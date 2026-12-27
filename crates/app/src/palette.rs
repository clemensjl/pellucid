//! Schnellsuche (Strg+K): öffnet das Feld im Overlay, sammelt die Quellen und ordnet die Treffer.
//! Auf dem Fenster-Thread entsteht nur ein Abzug der kleinen Listen, gesucht wird im Hintergrund.
//! Befehle und Einstellungen liefert die Oberfläche (`palette.items`), weil dort ihre Texte liegen.
use pellucid_store::{Found, bare, now_ms, page_text, search::{Words, fold}, weigh};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, atomic::{AtomicU64, Ordering::Relaxed}},
    time::Instant,
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{BOOL, Interface, PCWSTR, Result};

use crate::{
    background,
    browser::{Browser, Tab, resolve, search_url},
    brand,
    groups::{self, Label},
    ipc::{self, Reply},
    pdf, private, reader, ui_thread, wide, window,
};

/// So viele Treffer passen ohne Scrollen, dazu kommt die Websuche.
const ROWS: usize = 7;
/// Unter so vielen genauen Treffern lohnt die Suche mit Tippfehlern.
const FEW: usize = 4;
/// Nummer der jüngsten Eingabe. Ältere Suchen brechen ab, sobald sie sich ändert.
static LATEST: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
pub struct State {
    nr: u64,
    /// Tabs nach letzter Benutzung, der jüngste zuerst. Nie besuchte fehlen.
    recent: Vec<u32>,
    list: Arc<List>,
    pressed: Option<Instant>,
    /// Frage an die Seite, ob sie Strg+K selbst benutzt.
    asked: u64,
    /// Die Seite hat die Frage an ihre Rahmen weitergereicht.
    framed: bool,
    /// Tabs, die gerade kein Skript beantworten: Eine Navigation wartet noch auf den Server, oder es steht eine Fehlerseite da.
    pub mute: HashSet<u32>,
}

impl State {
    pub fn used(&mut self, tab: u32) {
        self.recent.retain(|t| *t != tab);
        self.recent.insert(0, tab);
        self.recent.truncate(500);
    }
    /// Der zuletzt gezeigte Tab außer diesem.
    pub fn before(&self, tab: u32, open: impl Fn(u32) -> bool) -> Option<u32> { self.recent.iter().copied().find(|t| *t != tab && open(*t)) }
}

/// Was die Oberfläche beisteuert.
#[derive(Default)]
struct List {
    items: Vec<Item>,
    /// Namen der internen Seiten, etwa `pellucid:history` → „Verlauf“.
    names: HashMap<String, String>,
}
struct Item {
    id: String,
    title: String,
    command: bool,
    /// Titel, dann Titel samt Stichwörtern.
    hay: [String; 2],
}

/// `id`: Tab, bei weggelegten die Gruppe und `at` die Stelle darin.
struct Page { id: u32, at: usize, title: String, url: String, group: Label }
struct Load { id: u64, name: String, url: String, done: bool }

/// Abzug aller kleinen Quellen für eine Eingabe.
struct Sources { tabs: Vec<Page>, active: u32, aside: Vec<Page>, closed: Vec<Page>, loads: Vec<Load>, list: Arc<List> }

#[derive(Debug, PartialEq, Clone, Copy)]
enum Kind { Tab, Aside, Closed, Bookmark, History, Download, Item }
impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Tab => "tab",
            Kind::Aside => "aside",
            Kind::Closed => "closed",
            Kind::Bookmark => "bookmark",
            Kind::History => "history",
            Kind::Download => "download",
            Kind::Item => "item",
        }
    }
}
struct Hit { score: f32, kind: Kind, id: Value, at: usize, title: String, url: String, group: Label, done: bool }

impl Hit {
    fn json(&self, words: &Words) -> Value {
        let (title, note) = (cut(&self.title), cut(bare(&self.url)));
        json!({"kind": self.kind.name(), "id": self.id, "at": self.at, "group": group(&self.group), "group_marks": words.marks(&self.group.name), "title": title, "marks": words.marks(title), "note": note, "note_marks": words.marks(note), "url": self.url, "done": self.done})
    }
}

/// Zeichen einer Gruppe für die Zeile, ohne Gruppe `null`.
fn group(g: &Label) -> Value { if g.color.is_empty() { Value::Null } else { json!({"name": g.name, "color": g.color}) } }

/// Niemand liest mehr, und jedes Zeichen kostet beim Zeichnen.
fn cut(text: &str) -> &str {
    text.char_indices().nth(240).map_or(text, |(i, _)| &text[..i])
}

impl Sources {
    fn only_tabs(self) -> Self {
        let names = self.list.names.clone();
        Sources { tabs: self.tabs, active: self.active, aside: vec![], closed: vec![], loads: vec![], list: Arc::new(List { items: vec![], names }) }
    }

    /// Alle passenden Tabs, der beste zuerst. Mit Tippfehlern erst, wenn sonst nichts passt.
    fn tabs_for(&self, words: &Words) -> Vec<Hit> {
        let mut hits = self.collect(words, false);
        if hits.is_empty() { hits = self.collect(words, true) }
        hits.sort_by(|a, b| b.score.total_cmp(&a.score));
        hits
    }

    fn collect(&self, words: &Words, loose: bool) -> Vec<Hit> {
        let fit = |hay: &str, host, key| if loose { words.rate_loose(hay, host, key) } else { words.rate(hay, host, key) };
        let mut hits = Vec::new();
        let mut push = |fit: f32, bonus: f32, kind, id: Value, title: &str, url: &str, done| if fit > 0.0 {
            hits.push(Hit { score: fit * 10.0 + bonus, kind, id, at: 0, title: title.into(), url: url.into(), group: Label::default(), done });
        };
        for d in &self.loads {
            let (hay, _, key) = page_text(&d.url, &d.name);
            push(fit(&hay, 0, key), 0.5, Kind::Download, json!(d.id), &d.name, &d.url, d.done);
        }
        for i in &self.list.items {
            // Stichwörter und Erklärung zählen weniger als der Name.
            let one = fit(&i.hay[0], 0, 0).max(words.rate(&i.hay[1], 0, 0) * 0.6);
            push(one, if i.command { 2.5 } else { 1.0 }, Kind::Item, json!(i.id), &i.title, "", false);
        }
        let mut page = |t: &Page, bonus: f32, kind, id: Value| {
            let title = if t.title.is_empty() { self.list.names.get(&t.url).map_or("", String::as_str) } else { &t.title };
            // Interne Adressen kennt niemand, ihr Name genügt.
            let (mut hay, host, key) = if t.url.starts_with("pellucid:") { (format!("\n{}", fold(title)), 0, 0) } else { page_text(&t.url, title) };
            if !t.group.name.is_empty() { hay = format!("{hay}\n{}", fold(&t.group.name)) }
            let fit = fit(&hay, host, key);
            if fit > 0.0 { hits.push(Hit { score: fit * 10.0 + bonus, kind, id, at: t.at, title: title.into(), url: t.url.clone(), group: t.group.clone(), done: false }) }
        };
        // Der offene Tab steht nur da, damit man ihn nicht vergeblich sucht.
        for t in &self.tabs { page(t, if t.id == self.active { 0.0 } else { 3.0 }, Kind::Tab, json!(t.id)) }
        for t in &self.aside { page(t, 1.5, Kind::Aside, json!(t.id)) }
        for t in &self.closed { page(t, 0.5, Kind::Closed, Value::Null) }
        hits
    }

    /// Reiht alles zusammen. Dieselbe Seite steht nur einmal da: als offener Tab, sonst als Lesezeichen, geschlossener Tab oder aus dem Verlauf.
    /// Ihren Rang bestimmt der beste dieser Einträge, sonst verlöre ein geschlossener Tab, was der Verlauf über ihn weiß.
    fn merge(&self, mut hits: Vec<Hit>, found: Vec<Found>) -> Vec<Hit> {
        hits.extend(found.into_iter().map(|f| Hit {
            score: f.score, kind: if f.bookmark { Kind::Bookmark } else { Kind::History }, id: Value::Null, at: 0, title: f.title, url: f.url, group: Label::default(), done: false,
        }));
        let page = |h: &Hit| matches!(h.kind, Kind::Aside | Kind::Bookmark | Kind::Closed | Kind::History);
        let mut best: HashMap<String, f32> = HashMap::new();
        for h in hits.iter().filter(|h| page(h)) {
            let top = best.entry(bare(&h.url).to_owned()).or_insert(h.score);
            *top = top.max(h.score);
        }
        for h in hits.iter_mut().filter(|h| page(h)) { h.score = best.get(bare(&h.url)).copied().unwrap_or(h.score) }
        hits.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut seen = HashSet::new();
        for kind in [Kind::Tab, Kind::Bookmark, Kind::Aside, Kind::Closed, Kind::History] {
            hits.retain(|h| {
                if h.kind != kind { return true }
                let key = bare(&h.url).to_owned();
                // Zwei offene Tabs derselben Seite sind zwei Ziele, zwei Einträge im Verlauf sind eines. Ein weggelegter bringt seine Gruppe mit.
                let new = if matches!(h.kind, Kind::Tab | Kind::Aside) { true } else { !seen.contains(&key) };
                seen.insert(key);
                new
            });
        }
        hits.truncate(ROWS);
        hits
    }
}

// ---- Öffnen

/// `page`: Die Tastatur war in der Webseite, dorthin kehrt sie zurück.
pub fn toggle(b: &mut Browser, page: bool) { show(b, page, false) }

/// `only_tabs`: die Liste aller Tabs statt der ganzen Suche.
fn show(b: &mut Browser, page: bool, only_tabs: bool) {
    b.palette.asked += 1;
    if b.overlay.showing("palette") { return b.overlay.hide() }
    // Lag die Tastatur in einer anderen Fläche, gilt deren Rückweg.
    let bar = b.overlay.back().unwrap_or(!page);
    b.overlay.hide();
    b.palette.nr += 1;
    reader::prepare(b, b.active);
    let s = window::scale(b.hwnd);
    let r = window::client(b.hwnd);
    let (width, height) = (f64::from(r.right) / s, f64::from(r.bottom) / s);
    let (w, h) = ((width - 24.0).clamp(200.0, 640.0).floor(), (height - 24.0).clamp(160.0, 428.0).floor());
    let theme = if b.dark() { "dark" } else { "light" };
    let data = data(b, only_tabs);
    let args = json!({
        "kind": "palette", "nr": data["nr"], "x": ((width - w) / 2.0).round(), "y": ((height - h) * 0.36).round(), "w": w, "h": h,
        "focus": true, "back": if bar { "bar" } else { "page" }, "data": data,
        "ui": {"language": b.settings["language"], "system": crate::browser::language(), "theme": theme},
    });
    b.overlay.show_ahead(b.hwnd, args);
}

/// Alles für das erste Bild, damit es ohne weitere Frage vollständig ist.
fn data(b: &Browser, only_tabs: bool) -> Value {
    let place = |id: u32| b.palette.recent.iter().position(|t| *t == id).unwrap_or(usize::MAX);
    let mut tabs: Vec<_> = b.tabs.iter().filter(|t| t.id != b.active).collect();
    tabs.sort_by_key(|t| place(t.id));
    let row = |t: &Tab| json!({"kind": "tab", "id": t.id, "title": cut(&t.title), "note": cut(bare(&t.url)), "url": t.url, "favicon": t.favicon, "group": group(&b.groups.label(t.group))});
    // Die Liste aller Tabs steht wie in der Leiste, damit man sich darin zurechtfindet.
    let mut rows: Vec<Value> = if only_tabs { b.tabs.iter().map(row).collect() } else { tabs.into_iter().take(ROWS + 1).map(row).collect() };
    // Der zuletzt geschlossene zuerst.
    for c in b.closed.iter().rev().take(if only_tabs { 0 } else { 3 }) {
        if rows.len() > ROWS { break }
        let Some((url, title)) = c.pages().next() else { continue };
        let label = c.label();
        let title = if c.whole().is_some() && !label.name.is_empty() { label.name.clone() } else if title.is_empty() { b.store.title_of(url).unwrap_or_default() } else { title.into() };
        rows.push(json!({"kind": "closed", "title": cut(&title), "note": cut(bare(url)), "url": url, "group": group(&label), "whole": c.whole(), "count": c.pages().count()}));
    }
    let tab = b.tab(b.active);
    let url = tab.map_or("", |t| t.url.as_str());
    let web = url.starts_with("http://") || url.starts_with("https://");
    json!({
        "nr": format!("palette-{}", b.palette.nr), "only": only_tabs.then_some("tabs"), "rows": rows, "brand": brand::NAME, "search": b.settings["search"], "ai": b.settings["variant"] == "ai", "dark": b.dark(),
        "marks": b.settings["bookmark_bar"] == true, "closed": b.closed.len(), "private": private::on(), "timing": b.timing,
        "groups": b.groups.json(), "aside": b.groups.aside_json(),
        "tab": {
            "group": tab.map_or(0, |t| t.group), "pair": b.pair(b.active).is_some(), "reader": reader::state(b, b.active), "pdf": pdf::shows(b, b.active),
            "id": b.active, "inner": tab.is_none_or(|t| t.internal()), "url": if web { url } else { "" },
            "pinned": tab.is_some_and(|t| t.pinned), "muted": tab.is_some_and(|t| t.muted), "back": tab.is_some_and(|t| t.back), "forward": tab.is_some_and(|t| t.forward),
            "shield": (web && b.settings["shield"] != false).then(|| b.shield.active_for(url)),
        },
    })
}

// ---- Strg+K in einer Webseite

/// Merkt sich in jedem Rahmen das letzte Strg+K. Ob die Seite es selbst benutzt hat, steht danach im Ereignis.
const WATCH: &str = r#"(() => {
  let last = null;
  addEventListener('keydown', (e) => { if (e.isTrusted && e.keyCode === 75 && e.ctrlKey && !e.altKey && !e.shiftKey && !e.repeat) last = e; }, true);
  Object.defineProperty(window, Symbol.for('pellucid.key'), { value: () => {
    const e = last;
    last = null;
    return e ? (e.defaultPrevented ? 'used' : 'free') : /^I?FRAME$/.test(document.activeElement?.tagName) ? 'frame' : 'none';
  } });
})()"#;
const ASK: &str = "window[Symbol.for('pellucid.key')]?.()";

pub fn watch(tab: u32, web: &ICoreWebView2) -> Result<()> {
    let js = wide(WATCH);
    let mut token = 0;
    let set = move |mute: bool| ui_thread::later(move |b| _ = if mute { b.palette.mute.insert(tab) } else { b.palette.mute.remove(&tab) });
    unsafe {
        web.AddScriptToExecuteOnDocumentCreated(PCWSTR(js.as_ptr()), None)?;
        // Bis der Server antwortet, stellt WebView2 jedes Skript zurück, auch das für die alte Seite.
        web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, _| { set(true); Ok(()) })), &mut token)?;
        web.add_ContentLoading(&ContentLoadingEventHandler::create(Box::new(move |_, args| {
            let mut broken = BOOL(0);
            if let Some(a) = args { a.IsErrorPage(&mut broken)? }
            set(broken.as_bool());
            Ok(())
        })), &mut token)?;
        // `ContentLoading` kann bei Fehlern ausbleiben. Ein Fehlercode des Servers kommt mit einer gewöhnlichen Seite,
        // und wer abbricht oder herunterlädt, behält die alte.
        web.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |_, args| {
            let Some(a) = args else { return Ok(()) };
            let (mut ok, mut why, mut code) = (BOOL(1), COREWEBVIEW2_WEB_ERROR_STATUS::default(), 0);
            a.IsSuccess(&mut ok)?;
            a.WebErrorStatus(&mut why)?;
            a.cast::<ICoreWebView2NavigationCompletedEventArgs2>()?.HttpStatusCode(&mut code)?;
            let stayed = [COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED, COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED].contains(&why);
            set(!ok.as_bool() && code == 0 && !stayed);
            Ok(())
        })), &mut token)
    }
}

/// Wie Chrome: Die Seite bekommt Strg+K zuerst. Erst wenn sie nichts damit anfängt, öffnet sich die Schnellsuche.
pub fn ask_page(b: &mut Browser, tab: u32) {
    b.palette.asked += 1;
    b.palette.framed = false;
    let nr = b.palette.asked;
    if b.palette.mute.contains(&tab) { return free(b, tab, nr) }
    ask(b, tab, nr, 12);
    // Eine Seite, die hängt, antwortet nie. Gerade dann will man woandershin.
    ui_thread::after(350, move |b| if !b.palette.framed { free(b, tab, nr) });
}

fn free(b: &mut Browser, tab: u32, nr: u64) {
    if b.palette.asked == nr && b.active == tab { b.shortcut("palette.page") }
}

fn ask(b: &mut Browser, tab: u32, nr: u64, tries: u8) {
    if b.palette.asked != nr || b.active != tab { return }
    let Some(view) = b.tab(tab).and_then(|t| t.view.as_ref()) else { return };
    view.eval(ASK, move |b, answer| match answer.trim_matches('"') {
        "free" => free(b, tab, nr),
        "used" => if b.palette.asked == nr { b.palette.asked += 1 },
        "frame" => ask_frames(b, tab, nr),
        // Die Taste ist noch unterwegs zur Seite. Antwortet diese und hat sie nach gut 100 ms immer noch nicht, kommt keine mehr.
        _ if tries > 0 => ui_thread::after(10, move |b| ask(b, tab, nr, tries - 1)),
        _ => free(b, tab, nr),
    });
}

/// Bleibt die Antwort aus, etwa bei verschachtelten Rahmen, gehört die Taste der Seite. Zweimal drücken geht immer.
fn ask_frames(b: &mut Browser, tab: u32, nr: u64) {
    if b.palette.asked != nr { return }
    b.palette.framed = true;
    let js = wide(ASK);
    for frame in b.page.frames_of(tab) {
        let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, answer| {
            if answer == "\"free\"" { ui_thread::later(move |b| free(b, tab, nr)) }
            Ok(())
        }));
        unsafe { _ = frame.ExecuteScript(PCWSTR(js.as_ptr()), &done) };
    }
}

/// Zeitpunkt des Tastendrucks, für `--timing`.
pub fn pressed(b: &mut Browser, at: Instant) { b.palette.pressed = Some(at) }

// ---- Befehle

pub fn command(b: &mut Browser, cmd: &str, args: &Value, reply: Reply) {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    match cmd {
        "palette.items" => {
            let items = args["items"].as_array().into_iter().flatten().map(|i| {
                let title = text(&i["title"]);
                let name = fold(&title);
                Item { id: text(&i["id"]), command: i["command"] == true, hay: [format!("\n{name}"), format!("\n{name}\n{}", fold(i["words"].as_str().unwrap_or_default()))], title }
            }).collect();
            let names = args["names"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), text(v))).collect();
            b.palette.list = Arc::new(List { items, names });
        }
        "palette.query" => query(b, args),
        "palette.tabs" => show(b, false, true),
        "palette.open" => show(b, false, false),
        // Erst schließen, dann handeln: Sonst nähme die Rückkehr der Tastatur dem Ziel den Fokus wieder weg.
        "palette.run" => {
            b.overlay.hide();
            let args = args.clone();
            return ui_thread::later(move |b| run(b, &args, reply));
        }
        "palette.seen" => if let Some(at) = b.palette.pressed.take() {
            b.mark(&format!("Schnellsuche zu sehen nach {:.1} ms", at.elapsed().as_secs_f64() * 1000.0));
        },
        _ => return reply.send(Err(format!("{cmd} gibt es nicht"))),
    }
    reply.ok();
}

/// Kürzel, die ein Eintrag auslösen darf.
const NAMES: [&str; 18] = [
    "private", "find", "bookmark", "downloads", "assistant", "reopen", "close", "fullscreen", "page.print", "page.source", "page.devtools",
    "page.zoom_in", "page.zoom_out", "page.zoom_reset", "nav.reload", "address", "group", "beside",
];

fn run(b: &mut Browser, args: &Value, reply: Reply) {
    if let Some(url) = args["reopen"].as_str() { groups::reopen_page(b, url) }
    if let Some(name) = NAMES.iter().find(|n| args["name"] == **n) { b.shortcut(name) }
    if let Some(title) = args["row"].as_str() {
        // Zuerst die Zeile, dann die Seite: Sie liest den Wunsch, wenn sie sich zeichnet.
        b.emit("settings.row", json!({"title": title}));
        match b.tabs.iter().find(|t| t.url == "pellucid:settings").map(|t| t.id) {
            Some(id) => b.select(id),
            None => _ = b.open("pellucid:settings", None, false),
        }
    }
    match args["cmd"].as_str() {
        Some(cmd) => ipc::run(b, cmd, &args["args"], reply),
        None => reply.ok(),
    }
}

fn query(b: &mut Browser, args: &Value) {
    let start = Instant::now();
    let text = args["text"].as_str().unwrap_or_default().to_owned();
    let (nr, seq) = (args["nr"].clone(), args["seq"].clone());
    let latest = LATEST.fetch_add(1, Relaxed) + 1;
    let search = b.settings["search"].as_str().unwrap_or_default();
    let address = resolve(&text, search) != search_url(text.trim(), search);
    let from = Sources {
        tabs: b.tabs.iter().map(|t| Page { id: t.id, at: 0, title: t.title.clone(), url: t.url.clone(), group: b.groups.label(t.group) }).collect(),
        aside: b.groups.aside_pages().map(|(id, group, at, url, title)| Page { id, at, title: title.into(), url: url.into(), group }).collect(),
        active: b.active,
        closed: b.closed.iter().rev().flat_map(|c| c.pages().filter(|p| !p.0.starts_with("pellucid:")).map(|(url, title)| Page { id: 0, at: 0, title: title.into(), url: url.into(), group: c.label() })).take(50).collect(),
        loads: b.page.downloads.names().map(|(id, name, url, done)| Load { id, name, url, done }).collect(),
        list: b.palette.list.clone(),
    };
    let only_tabs = args["only"] == "tabs";
    let store = b.store.clone();
    background(move || {
        let mut from = if only_tabs { from.only_tabs() } else { from };
        let words = Words::new(&text);
        let stop = || LATEST.load(Relaxed) != latest;
        for t in from.closed.iter_mut().filter(|t| t.title.is_empty()) { t.title = store.title_of(&t.url).unwrap_or_default() }
        let answer = |hits: Vec<Hit>, done: bool| {
            let mut rows: Vec<Value> = hits.iter().map(|h| h.json(&words)).collect();
            let (nr, seq) = (nr.clone(), seq.clone());
            ui_thread::remote(move |b| {
                // Bilder der Websites können groß sein und bleiben darum bis hier beim Tab.
                for r in rows.iter_mut().filter(|r| r["kind"] == "tab") {
                    if let Some(t) = r["id"].as_u64().and_then(|id| b.tab(id as u32)) { r["favicon"] = json!(t.favicon) }
                }
                if done { b.mark(&format!("Schnellsuche: {} Treffer in {:.1} ms", rows.len(), start.elapsed().as_secs_f64() * 1000.0)) }
                b.overlay.send(&json!({"event": "palette.rows", "data": {"nr": nr, "seq": seq, "rows": rows, "address": address, "done": done}}).to_string());
            });
        };
        if words.is_empty() { return answer(vec![], true) }
        if only_tabs { return answer(from.tabs_for(&words), true) }
        let few = |hits: Vec<Hit>, all: usize| if all < FEW { from.collect(&words, true) } else { hits };
        // Gleich nach dem Start ist der Verlauf noch nicht gelesen. Tabs und Befehle warten nicht auf ihn.
        if !store.ready() {
            let hits = from.collect(&words, false);
            let n = hits.len();
            answer(from.merge(few(hits, n), vec![]), false);
        }
        let hits = from.collect(&words, false);
        let Some(found) = store.find(&words, hits.len() < FEW, ROWS * 2, &stop) else { return };
        let all = hits.len() + found.iter().filter(|f| f.score >= weigh(0.45, 0, 0, now_ms())).count();
        answer(from.merge(few(hits, all), found), true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(id: u32, title: &str, url: &str) -> Page { Page { id, at: 0, title: title.into(), url: url.into(), group: Label::default() } }
    fn item(id: &str, title: &str, words: &str, command: bool) -> Item {
        Item { id: id.into(), title: title.into(), command, hay: [format!("\n{}", fold(title)), format!("\n{}\n{}", fold(title), fold(words))] }
    }
    fn sources() -> Sources {
        Sources {
            tabs: vec![page(1, "Glas – Wikipedia", "https://de.wikipedia.org/wiki/Glas"), page(2, "", "pellucid:history"), page(3, "Glas – Wikipedia", "https://de.wikipedia.org/wiki/Glas")],
            active: 1,
            aside: vec![Page { at: 4, group: Label { name: "Schule".into(), color: "teal".into() }, ..page(9, "Moodle", "https://moodle.example/") }],
            closed: vec![page(0, "Glasfaser", "https://faser.example/")],
            loads: vec![Load { id: 7, name: "Gläser.pdf".into(), url: "https://x.example/1".into(), done: true }],
            list: Arc::new(List {
                items: vec![item("theme", "Hell oder dunkel", "dark mode nacht", false), item("full", "Vollbild", "", true)],
                names: [("pellucid:history".into(), "Verlauf".into())].into(),
            }),
        }
    }
    fn titles(q: &str, loose: bool, found: Vec<Found>) -> Vec<(Kind, String)> {
        let s = sources();
        s.merge(s.collect(&Words::new(q), loose), found).into_iter().map(|h| (h.kind, h.title)).collect()
    }
    fn found(title: &str, url: &str, score: f32) -> Found { Found { url: url.into(), title: title.into(), bookmark: false, last: 0, score } }

    #[test]
    fn one_row_per_page_and_tabs_win() {
        let rows = titles("glas", false, vec![found("Glas", "https://www.de.wikipedia.org/wiki/Glas/", 99.0), found("Glasfaser", "http://faser.example", 5.0)]);
        assert_eq!(rows.iter().filter(|r| r.0 == Kind::Tab).count(), 2);
        assert_eq!(rows[2..], [(Kind::Closed, "Glasfaser".into())]);
        assert_eq!(titles("glasfaser", false, vec![])[0].0, Kind::Closed);
    }
    #[test]
    fn put_away_groups_are_found_by_name() {
        let s = sources();
        let rows = s.merge(s.collect(&Words::new("schule"), false), vec![found("Moodle", "https://moodle.example/", 5.0)]);
        assert_eq!(rows.iter().map(|h| (h.kind, h.id.clone(), h.at)).collect::<Vec<_>>(), [(Kind::Aside, json!(9), 4)]);
    }
    #[test]
    fn list_of_tabs_finds_only_open_tabs_and_all_of_them() {
        let mut s = sources();
        s.tabs.extend((10..40).map(|n| page(n, "Glas", "https://glas.example/")));
        let s = s.only_tabs();
        let hits = s.tabs_for(&Words::new("glas"));
        assert_eq!(hits.len(), 32);
        assert!(hits.iter().all(|h| h.kind == Kind::Tab));
        assert_eq!(s.tabs_for(&Words::new("verlauf"))[0].id, json!(2));
        assert!(s.tabs_for(&Words::new("moodle")).is_empty());
    }
    #[test]
    fn small_sources() {
        assert_eq!(titles("verlauf", false, vec![]), [(Kind::Tab, "Verlauf".into())]);
        assert_eq!(titles("glaeser", false, vec![]), [(Kind::Download, "Gläser.pdf".into())]);
        assert_eq!(titles("nacht", false, vec![]), [(Kind::Item, "Hell oder dunkel".into())]);
        assert_eq!(titles("volbild", true, vec![]), [(Kind::Item, "Vollbild".into())]);
        assert!(titles("pellucid", false, vec![]).is_empty());
        assert_eq!(cut(&"ü".repeat(999)).chars().count(), 240);
    }
}
