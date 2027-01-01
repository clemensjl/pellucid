//! Schwebende Flächen (Vorschläge, Menüs) in einem eigenen Popup-Fenster aus Acrylglas.
//! Nur so liegen sie über der Webseite, ohne sie zu verschieben.
use serde_json::{Value, json};
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2, ICoreWebView2Environment};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow},
    UI::WindowsAndMessaging::*,
};

use crate::{extensions, page, ui_thread, view::View, window};

#[derive(Default)]
pub struct Overlay {
    hwnd: Option<HWND>,
    view: Option<View>,
    zoom: Option<u64>,
    opaque: bool,
    reduce_motion: bool,
    /// Wunsch, der kam, bevor die View bereit war.
    waiting: Option<Value>,
    ready: bool,
    /// Zwischen `show` und `hide`. Eine Lage, die danach noch eintrifft, öffnet nichts mehr.
    wanted: bool,
    /// Laufende Nummer der Oberfläche, geht mit `overlay.closed` zurück.
    nr: Value,
    focus: bool,
    back_to_bar: bool,
    /// Zeichnet gerade unsichtbar zur Probe.
    warming: bool,
    /// Hat die Tastatur schon, das Bild kommt gleich.
    ahead: bool,
    pub open: bool,
    /// Bildschirmpunkt eines Menüs an der Maus. Es klappt dort nach der Seite auf, die Platz hat.
    screen: Option<POINT>,
}

/// Arbeitsfläche des Bildschirms an diesem Punkt und der Teil davon, den das Fenster belegt.
fn desk(main: HWND, at: POINT) -> (RECT, RECT) {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { _ = GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut info) };
    let (all, c, corner) = (info.rcWork, window::client(main), window::to_screen(main, POINT::default()));
    (all, RECT { left: corner.x.max(all.left), top: corner.y.max(all.top), right: (corner.x + c.right).min(all.right), bottom: (corner.y + c.bottom).min(all.bottom) })
}
/// Eine Richtung: Anfang bei `at` oder, wenn dahinter kein Platz ist, dort das Ende. Passt beides nicht, so weit wie nötig hereingerückt.
fn turn(at: i32, size: i32, from: i32, to: i32) -> i32 {
    if at + size <= to { at.max(from) } else if at - size >= from { at.min(to) - size } else { (to - size).max(from) }
}
/// Bleibt im Fenster. Ist das zu klein, zählt der Bildschirm.
fn corner(at: POINT, w: i32, h: i32, (all, own): (RECT, RECT)) -> POINT {
    let (x, y) = (if own.right - own.left >= w { own } else { all }, if own.bottom - own.top >= h { own } else { all });
    POINT { x: turn(at.x, w, x.left, x.right), y: turn(at.y, h, y.top, y.bottom) }
}

impl Overlay {
    /// Erst nach dem ersten Bild der Oberfläche, damit der Start nicht darauf wartet.
    pub fn prepare(&mut self, env: &ICoreWebView2Environment, main: HWND) {
        if self.hwnd.is_some() { return }
        let Ok(hwnd) = window::create_popup(main) else { return };
        self.hwnd = Some(hwnd);
        let env2 = env.clone();
        View::create(env, hwnd, true, move |b, view| {
            if let Ok(view) = view {
                _ = view.make_ui(&env2, "overlay.html", true);
                page::watch_overlay(&view.web);
                view.show(true);
                b.watch_keys(&view, None);
                b.overlay.view = Some(view);
                b.overlay.zoom = None;
                b.overlay.preferences(&b.settings);
            }
        });
    }

    pub fn preferences(&mut self, settings: &Value) {
        self.opaque = settings["opaque"] == true;
        self.reduce_motion = settings["reduce_motion"] == true;
        let zoom = settings["ui_zoom"].as_u64().unwrap_or(100);
        if self.zoom != Some(zoom) && let Some(view) = &self.view {
            self.zoom = Some(zoom);
            unsafe { _ = view.controller.SetZoomFactor(self.zoom()) }
        }
    }
    fn zoom(&self) -> f64 { self.zoom.unwrap_or(100) as f64 / 100.0 }

    pub fn is(&self, hwnd: HWND) -> bool { self.hwnd == Some(hwnd) }
    pub fn take_focus(&self) {
        let (Some(hwnd), Some(view)) = (self.hwnd.filter(|_| self.open), &self.view) else { return };
        window::focus_popup(hwnd);
        view.focus();
    }
    pub fn is_nr(&self, nr: &Value) -> bool { *nr == self.nr }
    pub fn view(&self) -> Option<&View> { self.view.as_ref() }
    /// Ein Punkt des Bildschirms in der eigenen Fläche, in CSS-Pixeln.
    pub fn inside(&self, at: POINT) -> (f64, f64) {
        let Some(hwnd) = self.hwnd else { return (0.0, 0.0) };
        let (at, s) = (window::to_client(hwnd, at), window::scale(hwnd) * self.zoom());
        (f64::from(at.x) / s, f64::from(at.y) / s)
    }
    /// So hoch darf ein Menü an dieser Stelle werden, in CSS-Pixeln.
    pub fn room(&self, main: HWND, at: POINT) -> f64 {
        let r = desk(main, at).0;
        (f64::from(r.bottom - r.top) / (window::scale(main) * self.zoom())).floor()
    }
    pub fn web(&self) -> Option<&ICoreWebView2> { self.view.as_ref().map(|v| &v.web) }
    pub fn send(&self, json: &str) {
        if let Some(v) = &self.view { v.send(json) }
    }

    /// Das Overlay hat sein Skript geladen.
    pub fn loaded(&mut self) {
        self.ready = true;
        if let Some(args) = self.waiting.take() { self.show(args) }
    }

    /// Der Prozess dahinter ist abgestürzt. Bis `loaded` wartet jeder Wunsch.
    pub fn reload(&mut self) {
        self.hide();
        self.ready = false;
        if let Some(v) = &self.view { unsafe { _ = v.web.Reload() } }
    }

    /// `{kind, nr, x, y, w, h, focus, back, data}`, Maße in CSS-Pixeln der Oberfläche.
    /// Sichtbar wird das Fenster erst mit `place`, wenn der Inhalt steht.
    pub fn show(&mut self, mut args: Value) {
        if !self.ready {
            self.waiting = Some(args);
            return;
        }
        args["ui"]["ui_zoom"] = json!(self.zoom.unwrap_or(100));
        args["ui"]["opaque"] = json!(self.opaque);
        args["ui"]["reduce_motion"] = json!(self.reduce_motion);
        self.wanted = true;
        // Eine Fläche löst die andere ab, ohne dass jemand geschlossen hat.
        if let Some(old) = self.nr.as_str().filter(|old| args["nr"] != **old).map(str::to_owned) { ui_thread::later(move |b| page::menu::closed(b, &old)) }
        self.nr = args["nr"].clone();
        self.screen = args["screen"][0].as_i64().zip(args["screen"][1].as_i64()).map(|(x, y)| POINT { x: x as i32, y: y as i32 });
        self.focus = args["focus"] == true;
        self.back_to_bar = args["back"] == "bar";
        self.send(&json!({"event": "overlay.show", "data": args}).to_string());
    }

    /// Das erste Bild einer Fläche ist teuer: Fenstergröße, Schrift, Symbole, Schatten. Das passiert einmal vorab,
    /// für Windows schon sichtbar, für den Nutzer verhüllt.
    pub fn warm(&mut self, main: HWND, args: &Value) {
        if !self.ready || self.wanted || self.warming { return }
        let (Some(hwnd), Some(view)) = (self.hwnd, &self.view) else { return };
        self.warming = true;
        window::cloak(hwnd, true);
        let s = window::scale(main) * self.zoom();
        let px = |k: &str| (args[k].as_f64().unwrap_or(1.0) * s).round() as i32;
        unsafe { _ = SetWindowPos(hwnd, None, 0, 0, px("w"), px("h"), SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW) };
        view.bounds(window::client(hwnd));
        self.send(&json!({"event": "overlay.warm", "data": args}).to_string());
    }
    pub fn warmed(&mut self) {
        if !std::mem::take(&mut self.warming) { return }
        let Some(hwnd) = self.hwnd else { return };
        unsafe { _ = ShowWindow(hwnd, SW_HIDE) };
        window::cloak(hwnd, false);
    }

    /// Wie `show`, aber die Tastatur gehört der Fläche sofort: Wer gleich weitertippt, soll keinen Buchstaben an die Seite verlieren.
    /// Das Fenster steht dafür schon verhüllt an seinem Platz, sichtbar wird es wie immer mit `place`.
    pub fn show_ahead(&mut self, main: HWND, args: Value) {
        self.show(args.clone());
        let Some(hwnd) = self.hwnd.filter(|_| self.wanted) else { return };
        self.warmed();
        window::cloak(hwnd, true);
        self.place(main, &args);
        self.ahead = true;
    }

    pub fn place(&mut self, main: HWND, args: &Value) {
        if !self.wanted || (!args["nr"].is_null() && args["nr"] != self.nr) { return }
        self.warmed();
        let (Some(hwnd), Some(view)) = (self.hwnd, &self.view) else { return };
        let s = window::scale(main) * self.zoom();
        let px = |k: &str| (args[k].as_f64().unwrap_or(0.0) * s).round() as i32;
        let mut at = POINT { x: px("x"), y: px("y") };
        let (w, h) = (px("w").max(1), px("h").max(1));
        unsafe {
            _ = ClientToScreen(main, &mut at);
            // Nie über den Rand des Bildschirms hinaus.
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if let Some(point) = self.screen { at = corner(point, w, h, desk(main, point)) }
            else if GetMonitorInfoW(MonitorFromWindow(main, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
                let r = info.rcWork;
                at = POINT { x: at.x.min(r.right - w).max(r.left), y: at.y.min(r.bottom - h).max(r.top) };
            }
            _ = SetWindowPos(hwnd, None, at.x, at.y, w, h, SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW);
        }
        view.bounds(window::client(hwnd));
        if self.focus && !self.open {
            window::focus_popup(hwnd);
            view.focus();
        }
        self.open = true;
        if std::mem::take(&mut self.ahead) { window::cloak(hwnd, false) }
    }

    pub fn hide(&mut self) {
        self.waiting = None;
        if !std::mem::take(&mut self.wanted) { return }
        let Some(hwnd) = self.hwnd else { return };
        let had_focus = window::is_active(hwnd);
        if std::mem::take(&mut self.open) { unsafe { _ = ShowWindow(hwnd, SW_HIDE) }; }
        if std::mem::take(&mut self.ahead) { window::cloak(hwnd, false) }
        self.send(r#"{"event":"overlay.hidden"}"#);
        let (nr, to_bar) = (self.nr.take(), self.back_to_bar);
        ui_thread::later(move |b| {
            b.emit("overlay.closed", json!({"nr": nr}));
            // Die Tastatur kehrt dorthin zurück, wo sie vor dem Öffnen war.
            if had_focus && !page::menu::back(b, &nr) { b.focus(to_bar) }
            // Erst danach wirken Befehle wie „Einfügen“ an der richtigen Stelle.
            page::menu::closed(b, nr.as_str().unwrap_or_default());
            page::menu::leave_field(b);
            // Eine Erweiterung fragt, und jemand hat danebengeklickt: Mit der Frage geht auch ihr Popup.
            if nr.as_str().is_some_and(|nr| nr.starts_with("dialog-")) && page::dialogs::from_popup(b) { extensions::close_popup(b) }
            // Wartet eine Frage der Seite, kommt sie nach einem Menü wieder nach vorn. Wer sie selbst weggeklickt hat, holt sie sich.
            if !nr.as_str().is_some_and(|nr| nr.starts_with("dialog-")) { ui_thread::later(|b| page::dialogs::show(b, b.active)) }
        });
    }

    /// Liegt gerade diese Fläche da? Gilt nur für solche, deren `nr` mit ihrem Namen beginnt.
    pub fn showing(&self, name: &str) -> bool { self.wanted && self.nr.as_str().is_some_and(|nr| nr.starts_with(name)) }
    /// Hat die offene Fläche die Tastatur, dann ihr Rückweg: in die Leiste?
    pub fn back(&self) -> Option<bool> { (self.open && self.focus).then_some(self.back_to_bar) }

    pub fn theme(&self, dark: bool) {
        if let Some(hwnd) = self.hwnd { window::apply_glass(hwnd, dark, true) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menus_turn_at_the_edge() {
        let screen = RECT { left: 0, top: 0, right: 2560, bottom: 1400 };
        let own = RECT { left: 100, top: 100, right: 1100, bottom: 900 };
        let at = |x, y, w, h| { let p = corner(POINT { x, y }, w, h, (screen, own)); (p.x, p.y) };
        assert_eq!(at(200, 200, 250, 300), (200, 200));
        assert_eq!(at(1000, 800, 250, 300), (750, 500));
        // Weder darunter noch darüber Platz.
        assert_eq!(at(200, 500, 250, 700), (200, 200));
        // Höher als das Fenster: Der Bildschirm zählt.
        assert_eq!(at(200, 500, 250, 850), (200, 500));
        assert_eq!(at(200, 890, 250, 850), (200, 40));
    }
}
