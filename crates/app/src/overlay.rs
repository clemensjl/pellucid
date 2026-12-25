//! Schwebende Flächen (Vorschläge, Menüs) in einem eigenen Popup-Fenster aus Acrylglas.
//! Nur so liegen sie über der Webseite, ohne sie zu verschieben.
use serde_json::{Value, json};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment;
use windows::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Gdi::ClientToScreen,
    UI::WindowsAndMessaging::*,
};

use crate::{page, view::View, window};

#[derive(Default)]
pub struct Overlay {
    hwnd: Option<HWND>,
    view: Option<View>,
    /// Wunsch, der kam, bevor die View bereit war.
    waiting: Option<Value>,
    ready: bool,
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
                b.overlay.view = Some(view);
            }
        });
    }

    pub fn send(&self, json: &str) {
        if let Some(v) = &self.view { v.send(json) }
    }

    /// Das Overlay hat sein Skript geladen.
    pub fn loaded(&mut self, main: HWND) {
        self.ready = true;
        if let Some(args) = self.waiting.take() { self.show(main, args) }
    }

    /// Der Prozess dahinter ist abgestürzt. Bis `loaded` wartet jeder Wunsch.
    pub fn reload(&mut self) {
        self.hide();
        self.ready = false;
        if let Some(v) = &self.view { unsafe { _ = v.web.Reload() } }
    }

    /// `{kind, x, y, w, h, data}`, Maße in CSS-Pixeln der Oberfläche.
    pub fn show(&mut self, main: HWND, args: Value) {
        if !self.ready {
            self.waiting = Some(args);
            return;
        }
        self.send(&json!({"event": "overlay.show", "data": args}).to_string());
        self.place(main, &args);
    }

    pub fn place(&mut self, main: HWND, args: &Value) {
        let (Some(hwnd), Some(view)) = (self.hwnd, &self.view) else { return };
        let s = window::scale(main);
        let px = |k: &str| (args[k].as_f64().unwrap_or(0.0) * s).round() as i32;
        let mut at = POINT { x: px("x"), y: px("y") };
        let (w, h) = (px("w").max(1), px("h").max(1));
        unsafe {
            _ = ClientToScreen(main, &mut at);
            _ = SetWindowPos(hwnd, None, at.x, at.y, w, h, SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW);
        }
        view.bounds(window::client(hwnd));
        self.open = true;
    }

    pub fn hide(&mut self) {
        self.waiting = None;
        if !std::mem::take(&mut self.open) { return }
        if let Some(hwnd) = self.hwnd { unsafe { _ = ShowWindow(hwnd, SW_HIDE) }; }
        self.send(r#"{"event":"overlay.hidden"}"#);
    }

    pub fn theme(&self, dark: bool) {
        if let Some(hwnd) = self.hwnd { window::apply_glass(hwnd, dark, true) }
    }
}
