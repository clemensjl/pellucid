//! PDFs im Tab: eigene Anzeige (`ui/pdf/`), gezeichnet von einem abgesicherten Prozess (`crates/pdf`).
//! Hier hängt beides zusammen: Woher die Datei kommt, wer sie zeigt und was die Anzeige darf. Siehe `docs/pdf.md`.
//!
//! Die Anzeige liegt im Tab der Website, aber auf einer eigenen Adresse. Nur von dort nimmt `watch_messages` Befehle an.
mod files;
mod net;

use pellucid_ai::Snapshot;
use pellucid_pdf::{host::{Message, Worker}, library, stream::Stream};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fs::File,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU32, Ordering}},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{Foundation::HANDLE, UI::Shell::SHCreateMemStream},
    core::{Interface, PCWSTR, Result, w},
};

use crate::{assets, background, browser::Browser, ipc::Reply, ui_thread, update, view::{View, text}, wide};

/// Wie die Oberfläche eine IP, damit kein DNS gefragt wird, aber eine andere, damit beide getrennt bleiben.
const ORIGIN: &str = "https://0.0.0.2/";
const VIEW: &str = "https://0.0.0.2/view?d=";
/// Gemeinsamer Speicher für fertige Bilder.
const ROOM: u64 = 64 << 20;

/// Gehört die Adresse der Anzeige? Eine Website kann dorthin wechseln, bekommt aber nichts: Ohne Dokument bleibt alles leer.
pub fn is_viewer(url: &str) -> bool { url.starts_with(ORIGIN) }
fn viewer_id(url: &str) -> Option<u64> { url.strip_prefix(VIEW)?.split(['&', '#']).next()?.parse().ok() }

type Answer = Box<dyn FnOnce(&mut Browser, Value)>;
type Then = Box<dyn FnOnce(&mut Browser)>;

#[derive(Clone)]
enum Source {
    File { file: Arc<File>, len: u64 },
    Net { stream: Arc<Mutex<Stream>>, stop: Arc<AtomicBool> },
}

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
    /// Wohin es geht, sobald die Frage nach den Änderungen beantwortet ist.
    next: Option<String>,
    password: Option<String>,
    extra: Vec<(u32, Arc<Stream>)>,
    napping: bool,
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
struct Served { id: u64, raw: Option<(String, Rc<Vec<u8>>)> }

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
fn name_of(url: &str) -> String {
    let part = url.split(['?', '#']).next().unwrap_or_default().rsplit('/').next().unwrap_or_default();
    let name = unescape(part);
    if url.starts_with("blob:") || url.starts_with("data:") || name.trim().is_empty() { "Dokument.pdf".into() } else { name }
}

fn create(b: &mut Browser, tab: u32, url: &str, name: String, only_here: bool) -> u64 {
    drop_doc(b, tab);
    b.pdf.next += 1;
    let id = b.pdf.next;
    b.pdf.past.insert(id, (tab, url.into(), only_here));
    b.pdf.docs.insert(tab, Doc {
        id, url: url.into(), name, only_here, source: None, worker: None, run: 0, buffer: None, booted: false, asked: false, shown: false, ready: false, queue: vec![],
        waiting: HashMap::new(), find: None, zoom: None, percent: 100, dirty: false, next: None, password: None, extra: vec![], napping: false,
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
        use std::os::windows::fs::OpenOptionsExt;
        // Andere dürfen die Datei weiter ändern, ersetzen und löschen.
        let file = std::fs::OpenOptions::new().read(true).share_mode(7).open(&path).ok()?;
        let mut head = [0; 1024];
        let n = std::os::windows::fs::FileExt::seek_read(&file, &mut head, 0).ok()?;
        let len = file.metadata().ok()?.len();
        (head.get(..n)?.windows(5).any(|w| w == b"%PDF-") && len <= pellucid_pdf::stream::MOST as u64).then(|| Source::File { file: Arc::new(file), len })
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
    if let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) { v.navigate(url) }
}
/// Zeigt die Anzeige, sobald Datei und View da sind.
fn show(b: &mut Browser, tab: u32) {
    let Some(d) = b.pdf.docs.get(&tab).filter(|d| d.asked && d.ready && !d.shown) else { return };
    let (id, url, url_of) = (d.id, format!("{VIEW}{}", d.id), d.url.clone());
    let Some(view) = b.tab(tab).and_then(|t| t.view.as_ref()) else { return };
    SERVED.with_borrow_mut(|s| s.insert(tab, Served { id, raw: None }));
    // Dieselbe Datei noch einmal: Neu laden macht keinen Eintrag für „Zurück“.
    let now = text(|p| unsafe { view.web.Source(p) });
    if now == url_of || viewer_id(&now).and_then(|n| b.pdf.past.get(&n)).is_some_and(|p| p.1 == url_of) { view.eval(&format!("location.replace({})", json!(url)), |_, _| {}) } else { view.navigate(&url) }
}

/// Holt die Datei und startet den PDF-Prozess. `source` läuft im Hintergrund, `None` heißt: kein PDF.
/// Die Anzeige lädt schon, während der Prozess noch startet.
fn launch(b: &mut Browser, tab: u32, id: u64, source: impl FnOnce() -> Option<Source> + Send + 'static) {
    let Some(d) = same(b, tab, id) else { return };
    d.run += 1;
    let run = d.run;
    let (dir, know) = (b.dir.clone(), b.pdf.book.is_some());
    background(move || {
        let source = source();
        let book = if know { Value::Null } else { files::load_book(&dir) };
        let good = source.is_some();
        ui_thread::remote(move |b| {
            if b.pdf.book.is_none() { b.pdf.book = Some(book) }
            arrived(b, tab, id, source);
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
    let dll = library::ready(dir)?;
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
fn arrived(b: &mut Browser, tab: u32, id: u64, source: Option<Source>) {
    let env = b.env.clone();
    let Some(d) = same(b, tab, id) else { return };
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
        Some(Source::File { file, len, .. }) => (order["file"], order["len"]) = (json!(worker.give_file(file)), json!(len)),
        Some(Source::Net { stream, .. }) => if let Ok(s) = stream.lock() {
            (order["stream"], order["stream2"]) = (json!(worker.give_memory(s.handle(), false)), json!(worker.give_memory(s.handle(), false)));
        },
        None => {}
    }
    order["extra"] = d.extra.iter().map(|(n, s)| json!({"file": n, "handle": worker.give_memory(s.handle(), false)})).collect();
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
            d.worker = None;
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
    if let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) { v.send(&json) }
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
        return show(b, tab);
    }
    b.pdf.past.remove(&id);
    if let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) { v.navigate(url) }
}
/// Neu laden holt die Datei noch einmal, nicht nur die Anzeige.
pub fn reload(b: &mut Browser, tab: u32) -> bool {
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
    let Some(d) = doc(b, tab).filter(|d| d.shown && d.worker.is_some()) else { return };
    d.napping = true;
    let worker = d.worker.take();
    background(move || drop(worker));
}
pub fn roused(b: &mut Browser, tab: u32) {
    let Some(d) = doc(b, tab).filter(|d| d.napping) else { return };
    d.napping = false;
    event(b, tab, json!({"ev": "woken"}));
}

/// Ungespeicherte Änderungen? Dann fragt die Anzeige, und der Tab bleibt vorerst.
pub fn may_close(b: &mut Browser, tab: u32) -> bool {
    if !b.pdf.docs.get(&tab).is_some_and(|d| d.dirty && d.booted) { return true }
    ask_leave(b, tab, "close");
    false
}
pub fn may_go(b: &mut Browser, tab: u32, url: &str) -> bool {
    let Some(d) = doc(b, tab).filter(|d| d.dirty && d.booted) else { return true };
    d.next = Some(url.into());
    ask_leave(b, tab, "go");
    false
}
/// Bevor mehrere Tabs auf einmal verschwinden. Ist nichts offen, geht es gleich weiter, sonst nach der Antwort.
pub fn before(b: &mut Browser, tabs: Vec<u32>, then: Then) {
    let Some(tab) = tabs.iter().copied().find(|id| b.pdf.docs.get(id).is_some_and(|d| d.dirty && d.booted)) else { return then(b) };
    b.pdf.then = Some((tab, Box::new(move |b| before(b, tabs, then))));
    ask_leave(b, tab, "then");
}
pub fn may_quit(b: &mut Browser) -> bool {
    let Some(tab) = b.tabs.iter().map(|t| t.id).find(|id| b.pdf.docs.get(id).is_some_and(|d| d.dirty && d.booted)) else { return true };
    // Bleibt man doch, darf der Neustart fürs Update nicht als beschlossen gelten. Nach der Antwort beginnt er von vorn.
    if update::hold(b) {
        b.pdf.then = Some((tab, Box::new(update::go)));
        ask_leave(b, tab, "then");
    } else { ask_leave(b, tab, "quit") }
    false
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
pub fn forget_places(b: &mut Browser) { files::forget_places(b) }

// ---- Die Anzeige

/// Was die Anzeige direkt an den Prozess schicken darf. Alles andere entscheidet `receive`.
const THROUGH: &[&str] = &["want", "text", "rects", "hits", "target", "outline", "find", "turn", "apply", "rebuild", "plain", "password"];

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
            let (body, status, head) = serve(tab, &uri, path);
            let (stream, head) = (SHCreateMemStream(Some(&body)), wide(&head));
            args.SetResponse(&env.CreateWebResourceResponse(stream.as_ref(), status, w!("OK"), PCWSTR(head.as_ptr()))?)
        })), &mut token)?;
        web.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let Some(id) = viewer_id(&text(|p| args.Source(p))) else { return Ok(()) };
            let json = text(|p| args.WebMessageAsJson(p));
            ui_thread::later(move |b| receive(b, tab, id, json));
            Ok(())
        })), &mut token)?;
    }
    net::attach(tab, web)
}

fn serve(tab: u32, uri: &str, path: &str) -> (std::borrow::Cow<'static, [u8]>, i32, String) {
    const NOTHING: (std::borrow::Cow<'static, [u8]>, i32, String) = (std::borrow::Cow::Borrowed(b""), 404, String::new());
    SERVED.with_borrow(|all| {
        let Some(served) = all.get(&tab) else { return NOTHING };
        if path.starts_with("raw/") {
            let Some((name, bytes)) = &served.raw else { return NOTHING };
            if path != name { return NOTHING }
            return (std::borrow::Cow::Owned(bytes.to_vec()), 200, "Content-Type: application/pdf\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff".into());
        }
        let file = if viewer_id(uri) == Some(served.id) { "pdf/index.html" } else { path.split('?').next().unwrap_or_default() };
        if !(file.starts_with("pdf/") || matches!(file, "tokens.css" | "i18n.js" | "bar/icons.js")) { return NOTHING }
        let Some((bytes, mime)) = assets::load(&format!("{}{file}", assets::ORIGIN)) else { return NOTHING };
        (bytes, 200, format!("Content-Type: {mime}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src data: blob:; frame-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"))
    })
}

fn boot(b: &mut Browser, tab: u32) {
    let (settings, system) = (b.settings.clone(), crate::browser::language());
    let place = files::place(b, tab);
    let signs = files::signs(b);
    let Some(d) = doc(b, tab).filter(|d| d.booted && d.ready) else { return };
    let hello = json!({"ev": "boot", "name": d.name, "url": d.url, "language": settings["language"], "system": system, "theme": settings["theme"], "place": place, "signs": signs,
        "total": match &d.source { Some(Source::File { len, .. }) => *len, _ => 0 }, "only_here": d.only_here, "local": matches!(d.source, Some(Source::File { .. }))});
    let (buffer, queue) = (d.buffer.clone(), std::mem::take(&mut d.queue));
    let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) else { return };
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
        if kind == "boot" && let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) { v.send(&json!({"ev": "gone"}).to_string()) }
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
            let again = std::mem::replace(&mut d.booted, true);
            d.dirty = false;
            boot(b, tab);
            if again { respawn(b, tab, id, json!([]), 0) }
        }
        // Prozess weg oder Tab geweckt: neu anfangen, mit denselben Änderungen.
        "restart" => respawn(b, tab, id, v["ops"].clone(), v["turn"].as_i64().unwrap_or(0)),
        "dirty" => d.dirty = v["on"] == true,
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
        "raw" => files::raw(b, tab, id, v["edited"] == true, |b, tab, url| event(b, tab, json!({"ev": "raw", "url": url}))),
        "builtin" => builtin(b, tab, id, v["edited"] == true),
        "leave" => {
            d.dirty = false;
            let next = d.next.take();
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
    let Some(d) = same(b, tab, id) else { return };
    d.run += 1;
    let run = d.run;
    let old = d.worker.take();
    background(move || {
        drop(old);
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
    b.pdf.plain.insert(tab);
    let d = &b.pdf.docs[&tab];
    if !edited && !d.only_here {
        let url = d.url.clone();
        return open(b, tab, &url);
    }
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
        assert_eq!((viewer_id("https://0.0.0.2/view?d=17"), viewer_id("https://0.0.0.2.a.at/view?d=17"), viewer_id("https://0.0.0.1/view?d=1")), (Some(17), None, None));
        assert_eq!((name_of("https://a.at/x/Rechnung%201.pdf?y=/z"), name_of("blob:https://a.at/1-2")), ("Rechnung 1.pdf".into(), "Dokument.pdf".into()));
        assert!(safe_link("MAILTO:a@b.at") && !safe_link("javascript:1") && !safe_link("file:///c:/x"));
    }
}
