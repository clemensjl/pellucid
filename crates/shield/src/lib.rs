//! Werbe- und Tracker-Blocker auf Braves `adblock`.
//!
//! Im Datenordner unter `shield/`: `sites.json` (Websites ohne Schild), `state.json` (Stand der Listen),
//! `<liste>.txt.gz` (geholte Listen) und `engine-<stand>.dat` (fertig übersetzt, wird nur eingeblendet).
//! Fehlt etwas oder ist es kaputt, gilt der Startbestand aus der exe.
mod lists;

use adblock::{Engine, engine::RegexDiscardPolicy, lists::{FilterSet, ParseOptions}, request::Request, resources::PermissionMask};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use flate2::{Compression, write::GzEncoder};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, RwLock, atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use lists::LISTS;

const DAY: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Document, Frame, Stylesheet, Image, Media, Font, Script, Xhr, Websocket, Ping, Other }

/// Was mit einer Anfrage geschieht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Block,
    /// Blocken, der Seite aber eine harmlose Ersatzdatei geben. Ohne sie brechen viele Seiten.
    Replace { mime: String, body: Vec<u8> },
}

#[derive(Debug, Default, Clone)]
pub struct Cosmetics {
    /// CSS, das Werbeflächen ausblendet.
    pub css: String,
    /// Scriptlets, die vor den Skripten der Seite laufen müssen.
    pub script: String,
    /// Regeln, die CSS allein nicht kann, als JSON-Liste für `page.js`.
    pub rules: String,
}

struct Ready {
    engine: Engine,
    /// Selektoren, die auf jeder Website gelten. Fremde Rahmen bekommen sie nicht.
    generic: HashSet<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    /// Letzte erfolgreiche Prüfung aller Listen, Millisekunden.
    checked: u64,
    /// Liste → ETag der geholten Fassung.
    lists: BTreeMap<String, String>,
}

pub struct Shield {
    dir: PathBuf,
    on: AtomicBool,
    off_sites: RwLock<BTreeSet<String>>,
    ready: RwLock<Option<Ready>>,
    updated: AtomicU64,
    /// Laden und Aktualisieren laufen nie gleichzeitig.
    work: Mutex<()>,
    sites_file: Mutex<()>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// `scheme://host:port` einer Webadresse, sonst `None`.
fn origin(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme != "http" && scheme != "https" { return None }
    let authority = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    (!authority.is_empty()).then(|| format!("{scheme}://{}", authority.to_ascii_lowercase()))
}

/// Name der Website ohne Port und ohne `www.`, leer bei allem außer http und https.
pub fn host(url: &str) -> String {
    let Some(origin) = origin(url) else { return String::new() };
    let authority = &origin[origin.find("://").unwrap() + 3..];
    let name = match authority.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => authority,
    };
    name.strip_prefix("www.").unwrap_or(name).into()
}

/// Erst daneben schreiben, dann tauschen: Ein Absturz hinterlässt nie eine halbe Datei.
fn write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)
}

fn sorted(set: &HashSet<String>) -> Vec<&String> {
    let mut v: Vec<_> = set.iter().collect();
    v.sort_unstable();
    v
}

impl Ready {
    fn new(mut engine: Engine) -> Self {
        engine.use_resources(lists::scriptlets());
        // Selten benutzte Muster länger behalten als die vorgesehenen drei Minuten: Neu übersetzen kostet Zeit auf dem Fenster-Thread.
        engine.set_regex_discard_policy(RegexDiscardPolicy {
            cleanup_interval: Duration::from_secs(300), discard_unused_time: Duration::from_secs(1800),
        });
        let generic = engine.url_cosmetic_resources("https://pellucid.invalid/").hide_selectors;
        Self { engine, generic }
    }

    fn load(path: &Path) -> Option<Self> {
        let file = fs::File::open(path).ok()?;
        let mut engine = Engine::default();
        // Sicher, weil die Datei nie verändert wird: Ein neuer Stand bekommt einen neuen Namen.
        // Die Prüfsumme darin fängt Beschädigungen ab.
        unsafe { engine.deserialize_from_owner(memmap2::Mmap::map(&file).ok()?).ok()? };
        Some(Self::new(engine))
    }

    fn check(&self, url: &str, source: &str, kind: Kind) -> Verdict {
        let kind = match kind {
            Kind::Document => return Verdict::Allow,
            Kind::Frame => "subdocument",
            Kind::Stylesheet => "stylesheet",
            Kind::Image => "image",
            Kind::Media => "media",
            Kind::Font => "font",
            Kind::Script => "script",
            Kind::Xhr => "xmlhttprequest",
            Kind::Websocket => "websocket",
            Kind::Ping => "ping",
            Kind::Other => "other",
        };
        let Ok(request) = Request::new(url, source, kind, "") else { return Verdict::Allow };
        let result = self.engine.check_network_request(&request);
        if !result.should_block() { return Verdict::Allow }
        // `data:<mime>;base64,<inhalt>`
        let replace = result.redirect.as_deref().and_then(|r| {
            let (mime, body) = r.strip_prefix("data:")?.split_once(";base64,")?;
            Some(Verdict::Replace { mime: mime.into(), body: BASE64_STANDARD.decode(body).ok()? })
        });
        replace.unwrap_or(Verdict::Block)
    }

    /// Fängt eine unbrauchbare Zusammenstellung ab, bevor sie eine gute ersetzt.
    fn sane(&self) -> bool {
        let blocked = |url| self.check(url, "https://example.com/", Kind::Script) != Verdict::Allow;
        blocked("https://securepubads.g.doubleclick.net/tag/js/gpt.js") && !blocked("https://example.com/app.js")
            && !blocked("https://upload.wikimedia.org/main.js")
    }

    /// `frame`: nur, was genau für diese Website gilt.
    fn cosmetics(&self, page: &str, frame: bool) -> Cosmetics {
        let mut r = self.engine.url_cosmetic_resources(page);
        if frame { r.hide_selectors.retain(|s| !self.generic.contains(s)) }
        // Jeder Selektor eine eigene Regel: Ein ungültiger risse sonst alle anderen mit.
        let mut css = hide(sorted(&r.hide_selectors));
        let mut rules = vec![];
        for rule in sorted(&r.procedural_actions) {
            match serde_json::from_str::<adblock::cosmetic_filter_cache::ProceduralOrActionFilter>(rule).ok().and_then(|f| f.as_css()) {
                Some((selector, style)) => css.push_str(&format!("{selector}{{{style}}}\n")),
                None => rules.push(rule.as_str()),
            }
        }
        let rules = if rules.is_empty() { String::new() } else { format!("[{}]", rules.join(",")) };
        Cosmetics { css, script: r.injected_script, rules }
    }
}

/// Macht aus Selektoren CSS.
pub fn hide<S: AsRef<str>>(selectors: impl IntoIterator<Item = S>) -> String {
    selectors.into_iter().fold(String::new(), |mut css, s| {
        css.push_str(s.as_ref());
        css.push_str("{display:none!important}\n");
        css
    })
}

impl Shield {
    /// Schnell und ohne Listen. Bis `load` fertig ist, lässt `block` alles durch.
    pub fn open(dir: &Path) -> Self {
        let dir = dir.join("shield");
        let sites = fs::read(dir.join("sites.json")).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default();
        Self {
            dir, on: AtomicBool::new(true), off_sites: RwLock::new(sites), ready: RwLock::new(None),
            updated: AtomicU64::new(0), work: Mutex::new(()), sites_file: Mutex::new(()),
        }
    }

    /// Lädt oder übersetzt die Listen. Nur auf einem Hintergrund-Thread aufrufen.
    pub fn load(&self) {
        let _work = self.work.lock().unwrap();
        if self.ready() { return }
        _ = fs::create_dir_all(&self.dir);
        // Beim letzten Übersetzen geholter Listen abgestürzt? Dann nicht noch einmal versuchen.
        let crashed = fs::remove_file(self.dir.join("compiling")).is_ok();
        let mut state = self.state();
        if crashed || state.checked < lists::seed_time() { state = State::default() }
        self.updated.store(state.checked.max(lists::seed_time()), Relaxed);
        let path = self.engine_path(&state);
        self.clean(&state, &path);
        let ready = Ready::load(&path).filter(Ready::sane).unwrap_or_else(|| {
            let ready = self.compile(&state, &path);
            if state.lists.is_empty() || ready.sane() { return ready }
            let state = State::default();
            self.compile(&state, &self.engine_path(&state))
        });
        self.swap(ready);
    }

    /// Die alte Engine freizugeben dauert. Unter der Sperre hielte das jede Anfrage auf.
    fn swap(&self, ready: Ready) {
        let old = self.ready.write().unwrap().replace(ready);
        drop(old);
    }

    pub fn ready(&self) -> bool { self.ready.read().unwrap().is_some() }

    /// Läuft auf dem Fenster-Thread bei jeder Anfrage: Mikrosekunden, kein Datenträger, kein Warten.
    pub fn block(&self, url: &str, page: &str, kind: Kind) -> bool {
        self.active_for(page) && self.check(url, page, kind) != Verdict::Allow
    }

    /// Wie `block`, mit Ersatzdatei und ohne Blick auf die Ausnahmen je Website.
    /// `source`: das Dokument, das anfragt. In einem Rahmen ist das der Rahmen, nicht die Seite.
    pub fn check(&self, url: &str, source: &str, kind: Kind) -> Verdict {
        // Nur http, https, ws, wss. `data:` und `blob:` kosten so nichts.
        if !(url.starts_with("http") || url.starts_with("ws")) { return Verdict::Allow }
        self.ready.read().unwrap().as_ref().map_or(Verdict::Allow, |r| r.check(url, source, kind))
    }

    pub fn cosmetics(&self, page: &str) -> Cosmetics {
        if !self.active_for(page) { return Cosmetics::default() }
        self.ready.read().unwrap().as_ref().map_or_else(Cosmetics::default, |r| r.cosmetics(page, false))
    }

    /// Fertiges Skript für `AddScriptToExecuteOnDocumentCreated`, wirkt nur in Dokumenten dieser Website.
    /// Die Zahl ändert sich, wenn sich der Inhalt ändert.
    pub fn document_script(&self, url: &str, frame: bool) -> Option<(u64, String)> {
        let origin = origin(url)?;
        let c = self.ready.read().unwrap().as_ref()?.cosmetics(url, frame);
        if c.css.is_empty() && c.script.is_empty() && c.rules.is_empty() { return None }
        let mut hash = DefaultHasher::new();
        // Die Scriptlets kommen in zufälliger Reihenfolge, ihre Länge reicht.
        (&origin, &c.css, &c.rules, c.script.len()).hash(&mut hash);
        let rules = if c.rules.is_empty() { "[]" } else { &c.rules };
        let script = format!(
            "{}({}, {}, {rules}, () => {{ const scriptletGlobals = {{}};\n{}\n}});",
            include_str!("page.js").trim_end(), serde_json::json!(origin), serde_json::json!(c.css), c.script,
        );
        Some((hash.finish(), script))
    }

    /// Selektoren für die Klassen und Kennungen, die auf der Seite wirklich vorkommen. Alle 13.000 allgemeinen
    /// Regeln in jedes Dokument zu geben, wäre teurer. Hintergrund-Thread.
    pub fn hide_present(&self, page: &str, classes: &[String], ids: &[String]) -> Vec<String> {
        let ready = self.ready.read().unwrap();
        let Some(r) = ready.as_ref() else { return vec![] };
        let page = r.engine.url_cosmetic_resources(page);
        if page.generichide { return vec![] }
        let mut found = r.engine.hidden_class_id_selectors(classes, ids, &page.exceptions);
        found.sort_unstable();
        found.dedup();
        found
    }

    pub fn set_enabled(&self, on: bool) { self.on.store(on, Relaxed) }
    pub fn enabled(&self) -> bool { self.on.load(Relaxed) }

    /// Schild für eine Website aus- oder einschalten. Bleibt gespeichert.
    pub fn set_site(&self, host: &str, on: bool) {
        let host = host.trim().to_ascii_lowercase();
        let host = host.strip_prefix("www.").unwrap_or(&host);
        if host.is_empty() { return }
        let mut sites = self.off_sites.write().unwrap();
        if on {
            // Auch wenn die Ausnahme an der übergeordneten Website hängt.
            sites.retain(|s| !covers(s, host));
        } else {
            sites.insert(host.into());
        }
    }

    /// Schreibt die Ausnahmen auf die Platte. Hintergrund-Thread.
    pub fn save_sites(&self) {
        let _file = self.sites_file.lock().unwrap();
        let json = serde_json::to_vec(&*self.off_sites.read().unwrap()).unwrap_or_default();
        _ = fs::create_dir_all(&self.dir);
        if let Err(e) = write(&self.dir.join("sites.json"), &json) { eprintln!("Schild-Ausnahmen: {e}") }
    }

    pub fn active_for(&self, page: &str) -> bool {
        if !self.enabled() { return false }
        let sites = self.off_sites.read().unwrap();
        if sites.is_empty() { return true }
        let host = host(page);
        !sites.iter().any(|s| covers(s, &host))
    }

    /// Stand der Listen in Millisekunden seit 1970.
    pub fn updated(&self) -> u64 { self.updated.load(Relaxed) }
    /// Letzte Prüfung über einen Tag her?
    pub fn due(&self) -> bool { now().saturating_sub(self.updated()) > DAY }

    /// Holt neue Listen. `true`, wenn sich etwas geändert hat. Hintergrund-Thread.
    pub fn update(&self) -> Result<bool, String> {
        let _work = self.work.lock().unwrap();
        fs::create_dir_all(&self.dir).map_err(disk)?;
        let mut state = self.state();
        if state.checked < lists::seed_time() { state = State::default() }
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .tls_config(ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build())
            .https_only(true)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(60)))
            .build().into();
        let (mut changed, mut failed) = (false, None);
        for list in &LISTS {
            let known = state.lists.get(list.id).filter(|_| self.list_path(list.id).exists()).cloned();
            match fetch(&agent, list, known.as_deref()) {
                Ok(None) => {}
                Ok(Some((etag, text))) => {
                    let mut gz = GzEncoder::new(vec![], Compression::fast());
                    let saved = gz.write_all(text.as_bytes()).and_then(|_| gz.finish()).and_then(|d| write(&self.list_path(list.id), &d));
                    saved.map_err(disk)?;
                    state.lists.insert(list.id.into(), etag);
                    changed = true;
                }
                Err(e) => failed = Some(e),
            }
        }
        if changed {
            let path = self.engine_path(&state);
            let ready = self.compile(&state, &path);
            if !ready.sane() {
                self.clean(&State::default(), &path);
                _ = fs::remove_file(self.dir.join("state.json"));
                return Err("err.lists_bad".into());
            }
            self.swap(ready);
            self.clean(&state, &path);
        }
        // Nur eine vollständige Prüfung zählt, sonst kommt der nächste Versuch früher.
        if failed.is_none() { state.checked = now() } else { state.checked = state.checked.max(lists::seed_time()) }
        self.updated.store(state.checked, Relaxed);
        write(&self.dir.join("state.json"), &serde_json::to_vec(&state).unwrap_or_default()).map_err(disk)?;
        failed.map_or(Ok(changed), Err)
    }

    fn list_path(&self, id: &str) -> PathBuf { self.dir.join(format!("{id}.txt.gz")) }

    fn state(&self) -> State {
        fs::read(self.dir.join("state.json")).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default()
    }

    fn engine_path(&self, state: &State) -> PathBuf {
        let mut hash = DefaultHasher::new();
        // Die erste Zahl hochzählen, wenn sich ändert, wie Listen übersetzt werden.
        (2u32, lists::seed_time(), &state.lists).hash(&mut hash);
        self.dir.join(format!("engine-{:016x}.dat", hash.finish()))
    }

    /// Entfernt alte Stände. Eine noch eingeblendete Datei lässt sich nicht löschen und bleibt bis zum nächsten Start.
    fn clean(&self, state: &State, engine: &Path) {
        for file in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let (path, name) = (file.path(), file.file_name().to_string_lossy().into_owned());
            let old_list = name.strip_suffix(".txt.gz").is_some_and(|id| !state.lists.contains_key(id));
            let old_engine = name.starts_with("engine-") && path != engine;
            if old_list || old_engine || name.ends_with(".tmp") { _ = fs::remove_file(path) }
        }
    }

    fn compile(&self, state: &State, path: &Path) -> Ready {
        let mut set = FilterSet::new(false);
        for list in &LISTS {
            let own = state.lists.contains_key(list.id).then(|| fs::read(self.list_path(list.id)).ok()).flatten();
            let text = own.and_then(|d| lists::unpack(&d)).unwrap_or_else(|| list.seed());
            let permissions = PermissionMask::from_bits(list.trusted as u8);
            set.add_filter_list(lists::conditions(&text), ParseOptions { permissions, ..Default::default() });
        }
        set.add_filter_list(lists::OWN.into(), ParseOptions::default());
        let marker = self.dir.join("compiling");
        if !state.lists.is_empty() { _ = fs::write(&marker, []) }
        let engine = Engine::new_with_filter_set(set);
        let saved = write(path, &engine.serialize());
        _ = fs::remove_file(marker);
        // Von der Platte eingeblendet belegt die Engine weniger eigenen Speicher.
        saved.ok().and_then(|_| Ready::load(path)).unwrap_or_else(|| Ready::new(engine))
    }
}

fn covers(site: &str, host: &str) -> bool {
    host.strip_suffix(site).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

fn disk(e: std::io::Error) -> String { format!("err.lists_save\n{e}") }
fn net(e: ureq::Error) -> String { eprintln!("Listen: {e}"); "err.lists_net".into() }

/// `None`: unverändert.
fn fetch(agent: &ureq::Agent, list: &lists::List, etag: Option<&str>) -> Result<Option<(String, String)>, String> {
    let mut request = agent.get(list.url);
    if let Some(etag) = etag.filter(|e| !e.is_empty()) { request = request.header("If-None-Match", etag) }
    let mut response = request.call().map_err(net)?;
    match response.status().as_u16() {
        304 => return Ok(None),
        200 => {}
        code => return Err(format!("err.lists_answer\n{code}")),
    }
    let etag = response.headers().get("etag").and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
    let text = response.body_mut().with_config().limit(16 << 20).read_to_string().map_err(net)?;
    if !list.plausible(&text) { return Err("err.lists_format".into()) }
    Ok(Some((etag, text)))
}

#[cfg(test)]
mod tests;
