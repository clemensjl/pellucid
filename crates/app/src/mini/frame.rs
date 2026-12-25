//! Fenster des Mini-Players: Lage, Größe, Bewegung. Kennt weder Tabs noch Videos.
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    ffi::c_void,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
    time::Instant,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::{BOOL, PCWSTR, Result, w},
};

use crate::ui_thread;

const CLASS: PCWSTR = w!("PellucidMini");
/// Abstand zum Bildschirmrand, in dem die Ecke zieht, und der, auf dem das Fenster dort liegt. In CSS-Pixeln.
const PULL: f64 = 64.0;
const MARGIN: f64 = 20.0;
const MIN_W: f64 = 200.0;
const MIN_H: f64 = 120.0;
/// Höchstens dieser Anteil des Bildschirms.
const MAX: f64 = 0.8;

/// Die beiden Fenster des Mini-Players, genau übereinander: unten das Video, darüber durchsichtig die Bedienung.
/// Zwei WebViews in einem Fenster gehen nicht, die obere würde die untere schwarz verdecken.
#[derive(Clone, Copy)]
pub struct Pair { pub video: HWND, pub glass: HWND }

impl Pair {
    pub fn create() -> Result<Pair> {
        let video = create(None)?;
        let glass = create(Some(video)).inspect_err(|_| unsafe { _ = DestroyWindow(video) })?;
        Ok(Pair { video, glass })
    }
    pub fn destroy(self) { unsafe { _ = DestroyWindow(self.glass); _ = DestroyWindow(self.video) } }
    pub fn rect(self) -> RECT {
        let mut r = RECT::default();
        unsafe { _ = GetWindowRect(self.video, &mut r) };
        r
    }
    /// Beide im selben Bild an dieselbe Stelle.
    pub fn place(self, r: &RECT) {
        unsafe {
            let Ok(mut all) = BeginDeferWindowPos(2) else { return };
            for h in [self.video, self.glass] {
                let Ok(next) = DeferWindowPos(all, h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOZORDER) else { return };
                all = next;
            }
            _ = EndDeferWindowPos(all);
        }
    }
    pub fn show(self) {
        for h in [self.video, self.glass] { unsafe { _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW) } }
    }
    pub fn hide(self) { for h in [self.glass, self.video] { unsafe { _ = ShowWindow(h, SW_HIDE) }; } }
    /// Nur das Video. Die Bedienung blendet sich selbst ein und aus, so bleibt ihr Fenster ohne zweite Art von Durchsicht.
    pub fn fade(self, alpha: f64) { fade(self.video, alpha) }
}

/// Immer im Vordergrund, ohne Eintrag in der Taskleiste, nimmt von selbst nie die Tastatur.
/// Ohne Besitzer: Sonst verschwände es zusammen mit dem minimierten Hauptfenster.
fn create(owner: Option<HWND>) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?, hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), ..Default::default()
        };
        // Beim zweiten Mal gibt es die Klasse schon.
        RegisterClassExW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, CLASS, w!("Mini-Player"), WS_POPUP | WS_CLIPCHILDREN,
            0, 0, 10, 10, owner, None, Some(instance.into()), None,
        )?;
        let set = |attr, value: i32| _ = DwmSetWindowAttribute(hwnd, attr, &value as *const _ as *const c_void, 4);
        if owner.is_some() {
            // Eine leere Unschärfe schaltet die Durchsichtigkeit je Bildpunkt ein. Die Ecken rundet die Bedienung selbst.
            let nowhere = CreateRectRgn(0, 0, -1, -1);
            _ = DwmEnableBlurBehindWindow(hwnd, &DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION, fEnable: true.into(), hRgnBlur: nowhere, ..Default::default() });
            _ = DeleteObject(nowhere.into());
            set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND.0);
        } else {
            set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0);
        }
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
        // Kein heller Rand um das Bild.
        set(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE as i32);
        Ok(hwnd)
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            // Knöpfe und Zeitleiste gehen, ohne dem anderen Programm die Tastatur zu nehmen.
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ACTIVATE => {
                let on = (wp.0 & 0xffff) != 0;
                ui_thread::later(move |b| super::focused(b, on));
                LRESULT(0)
            }
            // Alt+F4
            WM_CLOSE => {
                ui_thread::later(super::dismiss);
                LRESULT(0)
            }
            // Die Größe bestimmen wir selbst, Windows soll hier nichts umrechnen.
            WM_DPICHANGED => LRESULT(0),
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                ui_thread::later(super::screens_changed);
                // Fällt ein Bildschirm weg, verschiebt Windows die Fenster selbst noch einmal.
                if msg == WM_DISPLAYCHANGE { ui_thread::after(800, super::screens_changed) }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

// ---- Lage und Größe

#[derive(Clone, Debug)]
pub struct Screen { pub name: String, pub work: RECT, pub scale: f64 }

fn screen(m: HMONITOR) -> Option<Screen> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let (mut x, mut y) = (96, 96);
    unsafe {
        if !GetMonitorInfoW(m, &mut info as *mut _ as *mut MONITORINFO).as_bool() { return None }
        _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    let end = info.szDevice.iter().position(|c| *c == 0).unwrap_or(info.szDevice.len());
    Some(Screen { name: String::from_utf16_lossy(&info.szDevice[..end]), work: info.monitorInfo.rcWork, scale: x as f64 / 96.0 })
}
pub fn screen_of(hwnd: HWND) -> Option<Screen> { screen(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }) }
pub fn screen_at(r: &RECT) -> Option<Screen> { screen(unsafe { MonitorFromRect(r, MONITOR_DEFAULTTONEAREST) }) }
pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<Screen>) };
        out.extend(screen(m));
        true.into()
    }
    let mut out: Vec<Screen> = vec![];
    unsafe { _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut _ as isize)) };
    out
}

pub fn width(r: &RECT) -> f64 { (r.right - r.left) as f64 }
pub fn height(r: &RECT) -> f64 { (r.bottom - r.top) as f64 }

/// Lage relativ zur nächsten Ecke und längere Seite, beides in CSS-Pixeln. So passt sie nach einem Wechsel der
/// Auflösung, der Skalierung oder zwischen Quer- und Hochformat weiter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place { pub long: f64, right: bool, bottom: bool, dx: f64, dy: f64 }

impl Default for Place {
    fn default() -> Self { Place { long: 420.0, right: true, bottom: true, dx: MARGIN, dy: MARGIN } }
}

/// Breite und Höhe in Pixeln, innerhalb der Grenzen des Bildschirms. `aspect` ist Breite durch Höhe.
fn size(long: f64, aspect: f64, s: &Screen) -> (f64, f64) {
    let (w, h) = if aspect >= 1.0 { (long, long / aspect) } else { (long * aspect, long) };
    let small = (MIN_W / w).max(MIN_H / h);
    let large = (width(&s.work) / s.scale * MAX / w).min(height(&s.work) / s.scale * MAX / h);
    // Bei sehr schmalen Videos geht die Obergrenze vor.
    let k = 1f64.max(small).min(large) * s.scale;
    (w * k, h * k)
}

impl Place {
    pub fn rect(&self, aspect: f64, s: &Screen) -> RECT {
        let (w, h) = size(self.long, aspect, s);
        let x = if self.right { s.work.right as f64 - self.dx * s.scale - w } else { s.work.left as f64 + self.dx * s.scale };
        let y = if self.bottom { s.work.bottom as f64 - self.dy * s.scale - h } else { s.work.top as f64 + self.dy * s.scale };
        inside(boxed(x, y, w, h), s)
    }
    pub fn of(r: &RECT, s: &Screen) -> Place {
        let right = (r.left + r.right) > (s.work.left + s.work.right);
        let bottom = (r.top + r.bottom) > (s.work.top + s.work.bottom);
        let dx = if right { s.work.right - r.right } else { r.left - s.work.left };
        let dy = if bottom { s.work.bottom - r.bottom } else { r.top - s.work.top };
        Place { long: width(r).max(height(r)) / s.scale, right, bottom, dx: dx as f64 / s.scale, dy: dy as f64 / s.scale }
    }
    /// Nahe an einer Ecke liegt das Fenster genau in ihr.
    pub fn pulled(mut self) -> Place {
        if self.dx < PULL && self.dy < PULL { (self.dx, self.dy) = (MARGIN, MARGIN) }
        self
    }
    pub fn json(&self) -> Value { json!({"long": self.long, "right": self.right, "bottom": self.bottom, "dx": self.dx, "dy": self.dy}) }
    pub fn read(v: &Value) -> Option<Place> {
        let num = |k: &str| v[k].as_f64().filter(|n| n.is_finite() && (0.0..20_000.0).contains(n));
        Some(Place { long: num("long").filter(|l| *l >= 50.0)?, right: v["right"] == true, bottom: v["bottom"] == true, dx: num("dx")?, dy: num("dy")? })
    }
}

fn boxed(x: f64, y: f64, w: f64, h: f64) -> RECT {
    let (l, t) = (x.round() as i32, y.round() as i32);
    RECT { left: l, top: t, right: l + w.round() as i32, bottom: t + h.round() as i32 }
}

/// Schiebt das Fenster ganz auf den Bildschirm.
fn inside(r: RECT, s: &Screen) -> RECT {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let l = r.left.min(s.work.right - w).max(s.work.left);
    let t = r.top.min(s.work.bottom - h).max(s.work.top);
    RECT { left: l, top: t, right: l + w, bottom: t + h }
}

/// Neue Größe beim Ziehen an `edge` ("n", "se" …). Das Seitenverhältnis bleibt, die Gegenseite bleibt liegen.
/// Zieht man an einer Kante, wächst die andere Richtung von der Bildschirmecke weg, an der das Fenster liegt.
pub fn resized(from: &RECT, edge: &str, dx: f64, dy: f64, s: &Screen) -> RECT {
    let (w, h) = (width(from).max(1.0), height(from).max(1.0));
    let has = |c| edge.contains(c);
    let by_x = if has('e') { Some(1.0 + dx / w) } else if has('w') { Some(1.0 - dx / w) } else { None };
    let by_y = if has('s') { Some(1.0 + dy / h) } else if has('n') { Some(1.0 - dy / h) } else { None };
    let k = match (by_x, by_y) { (Some(x), Some(y)) => x.max(y), (a, b) => a.or(b).unwrap_or(1.0) }.max(0.05);
    let near = Place::of(from, s);
    let (nw, nh) = size(w.max(h) * k / s.scale, w / h, s);
    let keep_right = has('w') || (!has('e') && near.right);
    let keep_bottom = has('n') || (!has('s') && near.bottom);
    let x = if keep_right { from.right as f64 - nw } else { from.left as f64 };
    let y = if keep_bottom { from.bottom as f64 - nh } else { from.top as f64 };
    inside(boxed(x, y, nw, nh), s)
}

/// Gemerkte Lage je Bildschirm und der zuletzt benutzte.
#[derive(Default)]
pub struct Places { by: HashMap<String, Place>, last: String }

impl Places {
    pub fn read(v: &Value) -> Places {
        let by = v["screens"].as_object().into_iter().flatten().filter_map(|(k, p)| Some((k.clone(), Place::read(p)?))).collect();
        Places { by, last: v["last"].as_str().unwrap_or_default().into() }
    }
    pub fn json(&self) -> Value {
        json!({"last": self.last, "screens": self.by.iter().map(|(k, p)| (k.clone(), p.json())).collect::<serde_json::Map<_, _>>()})
    }
    pub fn keep(&mut self, r: &RECT, s: &Screen) {
        self.last = s.name.clone();
        self.by.insert(s.name.clone(), Place::of(r, s));
    }
    /// Der zuletzt benutzte Bildschirm, falls es ihn noch gibt, sonst der des Browsers.
    pub fn start(&self, aspect: f64, main: HWND) -> Option<RECT> {
        let s = screens().into_iter().find(|s| s.name == self.last).or_else(|| screen_of(main))?;
        Some(self.on(aspect, &s))
    }
    pub fn on(&self, aspect: f64, s: &Screen) -> RECT { self.by.get(&s.name).copied().unwrap_or_default().rect(aspect, s) }
}

// ---- Bewegung

#[derive(Default)]
pub enum Motion {
    #[default]
    Still,
    /// Gleitet mit Überblendung zum Ziel. `done` läuft genau einmal, wenn nichts dazwischenkommt.
    Glide { from: RECT, to: RECT, fade: (f64, f64), start: Instant, ms: f64, curve: fn(f64) -> f64, done: Option<fn(&mut crate::browser::Browser)> },
    /// Folgt dem Zeiger. `edge` leer heißt verschieben.
    Hand { edge: String, grip: POINT, from: RECT },
}

/// Kräftig los, ruhig an. Zum Aufgehen.
pub fn arrive(t: f64) -> f64 { 1.0 - (1.0 - t).powi(4) }
/// Zum Zugehen, kurz.
pub fn leave(t: f64) -> f64 { t * t * (3.0 - 2.0 * t) }
/// Setzt sich mit einem Hauch Nachfedern, für die Bildschirmecke.
pub fn settle(t: f64) -> f64 {
    if t >= 1.0 { return 1.0 }
    1.0 - (-7.0 * t).exp() * ((4.4 * t).cos() + 7.0 / 4.4 * (4.4 * t).sin())
}
pub fn mix(a: &RECT, b: &RECT, k: f64) -> RECT {
    let m = |a: i32, b: i32| a as f64 + (b - a) as f64 * k;
    boxed(m(a.left, b.left), m(a.top, b.top), m(a.right - a.left, b.right - b.left), m(a.bottom - a.top, b.bottom - b.top))
}

/// Windows-Einstellung „Animationseffekte“.
pub fn calm() -> bool {
    let mut on = BOOL(1);
    unsafe { _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut c_void), Default::default()) };
    !on.as_bool()
}

/// Deckkraft des ganzen Fensters. Voll deckend braucht es die Ebene nicht.
fn fade(hwnd: HWND, alpha: f64) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let layered = WS_EX_LAYERED.0 as isize;
        if style & layered == 0 {
            if alpha >= 1.0 { return }
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | layered);
        }
        _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), (alpha.clamp(0.0, 1.0) * 255.0).round() as u8, LWA_ALPHA);
    }
}

/// Ruft je Bild des Bildschirms einmal `super::step`, bis `stop` kommt oder ein neuer Takt anfängt.
/// Ein eigener Thread, weil der Zeitgeber von Windows für flüssige Bewegung zu grob ist.
static BEAT: AtomicU32 = AtomicU32::new(0);
static OWED: AtomicBool = AtomicBool::new(false);
pub fn beat() {
    let nr = BEAT.fetch_add(1, Ordering::Relaxed) + 1;
    OWED.store(false, Ordering::Relaxed);
    crate::background(move || while BEAT.load(Ordering::Relaxed) == nr {
        let start = Instant::now();
        if unsafe { DwmFlush() }.is_err() || start.elapsed().as_millis() < 2 { std::thread::sleep(std::time::Duration::from_millis(7)) }
        // Kommt der Fenster-Thread nicht nach, fallen Bilder aus, statt sich zu stauen.
        if !OWED.swap(true, Ordering::Relaxed) { ui_thread::remote(|b| { OWED.store(false, Ordering::Relaxed); super::step(b) }) }
    });
}
pub fn stop() { BEAT.fetch_add(1, Ordering::Relaxed); }

#[cfg(test)]
mod tests {
    use super::*;
    fn hd(scale: f64) -> Screen { Screen { name: "a".into(), work: RECT { left: 0, top: 0, right: 1920, bottom: 1040 }, scale } }
    const WIDE: f64 = 16.0 / 9.0;

    #[test]
    fn place_survives_scale_and_shape() {
        let r = Place::default().rect(WIDE, &hd(1.0));
        assert_eq!((r.right, r.bottom, r.right - r.left, r.bottom - r.top), (1900, 1020, 420, 236));
        assert_eq!(Place::of(&r, &hd(1.0)).rect(WIDE, &hd(1.0)), r);
        let tall = Place::of(&r, &hd(1.0)).rect(9.0 / 16.0, &hd(1.0));
        assert_eq!((tall.right, tall.bottom, tall.bottom - tall.top), (1900, 1020, 420));
        let big = Place::of(&r, &hd(1.0)).rect(WIDE, &hd(1.5));
        assert_eq!((big.right, big.right - big.left), (1890, 630));
    }
    #[test]
    fn limits_keep_the_shape() {
        for (long, aspect) in [(10.0, WIDE), (9000.0, WIDE), (10.0, 0.5625), (9000.0, 0.5625), (420.0, 2.4)] {
            let r = Place { long, ..Place::default() }.rect(aspect, &hd(1.0));
            assert!((width(&r) / height(&r) - aspect).abs() < 0.02, "{aspect}: {r:?}");
            assert!(width(&r) >= 199.0 && height(&r) >= 119.0 && width(&r) <= 1537.0 && height(&r) <= 833.0, "{r:?}");
        }
    }
    #[test]
    fn resize_holds_the_other_side() {
        let from = RECT { left: 1480, top: 784, right: 1900, bottom: 1020 };
        let r = resized(&from, "nw", -210.0, 0.0, &hd(1.0));
        assert_eq!((r.right, r.bottom, r.right - r.left), (1900, 1020, 630));
        // Unten rechts am Bildschirm wächst die linke Kante nach oben.
        assert_eq!(resized(&from, "w", -100.0, 0.0, &hd(1.0)).bottom, 1020);
        let r = resized(&RECT { left: 20, top: 20, right: 440, bottom: 256 }, "se", 100.0, 0.0, &hd(1.0));
        assert_eq!((r.left, r.top, r.right), (20, 20, 540));
    }
    #[test]
    fn corners_pull_and_nothing_leaves_the_screen() {
        let near = Place::of(&RECT { left: 1470, top: 770, right: 1890, bottom: 1006 }, &hd(1.0)).pulled();
        assert_eq!((near.dx, near.dy), (MARGIN, MARGIN));
        let far = Place::of(&RECT { left: 700, top: 770, right: 1120, bottom: 1006 }, &hd(1.0));
        assert_eq!(far.pulled(), far);
        let off = Place { dx: 5000.0, ..Place::default() }.rect(WIDE, &hd(1.0));
        assert!(off.left >= 0 && off.right <= 1920);
        assert!(Place::read(&serde_json::json!({"long": "x"})).is_none());
        assert_eq!(Place::read(&far.json()), Some(far));
    }
    #[test]
    fn curves_end_where_they_should() {
        for f in [arrive, leave, settle] { assert!(f(0.0).abs() < 1e-9 && (f(1.0) - 1.0).abs() < 1e-3) }
    }
}
