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

use crate::{brand, caption, private, split, ui_thread, wide};

const MAIN: PCWSTR = w!("PellucidMain");
/// Eigene Klasse: `find_running` sucht das normale Fenster, Links aus anderen Programmen landen so nie in einem privaten.
const PRIVATE: PCWSTR = w!("PellucidPrivate");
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
        for (name, proc) in [(MAIN, main_proc as WndProc), (PRIVATE, main_proc as WndProc), (POPUP, popup_proc as WndProc), (HOST, host_proc as WndProc), (caption::MAX_BUTTON, caption::max_button_proc as WndProc), (split::HANDLE, split::handle_proc as WndProc)] {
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

/// Kennzeichen am Hauptfenster: Dieses Pellucid sperrt seinen Datenordner, siehe `single.rs`.
const LOCKS: PCWSTR = w!("PellucidLocks");
pub fn mark(hwnd: HWND) { unsafe { _ = SetPropW(hwnd, LOCKS, Some(HANDLE(1 as _))) } }
pub fn marked(hwnd: HWND) -> bool { unsafe { !GetPropW(hwnd, LOCKS).is_invalid() } }

/// Alle Hauptfenster, auch private und die anderer Profile.
pub fn all() -> Vec<HWND> {
    let mut found = vec![];
    for class in [MAIN, PRIVATE] {
        let mut last = None;
        while let Ok(hwnd) = unsafe { FindWindowExW(None, last, class, None) } {
            found.push(hwnd);
            last = Some(hwnd);
        }
    }
    found
}
/// Gehört diese Nummer noch zu einem normalen Hauptfenster?
pub fn is_main(hwnd: HWND) -> bool {
    let mut name = [0u16; 32];
    let n = unsafe { GetClassNameW(hwnd, &mut name) } as usize;
    unsafe { name[..n] == *MAIN.as_wide() }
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
            WS_EX_APPWINDOW, if private::on() { PRIVATE } else { MAIN }, PCWSTR(title.as_ptr()), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            r.left, r.top, w, h, None, None, Some(GetModuleHandleW(None)?.into()), None,
        )?;
        caption::drop_native_buttons(hwnd);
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

/// Größe am oberen Rand oder an der rechten oberen Ecke ändern. Den Griff zeichnet die Oberfläche, ziehen lässt Windows.
pub fn resize_top(hwnd: HWND, corner: bool) {
    unsafe {
        _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
        _ = PostMessageW(Some(hwnd), WM_NCLBUTTONDOWN, WPARAM(if corner { HTTOPRIGHT } else { HTTOP } as usize), LPARAM(0));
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

/// Durchsichtige Fläche über allem, auch über der Taskleiste. Maus und Tastatur gehen durch sie hindurch.
pub fn create_cover(r: &RECT) -> Result<HWND> {
    unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP, HOST, w!(""), WS_POPUP,
            r.left, r.top, r.right - r.left, r.bottom - r.top, None, None, Some(GetModuleHandleW(None)?.into()), None,
        )
    }
}

/// Der Bildschirm, auf dem das Fenster liegt.
pub fn monitor(hwnd: HWND) -> RECT {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) };
    info.rcMonitor
}

/// Verhüllt ist ein Fenster für alles außer den Augen da.
pub fn cloak(hwnd: HWND, on: bool) {
    let on = on as i32;
    unsafe { _ = DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, &on as *const i32 as *const _, size_of::<i32>() as u32) };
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

pub fn to_screen(hwnd: HWND, mut at: POINT) -> POINT {
    unsafe { _ = ClientToScreen(hwnd, &mut at) };
    at
}
pub fn to_client(hwnd: HWND, mut at: POINT) -> POINT {
    unsafe { _ = ScreenToClient(hwnd, &mut at) };
    at
}

pub fn client(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { _ = GetClientRect(hwnd, &mut r) };
    r
}

/// Lässt Windows eine Nachricht erledigen, ohne dass es dabei die alte Titelleiste malt: Solange das Fenster als unsichtbar gilt, malt es nicht.
fn unpainted(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        SetWindowLongPtrW(hwnd, GWL_STYLE, style & !(WS_VISIBLE.0 as isize));
        let result = DefWindowProcW(hwnd, msg, wp, lp);
        SetWindowLongPtrW(hwnd, GWL_STYLE, style);
        result
    }
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            ui_thread::WM_RUN => {
                ui_thread::drain();
                LRESULT(0)
            }
            ui_thread::WM_BOOKMARKS => {
                ui_thread::later(|b| b.bookmarks_changed());
                LRESULT(0)
            }
            WM_NCCALCSIZE if wp.0 != 0 => {
                // Seiten und unten behält Windows seinen unsichtbaren Greifrand, oben gehört alles uns.
                let params = &mut *(lp.0 as *mut NCCALCSIZE_PARAMS);
                let top = params.rgrc[0].top;
                let result = DefWindowProcW(hwnd, msg, wp, lp);
                params.rgrc[0].top = top;
                // Im Vollbild ohne Rahmen ragt nichts über den Bildschirm hinaus, auch wenn das Fenster davor maximiert war.
                if IsZoomed(hwnd).as_bool() && GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0 {
                    let dpi = GetDpiForWindow(hwnd);
                    params.rgrc[0].top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi)
                        + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                }
                result
            }
            // Windows würde sonst die alte Titelleiste in unsere Fläche malen, sichtbar durchs Glas. Die -1 allein
            // verhindert das nicht immer, etwa wenn ein Menü den Fokus nimmt.
            WM_NCACTIVATE => {
                let on = wp.0 != 0 || POPUP_ACTIVE.load(Ordering::Relaxed);
                unpainted(hwnd, msg, WPARAM(on as usize), LPARAM(-1))
            }
            // WM_NCUAHDRAWCAPTION und WM_NCUAHDRAWFRAME: undokumentiert, malen dieselbe alte Titelleiste.
            0x00AE | 0x00AF => LRESULT(0),
            // Den Rahmen malt DWM. Alles, was Windows hier noch malen würde, wäre die alte Titelleiste.
            WM_NCPAINT => LRESULT(0),
            // 0x0313: Rechtsklick auf das Symbol in der Taskleiste, mit Umschalttaste.
            0x0313 => {
                caption::system_menu(hwnd, Some(caption::point(lp)));
                LRESULT(0)
            }
            WM_NCRBUTTONUP if wp.0 == HTCAPTION as usize => {
                let at = caption::point(lp);
                ui_thread::later(move |b| crate::page::menu::caption(b, at));
                LRESULT(0)
            }
            // Alt+Leertaste. Windows öffnet das Menü nur bei Fenstern mit eigenen Knöpfen.
            WM_SYSCOMMAND if wp.0 as u32 & 0xfff0 == SC_KEYMENU && lp.0 == 32 => {
                caption::system_menu(hwnd, None);
                LRESULT(0)
            }
            // Ein neuer Titel lässt Windows die alte Titelleiste malen, bei uns mitten in die Tabs.
            WM_SETTEXT | WM_SETICON => unpainted(hwnd, msg, wp, lp),
            WM_ENABLE => {
                if wp.0 != 0 { crate::page::dialog_gone() }
                LRESULT(0)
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
                // Nur aus einem anderen Programm zurück: Wer die Frage mit einem Klick in die Leiste weglegt, bekäme sie sonst gleich wieder.
                if active && !own { ui_thread::later(|b| crate::page::dialogs::show(b, b.active)) }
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
                // Die Nachricht kann von jedem Programm kommen. Ohne Adresse heißt: nur ein Fenster zeigen.
                let Some(data) = (lp.0 as *const windows::Win32::System::DataExchange::COPYDATASTRUCT).as_ref() else { return LRESULT(0) };
                if data.dwData == OPEN_URL && data.cbData < 65536 {
                    let bytes = if data.lpData.is_null() { &[] } else { std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize) };
                    let url = String::from_utf8_lossy(bytes).into_owned();
                    ui_thread::later(move |b| b.open_from_outside(&url));
                }
                LRESULT(1)
            }
            WM_CLOSE => {
                ui_thread::later(|b| b.quit());
                LRESULT(0)
            }
            // Sonst gingen Änderungen an einem PDF still verloren. Windows zeigt den Grund und lässt die Wahl.
            WM_QUERYENDSESSION => {
                ui_thread::later(crate::pdf::hold_shutdown);
                ui_thread::drain();
                LRESULT(!crate::pdf::UNSAVED.load(Ordering::Relaxed) as isize)
            }
            // Nach der Rückkehr kann der Prozess sofort enden, darum nicht erst in die Schlange.
            WM_ENDSESSION if wp.0 != 0 => {
                ui_thread::later(|b| { b.save_now(); b.clean_exit(); });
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
                let to = HWND(lp.0 as _);
                // Vom Popup einer Erweiterung zu ihrem Rechtsklickmenü und zurück bleibt man im Programm.
                let sibling = to != owner && GetWindow(to, GW_OWNER).is_ok_and(|o| o == owner);
                let outside = to != owner && !sibling;
                if outside { SendMessageW(owner, WM_NCACTIVATE, Some(WPARAM(0)), Some(LPARAM(0))); }
                ui_thread::later(move |b| {
                    if outside { b.window_active(false) } else if crate::page::dialogs::insists(b) {} else if !sibling || b.overlay.is(hwnd) { b.overlay.hide() }
                    if !sibling || !(crate::page::menu::from_popup(b) || crate::page::dialogs::from_popup(b)) { crate::extensions::popup_left(b, hwnd) }
                });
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
