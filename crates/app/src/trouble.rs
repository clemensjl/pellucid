//! Meldungen, wenn Pellucid gar nicht starten oder weiterlaufen kann. Die Oberfläche gibt es dann nicht, darum
//! zeigt Windows sie.
use std::path::Path;
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, HWND},
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
    core::{Error, PCWSTR, w},
};

use crate::{brand, page::default_app, wide};

/// Hier gibt es WebView2 von Microsoft selbst.
const WEBVIEW2: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";

fn show(owner: Option<HWND>, text: &str, kind: MESSAGEBOX_STYLE) -> bool {
    let (text, title) = (wide(text), wide(brand::NAME));
    unsafe { MessageBoxW(owner, PCWSTR(text.as_ptr()), PCWSTR(title.as_ptr()), kind) == IDYES }
}
pub fn tell(owner: HWND, text: &str) { show(Some(owner), text, MB_OK | MB_ICONERROR); }

/// Ohne Datenordner gäbe es kein Fenster und keine Einstellungen, also gilt die Sprache des Systems.
pub fn no_store(dir: &Path, why: &str) {
    let (name, dir) = (brand::NAME, dir.display());
    show(None, &if crate::browser::language().starts_with("de") {
        format!("{name} kann seine Daten nicht öffnen und startet darum nicht.\n\nOrdner: {dir}\n\nPrüf, ob auf dem Laufwerk Platz ist, ob du in den Ordner schreiben darfst und ob ihn gerade ein anderes Programm benutzt, etwa eine Datensicherung. Starte {name} danach noch einmal.\n\nFehler: {why}")
    } else {
        format!("{name} cannot open its data and will not start.\n\nFolder: {dir}\n\nCheck that the drive has free space, that you are allowed to write to the folder and that no other program is using it, such as a backup. Then start {name} again.\n\nError: {why}")
    }, MB_OK | MB_ICONERROR);
}

fn missing(e: &Error) -> bool { e.code() == ERROR_FILE_NOT_FOUND.to_hresult() }

pub fn no_engine(owner: HWND, german: bool, e: &Error) {
    let name = brand::NAME;
    if !missing(e) {
        let code = format!("0x{:08X}", e.code().0);
        return tell(owner, &if german {
            format!("WebView2 von Microsoft konnte nicht starten. Damit zeigt {name} alle Seiten an.\n\nStarte den PC neu. Hilft das nicht, installier WebView2 noch einmal:\n{WEBVIEW2}\n\nFehler: {code}")
        } else {
            format!("Microsoft WebView2 could not start. {name} needs it to show pages.\n\nRestart your PC. If that does not help, install WebView2 again:\n{WEBVIEW2}\n\nError: {code}")
        });
    }
    if show(Some(owner), &if german {
        format!("Auf diesem PC fehlt WebView2 von Microsoft. Damit zeigt {name} alle Seiten an.\n\nMöchtest du jetzt die Seite von Microsoft öffnen, auf der du es bekommst? Starte {name} nach der Installation noch einmal.\n\n{WEBVIEW2}")
    } else {
        format!("Microsoft WebView2 is missing on this PC. {name} needs it to show pages.\n\nDo you want to open the Microsoft page where you can get it? Start {name} again after installing.\n\n{WEBVIEW2}")
    }, MB_YESNO | MB_ICONERROR) {
        // Zuerst Edge: Ist Pellucid der Standardbrowser, käme der Link sonst wieder hier an.
        let open = |url: &str| { let url = wide(url); unsafe { ShellExecuteW(None, w!("open"), PCWSTR(url.as_ptr()), None, None, SW_SHOWNORMAL) }.0 as isize > 32 };
        if !open(&format!("microsoft-edge:{WEBVIEW2}")) && !default_app::is_default() { open(WEBVIEW2); }
    }
}
