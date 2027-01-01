//! Wechsel ins Vollbild einer Seite und zurück, als eine Bewegung.
//!
//! Eine Seite wie YouTube baut sich beim Wechsel mehrmals um, bis ihr Video steht. Damit das niemand sieht, liegt solange
//! ein Standbild darüber, in dem das Video von seinem alten Platz auf den ganzen Bildschirm wächst. Darunter bekommt die
//! Seite sofort ihre endgültige Größe. Steht sie, wächst das Fenster nach und das Standbild blendet aus.
mod scene;

use scene::{Picture, Pose, Scene, common, height, width};
use serde_json::{Value, json};
use std::time::Instant;
use webview2_com::WebMessageReceivedEventHandler;
use windows::{Win32::{Foundation::*, Graphics::Gdi::ClientToScreen}, core::PCWSTR};

use crate::{browser::Browser, mini, split, ui_thread, view::{View, text}, wide, window};

/// Dauer der Bewegung hinein und heraus, in Sekunden.
const GROW: f64 = 0.25;
const SHRINK: f64 = 0.22;
/// Ausblenden des Standbilds. Hinein bekommt das Fenster davor zwei Bilder Zeit, seine Größe zu zeigen, heraus hat es sie längst.
const FADE: f64 = 0.06;
const SETTLE: f64 = 0.034;
/// Länger bleibt nichts verdeckt, egal wie weit die Seite ist.
const PATIENCE: u32 = 1400;
/// So kurz vor dem Vollbild muss die Eingabe gewesen sein, die das Video gemeldet hat.
const RECENT: u128 = 1500;

#[derive(Default)]
pub struct Full {
    spot: Option<Spot>,
    scene: Option<Scene>,
    before: Option<Before>,
    /// Größe, die die Seite schon hat, während das Fenster noch die alte zeigt.
    ahead: Option<(i32, i32)>,
    /// Laufende Nummer. Meldungen zu einem älteren Wechsel zählen nicht mehr.
    nr: u32,
}

/// Platz des Videos in der Seite, `inner` ist deren Breite im selben Maß.
struct Spot { tab: u32, moves: u32, at: [f64; 4], inner: f64, stays: bool, told: Instant }

/// Das Fenster vor dem Vollbild. Dorthin geht es zurück.
struct Before { tab: u32, moves: u32, picture: Picture, seen: RECT, video: Option<RECT>, page: RECT, room: (f64, f64, f64) }

/// Hört in jeder Webseite mit, wo ihr Video steht. Aus der Meldung wird nur ein Platz, mehr kann eine Seite damit nicht auslösen.
pub fn attach(tab: u32, view: &View) {
    let js = wide(include_str!("full/spot.js"));
    let mut token = 0;
    unsafe {
        _ = view.web.AddScriptToExecuteOnDocumentCreated(PCWSTR(js.as_ptr()), None);
        _ = view.web.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let told: Value = serde_json::from_str(&text(|p| args.WebMessageAsJson(p))).unwrap_or_default();
            if let Some((at, inner)) = read(&told["pellucidSpot"]) {
                let (stays, now) = (told["stays"] == true, Instant::now());
                ui_thread::later(move |b| if let Some(moves) = b.tab(tab).map(|t| t.moves) { b.full.spot = Some(Spot { tab, moves, at, inner, stays, told: now }) });
            }
            Ok(())
        })), &mut token);
    }
}
fn read(v: &Value) -> Option<([f64; 4], f64)> {
    let n = |i: usize| v[i].as_f64().filter(|n| n.abs() < 1e5);
    let (at, inner) = ([n(0)?, n(1)?, n(2)?, n(3)?], n(4)?);
    (at[2] >= 1.0 && at[3] >= 1.0 && inner >= 1.0).then_some((at, inner))
}

/// Das größte Rechteck mit diesem Seitenverhältnis, mittig in `room`.
fn fit(shape: &RECT, room: &RECT) -> RECT {
    let (w, h) = (width(shape).max(1) as f64, height(shape).max(1) as f64);
    let k = (width(room) as f64 / w).min(height(room) as f64 / h);
    let (w, h) = ((w * k).round() as i32, (h * k).round() as i32);
    let (left, top) = (room.left + (width(room) - w) / 2, room.top + (height(room) - h) / 2);
    RECT { left, top, right: left + w, bottom: top + h }
}

/// Seitenfläche auf dem Bildschirm.
fn page_on_screen(b: &Browser) -> RECT {
    let (r, mut zero) = (b.area_of(b.active), POINT::default());
    unsafe { _ = ClientToScreen(b.hwnd, &mut zero) };
    RECT { left: r.left + zero.x, top: r.top + zero.y, right: r.right + zero.x, bottom: r.bottom + zero.y }
}

impl Before {
    fn of(b: &Browser) -> Option<Before> {
        let tab = b.tab(b.active)?;
        let page = page_on_screen(b);
        let spot = b.full.spot.as_ref().filter(|s| s.tab == tab.id && s.moves == tab.moves && (s.stays || s.told.elapsed().as_millis() < RECENT));
        let video = spot.and_then(|s| {
            let k = width(&page) as f64 / s.inner;
            let at = |i: usize| (s.at[i] * k).round() as i32;
            let r = RECT { left: page.left + at(0), top: page.top + at(1), right: page.left + at(0) + at(2), bottom: page.top + at(1) + at(3) };
            // Halb weggescrollt fehlt im Standbild zu viel.
            let seen = common(&r, &page);
            (width(&seen) as f64 * height(&seen) as f64 > 0.5 * width(&r) as f64 * height(&r) as f64).then_some(seen)
        });
        Some(Before { tab: tab.id, moves: tab.moves, picture: Picture::of(b.hwnd)?, seen: scene::seen(b.hwnd), video, page, room: b.room() })
    }
    fn place(&self) -> RECT { self.video.unwrap_or(self.page) }
    /// Wo das Standbild im Vollbild landet. Ohne Video wächst die ganze Seite.
    fn goal(&self, monitor: &RECT) -> RECT { self.video.map_or(*monitor, |v| fit(&v, monitor)) }
}

/// Größe der Seite, solange sie dem Fenster voraus ist.
pub fn ahead(b: &Browser) -> Option<(i32, i32)> { b.full.ahead }

/// Übernimmt den Weg ins Vollbild. `false`: Es geht nur der direkte Wechsel.
pub fn enter(b: &mut Browser) -> bool {
    if b.minimized() || !b.shows_page() { return false }
    let monitor = window::monitor(b.hwnd);
    // Mitten im Rückweg liegt das alte Fenster noch als Bild vor, und die Bewegung kehrt um, wo sie gerade ist.
    let turned = b.full.scene.take();
    let from = turned.as_ref().map(Scene::now);
    if turned.is_none() || b.full.before.is_none() { b.full.before = Before::of(b) }
    let Some(before) = &b.full.before else { return false };
    let Some(picture) = before.picture.part(&before.place()) else { return false };
    let from = from.unwrap_or(Pose { video: picture.at, dark: 0.0 });
    let calm = mini::calm();
    // Bei reduzierter Bewegung steht das alte Fenster still, bis das neue fertig ist.
    let to = if calm { from } else { Pose { video: before.goal(&monitor), dark: 1.0 } };
    let Ok(mut scene) = Scene::show(monitor, before.picture.part(&before.seen).as_ref(), &picture, from, to, GROW) else { return false };
    drop(turned);
    if !calm { scene.play() }
    b.full.scene = Some(scene);
    b.full.ahead = Some((width(&monitor), height(&monitor)));
    // Eine zweite Seite daneben geht unter dem Standbild aus dem Bild.
    split::refresh(b);
    b.arrange();
    let video = b.full.before.as_ref().and_then(|f| f.video).map(|v| fit(&v, &monitor));
    when_ready(b, true, video, move |b| {
        b.full.ahead = None;
        b.fullscreen(true);
        reveal(b, calm);
    });
    true
}

/// Der Weg zurück. `false`: Es geht nur der direkte Wechsel.
pub fn leave(b: &mut Browser) -> bool {
    if b.minimized() || !b.shows_page() { return false }
    let Some(before) = b.full.before.take() else { return false };
    let monitor = window::monitor(b.hwnd);
    let fresh = b.tab(b.active).is_some_and(|t| t.id == before.tab && t.moves == before.moves);
    let turned = b.full.scene.take();
    let goal = before.goal(&monitor);
    let full = if turned.is_none() { Picture::of(b.hwnd) } else { None };
    let (picture, from) = match (&turned, &full) {
        (Some(s), _) => (before.picture.part(&before.place()), s.now()),
        (None, full) => (full.as_ref().and_then(|p| p.part(&goal)), Pose { video: goal, dark: 1.0 }),
    };
    let Some(picture) = picture else { return false };
    let to = Pose { video: before.place(), dark: 0.0 };
    // Zeigt der Tab inzwischen etwas anderes, taugt das alte Bild nicht als Ziel. Dann wartet die Bewegung auf die Seite.
    let Ok(mut scene) = Scene::show(monitor, before.picture.part(&before.seen).filter(|_| fresh).as_ref(), &picture, from, to, SHRINK) else { return false };
    drop(turned);
    let calm = mini::calm();
    if fresh && !calm { scene.play() }
    b.full.scene = Some(scene);
    // Die Leiste gleich mitrechnen, sonst bekäme die Seite zwei neue Größen nacheinander.
    b.set_room(before.room);
    let small = b.full.ahead.take().is_some();
    split::refresh(b);
    if small { b.arrange() } else { b.fullscreen(false) }
    let video = before.video.filter(|_| fresh);
    b.full.before = Some(before);
    when_ready(b, false, video, move |b| {
        if !fresh && !calm && let Some(s) = &mut b.full.scene {
            s.play();
            let (nr, left) = (b.full.nr, s.left());
            return ui_thread::after(left, move |b| if b.full.nr == nr { reveal(b, false) });
        }
        reveal(b, calm);
    });
    true
}

/// Ruft `then` genau einmal, sobald die Seite steht und die Bewegung am Ziel ist, spätestens nach `PATIENCE`.
fn when_ready(b: &mut Browser, on: bool, video: Option<RECT>, then: impl FnOnce(&mut Browser) + 'static) {
    b.full.nr += 1;
    let nr = b.full.nr;
    let then = std::rc::Rc::new(std::cell::Cell::new(Some(then)));
    let go = {
        let then = then.clone();
        move |b: &mut Browser| if b.full.nr == nr && let Some(then) = then.take() { then(b) }
    };
    let late = go.clone();
    ui_thread::after(PATIENCE, late);
    let area = b.area_of(b.active);
    let size = |r: &RECT| json!([width(r), height(r)]);
    let js = format!("({})({on}, {}, {})", include_str!("full/ready.js").trim(), size(&area), json!(video.as_ref().map(size)));
    if let Some(v) = b.tab(b.active).and_then(|t| t.view.as_ref()) {
        v.promise(&js, move |b, ok| {
            // Lädt die Seite gerade neu oder ist sie abgestürzt, zählt nur noch die Frist.
            let Some(s) = b.full.scene.as_ref().filter(|_| ok && b.full.nr == nr) else { return };
            match s.left() { 0 => go(b), ms => ui_thread::after(ms, go) }
        });
    }
}

fn reveal(b: &mut Browser, calm: bool) {
    let nr = b.full.nr;
    let done = move |b: &mut Browser| if b.full.nr == nr {
        b.full.scene = None;
        if !b.page_is_full() { rest(b) }
    };
    let wait = if b.page_is_full() { SETTLE } else { 0.0 };
    match &b.full.scene {
        Some(s) if !calm => { s.fade(wait, FADE); ui_thread::after(((wait + FADE) * 1000.0) as u32 + 20, done) }
        _ => done(b),
    }
}

/// Bricht einen laufenden Wechsel ab und vergisst ihn. Danach gilt, was der Aufrufer einstellt.
pub fn cut(b: &mut Browser) {
    b.full.ahead = None;
    rest(b);
}
fn rest(b: &mut Browser) {
    b.full.nr += 1;
    (b.full.scene, b.full.before) = Default::default();
}
/// Bringt einen laufenden Wechsel sofort zu Ende, etwa weil ein anderes Programm nach vorn kommt.
pub fn settle(b: &mut Browser) {
    if b.full.scene.is_none() { return }
    b.full.nr += 1;
    if b.full.ahead.take().is_some() { b.fullscreen(true) }
    b.full.scene = None;
    if !b.page_is_full() { rest(b) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT { RECT { left, top, right, bottom } }
    #[test]
    fn fits() {
        let screen = rect(2560, -476, 3760, 1444);
        assert_eq!(fit(&rect(0, 0, 1600, 900), &screen), rect(2560, 146, 3760, 821));
        assert_eq!(fit(&rect(5, 5, 5, 5), &rect(0, 0, 100, 50)), rect(25, 0, 75, 50));
    }
    #[test]
    fn spots() {
        assert_eq!(read(&json!([1, 2, 300, 200, 1000])), Some(([1.0, 2.0, 300.0, 200.0], 1000.0)));
        for bad in [json!(null), json!([1, 2, 3, 4]), json!([1, 2, 0, 200, 1000]), json!([1e300, 2, 3, 4, 5]), json!(["1", 2, 3, 4, 5]), json!({"0": 1})] { assert_eq!(read(&bad), None, "{bad}") }
    }
}
