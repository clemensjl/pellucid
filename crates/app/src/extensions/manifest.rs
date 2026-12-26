//! Was über eine Erweiterung in ihrem Manifest steht: Name, Symbol, Rechte. Bereitet ihren Ordner für die Laufzeit vor.
use base64::{Engine, prelude::BASE64_STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::{Path, PathBuf}};

use super::crx::{Res, id_of};

/// Skript, das `chrome.tabs` und Verwandte auf Pellucids Tabs abbildet. Neue Fassung oder andere Aufbereitung des
/// Manifests: `BRIDGE` erhöhen.
pub const SCRIPT: &str = include_str!("bridge.js");
pub const BRIDGE: u32 = 2;
/// Seite, die beim Klick aufs Symbol entscheidet, ob es ein Popup gibt.
pub const ACTION_PAGE: &str = "pellucid-action.html";

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rights {
    /// Alle Websites.
    pub all: bool,
    /// Host, mit `*.` davor samt Unterdomains.
    pub sites: BTreeSet<String>,
    /// Dateien auf dem PC. Aus dem Store nur mit `debugger`, siehe `no_files`.
    pub files: bool,
    /// Berechtigungen im Wortlaut des Manifests.
    pub can: BTreeSet<String>,
}

/// Rechte, die für sich allein nichts über dich verraten und nichts verändern.
const HARMLESS: &[&str] = &[
    "activeTab", "alarms", "contextMenus", "declarativeContent", "fontSettings", "gcm", "idle", "menus", "offscreen", "power",
    "scripting", "search", "sidePanel", "storage", "system.cpu", "system.display", "system.memory", "tts",
    "unlimitedStorage", "webRequestBlocking", "webRequestAuthProvider", "declarativeNetRequestWithHostAccess",
];

const ALL: &str = "<all_urls>";
fn is_file(pattern: &str) -> bool { pattern.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("file:")) }

/// `*` oder eine ganze Endung wie `*.com` und `*.co.uk`: praktisch jede Website.
fn wide(host: &str) -> bool {
    host == "*" || host.strip_prefix("*.").is_some_and(|h| psl::suffix(h.as_bytes()).is_some_and(|s| s.as_bytes() == h.as_bytes() && s.typ() == Some(psl::Type::Icann)))
}
/// Schließt `old` die Websites von `new` ein?
fn covers(old: &str, new: &str) -> bool {
    old == new || old.strip_prefix("*.").is_some_and(|d| new.trim_start_matches("*.").strip_suffix(d).is_some_and(|r| r.is_empty() || r.ends_with('.')))
}

/// Nimmt einer Erweiterung aus dem Store den Weg zu Dateien auf dem PC. WebView2 lädt jede Erweiterung ungepackt, und
/// solche dürfen mit `<all_urls>` auch `file://` lesen, ohne den Schalter, den Chrome dafür hat. `*://*/*` meint dieselben
/// Websites ohne Dateien. `declarativeNetRequestFeedback` verriete ungepackt jede geladene Adresse.
fn no_files(m: &mut Value) {
    fn clean(list: &mut Value) {
        let Some(list) = list.as_array_mut() else { return };
        let mut seen = BTreeSet::new();
        for p in list.iter_mut() { if p == ALL { *p = json!("*://*/*") } }
        list.retain(|p| p.as_str().is_none_or(|p| !is_file(p) && p != "declarativeNetRequestFeedback" && seen.insert(p.to_owned())));
    }
    for part in ["permissions", "optional_permissions", "host_permissions", "optional_host_permissions"] { if let Some(list) = m.get_mut(part) { clean(list) } }
    for part in ["content_scripts", "web_accessible_resources"] {
        let Some(all) = m.get_mut(part).and_then(Value::as_array_mut) else { continue };
        // Ohne eine einzige Adresse lehnte Chromium das ganze Manifest ab.
        all.retain_mut(|s| s.get_mut("matches").is_none_or(|list| { let some = list.as_array().is_some_and(|l| !l.is_empty()); clean(list); !some || list.as_array().is_some_and(|l| !l.is_empty()) }));
    }
}

impl Rights {
    fn read(m: &Value) -> Self {
        let mut r = Rights::default();
        let texts = |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect::<Vec<_>>();
        let scripts = m["content_scripts"].as_array().into_iter().flatten().flat_map(|s| texts(&s["matches"]));
        for p in texts(&m["permissions"]).into_iter().chain(texts(&m["host_permissions"])).chain(scripts) {
            if p == ALL { (r.all, r.files) = (true, true); continue }
            if is_file(&p) { r.files = true; continue }
            let Some((_, rest)) = p.split_once("://") else { r.can.insert(p); continue };
            let host = rest.split('/').next().unwrap_or_default().to_ascii_lowercase();
            let host = host.rsplit_once(':').filter(|(_, port)| port.bytes().all(|b| b == b'*' || b.is_ascii_digit())).map_or(host.as_str(), |(h, _)| h).trim_end_matches('.');
            if wide(host) { r.all = true } else if !host.is_empty() { r.sites.insert(host.into()); }
        }
        // Steuert jeden Tab, auch einen mit einer Datei darin.
        r.files |= r.can.contains("debugger");
        let sites = std::mem::take(&mut r.sites);
        r.sites = sites.iter().filter(|s| !sites.iter().any(|o| o != *s && covers(o, s))).cloned().collect();
        r
    }
    /// Was hier dazukommt, verglichen mit `old`.
    pub fn beyond(&self, old: &Rights) -> Rights {
        Rights {
            all: self.all && !old.all,
            sites: self.sites.iter().filter(|s| !old.all && !old.sites.iter().any(|o| covers(o, s))).cloned().collect(),
            files: self.files && !old.files,
            can: self.can.difference(&old.can).filter(|c| !HARMLESS.contains(&c.as_str())).cloned().collect(),
        }
    }
    pub fn none(&self) -> bool { !self.all && !self.files && self.sites.is_empty() && self.can.is_empty() }
    pub fn json(&self) -> Value {
        let (quiet, loud): (Vec<_>, Vec<_>) = self.can.iter().partition(|c| HARMLESS.contains(&c.as_str()));
        json!({"all": self.all, "sites": self.sites, "files": self.files, "can": loud, "technical": quiet})
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    /// `chrome`, `edge` oder `folder`.
    pub source: String,
    /// Ordner des Entwicklers bei `folder`.
    pub origin: String,
    /// Unser Ordner mit den ausgepackten Dateien.
    pub folder: PathBuf,
    pub on: bool,
    pub pinned: bool,
    /// Hat einen Knopf für die Leiste.
    pub action: bool,
    pub options: String,
    pub icon: String,
    pub rights: Rights,
    /// Weist den Service Worker dieser Erweiterung gegenüber Pellucid aus.
    pub token: String,
    pub bridge: u32,
    /// Neue Fassung, die mehr dürfen will und auf ein Ja wartet.
    pub waiting: Option<Box<Entry>>,
    /// Fassung, die der Nutzer abgelehnt hat.
    pub declined: String,
}

/// Chromium erlaubt im Manifest `//`-Kommentare und eine Bytemarke am Anfang.
fn parse(text: &str) -> Option<Value> {
    let text = text.trim_start_matches('\u{feff}');
    if let Ok(v) = serde_json::from_str(text) { return Some(v) }
    let (mut out, mut chars, mut inside) = (String::with_capacity(text.len()), text.chars().peekable(), false);
    while let Some(c) = chars.next() {
        match c {
            '\\' if inside => { out.push(c); out.extend(chars.next()); continue }
            '"' => inside = !inside,
            '/' if !inside && chars.peek() == Some(&'/') => { while chars.next_if(|c| *c != '\n').is_some() {} continue }
            _ => {}
        }
        out.push(c);
    }
    serde_json::from_str(&out).ok()
}

/// Löst `__MSG_name__` in der Sprache des Nutzers auf, sonst in der Vorgabe der Erweiterung.
fn say(dir: &Path, m: &Value, text: &str, lang: &str) -> String {
    let Some(key) = text.strip_prefix("__MSG_").and_then(|t| t.strip_suffix("__")) else { return text.into() };
    [lang, m["default_locale"].as_str().unwrap_or("en"), "en"].iter().filter(|l| l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).find_map(|l| {
        let words = parse(&fs::read_to_string(dir.join("_locales").join(l).join("messages.json")).ok()?)?;
        let (_, word) = words.as_object()?.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?;
        word["message"].as_str().map(str::to_owned)
    }).unwrap_or_else(|| key.into())
}

/// Ohne Zeichen, die die Leserichtung umdrehen oder unsichtbar sind: Damit gäbe sich ein Name als ein anderer aus.
fn short(text: &str, max: usize) -> String {
    let hidden = |c: char| matches!(c, '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}') || (c.is_control() && !c.is_whitespace());
    text.replace(hidden, "").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// Datei der Erweiterung aus einer Angabe im Manifest. Nie außerhalb ihres Ordners.
fn inside(dir: &Path, name: &str) -> Option<PathBuf> {
    // Schon das Nachsehen bei `\\server\freigabe` meldete den Nutzer dort an.
    if name.contains(['\\', ':']) { return None }
    let path = dir.join(name.trim_start_matches('/')).canonicalize().ok()?;
    path.starts_with(dir.canonicalize().ok()?).then_some(path)
}

/// Symbol als Bild-Adresse, möglichst nahe an 48 Pixeln.
fn icon(dir: &Path, m: &Value) -> String {
    let mut all: Vec<(i64, &str)> = [&m["icons"], &m["action"]["default_icon"]].into_iter().filter_map(Value::as_object).flatten()
        .filter_map(|(size, path)| Some((size.parse::<i64>().ok()?, path.as_str()?))).collect();
    all.sort_by_key(|(size, _)| (*size < 32, (size - 48).abs()));
    all.iter().map(|i| i.1).chain(m["action"]["default_icon"].as_str()).find_map(|name| {
        let mime = match name.rsplit('.').next()?.to_ascii_lowercase().as_str() { "png" => "png", "jpg" | "jpeg" => "jpeg", "webp" => "webp", "gif" => "gif", _ => return None };
        let data = fs::read(inside(dir, name)?).ok().filter(|d| d.len() < 200_000)?;
        Some(format!("data:image/{mime};base64,{}", BASE64_STANDARD.encode(data)))
    }).unwrap_or_default()
}

impl Entry {
    /// Liest einen frisch angelegten Ordner und richtet ihn her: fester Schlüssel, damit die Kennung bleibt, dazu unser Skript.
    /// `key` haben nur Pakete aus dem Store.
    pub fn prepare(folder: &Path, key: Option<&[u8]>, fallback: &str, lang: &str) -> Res<Entry> {
        let file = folder.join("manifest.json");
        let mut m = fs::read_to_string(&file).ok().and_then(|t| parse(&t)).filter(Value::is_object).ok_or("manifest")?;
        if m["manifest_version"].as_i64() != Some(3) { return Err("old") }
        if m.get("theme").is_some() || m.get("app").is_some() { return Err("kind") }
        if key.is_some() { no_files(&mut m) }
        let given = m["key"].as_str().map(|k| k.split_whitespace().collect::<String>()).and_then(|k| BASE64_STANDARD.decode(k).ok()).filter(|k| !k.is_empty());
        // Ein Entwicklerordner ohne Schlüssel bekommt einen aus seinem Pfad, so behält er Kennung und Daten.
        let key = key.map(<[u8]>::to_vec).or(given).unwrap_or_else(|| fallback.as_bytes().to_vec());
        let mut random = [0; 16];
        unsafe {
            use windows::Win32::Security::Cryptography::*;
            if BCryptGenRandom(None, &mut random, BCRYPT_USE_SYSTEM_PREFERRED_RNG).is_err() { return Err("disk") }
        }
        let text = |k: &str| say(folder, &m, m[k].as_str().unwrap_or_default(), lang);
        let options = m["options_ui"]["page"].as_str().or(m["options_page"].as_str()).unwrap_or_default().trim_start_matches('/').to_owned();
        let entry = Entry {
            id: id_of(&key), name: short(&text("name"), 60), description: short(&text("description"), 200), version: short(m["version"].as_str().unwrap_or("0"), 30),
            folder: folder.into(), on: true, action: m.get("action").is_some(), options, icon: icon(folder, &m), rights: Rights::read(&m),
            token: random.iter().map(|b| format!("{b:02x}")).collect(), bridge: BRIDGE, ..Default::default()
        };
        if entry.name.is_empty() { return Err("manifest") }
        m["key"] = json!(BASE64_STANDARD.encode(&key));
        entry.finish(&mut m)?;
        Ok(entry)
    }

    fn finish(&self, m: &mut Value) -> Res<()> {
        self.bridge_into(m)?;
        fs::write(self.folder.join("manifest.json"), serde_json::to_vec_pretty(m).unwrap_or_default()).map_err(|_| "disk")
    }

    /// Legt unser Skript vor den Service Worker. So ist es sicher vor dessen erster Zeile da.
    fn bridge_into(&self, m: &mut Value) -> Res<()> {
        let write = |name: &str, text: String| fs::write(self.folder.join(name), text).map_err(|_| "disk");
        write("pellucid-bridge.js", format!("({})({});\n", SCRIPT.trim().trim_end_matches(';'), json!({"token": self.token})))?;
        write(ACTION_PAGE, "<!doctype html><meta charset=\"utf-8\"><script src=\"pellucid-action.js\"></script>".into())?;
        write("pellucid-action.js", include_str!("action.js").into())?;
        let Some(worker) = m["background"]["service_worker"].as_str().map(|w| w.trim_start_matches('/').to_owned()) else { return Ok(()) };
        let (dir, name) = worker.rsplit_once('/').map_or(("", worker.as_str()), |(d, n)| (d, n));
        if name == "pellucid-worker.js" { return Ok(()) }
        if inside(&self.folder, &worker).is_none() { return Err("manifest") }
        let (bridge, own) = (json!("/pellucid-bridge.js"), json!(format!("./{name}")));
        // Im selben Ordner wie das Original, sonst fände es seine eigenen Teile nicht.
        let ours = if dir.is_empty() { "pellucid-worker.js".into() } else { format!("{dir}/pellucid-worker.js") };
        write(&ours, if m["background"]["type"] == "module" { format!("import {bridge};\nimport {own};\n") } else { format!("importScripts({bridge});\nimportScripts({own});\n") })?;
        m["background"]["service_worker"] = json!(ours);
        Ok(())
    }

    /// Nach einem Update von Pellucid: unsere Dateien auf den heutigen Stand bringen.
    pub fn refresh(&mut self) -> Res<()> {
        let mut m = fs::read_to_string(self.folder.join("manifest.json")).ok().and_then(|t| parse(&t)).filter(Value::is_object).ok_or("manifest")?;
        if self.source != "folder" { no_files(&mut m) }
        self.finish(&mut m)?;
        (self.rights, self.bridge) = (Rights::read(&m), BRIDGE);
        if self.waiting.as_mut().is_some_and(|w| w.refresh().is_err()) { self.waiting = None }
        Ok(())
    }

    pub fn json(&self) -> Value {
        json!({
            "id": self.id, "name": self.name, "description": self.description, "version": self.version, "source": self.source, "origin": self.origin,
            "on": self.on, "pinned": self.pinned, "action": self.action, "options": !self.options.is_empty(), "icon": self.icon, "rights": self.rights.json(),
            "waiting": self.waiting.as_ref().map(|w| json!({"version": w.version, "more": w.rights.beyond(&self.rights).json()})),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rights_and_their_growth() {
        let read = |v| Rights::read(&v);
        let old = read(json!({"permissions": ["storage", "tabs"], "host_permissions": ["*://*.orf.at/*"], "content_scripts": [{"matches": ["https://test.at/x"]}]}));
        assert_eq!(old.sites.iter().collect::<Vec<_>>(), ["*.orf.at", "test.at"]);
        assert!(!old.all && old.can.contains("tabs"));
        assert!(read(json!({"content_scripts": [{"matches": ["https://*/*"]}]})).all);
        let new = read(json!({"permissions": ["storage", "tabs", "alarms", "history"], "host_permissions": ["*://orf.at/*", "https://a.at/*"]}));
        let more = new.beyond(&old);
        assert!(!more.all && more.sites.len() == 1 && more.can.iter().eq(["history"]));
        assert!(old.beyond(&old).none());
        assert!(old.beyond(&Rights { all: true, can: old.can.clone(), ..Default::default() }).none());
    }

    #[test]
    fn wide_rights_look_wide() {
        let hosts = |list: &[&str]| Rights::read(&json!({"host_permissions": list}));
        for wide in ["*://*.com/*", "https://*.co.uk/*", "https://*:443/*", "*://*/*", "https://*.at:8080/*", "wss://*/"] { assert!(hosts(&[wide]).all, "{wide}") }
        let some = hosts(&["https://orf.at:443/*", "*://*.test.at/*", "https://a.test.at/*", "https://*.github.io/*", "https://CO.UK/*"]);
        assert!(!some.all && some.sites.iter().eq(["*.github.io", "*.test.at", "co.uk", "orf.at"]), "{some:?}");
        // Neue Subdomains sind mehr, schon erlaubte nicht.
        assert!(hosts(&["*://*.orf.at/*"]).beyond(&hosts(&["*://orf.at/*"])).sites.iter().eq(["*.orf.at"]));
        assert!(hosts(&["*://orf.at/*", "*://*.tv.orf.at/*"]).beyond(&hosts(&["*://*.orf.at/*"])).none());
        assert!(!hosts(&["*://xorf.at/*"]).beyond(&hosts(&["*://*.orf.at/*"])).none());
    }

    #[test]
    fn warned_rights_are_named() {
        let new = Rights::read(&json!({"permissions": ["declarativeNetRequestFeedback", "favicon", "system.storage", "ttsEngine", "wallpaper", "storage"]}));
        assert_eq!(new.beyond(&Rights::default()).can.len(), 5);
        assert_eq!(new.json()["technical"], json!(["storage"]));
        assert!(!new.files && Rights::read(&json!({"permissions": ["debugger"]})).files);
    }

    #[test]
    fn store_packages_reach_no_files() {
        let dir = std::env::temp_dir().join(format!("pellucid-dateien-{}", std::process::id()));
        let m = json!({"manifest_version": 3, "name": "Pro\u{202e}be", "version": "1", "permissions": ["tabs", "file:///*", "declarativeNetRequestFeedback"], "optional_permissions": ["<all_urls>", "declarativeNetRequestFeedback"],
            "host_permissions": ["<all_urls>", "FILE:///C:/*"], "optional_host_permissions": ["<all_urls>", "file:///*"], "content_scripts": [{"matches": ["<all_urls>", "*://*/*"], "js": ["a.js"]}, {"matches": ["file:///*"], "js": ["b.js"]}],
            "web_accessible_resources": [{"resources": ["*"], "matches": ["<all_urls>"]}]});
        let prepare = |key: Option<&[u8]>| {
            _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("manifest.json"), m.to_string()).unwrap();
            let e = Entry::prepare(&dir, key, "x", "de").unwrap();
            (e, fs::read_to_string(dir.join("manifest.json")).unwrap())
        };
        let (e, text) = prepare(Some(b"k"));
        for bad in ["<all_urls>", "file:", "FILE:", "Feedback", "b.js"] { assert!(!text.contains(bad), "{bad} in {text}") }
        assert!(e.rights.all && !e.rights.files && text.contains("a.js") && e.name == "Probe");
        // Der eigene Ordner bleibt, wie er ist, und sagt dafür, dass er Dateien lesen kann.
        let (mut e, text) = prepare(None);
        assert!(e.rights.files && text.contains("<all_urls>"));
        // Früher Installiertes wird nachgezogen.
        e.source = "chrome".into();
        e.refresh().unwrap();
        assert!(!e.rights.files && !fs::read_to_string(dir.join("manifest.json")).unwrap().contains("<all_urls>"));
        _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prepares_a_folder() {
        let dir = std::env::temp_dir().join(format!("pellucid-manifest-{}", std::process::id()));
        _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("_locales/de")).unwrap();
        fs::create_dir_all(dir.join("js")).unwrap();
        fs::write(dir.join("_locales/de/messages.json"), r#"{"Name": {"message": "Probe"}}"#).unwrap();
        fs::write(dir.join("js/bg.js"), "").unwrap();
        fs::write(dir.join("manifest.json"), "\u{feff}{ // Kommentar\n\"manifest_version\": 3, \"name\": \"__MSG_name__\", \"version\": \"1.2\", \"description\": \"a // b\", \"background\": {\"service_worker\": \"js/bg.js\"}}").unwrap();
        let e = Entry::prepare(&dir, None, r"C:\x", "de").unwrap();
        assert_eq!((e.name.as_str(), e.description.as_str(), e.version.as_str(), e.action), ("Probe", "a // b", "1.2", false));
        let m: Value = serde_json::from_slice(&fs::read(dir.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(m["background"]["service_worker"], "js/pellucid-worker.js");
        assert_eq!(id_of(&BASE64_STANDARD.decode(m["key"].as_str().unwrap()).unwrap()), e.id);
        assert!(fs::read_to_string(dir.join("js/pellucid-worker.js")).unwrap().contains("./bg.js"));
        // Zweites Mal: nichts doppelt einhängen.
        e.clone().refresh().unwrap();
        assert!(fs::read_to_string(dir.join("js/pellucid-worker.js")).unwrap().contains("./bg.js"));
        fs::write(dir.join("manifest.json"), r#"{"manifest_version": 2, "name": "alt"}"#).unwrap();
        assert_eq!(Entry::prepare(&dir, None, "", "de").unwrap_err(), "old");
        fs::write(dir.join("a.png"), "x").unwrap();
        assert!(inside(&dir, "/js/../a.png").is_some());
        for bad in [r"\\server\x\a.png", r"C:\Windows\win.ini", "../a.png", "//../a.png", "a.png:x"] { assert!(inside(&dir, bad).is_none(), "{bad}") }
        _ = fs::remove_dir_all(&dir);
    }
}
