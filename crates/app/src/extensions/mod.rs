//! Chrome-Erweiterungen. WebView2 führt sie aus, alles darum herum fehlt dort und steht hier: Installieren aus dem
//! Store, Verwalten, Knöpfe in der Leiste mit Popup, Updates. Entscheidungen und Grenzen: `docs/erweiterungen.md`.
//!
//! Sobald es Erweiterungen gibt, leben Oberfläche und Overlay in einem eigenen Profil (`view.rs`). Erweiterungen gelten nur im Profil der Webseiten
//! und erreichen sie darum nicht.
mod crx;
mod manifest;
mod popup;
mod store;

use serde_json::{Value, json};
use std::{any::Any, fs, path::{Path, PathBuf}, sync::{Mutex, atomic::{AtomicU64, Ordering}}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{Interface, PCWSTR, Result};

use crate::{background, browser::{Browser, START}, ipc::Reply, page, pdf, ui_thread, view::text, wide};
use crx::Res;
use manifest::{BRIDGE, Entry, SCRIPT};
pub use popup::{area as popup_area, close as close_popup, focus as focus_popup, left as popup_left, view as popup_view};

const DAY: u64 = 24 * 60 * 60 * 1000;

#[derive(Default)]
pub struct Extensions {
    list: Vec<Entry>,
    /// Aus dem Profil zu nehmen, sobald es bereit ist.
    gone: Vec<String>,
    /// Letzte Frage nach neuen Fassungen, Millisekunden.
    checked: u64,
    /// Wird die Laufzeit mit Erweiterungen gestartet? Ohne bleibt es aus, weil es jeden Start bremst.
    pub engine: bool,
    /// Geprüft und ausgepackt, wartet auf das Ja des Nutzers.
    staged: Option<Entry>,
    /// Zustimmung da, muss noch ins Profil.
    queue: Vec<Entry>,
    /// Mit Ja beantwortet, läuft aber erst mit dem nächsten Start der Laufzeit, siehe `install`.
    later: Vec<String>,
    /// Die Laufzeit ist gerade neu, alle Seiten haben also schon neu geladen.
    anew: bool,
    /// Der Knopf im Chrome Web Store lässt sich nicht mehr abfangen. Dann steht unserer in der Adressleiste.
    plain: bool,
    /// Gerade auf dem Weg ins Profil.
    loading: Vec<String>,
    /// Was die Oberfläche noch erzählen soll. Überlebt den Neustart der Laufzeit.
    news: Value,
    popup: Option<popup::Popup>,
    closed: Option<(String, Instant)>,
    /// Letzter Ruf eines Service Workers und was bis zur Ruhe danach noch leben muss, siehe `let_go`.
    called: Option<Instant>,
    leaving: Vec<(Instant, Box<dyn Any>)>,
}

fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }

impl Extensions {
    pub fn load(dir: &Path) -> Self {
        if crate::safe_mode() { return Self::default() }
        let saved: Value = fs::read(dir.join("extensions/index.json")).ok().and_then(|f| serde_json::from_slice(&f).ok()).unwrap_or_default();
        let part = |k: &str| saved[k].clone();
        let list: Vec<Entry> = serde_json::from_value(part("list")).unwrap_or_default();
        let gone: Vec<String> = serde_json::from_value(part("gone")).unwrap_or_default();
        Self { engine: !list.is_empty() || !gone.is_empty(), list, gone, checked: saved["checked"].as_u64().unwrap_or(0), ..Default::default() }
    }
    /// Name der Erweiterung, wie ihn der Nutzer kennt.
    pub fn name(&self, id: &str) -> Option<String> { self.list.iter().find(|e| e.id == id).map(|e| e.name.clone()) }
    fn find(&mut self, id: &str) -> Option<&mut Entry> { self.list.iter_mut().find(|e| e.id == id) }
    /// Aus dem Profil heraus. Der Vermerk bleibt, solange noch eine Fassung dorthin unterwegs ist.
    fn removed(&mut self, id: &str) { if !self.loading.iter().any(|l| l == id) { self.gone.retain(|g| g != id) } }
    /// Trägt ein, was im Profil angekommen ist, und gibt die abgelöste Fassung zurück. Was der Nutzer inzwischen
    /// umgestellt hat, gilt. Hat er die Erweiterung entfernt, kommt sie als Fehler zurück.
    fn settle(&mut self, mut entry: Entry) -> std::result::Result<Option<Entry>, Box<Entry>> {
        if self.gone.contains(&entry.id) { return Err(Box::new(entry)) }
        let Some(old) = self.find(&entry.id) else { self.list.push(entry); return Ok(None) };
        (entry.on, entry.pinned) = (old.on, old.pinned);
        let same = old.folder == entry.folder;
        if same {
            entry.declined = std::mem::take(&mut old.declined);
            let folder = |w: &Option<Box<Entry>>| w.as_ref().map(|w| w.folder.clone());
            if folder(&old.waiting) != folder(&entry.waiting) { entry.waiting = old.waiting.take() }
        }
        let old = std::mem::replace(old, entry);
        Ok((!same).then_some(old))
    }
}

fn root(b: &Browser) -> PathBuf { b.dir.join("extensions") }

/// Schreibt die Liste. Ein älterer Stand überschreibt nie einen neueren.
fn save(b: &Browser) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    static WRITTEN: Mutex<u64> = Mutex::new(0);
    let (file, nr) = (root(b).join("index.json"), NEXT.fetch_add(1, Ordering::Relaxed));
    let e = &b.extensions;
    let data = json!({"list": e.list, "gone": e.gone, "checked": e.checked}).to_string();
    background(move || {
        let mut written = WRITTEN.lock().unwrap();
        if *written > nr { return }
        *written = nr;
        let part = file.with_extension("part");
        if let Err(e) = fs::write(&part, data).and_then(|_| fs::rename(&part, &file)) { eprintln!("Erweiterungen: {e}") }
    });
}

pub fn json(b: &Browser) -> Value {
    let e = &b.extensions;
    json!({"list": e.list.iter().map(Entry::json).collect::<Vec<_>>(), "news": e.news, "later": !e.engine && !e.list.is_empty(), "plain": e.plain})
}
fn changed(b: &Browser) {
    save(b);
    b.emit("ext", json(b));
}

// ---- Start und Laufzeit

/// Neue WebView2-Umgebung ist da.
pub fn engine_ready(b: &mut Browser) {
    if crate::safe_mode() { return }
    if !b.extensions.queue.is_empty() { return flush(b) }
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ui_thread::after(4000, |b| if b.extensions.engine { sync(b); sweep(b) });
        ui_thread::after(5 * 60_000, check_later);
    });
}

fn check_later(b: &mut Browser) {
    ui_thread::after(3 * 60 * 60_000, check_later);
    if now().saturating_sub(b.extensions.checked) >= DAY { check(b, |_, _| {}) }
}

/// Profil der Webseiten, in dem die Erweiterungen liegen.
fn web_profile(b: &mut Browser, then: impl FnOnce(&mut Browser, Result<ICoreWebView2Profile7>) + 'static) {
    page::web(b, |b, web| then(b, web.and_then(|w| unsafe { w.cast::<ICoreWebView2_13>()?.Profile()?.cast() })));
}

/// Vor dem Neustart der Laufzeit: alles loslassen, was an der alten hängt.
pub fn engine_gone(b: &mut Browser) {
    close_popup(b);
    b.extensions.leaving.clear();
}

const QUIET: Duration = Duration::from_millis(1500);

/// Baut eine View (oder das Popup darum) erst ab, wenn die Rufe der Service Worker verstummt sind. Sie muss schon
/// unsichtbar sein. Edge hängt jeden Ruf an die View, die zuletzt vorn war. Verschwindet sie währenddessen, greift
/// der Browser-Prozess auf freigegebenen Speicher zu und stürzt ab (Laufzeit 159). NordPass ruft beim Schließen
/// seines Popups zweimal kurz hintereinander und trifft genau das.
pub fn let_go(b: &mut Browser, what: impl Any) {
    fn wait(b: &mut Browser) {
        if !called_lately(b) { b.extensions.leaving.retain(|(since, _)| since.elapsed() < QUIET) }
        if !b.extensions.leaving.is_empty() { ui_thread::after(300, wait) }
    }
    b.extensions.leaving.push((Instant::now(), Box::new(what)));
    if b.extensions.leaving.len() == 1 { ui_thread::after(300, wait) }
}
pub fn called_lately(b: &Browser) -> bool { b.extensions.called.is_some_and(|t| t.elapsed() < QUIET) }

/// Was im Profil liegt: Kennung, eingeschaltet, Objekt.
type Installed = Vec<(String, bool, ICoreWebView2BrowserExtension)>;

fn installed(b: &mut Browser, then: impl FnOnce(&mut Browser, Installed) + 'static) {
    web_profile(b, move |_, p| {
        let Ok(p) = p else { return };
        let mut then = Some(then);
        let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, list| {
            let mut all = vec![];
            if let Some(list) = list { unsafe {
                let mut n = 0;
                list.Count(&mut n)?;
                for i in 0..n {
                    let e = list.GetValueAtIndex(i)?;
                    let mut on = Default::default();
                    e.IsEnabled(&mut on)?;
                    all.push((text(|p| e.Id(p)), on.as_bool(), e));
                }
            } }
            if let Some(then) = then.take() { ui_thread::later(move |b| then(b, all)) }
            Ok(())
        }));
        unsafe { _ = p.GetBrowserExtensions(&handler) };
    });
}

/// Gleicht das Profil mit unserer Liste ab: Entferntes heraus, Fehlendes hinein, an und aus wie gewählt.
fn sync(b: &mut Browser) {
    installed(b, |b, all| {
        // Vergessen erst, wenn es wirklich heraus ist. Sonst liefe es nach einem Fehlschlag unbemerkt weiter.
        let x = &mut b.extensions;
        x.gone.retain(|id| x.loading.contains(id) || all.iter().any(|i| i.0 == *id));
        for id in &x.gone { if let Some((_, _, e)) = all.iter().find(|i| i.0 == *id) { remove(e, id) } }
        for mut entry in b.extensions.list.clone() {
            match all.iter().find(|i| i.0 == entry.id) {
                Some((_, on, e)) if entry.bridge == BRIDGE => if *on != entry.on { enable(e, entry.on) },
                _ => {
                    background(move || {
                        let ok = entry.bridge == BRIDGE || entry.refresh().is_ok();
                        ui_thread::remote(move |b| if ok && b.extensions.find(&entry.id).is_some_and(|e| e.folder == entry.folder) { b.extensions.queue.push(entry); flush(b) });
                    });
                }
            }
        }
        save(b);
    });
}

fn enable(e: &ICoreWebView2BrowserExtension, on: bool) {
    unsafe { _ = e.Enable(on, &BrowserExtensionEnableCompletedHandler::create(Box::new(|r| { if let Err(e) = r { eprintln!("Erweiterung: {e}") } Ok(()) }))) };
}
fn remove(e: &ICoreWebView2BrowserExtension, id: &str) {
    let id = id.to_owned();
    unsafe { _ = e.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(move |r| {
        match r { Ok(()) => ui_thread::later(move |b| { b.extensions.removed(&id); save(b) }), Err(e) => eprintln!("Erweiterung: {e}") }
        Ok(())
    }))) };
}

/// Löscht Ordner, die niemand mehr braucht. WebView2 hält sie bis zum Neustart offen, darum beim Start.
fn sweep(b: &Browser) {
    let e = &b.extensions;
    let used: Vec<PathBuf> = e.list.iter().chain(e.list.iter().filter_map(|e| e.waiting.as_deref())).chain(&e.staged).chain(&e.queue).map(|e| e.folder.clone()).collect();
    let root = root(b);
    background(move || for dir in fs::read_dir(root).into_iter().flatten().flatten().filter(|d| d.path().is_dir()) {
        // Frische Ordner gehören vielleicht zu einer Installation, die gerade läuft.
        let old = dir.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|t| t > Duration::from_secs(600)));
        if old && !used.contains(&dir.path()) { _ = fs::remove_dir_all(dir.path()) }
    });
}

/// Bringt alles, wozu der Nutzer Ja gesagt hat, ins Profil. Gleiche Kennung ersetzt die alte Fassung.
fn flush(b: &mut Browser) {
    if b.extensions.queue.is_empty() { return }
    let anew = std::mem::take(&mut b.extensions.anew);
    web_profile(b, move |b, p| {
        for entry in std::mem::take(&mut b.extensions.queue) {
            let Ok(p) = &p else { added(b, entry, None, anew); continue };
            let path = wide(&entry.folder.to_string_lossy());
            let mut waiting = Some(entry.clone());
            b.extensions.loading.push(entry.id.clone());
            let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |result, e| {
                if let Err(e) = &result { eprintln!("Erweiterung: {e}") }
                if let Some(entry) = waiting.take() { ui_thread::later(move |b| added(b, entry, e, anew)) }
                Ok(())
            }));
            if unsafe { p.AddBrowserExtension(PCWSTR(path.as_ptr()), &handler) }.is_err() { added(b, entry, None, anew) }
        }
    });
}

fn added(b: &mut Browser, entry: Entry, e: Option<ICoreWebView2BrowserExtension>, anew: bool) {
    if let Some(i) = b.extensions.loading.iter().position(|id| *id == entry.id) { b.extensions.loading.remove(i); }
    let good = e.filter(|e| {
        let id = text(|p| unsafe { e.Id(p) });
        if id != entry.id { remove(e, &id) }
        id == entry.id
    });
    let first = b.extensions.later.iter().position(|id| *id == entry.id).map(|i| b.extensions.later.remove(i)).is_some();
    let known = b.extensions.find(&entry.id).map(|e| e.folder == entry.folder).filter(|_| !first);
    let (id, name) = (entry.id.clone(), entry.name.clone());
    let Some(e) = good else {
        let gone = b.extensions.gone.contains(&id);
        if known != Some(true) && !gone { b.extensions.news = json!({"kind": "failed", "id": id, "name": name}) }
        return changed(b);
    };
    match b.extensions.settle(entry) {
        Ok(before) => {
            if b.extensions.find(&id).is_some_and(|e| !e.on) { enable(&e, false) }
            if known != Some(true) { b.extensions.news = json!({"kind": if known.is_some() { "updated" } else { "added" }, "id": id, "name": name, "anew": anew}) }
            if let Some(before) = before { background(move || _ = fs::remove_dir_all(before.folder)) }
        }
        Err(entry) => {
            remove(&e, &id);
            background(move || _ = fs::remove_dir_all(entry.folder));
        }
    }
    changed(b);
}

// ---- Holen und Installieren

fn engine_version(b: &Browser) -> String {
    let all = b.env.as_ref().map(|e| text(|p| unsafe { e.BrowserVersionString(p) })).unwrap_or_default();
    all.split(' ').next().filter(|v| !v.is_empty()).unwrap_or("159.0.0.0").into()
}

fn fresh(root: &Path) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    root.join(format!("{}-{}", now(), N.fetch_add(1, Ordering::Relaxed)))
}

/// Läuft im Hintergrund. Scheitert etwas, bleibt kein halber Ordner zurück.
fn fetch(root: &Path, source: &str, id: &str, engine: &str, lang: &str) -> Res<Entry> {
    let file = store::package(source, id, engine)?;
    let (key, zip) = crx::verify(&file, id)?;
    build(root, |to| crx::unpack(zip, to), Some(key), "", lang).map(|e| Entry { source: source.into(), ..e })
}
fn from_folder(root: &Path, from: &str, lang: &str) -> Res<Entry> {
    if !Path::new(from).join("manifest.json").is_file() { return Err("nomanifest") }
    build(root, |to| crx::copy(Path::new(from), to), None, from, lang).map(|e| Entry { source: "folder".into(), origin: from.into(), ..e })
}
fn build(root: &Path, fill: impl FnOnce(&Path) -> Res<()>, key: Option<&[u8]>, fallback: &str, lang: &str) -> Res<Entry> {
    let to = fresh(root);
    let entry = fs::create_dir_all(&to).map_err(|_| "disk").and_then(|_| fill(&to)).and_then(|_| Entry::prepare(&to, key, fallback, lang));
    if entry.is_err() { _ = fs::remove_dir_all(&to) }
    entry
}

/// Kurzname der Sprache, wie ihn `_locales` verwendet.
fn lang(b: &Browser) -> &'static str { if b.german() { "de" } else { "en" } }

/// Legt eine geprüfte Erweiterung bereit und zeigt der Oberfläche, was sie dürfen will.
fn stage(b: &mut Browser, entry: Entry, reply: Reply) {
    let known = b.extensions.find(&entry.id).map(|e| e.version.clone());
    let mut shown = entry.json();
    shown["installed"] = json!(known);
    shown["later"] = json!(!b.extensions.engine && !alone(b));
    if let Some(old) = b.extensions.staged.replace(entry) { background(move || _ = fs::remove_dir_all(old.folder)) }
    reply.send(Ok(shown));
}

fn install(b: &mut Browser, mut entry: Entry) {
    if let Some(old) = b.extensions.find(&entry.id) {
        (entry.on, entry.pinned) = (old.on, old.pinned);
    } else {
        // Die ersten paar gleich sichtbar, danach entscheidet der Nutzer.
        entry.pinned = entry.action && b.extensions.list.iter().filter(|e| e.pinned).count() < 3;
    }
    b.extensions.gone.retain(|id| *id != entry.id);
    b.extensions.queue.push(entry);
    if b.extensions.engine { return flush(b) }
    if alone(b) { return switch_on(b) }
    // Erweiterungen kann WebView2 nur beim Start der Laufzeit einschalten, und mit ihr gingen alle offenen Seiten zu.
    // Video, Anruf und halb ausgefülltes Formular sind wichtiger: Die erste Erweiterung wartet auf den nächsten Start.
    for entry in std::mem::take(&mut b.extensions.queue) {
        let (id, name) = (entry.id.clone(), entry.name.clone());
        if !b.extensions.later.contains(&id) { b.extensions.later.push(id.clone()) }
        b.extensions.news = json!({"kind": "later", "id": id, "name": name});
        if let Ok(Some(before)) = b.extensions.settle(entry) { background(move || _ = fs::remove_dir_all(before.folder)) }
    }
    changed(b);
}

/// Ist außer Store-Seiten nichts geladen, stört ein Neustart der Laufzeit niemanden.
fn alone(b: &Browser) -> bool {
    !b.page.downloads.running() && b.tabs.iter().filter(|t| t.view.is_some()).all(|t| store::is_store(&t.url) && !t.audible)
}

/// Startet die Laufzeit mit Erweiterungen neu. Alle Tabs laden dabei neu.
fn switch_on(b: &mut Browser) {
    // Was in einem PDF noch nicht gespeichert ist, darf dabei nicht verschwinden.
    let tabs = b.tabs.iter().map(|t| t.id).collect();
    pdf::before(b, tabs, Box::new(|b| if !b.extensions.engine {
        let x = &mut b.extensions;
        for e in &x.list { if !x.queue.iter().any(|q| q.id == e.id) { x.queue.push(e.clone()) } }
        if x.queue.is_empty() { return }
        (x.engine, x.anew) = (true, true);
        b.change_engine();
    }));
}

/// Fragt nach neuen Fassungen und holt sie. Wollen sie nicht mehr dürfen als bisher, gelten sie gleich.
fn check(b: &mut Browser, done: impl FnOnce(&mut Browser, Res<usize>) + Send + 'static) {
    let (root, engine, lang) = (root(b), engine_version(b), lang(b));
    let list: Vec<Entry> = b.extensions.list.iter().filter(|e| e.source != "folder").cloned().collect();
    if list.is_empty() { return done(b, Ok(0)) }
    background(move || {
        let (mut found, mut failed) = (vec![], None);
        for source in ["chrome", "edge"] {
            let ask: Vec<_> = list.iter().filter(|e| e.source == source).map(|e| {
                // Was schon bereitliegt oder abgelehnt ist, nicht noch einmal holen.
                let known = e.waiting.as_ref().map(|w| &w.version).or(Some(&e.declined).filter(|v| !v.is_empty())).unwrap_or(&e.version);
                (e.id.clone(), known.clone())
            }).collect();
            if ask.is_empty() { continue }
            match store::newer(source, &ask, &engine) {
                Ok(ids) => for id in ids {
                    match fetch(&root, source, &id, &engine, lang) { Ok(e) => found.push(e), Err(e) => failed = Some(e) }
                },
                Err(e) => failed = Some(e),
            }
        }
        ui_thread::remote(move |b| {
            let n = found.len();
            if failed.is_none() { b.extensions.checked = now() }
            for entry in found { offer(b, entry) }
            save(b);
            done(b, failed.map_or(Ok(n), Err));
        });
    });
}

fn offer(b: &mut Browser, new: Entry) {
    let Some(old) = b.extensions.find(&new.id) else { return background(move || _ = fs::remove_dir_all(new.folder)) };
    // Eine ältere Fassung brächte behobene Lücken zurück.
    if !store::later(&new.version, &old.version) { return background(move || _ = fs::remove_dir_all(new.folder)) }
    if new.rights.beyond(&old.rights).none() { return install(b, new) }
    if let Some(before) = old.waiting.replace(Box::new(new)) { background(move || _ = fs::remove_dir_all(before.folder)) }
    changed(b);
}

// ---- Verbindung zu den Seiten der Erweiterungen

/// Hängt unser Skript an eine View. Es wirkt nur auf Seiten von Erweiterungen.
pub fn listen(web: &ICoreWebView2, popup: bool, blank: bool) {
    let js = wide(&format!("({})({});", SCRIPT.trim(), json!({"popup": popup, "blank": blank})));
    let mut token = 0;
    unsafe {
        _ = web.AddScriptToExecuteOnDocumentCreated(PCWSTR(js.as_ptr()), None);
        _ = web.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            // Den Absender nennt WebView2, nicht die Seite.
            let Some(id) = owner(&text(|p| args.Source(p))) else { return Ok(()) };
            let message: Value = serde_json::from_str(&text(|p| args.WebMessageAsJson(p))).unwrap_or_default();
            let what = message["pellucid"].clone();
            if !what.is_null() { ui_thread::later(move |b| told(b, &id, &what, popup)) }
            Ok(())
        })), &mut token);
        if popup {
            _ = web.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                let Some(args) = args else { return Ok(()) };
                args.SetHandled(true)?;
                let url = text(|p| args.Uri(p));
                let mut by_user = Default::default();
                args.IsUserInitiated(&mut by_user)?;
                let by_user = by_user.as_bool();
                ui_thread::later(move |b| if is_worker(&url) { from_worker(b, &url, by_user) } else if ["https://", "http://"].iter().any(|s| url.starts_with(s)) {
                    b.open(&url, None, false);
                    close_popup(b);
                });
                Ok(())
            })), &mut token);
        }
    }
}

pub fn attach(b: &Browser, tab: u32, web: &ICoreWebView2) {
    if b.extensions.engine { listen(web, false, false) }
    let (js, mut token) = (wide(include_str!("store.js")), 0);
    unsafe {
        _ = web.AddScriptToExecuteOnDocumentCreated(PCWSTR(js.as_ptr()), None);
        _ = web.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            if !store::is_store(&text(|p| args.Source(p))) { return Ok(()) }
            let message: Value = serde_json::from_str(&text(|p| args.WebMessageAsJson(p))).unwrap_or_default();
            let what = message["store"].clone();
            if !what.is_null() { ui_thread::later(move |b| offered(b, tab, &what)) }
            Ok(())
        })), &mut token);
    }
}

/// Der Knopf auf der Seite des Chrome Web Store. Mehr als unsere Frage öffnen kann die Seite damit nicht.
fn offered(b: &mut Browser, tab: u32, what: &Value) {
    if what == "plain" {
        if !std::mem::replace(&mut b.extensions.plain, true) { b.emit("ext", json(b)) }
    } else if what == "manage" && b.active == tab {
        b.open("pellucid:extensions", Some(tab), false);
    } else if let Some(id) = what["add"].as_str().filter(|id| crx::valid_id(id)) && b.active == tab {
        b.emit("ext.add", json!({"url": format!("https://chromewebstore.google.com/detail/{id}")}));
    }
}

/// Kennung aus `chrome-extension://<kennung>/…`.
fn owner(url: &str) -> Option<String> {
    let id = url.strip_prefix("chrome-extension://")?.split('/').next()?;
    crx::valid_id(id).then(|| id.into())
}

/// Manifeste der eingeschalteten Erweiterungen. `sets_proxy` liest sie, das gehört nicht auf den Fenster-Thread.
pub fn manifests(b: &Browser) -> Vec<PathBuf> { b.extensions.list.iter().filter(|e| e.on).map(|e| e.folder.join("manifest.json")).collect() }
/// Kann eine davon den Weg ins Netz umlenken? Auch ein Recht, um das sie erst später bittet, zählt.
pub fn sets_proxy(manifests: &[PathBuf]) -> bool { manifests.iter().any(|m| fs::read_to_string(m).is_ok_and(|t| t.contains("\"proxy\""))) }

pub fn same_owner(from: &str, to: &str) -> bool { owner(from).is_some_and(|id| owner(to) == Some(id)) }

const WORKER: &str = "https://pellucid.invalid/";

/// Ein Service Worker hat keinen anderen Weg zu uns als einen neuen Tab mit dieser Adresse. Der Schlüssel darin nennt
/// die Erweiterung. Geheim ist er nicht immer: Gibt sie alle ihre Dateien frei, kann eine Webseite ihn lesen. Als Herkunft
/// nennt WebView2 auch bei echten Rufen die Seite, die gerade vorn ist. Sie gelten aber immer als vom Nutzer gewollt.
/// Eine Webseite braucht dafür einen Klick und könnte dann ohnehin ein Fenster öffnen.
pub fn from_worker(b: &mut Browser, url: &str, by_user: bool) {
    if !by_user { return }
    let Some((token, what)) = url.strip_prefix(WORKER).and_then(|r| r.split_once('#')) else { return };
    let id = b.extensions.list.iter().find(|e| !e.token.is_empty() && e.token == token).map(|e| e.id.clone());
    if id.is_some() { b.extensions.called = Some(Instant::now()) }
    if let (Some(id), Ok(what)) = (id, serde_json::from_str(&unescape(what))) { told(b, &id, &what, false) }
}
pub fn is_worker(url: &str) -> bool { url.starts_with(WORKER) }

fn unescape(text: &str) -> String {
    let (mut out, bytes, mut i) = (vec![], text.as_bytes(), 0);
    while let Some(c) = bytes.get(i) {
        let hex = bytes.get(i + 1..i + 3).filter(|_| *c == b'%').and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(*c));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Bitte einer Erweiterung. Mehr als Tabs öffnen und zeigen kann sie hier nicht.
fn told(b: &mut Browser, id: &str, what: &Value, popup: bool) {
    if b.extensions.find(id).is_none_or(|e| !e.on) { return }
    if popup && !what["size"].is_null() && b.extensions.popup.as_ref().is_some_and(|p| p.id == id) { return popup::sized(b, what) }
    if let Some(url) = what["open"].as_str() {
        let background = what["active"] == false;
        let url = if url.is_empty() { START } else { url };
        let own = owner(url).is_some_and(|o| o == id);
        if !own && url != START && !["https://", "http://", "about:blank"].iter().any(|s| url.starts_with(s)) { return }
        // Schlafende Tabs sieht die Erweiterung nicht und öffnete ihre Seite sonst nach jedem Start noch einmal.
        let page = |u: &str| u.split('#').next().map(str::to_owned);
        let asleep = b.tabs.iter().find(|t| own && t.view.is_none() && page(&t.url) == page(url)).map(|t| t.id);
        match asleep { Some(tab) if !background => b.select(tab), _ => _ = b.open(url, None, background) }
        if !background { close_popup(b) }
    } else if let Some(url) = what["focus"]["url"].as_str().filter(|u| !u.is_empty()) {
        let title = what["focus"]["title"].as_str().unwrap_or_default();
        let hits: Vec<_> = b.tabs.iter().filter(|t| t.url == url).collect();
        let Some(tab) = hits.iter().find(|t| t.title == title).or(hits.first()).map(|t| t.id) else { return };
        if tab != b.active { b.select(tab) }
        close_popup(b);
    }
}

// ---- Befehle

pub fn command(b: &mut Browser, cmd: &str, args: &Value, reply: Reply) {
    let id = args["id"].as_str().unwrap_or_default().to_owned();
    let on = args["on"] == true;
    match cmd {
        "ext.list" => return reply.send(Ok(json(b))),
        "ext.seen" => b.extensions.news = Value::Null,
        "ext.look" => {
            let Some((source, id)) = store::parse(args["url"].as_str().unwrap_or_default()) else { return reply.send(Err("missing".into())) };
            let (root, engine, lang) = (root(b), engine_version(b), lang(b));
            return background(move || {
                let entry = fetch(&root, source, &id, &engine, lang);
                ui_thread::remote(move |b| match entry { Ok(e) => stage(b, e, reply), Err(e) => reply.send(Err(e.into())) });
            });
        }
        "ext.folder" => {
            let (root, lang, owner) = (root(b), lang(b), b.hwnd.0 as isize);
            return background(move || {
                let Some(from) = pick_folder(owner) else { return reply.send(Ok(Value::Null)) };
                let entry = from_folder(&root, &from, lang);
                ui_thread::remote(move |b| match entry { Ok(e) => stage(b, e, reply), Err(e) => reply.send(Err(e.into())) });
            });
        }
        "ext.reload" => {
            let Some(from) = b.extensions.find(&id).filter(|e| e.source == "folder").map(|e| e.origin.clone()) else { return reply.send(Err("missing".into())) };
            let (root, lang) = (root(b), lang(b));
            return background(move || {
                let entry = from_folder(&root, &from, lang);
                ui_thread::remote(move |b| match entry {
                    // Inzwischen entfernt.
                    Ok(e) if b.extensions.find(&id).is_none() => { background(move || _ = fs::remove_dir_all(e.folder)); reply.send(Err("missing".into())) }
                    Ok(e) => { install(b, e); reply.ok() }
                    Err(e) => reply.send(Err(e.into())),
                });
            });
        }
        "ext.install" => match b.extensions.staged.take_if(|e| e.id == id) {
            Some(entry) => install(b, entry),
            None => return reply.send(Err("missing".into())),
        },
        // Der Neustart der Laufzeit bräche laufende Downloads ab.
        "ext.start" => if !b.extensions.engine {
            if b.page.downloads.running() { return reply.send(Err("downloads".into())) }
            switch_on(b);
        },
        "ext.forget" => if let Some(old) = b.extensions.staged.take() { background(move || _ = fs::remove_dir_all(old.folder)) },
        "ext.on" => {
            if let Some(e) = b.extensions.find(&id) { e.on = on }
            installed(b, move |_, all| if let Some((_, _, e)) = all.iter().find(|i| i.0 == id) { enable(e, on) });
            changed(b);
        }
        "ext.pin" => { if let Some(e) = b.extensions.find(&id) { e.pinned = on } changed(b) }
        "ext.remove" => {
            let e = &mut b.extensions;
            if e.popup.as_ref().is_some_and(|p| p.id == id) { close_popup(b) }
            let e = &mut b.extensions;
            let Some(i) = e.list.iter().position(|e| e.id == id) else { return reply.send(Err("missing".into())) };
            let old = e.list.remove(i);
            e.queue.retain(|q| q.id != id);
            e.later.retain(|l| *l != id);
            // Gemerkt, falls das Entfernen erst nach einem Neustart gelingt.
            if e.engine { e.gone.push(id.clone()) }
            for tab in b.tabs.iter().filter(|t| owner(&t.url).is_some_and(|o| o == id)).map(|t| t.id).collect::<Vec<_>>() { b.close(tab) }
            changed(b);
            if b.extensions.engine { sync(b) }
            ui_thread::after(3000, move |_| background(move || {
                for dir in std::iter::once(old.folder).chain(old.waiting.map(|w| w.folder)) { _ = fs::remove_dir_all(dir) }
            }));
        }
        "ext.options" => if b.extensions.engine && let Some(page) = b.extensions.find(&id).filter(|e| e.on && !e.options.is_empty()).map(|e| format!("chrome-extension://{id}/{}", e.options)) {
            match b.tabs.iter().find(|t| t.url.split('#').next() == Some(&page)).map(|t| t.id) { Some(tab) => b.select(tab), None => _ = b.open(&page, None, false) }
        },
        "ext.click" => if b.extensions.engine && b.extensions.find(&id).is_some_and(|e| e.on && e.action) {
            popup::open(b, &id, (args["x"].as_f64().unwrap_or(0.0), args["y"].as_f64().unwrap_or(0.0)));
        },
        "ext.check" => return check(b, move |_, r| reply.send(r.map(|n| json!(n)).map_err(Into::into))),
        "ext.accept" => if let Some(new) = b.extensions.find(&id).and_then(|e| e.waiting.take()) { install(b, *new) },
        "ext.decline" => {
            if let Some(e) = b.extensions.find(&id) && let Some(new) = e.waiting.take() {
                let Entry { version, folder, .. } = *new;
                e.declined = version;
                background(move || _ = fs::remove_dir_all(folder));
            }
            changed(b);
        }
        _ => return reply.send(Err(format!("{cmd} gibt es nicht"))),
    }
    reply.ok();
}

/// Ordnerauswahl von Windows, in einem eigenen Thread, damit das Fenster weiterläuft.
fn pick_folder(owner: isize) -> Option<String> {
    use windows::Win32::{Foundation::HWND, System::Com::*, UI::Shell::*};
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let picked = (|| {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
            dialog.Show(Some(HWND(owner as _)))?;
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_string().unwrap_or_default();
            CoTaskMemFree(Some(name.0 as _));
            Result::Ok(path)
        })();
        CoUninitialize();
        picked.ok().filter(|p| !p.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_is_speaking() {
        let id = "eiaeiblijfjekdanodkjadfinkhbfgcd";
        assert_eq!(owner(&format!("chrome-extension://{id}/x.html")).as_deref(), Some(id));
        assert_eq!(owner("chrome-extension://invalid/"), None);
        assert_eq!(owner(&format!("https://{id}/")), None);
        assert_eq!(unescape("%7B%22a%22%3A%22%C3%BC%25%22%7D%"), "{\"a\":\"ü%\"}%");
    }

    #[test]
    fn a_choice_made_while_loading_stays() {
        let entry = |id: &str, folder: &str| Entry { id: id.into(), folder: folder.into(), on: true, pinned: true, ..Default::default() };
        // Ausgeschaltet und aus der Leiste genommen, während die neue Fassung lädt.
        let mut x = Extensions { list: vec![Entry { on: false, pinned: false, ..entry("a", "alt") }], ..Default::default() };
        let old = x.settle(entry("a", "neu")).unwrap();
        assert!(old.is_some_and(|o| o.folder == Path::new("alt")));
        assert!(!x.list[0].on && !x.list[0].pinned && x.list[0].folder == Path::new("neu"));
        // Nur neu geladen: Was inzwischen wartet oder abgelehnt ist, bleibt.
        x.list[0].declined = "2".into();
        x.list[0].waiting = Some(Box::new(entry("a", "wartet")));
        assert!(x.settle(entry("a", "neu")).unwrap().is_none());
        assert!(x.list[0].waiting.is_some() && x.list[0].declined == "2");
        // Entfernt, während sie lädt. Dass die alte Fassung heraus ist, darf den Vermerk nicht löschen.
        x.list.clear();
        x.gone.push("a".into());
        x.loading.push("a".into());
        x.removed("a");
        assert_eq!(x.settle(entry("a", "neu")).unwrap_err().id, "a");
        assert!(x.list.is_empty());
        x.loading.clear();
        x.removed("a");
        assert!(x.gone.is_empty());
        assert!(x.settle(entry("b", "b")).unwrap().is_none() && x.list.len() == 1);
    }
}
