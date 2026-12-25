//! Hauptfenster ohne Standard-Titelleiste, aber mit dem normalen Windows-Verhalten
//! (Andocken, Schatten, Größenänderung), und das Popup-Fenster für schwebende Flächen.
use std::{ffi::c_void, sync::atomic::{AtomicBool, Ordering}};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::GetModuleHandleW, Registry::*},
        UI::{Controls::MARGINS, HiDpi::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, Result, w},
};

use crate::{brand, ui_thread, wide};

const MAIN: PCWSTR = w!("PellucidMain");
const POPUP: PCWSTR = w!("PellucidPopup");
const HOST: PCWSTR = w!("PellucidHost");
pub const OPEN_URL: usize = 0x50454c;
/// Das Popup hat die Tastatur. Das Hauptfenster sieht dann weiter aktiv aus, sonst verlöre es sein Glas.
static POPUP_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn dark_mode() -> bool {
    let mut value = 1u32;
    let mut size = 4u32;
    unsafe {
        _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut _ as *mut c_void),
            Some(&mut size),
        );
    }
    value == 0
}

pub fn register() -> Result<()> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        // Nummer 1 aus build.rs, passend zur Bildschirmskalierung: groß für Taskleiste und Alt+Tab, klein für Listen.
        let icon = |metric| {
            let size = GetSystemMetrics(metric);
            LoadImageW(Some(instance.into()), PCWSTR(1 as _), IMAGE_ICON, size, size, LR_DEFAULTCOLOR).map(|h| HICON(h.0)).unwrap_or_default()
        };
        let (large, small) = (icon(SM_CXICON), icon(SM_CXSMICON));
        for (name, proc) in [(MAIN, main_proc as WndProc), (POPUP, popup_proc as WndProc), (HOST, host_proc as WndProc)] {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(proc),
                hInstance: instance.into(),
                lpszClassName: name,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                hIcon: large,
                hIconSm: small,
                ..Default::default()
            };
            RegisterClassExW(&class);
        }
        Ok(())
    }
}
type WndProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

pub fn find_running() -> Option<HWND> {
    unsafe { FindWindowW(MAIN, None).ok() }
}

/// Alle Hauptfenster, auch die anderer Profile.
pub fn all() -> Vec<HWND> {
    let mut found = vec![];
    let mut last = None;
    while let Ok(hwnd) = unsafe { FindWindowExW(None, last, MAIN, None) } {
        found.push(hwnd);
        last = Some(hwnd);
    }
    found
}

/// Glas hinter der ganzen Fläche. Die WebViews darüber sind durchsichtig.
pub fn apply_glass(hwnd: HWND, dark: bool, popup: bool) {
    unsafe {
        let set = |attr, value: i32| {
            _ = DwmSetWindowAttribute(hwnd, attr, &value as *const _ as *const c_void, 4);
        };
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, dark as i32);
        set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0);
        set(DWMWA_SYSTEMBACKDROP_TYPE, if popup { DWMSBT_TRANSIENTWINDOW.0 } else { DWMSBT_TABBEDWINDOW.0 });
        let all = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
        _ = DwmExtendFrameIntoClientArea(hwnd, &all);
    }
}

/// Liegt die Titelleiste auf einem Bildschirm? Sonst käme das Fenster nach dem Abstecken eines Monitors nie wieder.
/// Der Rand zählt nicht, er ist zum Teil unsichtbar.
pub fn reachable(r: &RECT) -> bool {
    let bar = RECT { left: r.left + 50, top: r.top, right: r.right - 50, bottom: r.top + 50 };
    unsafe { !MonitorFromRect(&bar, MONITOR_DEFAULTTONULL).is_invalid() }
}

pub fn create_main(rect: Option<RECT>) -> Result<HWND> {
    unsafe {
        let r = rect.unwrap_or(RECT { left: CW_USEDEFAULT, top: 0, right: CW_USEDEFAULT, bottom: 0 });
        let (w, h) = if rect.is_some() { (r.right - r.left, r.bottom - r.top) } else { (1360, 860) };
        let title = wide(brand::NAME);
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW, MAIN, PCWSTR(title.as_ptr()), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            r.left, r.top, w, h, None, None, Some(GetModuleHandleW(None)?.into()), None,
        )?;
        apply_glass(hwnd, dark_mode(), false);
        // Rahmenberechnung mit unserem WM_NCCALCSIZE neu anstoßen.
        _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
        Ok(hwnd)
    }
}

/// Trägerfenster je WebView. Damit liegen Reihenfolge und Lage bei uns: Seiten oben, Oberfläche darunter.
pub fn create_host(parent: HWND, on_top: bool) -> Result<HWND> {
    unsafe {
        let hwnd = CreateWindowExW(
            Default::default(), HOST, w!(""), WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            0, 0, 10, 10, Some(parent), None, Some(GetModuleHandleW(None)?.into()), None,
        )?;
        _ = SetWindowPos(hwnd, Some(if on_top { HWND_TOP } else { HWND_BOTTOM }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        Ok(hwnd)
    }
}

/// Größe am oberen Rand ändern. Den Griff zeichnet die Oberfläche, ziehen lässt Windows.
pub fn resize_top(hwnd: HWND) {
    unsafe {
        _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
        _ = PostMessageW(Some(hwnd), WM_NCLBUTTONDOWN, WPARAM(HTTOP as usize), LPARAM(0));
    }
}

pub fn create_popup(owner: HWND) -> Result<HWND> {
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, POPUP, w!("Pellucid Overlay"), WS_POPUP | WS_CLIPCHILDREN,
            0, 0, 10, 10, Some(owner), None, Some(GetModuleHandleW(None)?.into()), None,
        )?;
        apply_glass(hwnd, dark_mode(), true);
        // Acryl wirkt nur in aktiven Fenstern; das Popup bleibt absichtlich inaktiv.
        SendMessageW(hwnd, WM_NCACTIVATE, Some(WPARAM(1)), Some(LPARAM(0)));
        Ok(hwnd)
    }
}

/// Menüs bekommen die Tastatur, ohne dass das Hauptfenster inaktiv aussieht.
pub fn focus_popup(hwnd: HWND) {
    use windows::Win32::UI::Input::KeyboardAndMouse::SetActiveWindow;
    POPUP_ACTIVE.store(true, Ordering::Relaxed);
    unsafe { _ = SetActiveWindow(hwnd) };
}

pub fn is_active(hwnd: HWND) -> bool {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() == hwnd }
}

pub fn scale(hwnd: HWND) -> f64 {
    unsafe { GetDpiForWindow(hwnd) as f64 / 96.0 }
}

pub fn client(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { _ = GetClientRect(hwnd, &mut r) };
    r
}

/// Fläche der echten Windows-Fensterknöpfe, in Pixeln der Fensterfläche. Dort darf nichts darüberliegen,
/// dann sind sie immer sichtbar und Windows zeigt seine Andock-Vorschau.
pub fn caption_buttons(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    let mut frame = RECT::default();
    let mut at = POINT::default();
    unsafe {
        _ = DwmGetWindowAttribute(hwnd, DWMWA_CAPTION_BUTTON_BOUNDS, &mut r as *mut _ as *mut c_void, size_of::<RECT>() as u32);
        _ = GetWindowRect(hwnd, &mut frame);
        _ = ClientToScreen(hwnd, &mut at);
    }
    let (dx, dy) = (frame.left - at.x, frame.top - at.y);
    RECT { left: r.left + dx, top: (r.top + dy).max(0), right: client(hwnd).right, bottom: r.bottom + dy }
}

fn clear_old_caption(hwnd: HWND) {
    unsafe {
        let buttons = caption_buttons(hwnd);
        let (mut frame, mut at) = (RECT::default(), POINT::default());
        _ = GetWindowRect(hwnd, &mut frame);
        _ = ClientToScreen(hwnd, &mut at);
        let (dx, dy) = (at.x - frame.left, at.y - frame.top);
        let dc = GetDCEx(Some(hwnd), None, DCX_WINDOW | DCX_CACHE);
        let area = RECT { left: dx, top: dy, right: buttons.left + dx, bottom: buttons.bottom + dy + 2 };
        // Unter den Knöpfen bleibt sonst die helle Unterkante der alten Leiste stehen.
        let edge = RECT { left: area.right, top: area.bottom - 3, right: buttons.right + dx, ..area };
        for r in [area, edge] { FillRect(dc, &r, HBRUSH(GetStockObject(BLACK_BRUSH).0)); }
        ReleaseDC(Some(hwnd), dc);
    }
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let mut result = LRESULT(0);
        if DwmDefWindowProc(hwnd, msg, wp, lp, &mut result).as_bool() {
            return result;
        }
        match msg {
            ui_thread::WM_RUN => {
                ui_thread::drain();
                LRESULT(0)
            }
            WM_NCCALCSIZE if wp.0 != 0 => {
                // Seiten und unten behält Windows seinen unsichtbaren Greifrand, oben gehört alles uns.
                let params = &mut *(lp.0 as *mut NCCALCSIZE_PARAMS);
                let top = params.rgrc[0].top;
                let result = DefWindowProcW(hwnd, msg, wp, lp);
                params.rgrc[0].top = top;
                if IsZoomed(hwnd).as_bool() {
                    let dpi = GetDpiForWindow(hwnd);
                    params.rgrc[0].top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi)
                        + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                }
                result
            }
            // Windows würde sonst die alte Titelleiste in unsere Fläche malen, sichtbar durchs Glas.
            WM_NCACTIVATE => {
                let on = wp.0 != 0 || POPUP_ACTIVE.load(Ordering::Relaxed);
                DefWindowProcW(hwnd, msg, WPARAM(on as usize), LPARAM(-1))
            }
            // WM_NCUAHDRAWCAPTION und WM_NCUAHDRAWFRAME: undokumentiert, malen dieselbe alte Titelleiste.
            0x00AE | 0x00AF => LRESULT(0),
            // Windows malt hier neben den Fensterknöpfen auch die alte Titelleiste. Links der Knöpfe wird sie gleich
            // wieder gelöscht: Schwarz ist im Glasrahmen durchsichtig.
            WM_NCPAINT => {
                let result = DefWindowProcW(hwnd, msg, wp, lp);
                clear_old_caption(hwnd);
                result
            }
            // Ein neuer Titel lässt Windows die alte Titelleiste malen, bei uns mitten in die Tabs.
            // Solange das Fenster als unsichtbar gilt, malt es nicht.
            WM_SETTEXT | WM_SETICON => {
                let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                SetWindowLongPtrW(hwnd, GWL_STYLE, style & !(WS_VISIBLE.0 as isize));
                let result = DefWindowProcW(hwnd, msg, wp, lp);
                SetWindowLongPtrW(hwnd, GWL_STYLE, style);
                result
            }
            WM_SIZE => {
                ui_thread::later(|b| b.window_changed());
                LRESULT(0)
            }
            WM_MOVE => {
                ui_thread::later(|b| b.window_moved());
                LRESULT(0)
            }
            WM_ACTIVATE => {
                let active = (wp.0 & 0xffff) != 0;
                // Auch ein Klick in die Vorschläge macht das Popup kurz aktiv; das Programm ist dann weiter im Vordergrund.
                let own = GetWindow(HWND(lp.0 as _), GW_OWNER).is_ok_and(|o| o == hwnd);
                if active || !own { ui_thread::later(move |b| b.window_active(active)) }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                LRESULT(0)
            }
            WM_SETTINGCHANGE => {
                ui_thread::later(|b| b.theme_changed());
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_GETMINMAXINFO => {
                let info = &mut *(lp.0 as *mut MINMAXINFO);
                let s = scale(hwnd);
                info.ptMinTrackSize = POINT { x: (480.0 * s) as i32, y: (360.0 * s) as i32 };
                LRESULT(0)
            }
            WM_COPYDATA => {
                let data = &*(lp.0 as *const windows::Win32::System::DataExchange::COPYDATASTRUCT);
                if data.dwData == OPEN_URL && data.cbData < 65536 {
                    let bytes = std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize);
                    let url = String::from_utf8_lossy(bytes).into_owned();
                    ui_thread::later(move |b| b.open_from_outside(&url));
                }
                LRESULT(1)
            }
            WM_CLOSE => {
                ui_thread::later(|b| b.quit());
                LRESULT(0)
            }
            // Nach der Rückkehr kann der Prozess sofort enden, darum nicht erst in die Schlange.
            WM_ENDSESSION if wp.0 != 0 => {
                ui_thread::later(|b| b.windows_ends());
                ui_thread::drain();
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_NCACTIVATE => DefWindowProcW(hwnd, msg, WPARAM(1), LPARAM(-1)),
            WM_ACTIVATE if (wp.0 & 0xffff) == 0 => {
                // Klick daneben: Menü zu. Ging es an ein fremdes Programm, ist auch das Hauptfenster inaktiv.
                POPUP_ACTIVE.store(false, Ordering::Relaxed);
                let owner = GetWindow(hwnd, GW_OWNER).unwrap_or_default();
                let outside = HWND(lp.0 as _) != owner;
                if outside { SendMessageW(owner, WM_NCACTIVATE, Some(WPARAM(0)), Some(LPARAM(0))); }
                ui_thread::later(move |b| if outside { b.window_active(false) } else { b.overlay.hide() });
                LRESULT(0)
            }
            WM_ACTIVATE => {
                POPUP_ACTIVE.store(true, Ordering::Relaxed);
                SendMessageW(GetWindow(hwnd, GW_OWNER).unwrap_or_default(), WM_NCACTIVATE, Some(WPARAM(1)), Some(LPARAM(0)));
                LRESULT(0)
            }
            WM_CLOSE => {
                ui_thread::later(|b| b.quit());
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lost_windows() {
        assert!(reachable(&RECT { left: 100, top: 100, right: 900, bottom: 700 }));
        assert!(!reachable(&RECT { left: 90_000, top: 100, right: 91_000, bottom: 700 }));
        assert!(!reachable(&RECT { left: -993, top: -900, right: 7, bottom: 7 }));
    }
}
