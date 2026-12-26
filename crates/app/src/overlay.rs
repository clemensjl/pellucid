//! Schwebende Flächen (Vorschläge, Menüs) in einem eigenen Popup-Fenster aus Acrylglas.
//! Nur so liegen sie über der Webseite, ohne sie zu verschieben.
use serde_json::{Value, json};
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2, ICoreWebView2Environment};
use windows::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Gdi::{ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    UI::WindowsAndMessaging::*,
};

use crate::{page, ui_thread, view::View, window};

#[derive(Default)]
pub struct Overlay {
    hwnd: Option<HWND>,
    view: Option<View>,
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
            }
        });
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
    pub fn show(&mut self, args: Value) {
        if !self.ready {
            self.waiting = Some(args);
            return;
        }
        self.wanted = true;
        self.nr = args["nr"].clone();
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
        let s = window::scale(main);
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
        let s = window::scale(main);
        let px = |k: &str| (args[k].as_f64().unwrap_or(0.0) * s).round() as i32;
        let mut at = POINT { x: px("x"), y: px("y") };
        let (w, h) = (px("w").max(1), px("h").max(1));
        unsafe {
            _ = ClientToScreen(main, &mut at);
            // Nie über den Rand des Bildschirms hinaus.
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(MonitorFromWindow(main, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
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
            if had_focus { b.focus(to_bar) }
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
