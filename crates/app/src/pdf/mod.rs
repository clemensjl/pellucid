//! PDFs im Tab: eigene Anzeige (`ui/pdf/`), gezeichnet von einem abgesicherten Prozess (`crates/pdf`).
//! Hier hängt beides zusammen: Woher die Datei kommt, wer sie zeigt und was die Anzeige darf. Siehe `docs/pdf.md`.
//!
//! Die Anzeige liegt im Tab der Website, aber auf einer eigenen Adresse. Nur von dort nimmt `watch_messages` Befehle an.
mod drafts;
mod files;
mod http;
mod net;

use pellucid_ai::Snapshot;
use pellucid_pdf::{base::{Base, Seal}, host::{Message, Worker}, library, stream::Stream};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, atomic::{AtomicBool, AtomicU32, Ordering}},
    time::{Duration, Instant},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{Foundation::HANDLE, System::{Com::IStream, Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy}}, UI::Shell::SHCreateMemStream},
    core::{Interface, PCWSTR, Result, w},
};

use crate::{assets, background, browser::Browser, ipc::Reply, ui_thread, update, view::{View, text}, wide};

/// Ein eigenes Schema, nur in Pellucid bekannt. Chromium lässt Erweiterungen allein auf Schemata wie `https` und `file`,
/// auch mit `<all_urls>`, `scripting` und `debugger`. So sehen sie weder das PDF noch, was Pellucid der Anzeige schickt.
const SCHEME: &str = "pellucid-pdf";
const ORIGIN: &str = "pellucid-pdf://view/";
const VIEW: &str = "pellucid-pdf://view/view?d=";
/// Muss beim Start der Laufzeit angemeldet sein.
pub fn scheme() -> ICoreWebView2CustomSchemeRegistration {
    let s = CoreWebView2CustomSchemeRegistration::new(SCHEME.into());
    unsafe { s.set_treat_as_secure(true); s.set_has_authority_component(true) }
    s.into()
}
/// Gemeinsamer Speicher für fertige Bilder.
const ROOM: u64 = 64 << 20;

/// Gehört die Adresse der Anzeige? Eine Website kann dorthin wechseln, bekommt aber nichts: Ohne Dokument bleibt alles leer.
pub fn is_viewer(url: &str) -> bool { url.starts_with(ORIGIN) }
fn viewer_id(url: &str) -> Option<u64> { url.strip_prefix(VIEW)?.split(['&', '#']).next()?.parse().ok() }

type Answer = Box<dyn FnOnce(&mut Browser, Value)>;
type Then = Box<dyn FnOnce(&mut Browser)>;

#[derive(Clone)]
enum Source {
    File(Arc<Base>),
    /// `mark`: Prüfsumme des Inhalts, sobald sie jemand gebraucht hat.
    Net { stream: Arc<Mutex<Stream>>, stop: Arc<AtomicBool>, mark: Arc<OnceLock<String>> },
}

impl Source {
    /// Ist noch, was der PDF-Prozess liest, dasselbe wie beim Öffnen? Ein anderes Programm kann in dieselbe Datei schreiben.
    fn intact(&self) -> bool { match self { Source::File(base) => base.intact(), Source::Net { .. } => true } }
}
/// Ein angehängtes PDF: Nummer, Inhalt, Herkunft und Prüfsumme.
#[derive(Clone)]
struct Extra { nr: u32, stream: Arc<Stream>, path: PathBuf, mark: String }

pub struct Doc {
    id: u64,
    /// Adresse, unter der die Datei zu finden ist, so wie sie in der Leiste steht.
    url: String,
    name: String,
    /// Kam als Antwort auf ein Formular oder liegt nur in der Seite. Noch einmal laden geht dann nicht.
    only_here: bool,
    source: Option<Source>,
    worker: Option<Worker>,
    /// Zählt Prozesse, damit das Ende des alten den neuen nicht trifft.
    run: u32,
    buffer: Option<ICoreWebView2SharedBuffer>,
    /// Die Anzeige hat sich gemeldet und versteht Nachrichten.
    booted: bool,
    asked: bool,
    shown: bool,
    ready: bool,
    queue: Vec<String>,
    waiting: HashMap<String, Answer>,
    find: Option<Reply>,
    zoom: Option<Reply>,
    percent: u64,
    dirty: bool,
    /// Alle Änderungen, je Schritt die Aufträge dafür. Stirbt die Anzeige, bekommt die nächste sie zurück.
    steps: Vec<Value>,
    /// So viele Schritte stecken in der gespeicherten Datei.
    kept: i64,
    /// Jemand tippt gerade in ein Feld oder eine Notiz.
    typing: bool,
    /// Die Seite im Tab ist abgestürzt, die nächste macht mit `steps` weiter.
    fallen: bool,
    fell: Option<Instant>,
    saving: bool,
    /// Was nach dem Speichern noch ansteht: `quit`, `close` oder `then`.
    after: Option<&'static str>,
    /// Wohin es geht, sobald die Frage nach den Änderungen beantwortet ist.
    next: Option<String>,
    password: Option<String>,
    extra: Vec<Extra>,
    napping: bool,
    /// Die Datei gibt es nicht mehr. Die Anzeige sagt das.
    lost: bool,
    /// Die gespeicherte Fassung, sobald es eine gibt. Ihr gehört der Tab dann.
    file: Option<(PathBuf, Seal)>,
    /// Nach einem Entwurf ist gefragt. Vorher schreibt niemand darüber.
    offered: bool,
    /// Auf der Platte liegt ein Entwurf dieses Dokuments.
    draft: bool,
    draft_due: bool,
    /// Dass ein anderes Programm die Datei geändert hat, ist schon gesagt.
    stale: bool,
}

#[derive(Default)]
pub struct State {
    docs: HashMap<u32, Doc>,
    /// Frühere Anzeigen je Kennung, für Zurück und Vor.
    past: HashMap<u64, (u32, String, bool)>,
    /// Tabs, deren nächstes PDF der eingebaute Viewer zeigt.
    plain: HashSet<u32>,
    next: u64,
    book: Option<Value>,
    /// Was weitergeht, sobald die Frage nach den Änderungen in diesem Tab beantwortet ist.
    then: Option<(u32, Then)>,
}
impl State {
    /// Mit der Laufzeit sind alle Anzeigen weg.
    pub fn forget_all(&mut self) {
        self.docs.clear();
        self.past.clear();
        SERVED.with_borrow_mut(HashMap::clear);
    }
}

thread_local! {
    /// Was ein Tab gerade von `ORIGIN` holen darf. Außerhalb des Browsers, weil WebView2 die Antwort noch im Ereignis braucht.
    static SERVED: RefCell<HashMap<u32, Served>> = RefCell::default();
}
#[derive(Default)]
struct Served { id: u64, linked: bool, raw: Option<(String, files::Raw)> }

// ---- Öffnen

fn file_of(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("file:")?.split(['?', '#']).next()?;
    if !rest.to_ascii_lowercase().ends_with(".pdf") { return None }
    let path = match rest.strip_prefix("///") { Some(local) => unescape(local), None => format!("//{}", unescape(rest.trim_start_matches('/'))) };
    Some(PathBuf::from(path.replace('/', "\\")))
}
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while let Some(c) = b.get(i) {
        let hex = (*c == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(*c));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}
/// Vor der Kennung darf Fremdes stehen, so halten es auch andere Programme. `head` sind die ersten 1024 Bytes.
fn is_head(head: &[u8]) -> bool { head.windows(5).any(|w| w == b"%PDF-") }
/// Name für ein PDF, das keinen mitbringt.
fn untitled() -> String { if crate::browser::language().starts_with("de") { "Dokument.pdf" } else { "Document.pdf" }.into() }
fn name_of(url: &str) -> String {
    let part = url.split(['?', '#']).next().unwrap_or_default().rsplit('/').next().unwrap_or_default();
    let name = unescape(part);
    if url.starts_with("blob:") || url.starts_with("data:") || name.trim().is_empty() { untitled() } else { name }
}

fn create(b: &mut Browser, tab: u32, url: &str, name: String, only_here: bool) -> u64 {
    drop_doc(b, tab);
    b.pdf.next += 1;
    let id = b.pdf.next;
    b.pdf.past.insert(id, (tab, url.into(), only_here));
    b.pdf.docs.insert(tab, Doc {
        id, url: url.into(), name, only_here, source: None, worker: None, run: 0, buffer: None, booted: false, asked: false, shown: false, ready: false, queue: vec![],
        waiting: HashMap::new(), find: None, zoom: None, percent: 100, dirty: false, steps: vec![], kept: 0, typing: false, fallen: false, fell: None, saving: false, after: None, next: None, password: None, extra: vec![], napping: false, lost: false, file: None, offered: false, draft: false, draft_due: false, stale: false,
    });
    id
}
fn drop_doc(b: &mut Browser, tab: u32) {
    SERVED.with_borrow_mut(|s| s.remove(&tab));
    let Some(doc) = b.pdf.docs.remove(&tab) else { return };
    if let Some(Source::Net { stop, .. }) = &doc.source { stop.store(true, Ordering::Relaxed) }
    for r in [doc.find, doc.zoom].into_iter().flatten() { r.send(Err("closed".into())) }
    // Prozess und Speicher freizugeben kann einen Moment dauern.
    let (worker, source, extra) = (doc.worker, doc.source, doc.extra);
    background(move || drop((worker, source, extra)));
    if let Some(buffer) = doc.buffer { unsafe { _ = buffer.Close() } }
}

fn doc(b: &mut Browser, tab: u32) -> Option<&mut Doc> { b.pdf.docs.get_mut(&tab) }
fn same(b: &mut Browser, tab: u32, id: u64) -> Option<&mut Doc> { b.pdf.docs.get_mut(&tab).filter(|d| d.id == id) }
/// Zeigt der Tab gerade ein PDF mit unserer Anzeige?
pub fn shows(b: &Browser, tab: u32) -> bool { b.pdf.docs.get(&tab).is_some_and(|d| d.shown) }

/// Liegt das PDF auf diesem PC, beginnt die Arbeit schon, bevor der Tab seine View hat.
pub fn prepare(b: &mut Browser, tab: u32) {
    let Some(url) = b.tab(tab).map(|t| t.url.clone()) else { return };
    begin(b, tab, &url);
}
/// Nur im Debug-Bau: der eingebaute Viewer für alles, zum Vergleichen (`--set PELLUCID_PDF_PLAIN=1`).
fn plain_test() -> bool { cfg!(debug_assertions) && std::env::var_os("PELLUCID_PDF_PLAIN").is_some() }
fn begin(b: &mut Browser, tab: u32, url: &str) -> bool {
    let Some(path) = file_of(url) else { return false };
    if b.pdf.plain.contains(&tab) || plain_test() { return false }
    if b.pdf.docs.get(&tab).is_some_and(|d| d.url == url && !d.shown) { return true }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let id = create(b, tab, url, name, false);
    launch(b, tab, id, move || {
        let base = Base::open(&path)?;
        let mut head = [0; 1024];
        let n = std::os::windows::fs::FileExt::seek_read(&base.file, &mut head, 0).ok()?;
        (is_head(head.get(..n)?) && base.len <= pellucid_pdf::stream::MOST as u64).then(|| Source::File(Arc::new(base)))
    });
    true
}

/// Lädt eine Adresse in den Tab, ein PDF von diesem PC gleich in die eigene Anzeige.
pub fn open(b: &mut Browser, tab: u32, url: &str) {
    if begin(b, tab, url) {
        if let Some(d) = doc(b, tab) { d.asked = true }
        b.patch(tab, |t| t.loading = true);
        return show(b, tab);
    }
    if doc(b, tab).is_some_and(|d| !d.shown) { drop_doc(b, tab) }
    if b.tab(tab).and_then(|t| t.view.as_ref()).is_some_and(|v| !v.starts(url)) { crate::page::safety::stays(b, tab) }
}
/// Zeigt die Anzeige, sobald Datei und View da sind.
fn show(b: &mut Browser, tab: u32) {
    let Some(d) = b.pdf.docs.get(&tab).filter(|d| d.asked && d.ready && !d.shown) else { return };
    let (id, url, url_of) = (d.id, format!("{VIEW}{}", d.id), d.url.clone());
    let Some((view, under_way)) = b.tab(tab).and_then(|t| Some((t.view.as_ref()?, t.open.under_way()))) else { return };
    // Nur zwischen solchen Tabs gibt es `window.opener`, mit dem eine Website den anderen umleiten kann.
    let linked = b.tabs.iter().any(|t| t.id == tab && t.opener.is_some() || t.opener == Some(tab));
    SERVED.with_borrow_mut(|s| s.insert(tab, Served { id, linked, raw: None }));
    // Dieselbe Datei noch einmal: Neu laden macht keinen Eintrag für „Zurück“. Das Skript prüft, wo es läuft,
    // denn WebView2 führt es womöglich erst in der nächsten Seite aus. Ist schon eine unterwegs, geht es gar nicht.
    let now = text(|p| unsafe { view.web.Source(p) });
    let again = now == url_of || viewer_id(&now).and_then(|n| b.pdf.past.get(&n)).is_some_and(|p| p.1 == url_of);
    if !again || under_way { return view.navigate(&url) }
    // Ein weggeräumtes PDF hinterlässt bei „Zurück“ und „Vor“ kurz eine Fehlerseite, die sich selbst anders nennt.
    let from = json!([now, "chrome-error://chromewebdata/"]);
    view.eval(&format!("location.href === {0} || {from}.includes(location.href) && (location.replace({0}), true)", json!(url)), move |b, went| {
        if went == "false" && same(b, tab, id).is_some_and(|d| !d.shown) && let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) { v.navigate(&url) }
    });
}

/// Holt die Datei und startet den PDF-Prozess. `source` läuft im Hintergrund, `None` heißt: kein PDF.
/// Die Anzeige lädt schon, während der Prozess noch startet.
fn launch(b: &mut Browser, tab: u32, id: u64, source: impl FnOnce() -> Option<Source> + Send + 'static) {
    let (dir, know) = (b.dir.clone(), b.pdf.book.is_some());
    let Some(d) = same(b, tab, id) else { return };
    d.run += 1;
    let (run, path) = (d.run, file_of(&d.url));
    background(move || {
        files::sweep(&dir);
        let source = source();
        let book = if know { Value::Null } else { files::load_book(&dir) };
        let good = source.is_some();
        let lost = !good && path.is_some_and(|p| !p.exists());
        ui_thread::remote(move |b| {
            if b.pdf.book.is_none() { b.pdf.book = Some(book) }
            arrived(b, tab, id, source, lost);
        });
        if !good { return }
        let worker = spawn(&dir, tab, id, run).map_err(|e| eprintln!("PDF: {e}")).ok();
        ui_thread::remote(move |b| match (worker, same(b, tab, id)) {
            (Some(w), Some(d)) => start_worker(d, w, &json!([]), 0),
            (None, Some(_)) => builtin(b, tab, id, false),
            _ => {}
        });
    });
}
/// Wem ein Prozess gehört: Tab, Dokument, Lauf. Ein Ersatz gehört noch niemandem.
type Owner = Arc<Mutex<Option<(u32, u64, u32)>>>;
/// Nach dem ersten PDF steht kurz ein fertiger Prozess bereit, das spart beim nächsten den Start.
static SPARE: Mutex<Option<(Worker, Owner)>> = Mutex::new(None);
static USED: AtomicU32 = AtomicU32::new(0);
const SPARE_TIME: u32 = 120_000;

fn fresh(dir: &Path) -> std::result::Result<(Worker, Owner), String> {
    // Die DLL bleibt bis zum Ende offen. Aus dem Ordner eines privaten Fensters wäre der dann nicht zu löschen, und sie verrät nichts.
    let dll = library::ready(crate::private::home().unwrap_or(dir))?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let owner = Owner::default();
    let of = owner.clone();
    let worker = Worker::spawn(&exe, &dll, move |m| match of.lock().ok().and_then(|o| *o) {
        Some((tab, id, run)) => ui_thread::remote(move |b| heard(b, tab, id, run, m)),
        // Ein Ersatz, der von selbst endet, taugt nichts.
        None => if matches!(m, Message::Gone) && let Ok(mut spare) = SPARE.try_lock() { *spare = None },
    }).map_err(|e| e.message())?;
    Ok((worker, owner))
}
fn spawn(dir: &Path, tab: u32, id: u64, run: u32) -> std::result::Result<Worker, String> {
    let ready = SPARE.lock().ok().and_then(|mut s| s.take());
    let (worker, owner) = match ready { Some(r) => r, None => fresh(dir)? };
    if let Ok(mut o) = owner.lock() { *o = Some((tab, id, run)) }
    let (nr, dir) = (USED.fetch_add(1, Ordering::Relaxed) + 1, dir.to_owned());
    ui_thread::remote(move |_| ui_thread::after(1500, move |_| {
        if USED.load(Ordering::Relaxed) != nr { return }
        background(move || if let Ok(new) = fresh(&dir) && let Ok(mut s) = SPARE.lock() { *s = Some(new) });
        ui_thread::after(SPARE_TIME, move |_| if USED.load(Ordering::Relaxed) == nr {
            background(|| { let old = SPARE.lock().ok().and_then(|mut s| s.take()); drop(old) });
        });
    }));
    Ok(worker)
}
/// Die Datei ist da, oder es war keine.
fn arrived(b: &mut Browser, tab: u32, id: u64, source: Option<Source>, lost: bool) {
    let env = b.env.clone();
    let Some(d) = same(b, tab, id) else { return };
    if lost {
        (d.lost, d.ready) = (true, true);
        show(b, tab);
        return boot(b, tab);
    }
    let (Some(source), Some(env)) = (source, env) else {
        // Dann zeigt der eingebaute Viewer oder seine Fehlerseite, was ist.
        let url = d.url.clone();
        drop_doc(b, tab);
        b.pdf.plain.insert(tab);
        if let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) { v.navigate(&url) }
        return;
    };
    d.source = Some(source);
    if d.buffer.is_none() { d.buffer = env.cast::<ICoreWebView2Environment12>().and_then(|e| unsafe { e.CreateSharedBuffer(ROOM) }).ok() }
    d.ready = true;
    show(b, tab);
    boot(b, tab);
}
fn start_worker(d: &mut Doc, worker: Worker, ops: &Value, turn: i64) {
    let mut order = json!({"cmd": "start", "room": 0, "ops": ops, "turn": turn, "password": d.password});
    let mut section = HANDLE::default();
    if let Some(buffer) = &d.buffer && unsafe { buffer.FileMappingHandle(&mut section) }.is_ok() {
        (order["pixels"], order["room"]) = (json!(worker.give_memory(section, true)), json!(ROOM));
    }
    match &d.source {
        Some(Source::File(base)) => (order["file"], order["len"]) = (json!(worker.give_file(&base.file)), json!(base.len)),
        Some(Source::Net { stream, .. }) => if let Ok(s) = stream.lock() {
            (order["stream"], order["stream2"]) = (json!(worker.give_memory(s.handle(), false)), json!(worker.give_memory(s.handle(), false)));
        },
        None => {}
    }
    order["extra"] = d.extra.iter().map(|e| json!({"file": e.nr, "handle": worker.give_memory(e.stream.handle(), false)})).collect();
    worker.send(&order);
    d.worker = Some(worker);
}

/// Nachricht aus dem PDF-Prozess. Er gilt als nicht vertrauenswürdig: Was für die Anzeige ist, zeigt sie nur an.
fn heard(b: &mut Browser, tab: u32, id: u64, run: u32, message: Message) {
    let Some(d) = same(b, tab, id).filter(|d| d.run == run) else { return };
    match message {
        Message::Page(json) => tell(b, tab, json),
        Message::Host(v) => {
            if let Some(p) = v["unlocked"].as_str() { d.password = Some(p.into()) }
            if let Some(done) = v["id"].as_str().and_then(|i| d.waiting.remove(i)) { done(b, v["ok"].clone()) }
        }
        Message::Gone => {
            let worker = d.worker.take();
            background(move || drop(worker));
            let waiting = std::mem::take(&mut d.waiting);
            let napping = d.napping;
            for (_, done) in waiting { done(b, Value::Null) }
            if !napping { tell(b, tab, json!({"ev": "crashed"}).to_string()) }
        }
    }
}
/// An die Anzeige, notfalls sobald sie so weit ist.
fn tell(b: &mut Browser, tab: u32, json: String) {
    let Some(d) = doc(b, tab) else { return };
    if !d.booted { return d.queue.push(json) }
    if let Some(v) = page(b, tab) { v.send(&json) }
}
/// Die View, solange sie wirklich die Anzeige dieses Dokuments zeigt. Eine Website, die den Tab inzwischen umgeleitet hat, bekommt nichts.
fn page(b: &Browser, tab: u32) -> Option<&View> {
    let id = b.pdf.docs.get(&tab)?.id;
    b.tab(tab)?.view.as_ref().filter(|v| viewer_id(&text(|p| unsafe { v.web.Source(p) })) == Some(id))
}
fn event(b: &mut Browser, tab: u32, v: Value) { tell(b, tab, v.to_string()) }

/// Fragt den Prozess. `done` kommt genau einmal, `Null` heißt: Er ist nicht mehr da.
fn ask(b: &mut Browser, tab: u32, mut order: Value, done: impl FnOnce(&mut Browser, Value) + 'static) {
    b.pdf.next += 1;
    let nr = format!("h{}", b.pdf.next);
    order["id"] = json!(nr);
    match doc(b, tab) {
        Some(Doc { worker: Some(w), waiting, .. }) => {
            waiting.insert(nr, Box::new(done));
            w.send(&order);
        }
        _ => done(b, Value::Null),
    }
}

// ---- Wege des Tabs

/// Name der Datei, solange der Tab sie zeigt.
pub fn name(b: &Browser, tab: u32) -> Option<String> { b.pdf.docs.get(&tab).filter(|d| d.shown).map(|d| d.name.clone()) }
/// Eine Datei ist unterwegs in die Anzeige, die Seite davor geht gleich.
pub fn coming(b: &Browser, tab: u32) -> bool { b.pdf.docs.get(&tab).is_some_and(|d| !d.shown) }
/// Übersetzt die Adresse der Anzeige zurück in die der Datei.
pub fn navigated(b: &mut Browser, tab: u32, url: String) -> String {
    let Some(id) = viewer_id(&url) else {
        let plain = b.pdf.plain.remove(&tab) || plain_test();
        if doc(b, tab).is_some_and(|d| d.shown) { drop_doc(b, tab) }
        if url.starts_with("blob:") && !plain { net::blob(b, tab, url.clone(), false) }
        return url;
    };
    if let Some(d) = same(b, tab, id) {
        d.shown = true;
        return d.url.clone();
    }
    // Zurück oder Vor zu einem PDF, das schon weggeräumt ist.
    match b.pdf.past.get(&id).cloned() {
        Some((from, real, only_here)) if from == tab => {
            if !only_here { again(b, tab, id, &real) }
            real
        }
        _ => url,
    }
}
fn again(b: &mut Browser, tab: u32, id: u64, url: &str) {
    if begin(b, tab, url) {
        if let Some(d) = doc(b, tab) { d.asked = true }
        // Die Seite ist da, im Tab steht das aber erst gleich. Vorher sähe `show` sie noch unterwegs.
        return ui_thread::later(move |b| show(b, tab));
    }
    b.pdf.past.remove(&id);
    if let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) { v.navigate(url) }
}
/// Neu laden holt die Datei noch einmal, nicht nur die Anzeige.
pub fn reload(b: &mut Browser, tab: u32) -> bool {
    // Die abgestürzte Anzeige kann nicht mehr fragen. Neu laden bringt sie samt Änderungen zurück.
    if b.pdf.docs.get(&tab).is_some_and(|d| d.shown && d.fallen) {
        if let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) { unsafe { _ = v.web.Reload() } }
        return true;
    }
    let Some((url, only_here)) = b.pdf.docs.get(&tab).filter(|d| d.shown).map(|d| (d.url.clone(), d.only_here)) else { return false };
    if only_here { return true }
    if b.pdf.docs.get(&tab).is_some_and(|d| d.dirty) { ask_leave(b, tab, "reload"); return true }
    if file_of(&url).is_some() {
        drop_doc(b, tab);
        open(b, tab, &url);
    } else if let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) { v.navigate(&url) }
    true
}
pub fn closed(b: &mut Browser, tab: u32) {
    drop_doc(b, tab);
    b.pdf.plain.remove(&tab);
    b.pdf.past.retain(|_, p| p.0 != tab);
}
/// Ruht der Tab, braucht er keinen Prozess. Änderungen kennt die Anzeige und spielt sie danach wieder ein.
pub fn asleep(b: &mut Browser, tab: u32) {
    let Some(d) = doc(b, tab).filter(|d| d.shown && d.worker.is_some() && !d.saving) else { return };
    d.napping = true;
    dismiss(b, tab);
}
pub fn roused(b: &mut Browser, tab: u32) {
    let Some(d) = doc(b, tab).filter(|d| d.napping) else { return };
    d.napping = false;
    event(b, tab, json!({"ev": "woken"}));
}

/// Beendet den Prozess. Wer noch auf eine Antwort wartet, erfährt es.
fn dismiss(b: &mut Browser, tab: u32) {
    let Some(d) = doc(b, tab) else { return };
    let (worker, waiting) = (d.worker.take(), std::mem::take(&mut d.waiting));
    background(move || drop(worker));
    for (_, done) in waiting { done(b, Value::Null) }
}

/// Der Prozess der Seite im Tab ist weg. `true`: Die Anzeige kommt gleich mit allen Änderungen wieder.
pub fn page_gone(b: &mut Browser, tab: u32) -> bool {
    let Some(d) = doc(b, tab).filter(|d| d.shown) else { return false };
    (d.booted, d.fallen, d.typing) = (false, true, false);
    d.queue.clear();
    let (find, zoom) = (d.find.take(), d.zoom.take());
    let again = d.fell.replace(Instant::now()).is_some_and(|t| t.elapsed() < Duration::from_secs(10));
    for r in [find, zoom].into_iter().flatten() { r.send(Err("closed".into())) }
    // Zweimal kurz hintereinander: Dann zeigt der Tab die Meldung mit „Neu laden“.
    if again { return false }
    if let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) { unsafe { _ = v.web.Reload() } }
    true
}

pub static UNSAVED: AtomicBool = AtomicBool::new(false);
/// Windows will herunterfahren. Mit offenen Änderungen steht dort dann, worauf es wartet.
pub fn hold_shutdown(b: &mut Browser) {
    let open = b.pdf.docs.values().any(|d| d.dirty || d.saving);
    UNSAVED.store(open, Ordering::Relaxed);
    unsafe {
        if !open { _ = ShutdownBlockReasonDestroy(b.hwnd); return }
        let why = wide(if b.german() { "Ein PDF hat Änderungen, die noch nicht gespeichert sind." } else { "A PDF has unsaved changes." });
        _ = ShutdownBlockReasonCreate(b.hwnd, PCWSTR(why.as_ptr()));
    }
}

impl Doc {
    /// Muss vor dem Verlassen gefragt werden? Nach einem Absturz antwortet niemand, dann nur, wenn die Anzeige wiederkommt.
    fn asks(&self) -> bool { self.dirty && self.shown && (!self.fallen || self.fell.is_some_and(|t| t.elapsed() < Duration::from_secs(3))) }
}

/// Ungespeicherte Änderungen? Dann fragt die Anzeige, und der Tab bleibt vorerst.
pub fn may_close(b: &mut Browser, tab: u32) -> bool {
    let Some(d) = doc(b, tab) else { return true };
    if d.saving { d.after = Some("close"); return false }
    if !d.asks() { return true }
    ask_leave(b, tab, "close");
    false
}
pub fn may_go(b: &mut Browser, tab: u32, url: &str) -> bool {
    let Some(d) = doc(b, tab).filter(|d| d.asks()) else { return true };
    d.next = Some(url.into());
    ask_leave(b, tab, "go");
    false
}
/// Der erste dieser Tabs, dessen Anzeige vor dem Verlassen fragen muss.
fn unsettled(b: &Browser, tabs: &[u32]) -> Option<u32> { tabs.iter().copied().find(|id| b.pdf.docs.get(id).is_some_and(Doc::asks)) }
/// Bevor mehrere Tabs auf einmal verschwinden. Ist nichts offen, geht es gleich weiter, sonst nach der Antwort.
pub fn before(b: &mut Browser, tabs: Vec<u32>, then: Then) {
    if let Some((tab, d)) = b.pdf.docs.iter_mut().find(|(id, d)| tabs.contains(id) && d.saving) {
        d.after = Some("then");
        b.pdf.then = Some((*tab, Box::new(move |b| before(b, tabs, then))));
        return;
    }
    let Some(tab) = unsettled(b, &tabs) else { return then(b) };
    b.pdf.then = Some((tab, Box::new(move |b| before(b, tabs, then))));
    ask_leave(b, tab, "then");
}
pub fn may_quit(b: &mut Browser) -> bool {
    let ids: Vec<u32> = b.tabs.iter().map(|t| t.id).collect();
    if unsettled(b, &ids).is_none() && !b.pdf.docs.values().any(|d| d.saving) { return true }
    // Bleibt man doch, darf der Neustart fürs Update nicht als beschlossen gelten. Nach der Antwort beginnt er von vorn.
    if update::hold(b) { before(b, ids, Box::new(update::go)); return false }
    if let Some(d) = b.pdf.docs.values_mut().find(|d| d.saving) { d.after = Some("quit"); return false }
    let Some(tab) = unsettled(b, &ids) else { return true };
    ask_leave(b, tab, "quit");
    false
}
/// Ab jetzt gehört der Tab der gespeicherten Datei: Titel, Adresse, Verlauf und Sitzung. Der Prozess arbeitet mit dem weiter,
/// was er schon hat, darum bleibt auch das Rückgängigmachen.
fn belongs(b: &mut Browser, tab: u32, id: u64, path: PathBuf, seal: Seal) {
    drafts::forget(b, tab);
    let (url, name) = (crate::browser::resolve(&path.to_string_lossy(), ""), path.file_name().unwrap_or_default().to_string_lossy().into_owned());
    let Some(d) = same(b, tab, id) else { return };
    (d.url, d.name, d.only_here, d.file) = (url.clone(), name.clone(), false, Some((path, seal)));
    b.pdf.past.insert(id, (tab, url.clone(), false));
    b.patch(tab, |t| { t.open.is(&url); t.url = url; t.title = name.clone(); });
    b.visited(tab, name);
}
/// Das Speichern ist durch. Hat jemand inzwischen schließen oder beenden wollen, geht das jetzt weiter, aber nur nach einem Erfolg.
fn saved(b: &mut Browser, tab: u32, id: u64, good: bool) {
    let Some(d) = same(b, tab, id) else { return };
    d.saving = false;
    let after = d.after.take();
    let Some(after) = after.filter(|_| good) else { return };
    // Ob seitdem etwas dazukam, weiß die Anzeige. Bis sie es gesagt hat, gilt noch „ungespeichert“, dann fragt sie eben.
    ui_thread::after(200, move |b| match after {
        "quit" => b.quit(),
        "then" => if let Some((_, then)) = b.pdf.then.take_if(|(t, _)| *t == tab) { then(b) },
        _ => b.close(tab),
    });
}
fn ask_leave(b: &mut Browser, tab: u32, why: &str) {
    if b.active != tab { b.select(tab) }
    event(b, tab, json!({"ev": "leave", "why": why}));
}

// ---- Befehle aus der Oberfläche und von der KI

pub fn page_command(b: &mut Browser, tab: u32, cmd: &str, args: &Value, reply: Reply) {
    let Some(d) = doc(b, tab) else { return reply.ok() };
    match cmd {
        "page.find" => {
            if let Some(old) = d.find.replace(reply) { old.send(Ok(json!({"current": 0, "total": 0}))) }
            event(b, tab, json!({"ev": "find", "text": args["text"], "next": args["next"]}));
        }
        "page.zoom" if args["delta"].is_i64() => {
            if let Some(old) = d.zoom.replace(reply) { old.ok() }
            event(b, tab, json!({"ev": "zoom", "delta": args["delta"]}));
        }
        "page.zoom" => reply.send(Ok(json!({"percent": d.percent}))),
        "page.save_as" => { event(b, tab, json!({"ev": "press", "what": "save"})); reply.ok() }
        _ => { event(b, tab, json!({"ev": "print"})); reply.ok() }
    }
}
/// `pdf.do {what}` aus der Schnellsuche: drückt den Knopf der Anzeige im vorderen Tab.
pub fn command(b: &mut Browser, args: &Value, reply: Reply) {
    let tab = b.active;
    let known = args["what"].as_str().filter(|w| ["save", "highlight", "note", "draw", "sign", "side"].contains(w));
    if let Some(what) = known && shows(b, tab) { event(b, tab, json!({"ev": "press", "what": what})) }
    reply.ok();
}
/// Aus dem Rechtsklickmenü der Anzeige.
pub fn menu(b: &mut Browser, tab: u32, what: &str) {
    if !shows(b, tab) { return }
    event(b, tab, if what == "print" { json!({"ev": "print"}) } else { json!({"ev": "press", "what": what}) });
}
pub fn shortcut(b: &mut Browser, tab: u32, name: &str) -> bool {
    let v = match name {
        "page.zoom_in" => json!({"ev": "zoom", "delta": 1}),
        "page.zoom_out" => json!({"ev": "zoom", "delta": -1}),
        "page.zoom_reset" => json!({"ev": "zoom", "delta": 0}),
        "page.find_next" => json!({"ev": "find", "next": 1}),
        "page.find_previous" => json!({"ev": "find", "next": -1}),
        "page.print" => json!({"ev": "print"}),
        // Der Quelltext eines PDFs hilft niemandem.
        "page.source" => return true,
        _ => return false,
    };
    event(b, tab, v);
    true
}
/// Text für die KI, mit Seitenzahlen. `false`: Hier ist kein PDF.
pub fn read(b: &mut Browser, tab: u32, done: impl FnOnce(Snapshot) + Send + 'static) -> bool {
    if !shows(b, tab) { return false }
    let (url, title) = b.tab(tab).map(|t| (t.url.clone(), t.title.clone())).unwrap_or_default();
    ask(b, tab, json!({"cmd": "plain", "from": 0, "limit": 400_000, "marked": true}), move |_, v| {
        let text = v["text"].as_str().unwrap_or_default().to_owned();
        done(Snapshot { url, title, text, elements: vec![], more_below: v["next"].as_i64() < v["count"].as_i64() });
    });
    true
}
pub fn jump(b: &mut Browser, tab: u32, quote: &str) -> bool {
    if !shows(b, tab) { return false }
    event(b, tab, json!({"ev": "jump", "text": quote}));
    true
}
pub fn forget_places(b: &mut Browser, since: u64) { files::forget_places(b, since); drafts::forget_since(b, since) }

// ---- Die Anzeige

/// Was die Anzeige direkt an den Prozess schicken darf. Alles andere entscheidet `receive`.
const THROUGH: &[&str] = &["want", "text", "rects", "hits", "target", "outline", "find", "turn", "apply", "rebuild", "plain", "password", "ping"];

pub fn attach(b: &Browser, tab: u32, view: &View) -> Result<()> {
    let web = &view.web;
    let mut token = 0;
    unsafe {
        let filter = wide(&format!("{ORIGIN}*"));
        web.AddWebResourceRequestedFilter(PCWSTR(filter.as_ptr()), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        let env = b.env.clone().ok_or_else(windows::core::Error::empty)?;
        web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let uri = text(|p| args.Request().and_then(|r| r.Uri(p)));
            let Some(path) = uri.strip_prefix(ORIGIN) else { return Ok(()) };
            let (stream, status, head) = serve(tab, &uri, path);
            let head = wide(&head);
            args.SetResponse(&env.CreateWebResourceResponse(stream.as_ref(), status, w!("OK"), PCWSTR(head.as_ptr()))?)
        })), &mut token)?;
        web.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let Some(id) = viewer_id(&text(|p| args.Source(p))) else { return Ok(()) };
            let (json, files) = (text(|p| args.WebMessageAsJson(p)), crate::open_file::dropped(&args));
            ui_thread::later(move |b| if files.is_empty() { receive(b, tab, id, json) } else if same(b, tab, id).is_some() { crate::open_file::open_dropped(b, &files) });
            Ok(())
        })), &mut token)?;
    }
    net::attach(tab, web)
}

fn serve(tab: u32, uri: &str, path: &str) -> (Option<IStream>, i32, String) {
    const NOTHING: (Option<IStream>, i32, String) = (None, 404, String::new());
    SERVED.with_borrow(|all| {
        let Some(served) = all.get(&tab) else { return NOTHING };
        if path.starts_with("raw/") {
            let Some((_, raw)) = served.raw.as_ref().filter(|r| r.0 == path) else { return NOTHING };
            // Von der Platte, Stück für Stück. Im Speicher wäre ein großes PDF hier eine lange Pause.
            let Some(stream) = raw.stream() else { return NOTHING };
            return (Some(stream), 200, "Content-Type: application/pdf\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff".into());
        }
        let file = if viewer_id(uri) == Some(served.id) { "pdf/index.html" } else { path.split('?').next().unwrap_or_default() };
        if !(file.starts_with("pdf/") || matches!(file, "tokens.css" | "i18n.js" | "bar/icons.js")) { return NOTHING }
        let Some((bytes, mime)) = assets::load(&format!("{}{file}", assets::ORIGIN)) else { return NOTHING };
        // Trennt den Tab von der Website, die ihn geöffnet hat. Das kostet 35 ms für einen neuen Prozess, darum nur, wo es etwas zu trennen gibt.
        let apart = if served.linked { "Cross-Origin-Opener-Policy: same-origin\r\n" } else { "" };
        (unsafe { SHCreateMemStream(Some(&bytes)) }, 200, format!("Content-Type: {mime}\r\nCache-Control: no-store\r\n{apart}X-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src data: blob:; frame-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"))
    })
}

fn boot(b: &mut Browser, tab: u32) {
    let (settings, system) = (b.settings.clone(), crate::browser::language());
    let place = files::place(b, tab);
    let Some(d) = doc(b, tab).filter(|d| d.booted && d.ready) else { return };
    let hello = json!({"ev": "boot", "name": d.name, "url": d.url, "language": settings["language"], "system": system, "theme": settings["theme"], "place": place, "steps": d.steps, "kept": d.kept,
        "total": match &d.source { Some(Source::File(base)) => base.len, _ => 0 }, "only_here": d.only_here, "local": file_of(&d.url).is_some(), "lost": d.lost});
    let (buffer, queue) = (d.buffer.clone(), std::mem::take(&mut d.queue));
    let Some(v) = page(b, tab) else { return };
    if let (Some(buffer), Ok(web)) = (buffer, v.web.cast::<ICoreWebView2_17>()) {
        unsafe { _ = web.PostSharedBufferToScript(&buffer, COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY, w!("{}")) };
    }
    v.send(&hello.to_string());
    for m in queue { v.send(&m) }
}

fn receive(b: &mut Browser, tab: u32, id: u64, json: String) {
    #[derive(serde::Deserialize)]
    struct Kind<'a> { #[serde(borrow)] cmd: std::borrow::Cow<'a, str> }
    let Some(kind) = serde_json::from_str::<Kind>(&json).ok().map(|k| k.cmd.into_owned()) else { return };
    let Some(d) = same(b, tab, id) else {
        // Ein PDF, das nur in der Seite lag und schon weggeräumt ist.
        if kind == "boot" && let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()).filter(|v| viewer_id(&text(|p| unsafe { v.web.Source(p) })) == Some(id)) { v.send(&json!({"ev": "gone"}).to_string()) }
        return;
    };
    if THROUGH.contains(&kind.as_str()) {
        if let Some(w) = &d.worker { w.send_raw(json) }
        return;
    }
    let Ok(v) = serde_json::from_str::<Value>(&json) else { return };
    match kind.as_str() {
        "boot" => {
            // Nur die Anzeige wurde neu geladen: Der Prozess hat alles schon gesagt und fängt darum auch neu an.
            // Nach einem Absturz mit den Änderungen von vorher, sonst hat der Nutzer sie gerade verworfen.
            let fallen = std::mem::take(&mut d.fallen);
            let again = std::mem::replace(&mut d.booted, true) || fallen;
            // Inzwischen gespeichert: Dann ist die gespeicherte Datei gemeint, nicht mehr das Original.
            if again && !fallen && d.file.is_some() { d.dirty = false; reload(b, tab); return }
            if !fallen { (d.dirty, d.typing, d.kept) = (false, false, 0); d.steps.clear() }
            let ops = d.steps.iter().filter_map(Value::as_array).flatten().cloned().collect();
            if !fallen { drafts::forget(b, tab) }
            boot(b, tab);
            if again { respawn(b, tab, id, ops, 0) }
        }
        // Prozess weg oder Tab geweckt: neu anfangen, mit denselben Änderungen.
        "restart" => respawn(b, tab, id, v["ops"].clone(), v["turn"].as_i64().unwrap_or(0)),
        // Neuer Stand: Die ersten `keep` Schritte bleiben, `add` kommt dazu.
        "steps" => {
            d.steps.truncate(v["keep"].as_u64().unwrap_or(0) as usize);
            d.steps.extend(v["add"].as_array().into_iter().flatten().cloned());
            (d.kept, d.dirty, d.typing) = (v["kept"].as_i64().unwrap_or(0), v["dirty"] == true, v["typing"] == true);
            drafts::changed(b, tab, id);
        }
        "draft" => drafts::offer(b, tab, id, v["id"].clone()),
        "no_draft" => drafts::forget(b, tab),
        "draft_later" => drafts::put_aside(b, tab),
        "signs" => {
            let list = files::signs(b);
            tell(b, tab, json!({"id": v["id"], "ok": list}).to_string());
        }
        "found" => {
            let r = json!({"current": v["current"], "total": v["total"]});
            if let Some(reply) = d.find.take() { reply.send(Ok(r)) } else { b.emit("find", json!({"tab": tab, "current": v["current"], "total": v["total"]})) }
        }
        "zoomed" => {
            let percent = v["percent"].as_u64().unwrap_or(100);
            d.percent = percent;
            if let Some(reply) = d.zoom.take() { reply.send(Ok(json!({"percent": percent}))) } else if v["quiet"] != true { b.emit("zoom", json!({"tab": tab, "percent": percent})) }
        }
        "search" => b.command_find(),
        "link" => if let Some(url) = v["url"].as_str().filter(|u| safe_link(u)) {
            if url.to_ascii_lowercase().starts_with("mailto:") { if let Some(view) = b.tab(tab).and_then(|t| t.view.as_ref()) { view.eval(&format!("location.href = {}", json!(url)), |_, _| {}) } }
            else { b.open(url, Some(tab), v["quiet"] == true); }
        },
        "place" => files::keep_place(b, tab, &v),
        "sign" => files::keep_signs(b, &v["list"]),
        "save" => files::save(b, tab, id, &v),
        "append" => files::append(b, tab, id),
        "retry" => _ = reload(b, tab),
        "pick" => crate::open_file::ask(b, Some(tab)),
        "raw" => files::raw(b, tab, id, v["edited"] == true, |b, tab, url| event(b, tab, json!({"ev": "raw", "url": url}))),
        "builtin" => builtin(b, tab, id, v["edited"] == true),
        // Doch geblieben. Was andere PDFs schon verwerfen durften, ist noch da und gilt wieder als ungespeichert.
        "stay" => {
            d.next = None;
            b.pdf.then = None;
            // Wer bleibt, wird beim nächsten Beenden auch wieder nach laufenden Downloads gefragt.
            b.page.downloads.quit_confirmed = false;
            for d in b.pdf.docs.values_mut() { d.dirty = d.typing || d.steps.len() as i64 != d.kept }
        }
        "leave" => {
            (d.dirty, d.typing) = (false, false);
            let next = d.next.take();
            drafts::forget(b, tab);
            match (v["why"].as_str(), next) {
                (Some("quit"), _) => b.quit(),
                (Some("then"), _) => if let Some((_, then)) = b.pdf.then.take_if(|t| t.0 == tab) { then(b) },
                (Some("reload"), _) => _ = reload(b, tab),
                (Some("go"), Some(url)) => b.go(tab, &url),
                (Some("close"), _) => b.close(tab),
                _ => {}
            }
        }
        _ => {}
    }
}
fn respawn(b: &mut Browser, tab: u32, id: u64, ops: Value, turn: i64) {
    let dir = b.dir.clone();
    let Some(d) = same(b, tab, id).filter(|d| !d.lost) else { return };
    d.run += 1;
    let (run, source) = (d.run, d.source.clone());
    dismiss(b, tab);
    background(move || {
        // Auf einer fremden Fassung ergeben die Änderungen etwas anderes.
        if source.is_some_and(|s| !s.intact()) {
            let edited = ops.as_array().is_some_and(|o| !o.is_empty());
            return ui_thread::remote(move |b| if same(b, tab, id).is_some_and(|d| d.run == run) { if edited { event(b, tab, json!({"ev": "stale", "stop": true})) } else { _ = reload(b, tab) } });
        }
        let worker = spawn(&dir, tab, id, run);
        ui_thread::remote(move |b| match (worker, same(b, tab, id).filter(|d| d.run == run)) {
            (Ok(w), Some(d)) => start_worker(d, w, &ops, turn),
            (Err(_), Some(_)) => event(b, tab, json!({"ev": "crashed"})),
            _ => {}
        });
    });
}
fn safe_link(url: &str) -> bool {
    let l = url.to_ascii_lowercase();
    ["http://", "https://", "mailto:"].iter().any(|s| l.starts_with(s))
}

/// Dieselbe Datei im eingebauten Viewer von WebView2.
fn builtin(b: &mut Browser, tab: u32, id: u64, edited: bool) {
    let Some(d) = same(b, tab, id) else { return };
    d.dirty = false;
    let url = (!edited && !d.only_here && d.file.is_none()).then(|| d.url.clone());
    b.pdf.plain.insert(tab);
    if let Some(url) = url { return open(b, tab, &url) }
    files::raw(b, tab, id, edited, |b, tab, url| if let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) { v.navigate(url) });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        assert_eq!(file_of("file:///C:/Alte%20Daten/a%231.PDF#page=2"), Some(PathBuf::from(r"C:\Alte Daten\a#1.PDF")));
        assert_eq!(file_of("file://nas/docs/a b.pdf"), Some(PathBuf::from(r"\\nas\docs\a b.pdf")));
        assert!(file_of("file:///C:/a.html").is_none() && file_of("https://a.at/x.pdf").is_none());
        assert_eq!((viewer_id("pellucid-pdf://view/view?d=17"), viewer_id("https://view/view?d=17"), viewer_id("https://0.0.0.1/view?d=1")), (Some(17), None, None));
        assert_eq!((name_of("https://a.at/x/Rechnung%201.pdf?y=/z"), name_of("blob:https://a.at/1-2")), ("Rechnung 1.pdf".into(), untitled()));
        assert!(safe_link("MAILTO:a@b.at") && !safe_link("javascript:1") && !safe_link("file:///c:/x"));
    }
}
