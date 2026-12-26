//! Mini-Player: Läuft in einem verlassenen Tab ein Video weiter, zeigt ihn ein kleines Fenster über allen anderen.
//! Die Webseite selbst zieht dafür um, mit ihrem Trägerfenster und ohne etwas davon zu merken: DevTools halten ihr die
//! alte Fenstergröße vor und zeigen nur den Ausschnitt mit dem Video. So lädt nichts neu, der Ton reißt nicht ab, und
//! danach steht die Seite da wie vorher.
//!
//! Je Mini-Player läuft ein Thread (`life`), der auf die Seite wartet. Den Zustand fasst nur der Fenster-Thread an.
mod frame;
mod video;

pub use frame::calm;
use frame::{Motion, Pair, Places, Screen};
use serde_json::{Value, json};
use std::{
    cell::Cell,
    collections::HashMap,
    sync::{Arc, Condvar, Mutex, atomic::{AtomicU8, Ordering}, mpsc::{Receiver, RecvTimeoutError, Sender, channel}},
    time::{Duration, Instant},
};
use video::{Spot, Video, devtools};
use windows::Win32::{Foundation::*, Graphics::Gdi::ClientToScreen, UI::{Input::KeyboardAndMouse::GetFocus, WindowsAndMessaging::*}};

use crate::{ai_bridge, background, browser::Browser, ipc::Reply, page, ui_thread, view::View, window};

/// So lange muss das Video verdeckt sein, bevor der Mini-Player aufgeht. Ein kurzes Alt+Tab löst ihn nicht aus.
const LOOK: u32 = 450;
/// Danach wird die Fläche mit den Knöpfen wieder freigegeben.
const KEEP: u32 = 120_000;

#[derive(Default)]
pub struct Mini {
    pair: Option<Pair>,
    controls: Option<View>,
    /// Die Fläche mit den Knöpfen ist bestellt oder da.
    ordered: bool,
    held: Option<Held>,
    /// Tab, dessen Seite schon ins kleine Fenster umgezogen ist, während noch nach dem Video gesucht wird.
    parked: Option<u32>,
    /// Tab, in dem gerade gesucht wird.
    searching: Option<u32>,
    /// Die letzte vergebliche Suche, damit der Hintergrund nicht ständig dieselbe Seite fragt.
    miss: Option<Miss>,
    /// Tabs auf dem Rückweg, mit ihrem alten Platz: Ihre Seite wird gerade noch hergerichtet.
    homing: Vec<(u32, RECT)>,
    /// Die Seite sollte die Tastatur bekommen, war aber noch im kleinen Fenster.
    owed: Cell<Option<Instant>>,
    /// Laufende Nummer. Antworten zu einer älteren zählen nicht mehr.
    nr: u32,
    /// Geschlossen: Für diese Adresse in diesem Tab geht er nicht mehr von selbst auf.
    dismissed: HashMap<u32, String>,
    /// Seit wann niemand das Fenster braucht.
    idle: Option<Instant>,
    places: Places,
    motion: Motion,
    /// Zeiger laut Oberfläche, falls Windows ihn nicht nennt.
    pointer: Option<POINT>,
    /// Zählt, wie oft das Hauptfenster nach hinten ging. Beendet alte Beobachtungen.
    watch: u32,
}
impl Mini {
    /// Solange die Seite im kleinen Fenster steckt, würde ihr die Tastatur das Hauptfenster nach hinten schicken.
    pub fn focus_later(&self) { self.owed.set(Some(Instant::now())) }
}
impl Drop for Mini {
    fn drop(&mut self) {
        frame::stop();
        self.controls = None;
        if let Some(p) = self.pair { p.destroy() }
    }
}

struct Held {
    tab: u32,
    nr: u32,
    orders: Sender<Order>,
    /// Von Hand geöffnet: bleibt auch auf, wenn der Browser vorn ist.
    by_hand: bool,
    /// Größe der Seite im Hauptfenster und ihre Skalierung. Beides behält sie.
    page: (f64, f64),
    scale: f64,
    /// Ihr Platz im Hauptfenster in Pixeln. Minimiert hat das keine Größe, aus der er sich berechnen ließe.
    old: RECT,
    spot: Spot,
    shown: bool,
}

struct Miss {
    tab: u32,
    url: String,
    /// Wie oft hintereinander.
    n: u32,
    at: Instant,
    /// Seitdem lief ununterbrochen Ton.
    loud: bool,
    /// Ein Video gibt es, es war nur nicht verdeckt.
    free: Option<Spot>,
}
impl Miss {
    /// Bis zur nächsten Suche auf derselben Seite: 4 Sekunden, dann immer doppelt so lang, höchstens gut eine Minute.
    fn pause(&self) -> Duration { Duration::from_secs(4 << (self.n - 1).min(4)) }
}

enum Order { Do(String, Value), Hover(bool), End }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Why { Left, Away, Hand }

fn wanted(b: &Browser) -> bool { b.settings["mini_player"] != false }
/// Zeigt das kleine Fenster gerade diesen Tab? Dann darf er weder schlafen noch neu angeordnet werden.
pub fn holds(b: &Browser, tab: u32) -> bool { b.mini.parked == Some(tab) || b.mini.homing.iter().any(|(t, _)| *t == tab) || b.mini.held.as_ref().is_some_and(|h| h.tab == tab) }
fn audible(b: &Browser, tab: u32) -> bool { b.tab(tab).is_some_and(|t| t.audible) }

pub fn start(b: &Browser) {
    let file = b.dir.join("mini.json");
    background(move || if let Some(v) = std::fs::read(file).ok().and_then(|f| serde_json::from_slice::<Value>(&f).ok()) {
        let places = Places::read(&v);
        ui_thread::remote(move |b| b.mini.places = places);
    });
}
fn save(b: &Browser) {
    let (file, data) = (b.dir.join("mini.json"), b.mini.places.json().to_string());
    background(move || if let Err(e) = std::fs::write(&file, data) { eprintln!("mini.json: {e}") });
}

// ---- Wann er aufgeht

/// Der Nutzer hat diesen Tab verlassen. Blendet ihn aus, außer sein Video läuft klein weiter.
pub fn left(b: &mut Browser, tab: u32) {
    if let Some(h) = b.mini.held.as_mut().filter(|h| h.tab == tab) {
        h.by_hand = false;
        // Der Platzhalter gehört zu diesem Tab, nicht zum nächsten.
        return b.emit("mini", json!({"tab": tab, "on": false}));
    }
    let loud = audible(b, tab);
    // Schnell durch mehrere Tabs: Ein stiller Tab verdrängt nicht die Suche in dem, der zu hören ist.
    let go = may_start(b, tab) && (loud || !b.mini.searching.is_some_and(|t| t != tab && audible(b, t)));
    // Läuft Ton, bleibt die Seite durchgehend sichtbar, sonst hielten manche ihr Video an.
    if !(go && loud && park(b, tab)) && let Some(v) = view(b, tab) { v.show(false) }
    if go { search(b, tab, Why::Left) }
}

fn may_start(b: &Browser, tab: u32) -> bool {
    wanted(b) && !holds(b, tab) && !ai_bridge::acting(b, tab)
        && b.tab(tab).is_some_and(|t| t.view.is_some() && !t.napping && !t.internal() && b.mini.dismissed.get(&tab) != Some(&t.url))
}
fn view(b: &Browser, tab: u32) -> Option<&View> { b.tab(tab).and_then(|t| t.view.as_ref()) }

/// Hängt die Seite ins kleine Fenster, das dabei verborgen bleibt.
fn park(b: &mut Browser, tab: u32) -> bool {
    let Some(pair) = pair(b) else { return false };
    let Some(v) = view(b, tab) else { return false };
    v.move_to(pair.video, false);
    if let Some(old) = b.mini.parked.replace(tab) { home(b, old, None) }
    true
}

fn search(b: &mut Browser, tab: u32, why: Why) {
    // Wer noch auf die Antwort einer älteren Suche wartet, geht leer aus.
    if let Some(old) = b.mini.parked.take_if(|p| *p != tab) { home(b, old, None) }
    b.mini.nr += 1;
    b.mini.searching = Some(tab);
    let nr = b.mini.nr;
    background(move || alone(tab, || life(tab, nr, why)));
}
/// Der Anlass ist weg: Die Antwort zählt nicht mehr, eine schon umgezogene Seite kommt sofort zurück.
fn cancel(b: &mut Browser, tab: u32) {
    if b.mini.searching.take_if(|t| *t == tab).is_some() { b.mini.nr += 1 }
    if b.mini.parked.take_if(|t| *t == tab).is_some() { home(b, tab, None) }
}

/// Das Hauptfenster ist nach hinten gerückt oder minimiert: ab jetzt beobachten, ob das Video verdeckt ist.
pub fn main_left(b: &mut Browser) {
    b.mini.watch += 1;
    b.mini.miss = None;
    let nr = b.mini.watch;
    ui_thread::after(if b.minimized() { 120 } else { LOOK }, move |b| look(b, nr, 0));
}
/// Das Hauptfenster ist wieder vorn.
pub fn main_back(b: &mut Browser) {
    // Beim Zurückholen aus der Taskleiste kommt die Meldung schon, bevor es wieder groß ist.
    if b.minimized() { return }
    b.mini.watch += 1;
    if b.mini.held.as_ref().is_some_and(|h| b.visible(h.tab) && !h.by_hand) { give_back(b) }
}

fn look(b: &mut Browser, nr: u32, hits: u32) {
    if nr != b.mini.watch { return }
    // Nebeneinander zählt die Seite, die schon klein läuft oder zu hören ist.
    let seen = b.visible_tabs();
    let tab = seen.iter().copied().find(|t| holds(b, *t)).or(seen.iter().copied().find(|t| audible(b, *t))).unwrap_or(b.active);
    let gone = b.minimized();
    let mut hits = hits;
    if let Some(h) = b.mini.held.as_ref().filter(|h| h.tab == tab) {
        // Das andere Fenster ist wieder weg, ohne dass der Browser nach vorn kam.
        let free = !gone && !h.by_hand && covered(b, tab, &h.spot) < 0.15;
        hits = if free { hits + 1 } else { 0 };
        if hits >= 2 { hits = 0; give_back(b) }
    } else if b.mini.searching.is_none() && may_start(b, tab) {
        let loud = audible(b, tab);
        if let Some(m) = b.mini.miss.as_mut().filter(|_| !loud) { m.loud = false }
        // Erst grob über die ganze Seite, die Webseite selbst wird nur gefragt, wenn wirklich etwas davorliegt.
        let near = || gone || covered(b, tab, &whole(b, tab)) > 0.05;
        let go = match b.mini.miss.as_ref().filter(|m| m.tab == tab && b.tab(tab).is_some_and(|t| t.url == m.url)) {
            None => near(),
            Some(m) => m.free.is_some_and(|at| gone || covered(b, tab, &at) > 0.6)
                // Ohne Ton lohnt sich kein zweites Mal. Fängt welcher an, dann bald.
                || loud && m.at.elapsed() >= if m.loud { m.pause() } else { Duration::from_secs(4) } && near(),
        };
        hits = if go { hits + 1 } else { 0 };
        if go && (gone || hits >= 2) { hits = 0; search(b, tab, Why::Away) }
    }
    ui_thread::after(LOOK, move |b| look(b, nr, hits));
}

fn whole(b: &Browser, tab: u32) -> Spot {
    let (c, s) = (b.area_of(tab), window::scale(b.hwnd));
    let (w, h) = (frame::width(&c) / s, frame::height(&c) / s);
    Spot { w, h, shown: 1.0, dpr: s, inner: (w, h), ..Spot::default() }
}

/// Anteil des Videos, der hinter fremden Fenstern liegt, an 35 Stellen geprüft.
fn covered(b: &Browser, tab: u32, at: &Spot) -> f64 {
    let area = b.area_of(tab);
    let mut zero = POINT { x: area.left, y: area.top };
    unsafe { _ = ClientToScreen(b.hwnd, &mut zero) };
    let me = std::process::id();
    let mut hidden = 0;
    for i in 0..35 {
        let (u, v) = (((i % 7) as f64 + 0.5) / 7.0, ((i / 7) as f64 + 0.5) / 5.0);
        let p = POINT { x: zero.x + ((at.x + at.w * u) * at.dpr) as i32, y: zero.y + ((at.y + at.h * v) * at.dpr) as i32 };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(GetAncestor(WindowFromPoint(p), GA_ROOT), Some(&mut pid)) };
        if pid != me { hidden += 1 }
    }
    hidden as f64 / 35.0
}

/// Ist der Anlass noch gültig? Läuft, sobald das Video gefunden ist.
fn still_wanted(b: &Browser, tab: u32, nr: u32, why: Why, at: &Spot) -> bool {
    nr == b.mini.nr && view(b, tab).is_some() && !ai_bridge::acting(b, tab) && (why == Why::Hand || wanted(b)) && match why {
        Why::Left => !b.visible(tab),
        Why::Away => b.visible(tab) && (b.minimized() || !window::is_active(b.hwnd) && covered(b, tab, at) > 0.6),
        Why::Hand => true,
    }
}

// ---- Ein Leben lang: suchen, übernehmen, begleiten, zurückgeben. Läuft auf einem eigenen Thread.

/// Fragt den Fenster-Thread. Kommt er 5 Sekunden nicht dran, fällt der Auftrag ganz aus, statt später allein loszulaufen.
fn ask<T: Send + 'static>(job: impl FnOnce(&mut Browser) -> T + Send + 'static) -> Option<T> {
    const BEGUN: u8 = 1;
    const DROPPED: u8 = 2;
    let (tx, rx) = channel();
    let mine = Arc::new(AtomicU8::new(0));
    let theirs = mine.clone();
    let claim = |s: &AtomicU8, to| s.compare_exchange(0, to, Ordering::AcqRel, Ordering::Acquire).is_ok();
    ui_thread::remote(move |b| if claim(&theirs, BEGUN) { _ = tx.send(job(b)) });
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(answer) => Some(answer),
        Err(_) if claim(&mine, DROPPED) => None,
        // Läuft gerade, dann zählt die Antwort.
        Err(_) => rx.recv().ok(),
    }
}

/// Tabs, auf deren Seite gerade ein Thread arbeitet. Der nächste wartet, sonst räumte der eine dem anderen hinterher.
static BUSY: (Mutex<Vec<u32>>, Condvar) = (Mutex::new(vec![]), Condvar::new());
fn alone(tab: u32, job: impl FnOnce()) {
    let lock = || BUSY.0.lock().unwrap_or_else(|e| e.into_inner());
    let mut busy = BUSY.1.wait_while(lock(), |b| b.contains(&tab)).unwrap_or_else(|e| e.into_inner());
    busy.push(tab);
    drop(busy);
    job();
    lock().retain(|t| *t != tab);
    BUSY.1.notify_all();
}

fn life(tab: u32, nr: u32, why: Why) {
    // Inzwischen kann längst eine andere Suche laufen.
    if ask(move |b| nr == b.mini.nr) != Some(true) { return ui_thread::remote(move |b| nothing(b, tab, nr, None)) }
    let found = Video::find(tab, why == Why::Hand).and_then(|v| v.spot().map(|s| (v, s)));
    let Some((mut video, spot)) = found else {
        ui_thread::remote(move |b| {
            nothing(b, tab, nr, None);
            if why == Why::Hand { b.emit("mini.none", json!({"tab": tab})) }
        });
        return;
    };
    let go = ask(move |b| still_wanted(b, tab, nr, why, &spot).then(|| b.visible(tab) && !b.minimized()));
    let Some(Some(seen)) = go else { return ui_thread::remote(move |b| nothing(b, tab, nr, Some(spot))) };
    // Bleibt der leere Platz im Hauptfenster zu sehen, steht dort solange ein Standbild.
    let still = if seen { video.still() } else { None };
    if video.take().is_none() {
        drop(video);
        return ui_thread::remote(move |b| nothing(b, tab, nr, None));
    }
    let (tx, orders) = channel();
    let took = video.state().and_then(|(state, spot)| ask(move |b| still_wanted(b, tab, nr, why, &spot) && take(b, tab, nr, why, spot, state, tx, still)));
    if took != Some(true) {
        drop(video);
        return ui_thread::remote(move |b| nothing(b, tab, nr, Some(spot)));
    }
    accompany(&video, nr, &orders);
    // Erst die Seite herrichten, dann zieht sie zurück.
    video.drop_it();
    ui_thread::remote(move |b| finish(b, tab, nr));
}

fn accompany(video: &Video, nr: u32, orders: &Receiver<Order>) {
    let (mut hover, mut missed) = (false, 0);
    loop {
        let answer = match orders.recv_timeout(Duration::from_millis(if hover { 250 } else { 1000 })) {
            Ok(Order::Do(mut what, mut value)) => {
                // Beim Ziehen zählt nur die letzte Stelle.
                let mut rest = vec![];
                for next in orders.try_iter() {
                    match next {
                        Order::Do(w, v) if w == what && matches!(w.as_str(), "seek" | "volume") => value = v,
                        other => rest.push(other),
                    }
                }
                let mut answer = video.act(&what, &value);
                for next in rest {
                    match next {
                        Order::End => return,
                        Order::Hover(on) => hover = on,
                        Order::Do(w, v) => { (what, value) = (w, v); answer = video.act(&what, &value) }
                    }
                }
                answer
            }
            Ok(Order::Hover(on)) => { hover = on; video.state() }
            Err(RecvTimeoutError::Timeout) => video.state(),
            Ok(Order::End) | Err(RecvTimeoutError::Disconnected) => return,
        };
        match answer {
            Some((state, spot)) => { missed = 0; ui_thread::remote(move |b| update(b, nr, state, spot)) }
            // Seite gewechselt oder Video entfernt.
            None => { missed += 1; if missed > 1 { return } }
        }
    }
}

// ---- Übernehmen und zurückgeben. Alles ab hier läuft auf dem Fenster-Thread.

/// Vergeblich gesucht. `spot`: Ein Video gab es, nur der Anlass fehlte.
fn nothing(b: &mut Browser, tab: u32, nr: u32, spot: Option<Spot>) {
    if nr != b.mini.nr { return }
    b.mini.searching = None;
    if b.mini.parked.take_if(|t| *t == tab).is_some() { home(b, tab, None) }
    let Some(url) = b.tab(tab).map(|t| t.url.clone()) else { return };
    let n = b.mini.miss.as_ref().filter(|m| m.tab == tab && m.url == url).map_or(0, |m| m.n) + 1;
    let free = spot.filter(|at| !b.minimized() && covered(b, tab, at) <= 0.6);
    b.mini.miss = Some(Miss { tab, url, n, at: Instant::now(), loud: audible(b, tab), free });
}

fn pair(b: &mut Browser) -> Option<Pair> {
    if b.mini.pair.is_none() { b.mini.pair = Pair::create().ok() }
    b.mini.pair
}

/// Die Knöpfe entstehen erst beim ersten Mal und liegen als durchsichtige Fläche über dem Video.
fn controls(b: &mut Browser, glass: HWND) {
    if std::mem::replace(&mut b.mini.ordered, true) { return }
    let Some(env) = b.env.clone() else { b.mini.ordered = false; return };
    let env2 = env.clone();
    View::create(&env, glass, true, move |b, view| {
        let Ok(view) = view else { b.mini.ordered = false; return };
        if b.mini.pair.is_none_or(|p| p.glass != glass) || view.make_ui(&env2, "mini/index.html", true).is_err() { return }
        page::watch_mini(&view.web);
        view.bounds(window::client(glass));
        view.show(b.mini.held.is_some());
        b.mini.controls = Some(view);
    });
}

#[allow(clippy::too_many_arguments)]
fn take(b: &mut Browser, tab: u32, nr: u32, why: Why, spot: Spot, state: Value, orders: Sender<Order>, still: Option<String>) -> bool {
    if spot.w < 1.0 || spot.h < 1.0 { return false }
    if b.mini.held.is_some() { give_back(b) }
    let (Some(pair), scale) = (pair(b), window::scale(b.hwnd)) else { return false };
    let Some(rect) = b.mini.places.start(spot.w / spot.h, b.hwnd) else { return false };
    // Von der Seite selbst: Minimiert hat das Hauptfenster keine Größe.
    let page = (spot.inner.0 * spot.dpr / scale, spot.inner.1 * spot.dpr / scale);
    let Some(old) = view(b, tab).map(|v| v.place_in(b.area_of(tab).left, b.area_of(tab).top)) else { return false };
    b.mini.parked = None;
    b.mini.searching = None;
    b.mini.miss = None;
    b.mini.idle = None;
    b.mini.held = Some(Held { tab, nr, orders, by_hand: why == Why::Hand, page, scale, old, spot, shown: false });
    frame::stop();
    b.mini.motion = Motion::Still;
    pair.hide();
    pair.place(&rect);
    let (Some(v), Some(h)) = (view(b, tab), &b.mini.held) else { return false };
    // Über eine Seite, die hier gerade noch auf dem Rückweg ist.
    v.move_to(pair.video, true);
    v.show(true);
    // Drei Schritte, sonst sähe die Seite für ein Bild die kleine Größe und ordnete sich um: erst ihre Größe festhalten,
    // dann den Ausschnitt wählen, dann das Fenster verkleinern. Die Antworten kommen ein, zwei Bilder zu früh.
    devtools(&v.web, "", "Emulation.setDeviceMetricsOverride", &metrics(h), move |_| ui_thread::after(20, move |b| {
        let Some((v, h)) = b.mini.held.as_ref().filter(|h| h.nr == nr).and_then(|h| Some((view(b, h.tab)?, h))) else { return };
        crop(v, h, frame::width(&rect), move |_| ui_thread::after(30, move |b| {
            if b.mini.held.as_ref().is_none_or(|h| h.nr != nr) { return }
            place(b, &rect);
            // Etwas Zeit, damit beim Aufgehen schon das Video zu sehen ist.
            ui_thread::after(60, move |b| reveal(b, nr));
        }));
    }));
    controls(b, pair.glass);
    b.emit("mini", json!({"tab": tab, "on": true, "still": still}));
    // Die Bedienung kann noch vom Vorgänger ausgeblendet sein.
    send(b, "mini.hidden", Value::Null);
    look_of(b);
    tell(b, &state);
    true
}

/// Legt Fenster, Seite und Knöpfe auf diese Fläche. Die Seite zeigt dabei nur ihr Video.
fn place(b: &Browser, r: &RECT) {
    let (Some(pair), Some(h)) = (b.mini.pair, &b.mini.held) else { return };
    let old = pair.rect();
    pair.place(r);
    let c = RECT { left: 0, top: 0, right: r.right - r.left, bottom: r.bottom - r.top };
    if let Some(v) = view(b, h.tab) {
        if (old.right - old.left, old.bottom - old.top) != (c.right, c.bottom) || !h.shown {
            crop(v, h, c.right as f64, |_| {});
            v.bounds(c);
            if let Some(k) = &b.mini.controls { k.bounds(c) }
        } else {
            for v in [Some(v), b.mini.controls.as_ref()].into_iter().flatten() { unsafe { _ = v.controller.NotifyParentWindowPositionChanged() } }
        }
    }
}

fn metrics(h: &Held) -> Value {
    json!({"width": h.page.0.round() as i64, "height": h.page.1.round() as i64, "deviceScaleFactor": h.scale, "mobile": false})
}
/// Die Seite behält ihre Größe, gezeigt wird nur der Ausschnitt mit dem Video, auf `width` Pixel gebracht.
fn crop(v: &View, h: &Held, width: f64, done: impl FnOnce(&mut Browser) + 'static) {
    // `Spot` zählt in CSS-Pixeln der Seite, DevTools in Pixeln ohne deren Zoom.
    let zoom = h.spot.dpr / h.scale;
    let (x, y) = ((h.spot.x + h.spot.scroll.0) * zoom, (h.spot.y + h.spot.scroll.1) * zoom);
    let (w, high) = (h.spot.w * zoom, h.spot.h * zoom);
    let mut all = metrics(h);
    all["viewport"] = json!({"x": x, "y": y, "width": w, "height": high, "scale": width / (w * h.scale)});
    devtools(&v.web, "", "Emulation.setDeviceMetricsOverride", &all, move |_| ui_thread::later(done));
}

fn reveal(b: &mut Browser, nr: u32) {
    let Some(h) = b.mini.held.as_mut().filter(|h| h.nr == nr) else { return };
    h.shown = true;
    let Some(pair) = b.mini.pair else { return };
    let to = pair.rect();
    if let Some(k) = &b.mini.controls { k.show(true) }
    if frame::calm() {
        pair.fade(1.0);
    } else {
        // Steigt ein kleines Stück aus dem Bildschirmrand auf, an dem es liegen wird.
        let lift = (18.0 * window::scale(pair.video)) as i32 * if frame::screen_at(&to).is_some_and(|s| to.top + to.bottom < s.work.top + s.work.bottom) { -1 } else { 1 };
        let from = RECT { top: to.top + lift, bottom: to.bottom + lift, ..to };
        pair.fade(0.0);
        place(b, &from);
        glide(b, from, to, (0.0, 1.0), 280.0, frame::arrive, None);
    }
    pair.show();
}

/// Beendet den Mini-Player. Die Seite kehrt zurück, sobald ihr Thread sie hergerichtet hat.
pub fn give_back(b: &mut Browser) {
    let Some(h) = b.mini.held.take() else { return };
    let tab = h.tab;
    b.mini.homing.push((tab, h.old));
    if h.orders.send(Order::End).is_err() { return finish(b, tab, h.nr) }
    // Antwortet die Seite nicht, kommt sie trotzdem zurück.
    ui_thread::after(400, move |b| finish(b, tab, 0));
}

/// Letzter Schritt von `life`: Die Seite ist wieder die alte und zieht um.
fn finish(b: &mut Browser, tab: u32, nr: u32) {
    // Der Thread hat von selbst aufgehört, etwa weil die Seite gewechselt hat.
    let quit = b.mini.held.take_if(|h| h.nr == nr && h.tab == tab).map(|h| h.old);
    let back = b.mini.homing.iter().find(|(t, _)| *t == tab).map(|(_, old)| *old);
    b.mini.homing.retain(|(t, _)| *t != tab);
    if let Some(old) = quit.or(back) { home(b, tab, Some(old)) }
}

/// Zurück ins Hauptfenster, in alter Größe. `old` fehlt, solange die Seite ihre noch hat.
fn home(b: &mut Browser, tab: u32, old: Option<RECT>) {
    if let Some(v) = view(b, tab) {
        devtools(&v.web, "", "Emulation.clearDeviceMetricsOverride", &json!({}), |_| {});
        v.move_to(b.hwnd, true);
        let c = window::client(b.hwnd);
        if c.right > 0 && c.bottom > 0 { b.place(tab, v) } else if let Some(old) = old { v.bounds(old) }
        v.show(b.visible(tab));
        // Beim Umzug verliert die Seite die Tastatur. Hat sie inzwischen die Leiste, bleibt sie dort.
        let owed = b.mini.owed.take().is_some_and(|t| t.elapsed().as_millis() < 1500);
        if b.active == tab && window::is_active(b.hwnd) && (owed || unsafe { GetFocus() } == b.hwnd) { v.focus() }
    }
    b.emit("mini", json!({"tab": tab, "on": false}));
    if b.mini.held.is_none() { hide(b) }
}

fn hide(b: &mut Browser) {
    frame::stop();
    b.mini.motion = Motion::Still;
    let Some(pair) = b.mini.pair else { return };
    pair.hide();
    if let Some(k) = &b.mini.controls { k.send(r#"{"event":"mini.hidden"}"#); k.show(false) }
    if b.mini.controls.is_none() { return }
    b.mini.idle = Some(Instant::now());
    ui_thread::after(KEEP, |b| if b.mini.idle.is_some_and(|t| t.elapsed().as_millis() + 100 >= KEEP as u128) { b.mini.controls = None; b.mini.ordered = false });
}

/// Schließen: hält das Video an und bleibt für diese Seite zu.
pub fn dismiss(b: &mut Browser) {
    let Some(h) = &b.mini.held else { return };
    if leaving(b) { return }
    _ = h.orders.send(Order::Do("pause".into(), Value::Null));
    let tab = h.tab;
    if let Some(url) = b.tab(tab).map(|t| t.url.clone()) { b.mini.dismissed.insert(tab, url); }
    // Noch gar nicht zu sehen: Dann gibt es nichts auszublenden, und `reveal` darf ihn nicht mehr zeigen.
    let shown = b.mini.held.as_ref().is_some_and(|h| h.shown);
    let Some(pair) = b.mini.pair.filter(|_| shown && !frame::calm()) else { return give_back(b) };
    let from = pair.rect();
    send(b, "mini.leave", Value::Null);
    let sink = (10.0 * window::scale(pair.video)) as i32;
    glide(b, from, RECT { top: from.top + sink, bottom: from.bottom + sink, ..from }, (1.0, 0.0), 170.0, frame::leave, Some(give_back));
}

/// Schon am Zugehen?
fn leaving(b: &Browser) -> bool { matches!(&b.mini.motion, Motion::Glide { done: Some(_), .. }) }

/// Der Tab geht zu, noch bevor seine View verschwindet.
pub fn forget(b: &mut Browser, tab: u32) {
    b.mini.dismissed.remove(&tab);
    cancel(b, tab);
    if !holds(b, tab) { return }
    let old = b.mini.held.take_if(|h| h.tab == tab).map(|h| h.old);
    let old = old.or(b.mini.homing.iter().find(|(t, _)| *t == tab).map(|(_, old)| *old));
    b.mini.homing.retain(|(t, _)| *t != tab);
    home(b, tab, old);
}
/// Vor allem, was die ganze Seite braucht: Der Tab kommt sofort zurück.
pub fn release(b: &mut Browser, tab: u32) {
    cancel(b, tab);
    if b.mini.held.as_ref().is_some_and(|h| h.tab == tab) { give_back(b) }
}
/// Neue Adresse: Ein geschlossener Mini-Player darf hier wieder aufgehen.
pub fn navigated(b: &mut Browser, tab: u32) {
    if let Some(t) = b.tab(tab) && b.mini.dismissed.get(&tab).is_some_and(|u| *u != t.url) { b.mini.dismissed.remove(&tab); }
}
pub fn reset(b: &mut Browser) {
    let mut fresh = Mini::default();
    fresh.nr = b.mini.nr + 1;
    std::mem::swap(&mut fresh.places, &mut b.mini.places);
    b.mini = fresh;
}
/// Der Prozess hinter den Knöpfen ist weg.
pub fn controls_gone(b: &mut Browser) {
    // Das Loslassen käme sonst nie an.
    let_go(b);
    if let Some(k) = &b.mini.controls { unsafe { _ = k.web.Reload() } }
}

pub fn settings_changed(b: &mut Browser) { if !wanted(b) && b.mini.held.as_ref().is_some_and(|h| !h.by_hand) { give_back(b) } }

// ---- Anzeige

fn send(b: &Browser, event: &str, data: Value) {
    if let Some(k) = &b.mini.controls { k.send(&json!({"event": event, "data": data}).to_string()) }
}
/// Sprache und Farbe der Website.
fn look_of(b: &Browser) {
    send(b, "mini.look", json!({"language": b.settings["language"], "system": crate::browser::language(), "site": b.tab(h_tab(b)).map(|t| t.color.clone())}));
}
fn tell(b: &Browser, state: &Value) { send(b, "mini.state", state.clone()) }

/// Neues vom Video, mindestens einmal je Sekunde.
fn update(b: &mut Browser, nr: u32, state: Value, spot: Spot) {
    let Some(h) = b.mini.held.as_mut().filter(|h| h.nr == nr) else { return };
    let old = h.spot;
    if old != spot && spot.w > 1.0 && spot.h > 1.0 && matches!(b.mini.motion, Motion::Still) && let Some(pair) = b.mini.pair {
        h.spot = spot;
        let mut r = pair.rect();
        // Anderes Format, etwa beim nächsten Kurzvideo: gleiche Ecke, neue Form.
        if (spot.w / spot.h / (old.w / old.h) - 1.0).abs() > 0.01 && let Some(s) = frame::screen_at(&r) {
            r = frame::Place::of(&r, &s).rect(spot.w / spot.h, &s);
        }
        place(b, &r);
        if let (Some(h), Some(v)) = (&b.mini.held, view(b, h_tab(b))) { crop(v, h, frame::width(&r), |_| {}) }
    }
    tell(b, &state);
}
fn h_tab(b: &Browser) -> u32 { b.mini.held.as_ref().map_or(0, |h| h.tab) }

/// Das kleine Fenster hat die Tastatur bekommen oder verloren.
pub fn focused(b: &mut Browser, on: bool) { send(b, "mini.focus", json!(on)) }

pub fn screens_changed(b: &mut Browser) {
    let Some(h) = b.mini.held.as_ref().filter(|_| matches!(b.mini.motion, Motion::Still)) else { return };
    if let Some(r) = b.mini.places.start(h.spot.w / h.spot.h, b.hwnd) { place(b, &r) }
}

// ---- Bewegung

fn glide(b: &mut Browser, from: RECT, to: RECT, fade: (f64, f64), ms: f64, curve: fn(f64) -> f64, done: Option<fn(&mut Browser)>) {
    b.mini.motion = Motion::Glide { from, to, fade, start: Instant::now(), ms, curve, done };
    frame::beat();
}

/// Ein Bild weiter.
fn step(b: &mut Browser) {
    let Some(pair) = b.mini.pair else { return };
    match &mut b.mini.motion {
        Motion::Still => frame::stop(),
        Motion::Glide { from, to, fade, start, ms, curve, done } => {
            let t = (start.elapsed().as_secs_f64() * 1000.0 / *ms).min(1.0);
            let r = if t >= 1.0 { *to } else { frame::mix(from, to, curve(t)) };
            // Die Deckkraft ist früher fertig als der Weg.
            let alpha = fade.0 + (fade.1 - fade.0) * (t * 1.6).min(1.0);
            let done = if t >= 1.0 { Some(done.take()) } else { None };
            if fade.0 != fade.1 { pair.fade(alpha) }
            if done.is_some() { b.mini.motion = Motion::Still; frame::stop() }
            place(b, &r);
            if let Some(Some(done)) = done { done(b) }
        }
        Motion::Hand { edge, grip, from } => {
            let Some(now) = cursor(b.mini.pointer) else { return };
            let (dx, dy) = ((now.x - grip.x) as f64, (now.y - grip.y) as f64);
            let r = if edge.is_empty() {
                RECT { left: from.left + dx as i32, top: from.top + dy as i32, right: from.right + dx as i32, bottom: from.bottom + dy as i32 }
            } else {
                let Some(s) = frame::screen_at(from) else { return };
                frame::resized(from, edge, dx, dy, &s)
            };
            place(b, &r);
        }
    }
}

/// Lage des Zeigers. Die Angabe der Oberfläche hinkt nach und springt zwischen Bildschirmen, darum nur als Ersatz.
fn cursor(told: Option<POINT>) -> Option<POINT> {
    let mut p = POINT::default();
    if cfg!(debug_assertions) && told.is_some() { return told }
    if unsafe { GetCursorPos(&mut p) }.is_ok() { Some(p) } else { told }
}

fn grab(b: &mut Browser, edge: &str) {
    let (Some(pair), Some(grip)) = (b.mini.pair, cursor(b.mini.pointer)) else { return };
    // Schon am Zugehen, dann ist es zu spät.
    if leaving(b) { return }
    let from = pair.rect();
    pair.fade(1.0);
    b.mini.motion = Motion::Hand { edge: edge.into(), grip, from };
    frame::beat();
}
fn let_go(b: &mut Browser) {
    let Motion::Hand { edge, .. } = &b.mini.motion else { return };
    let moved = edge.is_empty();
    step(b);
    b.mini.motion = Motion::Still;
    frame::stop();
    rest(b, moved);
}
/// Nach dem Loslassen: ganz auf den Bildschirm, nahe einer Ecke genau hinein, und merken.
fn rest(b: &mut Browser, pull: bool) {
    let (Some(pair), Some(h)) = (b.mini.pair, &b.mini.held) else { return };
    let r = pair.rect();
    let Some(s) = frame::screen_at(&r) else { return };
    let to = target(&r, &s, h.spot.w / h.spot.h, pull);
    b.mini.places.keep(&to, &s);
    save(b);
    if to == r { return }
    if frame::calm() { place(b, &to) } else { glide(b, r, to, (1.0, 1.0), 340.0, frame::settle, None) }
}
fn target(r: &RECT, s: &Screen, aspect: f64, pull: bool) -> RECT {
    let p = frame::Place::of(r, s);
    if pull { p.pulled() } else { p }.rect(aspect, s)
}

/// Strg+Mausrad: größer oder kleiner, von der nächsten Bildschirmecke aus.
fn zoom(b: &mut Browser, by: f64) {
    let (Some(pair), Some(h)) = (b.mini.pair, &b.mini.held) else { return };
    let r = pair.rect();
    let Some(s) = frame::screen_at(&r) else { return };
    let mut p = frame::Place::of(&r, &s);
    p.long *= by.clamp(0.8, 1.25);
    let to = p.rect(h.spot.w / h.spot.h, &s);
    b.mini.places.keep(&to, &s);
    save(b);
    place(b, &to);
}

// ---- Befehle

pub fn command(b: &mut Browser, cmd: &str, args: &Value, reply: Reply) {
    if let (Some(x), Some(y)) = (args["x"].as_f64(), args["y"].as_f64()) { b.mini.pointer = Some(POINT { x: x as i32, y: y as i32 }) }
    match cmd {
        // Aus dem Menü eines Tabs oder Videos.
        "mini.open" => {
            let id = args["id"].as_u64().map_or(b.active, |v| v as u32);
            open(b, id);
        }
        "mini.ready" => {
            look_of(b);
            if let Some(h) = &b.mini.held { _ = h.orders.send(Order::Hover(false)) }
        }
        "mini.do" => if let (Some(h), Some(what)) = (&b.mini.held, args["what"].as_str()) { _ = h.orders.send(Order::Do(what.into(), args["value"].clone())) },
        "mini.hover" => if let Some(h) = &b.mini.held { _ = h.orders.send(Order::Hover(args["on"] == true)) },
        "mini.back" => back(b),
        "mini.close" => dismiss(b),
        "mini.focus" => if let (Some(pair), Some(k)) = (b.mini.pair, &b.mini.controls) { unsafe { _ = SetForegroundWindow(pair.glass) }; k.focus() },
        "mini.grab" => { let edge = args["edge"].as_str().unwrap_or_default().to_owned(); grab(b, &edge) }
        "mini.at" => {}
        "mini.drop" => let_go(b),
        "mini.zoom" => zoom(b, args["by"].as_f64().unwrap_or(1.0)),
        _ => return reply.send(Err(format!("{cmd} gibt es nicht"))),
    }
    reply.ok();
}

/// Von Hand. Gilt auch für ein angehaltenes Video und nach dem Schließen.
pub fn open(b: &mut Browser, tab: u32) {
    if holds(b, tab) || view(b, tab).is_none() || ai_bridge::acting(b, tab) { return }
    b.mini.dismissed.remove(&tab);
    b.wake(tab);
    search(b, tab, Why::Hand);
}

/// Zurück zum Tab, auch aus einem anderen Programm heraus.
fn back(b: &mut Browser) {
    let tab = h_tab(b);
    if b.tab(tab).is_none() { return }
    unsafe {
        if b.minimized() { _ = ShowWindow(b.hwnd, SW_RESTORE) }
        _ = SetForegroundWindow(b.hwnd);
    }
    if b.active == tab { b.focus_page(); give_back(b) } else { b.select(tab) }
}
