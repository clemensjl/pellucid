//! Die Fläche unter dem Symbol einer Erweiterung: ein eigenes Popup-Fenster mit ihrer Seite.
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use webview2_com::{ProcessFailedEventHandler, WindowCloseRequestedEventHandler};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    UI::WindowsAndMessaging::*,
};

use super::{listen, manifest::ACTION_PAGE};
use crate::{browser::Browser, page, split, ui_thread, view::View, window};

/// Grenzen wie in Chrome, in CSS-Pixeln.
const MIN: f64 = 25.0;
const MAX: (f64, f64) = (800.0, 600.0);

pub struct Popup {
    pub id: String,
    hwnd: HWND,
    view: Option<View>,
    /// Rechte untere Ecke des Knopfs, in CSS-Pixeln der Oberfläche.
    corner: (f64, f64),
    size: (f64, f64),
    shown: bool,
}

impl Drop for Popup {
    fn drop(&mut self) {
        self.view = None;
        unsafe { _ = DestroyWindow(self.hwnd) };
    }
}

pub fn open(b: &mut Browser, id: &str, corner: (f64, f64)) {
    // Zweiter Klick: Meist hat schon der Druck auf den Knopf die Fläche geschlossen, dann öffnet der Klick sie nicht neu.
    let again = b.extensions.popup.as_ref().is_some_and(|p| p.id == id) || b.extensions.closed.as_ref().is_some_and(|(i, at)| i == id && at.elapsed() < Duration::from_millis(300));
    b.extensions.closed = None;
    close(b);
    if again { return }
    b.overlay.hide();
    let (Some(env), Ok(hwnd)) = (b.env.clone(), window::create_popup(b.hwnd)) else { return };
    window::apply_glass(hwnd, b.dark(), true);
    b.extensions.popup = Some(Popup { id: id.into(), hwnd, view: None, corner, size: (MIN, MIN), shown: false });
    b.emit("ext.popup", json!({"id": id}));
    split::front(b);
    let id = id.to_owned();
    View::create(&env, hwnd, false, move |b, view| {
        let blank = b.tab(b.active).is_none_or(|t| t.view.is_none());
        if !is(b, hwnd) { return }
        let Ok(view) = view else { return close(b) };
        listen(&view.web, true, blank);
        page::watch_popup(b, &view.web);
        let mut token = 0;
        unsafe {
            _ = view.web.add_WindowCloseRequested(&WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                ui_thread::later(move |b| if is(b, hwnd) { close(b) });
                Ok(())
            })), &mut token);
            _ = view.web.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, _| {
                ui_thread::later(move |b| if is(b, hwnd) { close(b) });
                Ok(())
            })), &mut token);
        }
        view.navigate(&format!("chrome-extension://{id}/{ACTION_PAGE}"));
        view.bounds(RECT { left: 0, top: 0, right: MIN as i32, bottom: MIN as i32 });
        view.show(true);
        b.watch_keys(&view, None);
        if let Some(p) = &mut b.extensions.popup { p.view = Some(view) }
        // Meldet sich die Seite nicht, kommt sie trotzdem, dann in einer üblichen Größe. Sonst bliebe der Klick stumm.
        ui_thread::after(4000, move |b| if is(b, hwnd) && b.extensions.popup.as_ref().is_some_and(|p| !p.shown) {
            sized(b, &json!({"size": [360, 480], "ready": true}));
        });
    });
}

fn is(b: &Browser, hwnd: HWND) -> bool { b.extensions.popup.as_ref().is_some_and(|p| p.hwnd == hwnd) }

/// Der Inhalt kennt seine Größe. Sichtbar wird die Fläche erst, wenn die Seite fertig geladen ist.
pub fn sized(b: &mut Browser, what: &Value) {
    let main = b.hwnd;
    let Some(p) = &mut b.extensions.popup else { return };
    let Some(view) = &p.view else { return };
    let num = |i: usize, max: f64| what["size"][i].as_f64().unwrap_or(MIN).clamp(MIN, max);
    p.size = (num(0, MAX.0), num(1, MAX.1));
    let show = p.shown || (what["ready"] == true && p.size.0 > MIN);
    let s = window::scale(main);
    let px = |v: f64| (v * s).round() as i32;
    let (w, h) = (px(p.size.0), px(p.size.1));
    if !show { return view.bounds(RECT { left: 0, top: 0, right: w, bottom: h }) }
    unsafe {
        let mut at = POINT { x: px(p.corner.0) - w, y: px(p.corner.1) };
        _ = ClientToScreen(main, &mut at);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(MonitorFromWindow(main, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
            let r = info.rcWork;
            at = POINT { x: at.x.min(r.right - w).max(r.left), y: at.y.min(r.bottom - h).max(r.top) };
        }
        _ = SetWindowPos(p.hwnd, None, at.x, at.y, w, h, SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW);
    }
    view.bounds(window::client(p.hwnd));
    if !std::mem::replace(&mut p.shown, true) {
        window::focus_popup(p.hwnd);
        view.focus();
        // Hat sie schon beim Laden gefragt, gab es dafür noch keinen Platz.
        page::dialogs::show(b, page::dialogs::POPUP);
    }
}

/// Sichtbare Fläche in Pixeln des Hauptfensters, und ob sie vorn ist.
pub fn area(b: &Browser) -> Option<(RECT, bool)> {
    let p = b.extensions.popup.as_ref().filter(|p| p.shown)?;
    let (size, mut at) = (window::client(p.hwnd), POINT::default());
    unsafe { _ = ClientToScreen(p.hwnd, &mut at) };
    let at = window::to_client(b.hwnd, at);
    Some((RECT { left: at.x, top: at.y, right: at.x + size.right, bottom: at.y + size.bottom }, window::is_active(p.hwnd)))
}

pub fn view(b: &Browser) -> Option<&View> { b.extensions.popup.as_ref()?.view.as_ref() }
/// Die Tastatur kehrt ins Popup zurück, etwa aus dessen Rechtsklickmenü.
pub fn focus(b: &Browser) -> bool {
    let Some((p, view)) = b.extensions.popup.as_ref().and_then(|p| Some((p, p.view.as_ref()?))) else { return false };
    window::focus_popup(p.hwnd);
    view.focus();
    true
}

/// Das Popup-Fenster `hwnd` ist nicht mehr vorn.
pub fn left(b: &mut Browser, hwnd: HWND) { if is(b, hwnd) { close(b) } }

pub fn close(b: &mut Browser) {
    let Some(p) = b.extensions.popup.take() else { return };
    let had_focus = window::is_active(p.hwnd);
    b.extensions.closed = Some((p.id.clone(), Instant::now()));
    if let Some(v) = &p.view { v.show(false) }
    unsafe { _ = ShowWindow(p.hwnd, SW_HIDE) };
    super::let_go(b, p);
    b.emit("ext.popup", json!({"id": null}));
    if had_focus { b.focus(false) }
    page::dialogs::left(b, page::dialogs::POPUP);
}
