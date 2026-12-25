//! Was von der Titelleiste bei Windows bleibt: das Systemmenü und die Andock-Vorschau. Die Knöpfe selbst zeichnet
//! die Oberfläche. Windows zeigt die Vorschau nur, wo ein Fenster des eigenen Prozesses `HTMAXBUTTON` meldet, und
//! WebView2 kann das nicht. Darum liegt über dem Maximieren-Knopf ein unsichtbares Kindfenster.
use serde_json::{Value, json};
use std::cell::Cell;
use windows::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, Result, w},
};

use crate::ui_thread;

pub const MAX_BUTTON: PCWSTR = w!("PellucidMaxButton");

/// Lage des Maximieren-Knopfs in CSS-Pixeln, von der rechten oberen Ecke aus. So stimmt sie bei jeder Fenstergröße.
#[derive(Clone, Copy, PartialEq)]
pub struct Place { right: f64, top: f64, w: f64, h: f64 }

impl Place {
    pub fn read(v: &Value) -> Option<Place> {
        let n = |k: &str| v[k].as_f64().filter(|n| (0.0..4000.0).contains(n));
        Some(Place { right: n("right")?, top: n("top")?, w: n("w")?, h: n("h")? })
    }
    fn rect(&self, width: i32, scale: f64) -> RECT {
        let px = |v: f64| (v * scale).round() as i32;
        let right = width - px(self.right);
        RECT { left: right - px(self.w), top: px(self.top), right, bottom: px(self.top + self.h) }
    }
}

pub struct MaxButton { hwnd: HWND, shown: Cell<Option<RECT>> }

impl MaxButton {
    pub fn create(parent: HWND) -> Result<MaxButton> {
        unsafe {
            // Ohne eigene Zeichenfläche: Es gibt nichts zu sehen, aber Windows findet hier ein Fenster unter der Maus.
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP, MAX_BUTTON, w!(""), WS_CHILD,
                0, 0, 0, 0, Some(parent), None, Some(GetModuleHandleW(None)?.into()), None,
            )?;
            _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            Ok(MaxButton { hwnd, shown: Cell::new(None) })
        }
    }
    /// `None`: gerade kein Knopf da, etwa im Vollbild.
    pub fn place(&self, at: Option<Place>, width: i32, scale: f64) {
        let rect = at.map(|p| p.rect(width, scale));
        if self.shown.replace(rect) == rect { return }
        unsafe {
            match rect {
                Some(r) => _ = SetWindowPos(self.hwnd, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW),
                None => _ = ShowWindow(self.hwnd, SW_HIDE),
            }
        }
    }
}

thread_local! {
    /// Die Maus steht über dem Knopf, und sie wurde dort gedrückt.
    static STATE: Cell<(bool, bool)> = const { Cell::new((false, false)) };
}
/// Die Oberfläche bekommt über dem Knopf keine Maus und erfährt hier, wie er aussehen soll.
fn tell(over: bool, down: bool) {
    if STATE.replace((over, down)) != (over, down) {
        ui_thread::later(move |b| b.emit("win.max_button", json!({"over": over, "down": down})));
    }
}

pub unsafe extern "system" fn max_button_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => return LRESULT(HTMAXBUTTON as isize),
            WM_NCMOUSEMOVE => {
                let (over, down) = STATE.get();
                if !over {
                    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: hwnd, dwHoverTime: 0 };
                    _ = TrackMouseEvent(&mut track);
                }
                // Losgelassen wurde vielleicht anderswo.
                tell(true, down && GetKeyState(VK_LBUTTON.0 as i32) < 0);
            }
            WM_NCMOUSELEAVE | WM_MOUSELEAVE => tell(false, false),
            // Die gewöhnlichen Klicks schicken nur Bedienhilfen und Testwerkzeuge.
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK | WM_LBUTTONDOWN => tell(true, true),
            WM_NCLBUTTONUP | WM_LBUTTONUP => {
                let (_, down) = STATE.get();
                tell(true, false);
                if down { ui_thread::later(|b| b.toggle_max()) }
            }
            WM_NCRBUTTONUP => system_menu(GetParent(hwnd).unwrap_or_default(), Some(point(lp))),
            WM_SHOWWINDOW if wp.0 == 0 => tell(false, false),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

pub fn point(lp: LPARAM) -> POINT {
    POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 }
}

thread_local! {
    static MENU: Cell<HMENU> = const { Cell::new(HMENU(std::ptr::null_mut())) };
    static OPEN: Cell<bool> = const { Cell::new(false) };
}

/// Mit `WS_SYSMENU` malt Windows seine eigenen Knöpfe durchs Glas. Das Menü dazu holen wir vorher ab, es bleibt gültig.
pub fn drop_native_buttons(hwnd: HWND) {
    unsafe {
        MENU.set(GetSystemMenu(hwnd, false));
        SetWindowLongW(hwnd, GWL_STYLE, (GetWindowLongW(hwnd, GWL_STYLE) as u32 & !WS_SYSMENU.0) as i32);
    }
}

/// Das Menü hat eine eigene Nachrichtenschleife und darf nie laufen, solange jemand den Browser-Zustand hält.
pub fn ask_menu(hwnd: HWND, at_mouse: bool) {
    let mut p = POINT::default();
    unsafe {
        _ = if at_mouse && GetCursorPos(&mut p).is_ok() {
            let at = (p.y as u16 as isize) << 16 | p.x as u16 as isize;
            PostMessageW(Some(hwnd), WM_NCRBUTTONUP, WPARAM(HTCAPTION as usize), LPARAM(at))
        } else {
            PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(SC_KEYMENU as usize), LPARAM(32))
        };
    }
}

/// Zeigt das Systemmenü an der Maus, ohne Punkt links unter der Leiste (Alt+Leertaste).
pub fn system_menu(hwnd: HWND, at: Option<POINT>) {
    let menu = MENU.get();
    // Solange es offen ist, laufen Nachrichten weiter, auch der zweite Rechtsklick.
    if menu.is_invalid() || OPEN.replace(true) { return }
    unsafe {
        let at = at.unwrap_or_else(|| {
            let mut p = POINT { x: 0, y: (40.0 * crate::window::scale(hwnd)) as i32 };
            _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut p);
            p
        });
        let (zoomed, small) = (IsZoomed(hwnd).as_bool(), IsIconic(hwnd).as_bool());
        // Im Vollbild hat das Fenster keinen Rahmen. Verschieben oder Verkleinern ließe es dort halb fertig stehen.
        let full = GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0;
        let free = !zoomed && !small && !full;
        for (item, on) in [(SC_RESTORE, small || zoomed && !full), (SC_MOVE, free), (SC_SIZE, free), (SC_MINIMIZE, !small), (SC_MAXIMIZE, !zoomed && !full), (SC_CLOSE, true)] {
            _ = EnableMenuItem(menu, item, MF_BYCOMMAND | if on { MF_ENABLED } else { MF_GRAYED });
        }
        _ = SetMenuDefaultItem(menu, SC_CLOSE, 0);
        _ = SetForegroundWindow(hwnd);
        let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, None, hwnd, None);
        OPEN.set(false);
        if picked.0 != 0 { _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(picked.0 as usize), LPARAM(0)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn button_place() {
        let p = Place::read(&json!({"right": 44, "top": 4, "w": 44, "h": 36})).unwrap();
        assert_eq!(p.rect(1000, 1.0), RECT { left: 912, top: 4, right: 956, bottom: 40 });
        assert_eq!(p.rect(2000, 1.5), RECT { left: 1868, top: 6, right: 1934, bottom: 60 });
        assert!(Place::read(&json!({"right": -5, "top": 4, "w": 44, "h": 36})).is_none());
        assert!(Place::read(&Value::Null).is_none());
        assert_eq!(point(LPARAM(((-20i32 as u16 as isize) << 16) | (-8i32 as u16 as isize))), POINT { x: -8, y: -20 });
    }
}
