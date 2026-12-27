#![windows_subsystem = "windows"]

mod ai_bridge;
mod assets;
mod brand;
mod browser;
mod browsers;
mod caption;
mod data;
mod file_dialog;
mod extensions;
mod full;
mod groups;
mod icons;
mod import_bridge;
mod ipc;
mod mini;
mod overlay;
mod page;
mod palette;
mod pdf;
mod preload;
mod open_file;
mod private;
mod reader;
mod shield_bridge;
mod single;
mod split;
mod trouble;
mod turbo;
mod ui_thread;
mod update;
mod view;
mod window;

use std::path::PathBuf;
use windows::Win32::{
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Arbeit, die Datenträger oder Netz braucht, nie auf dem Fenster-Thread.
pub fn background(job: impl FnOnce() + Send + 'static) {
    _ = std::thread::Builder::new().stack_size(1 << 20).spawn(job);
}

fn main() -> windows::core::Result<()> {
    let started = std::time::Instant::now();
    // Der abgesicherte Prozess für PDFs. Er ist diese exe, macht aber nichts von dem, was hier folgt.
    if std::env::args().nth(1).as_deref() == Some(pellucid_pdf::worker::SWITCH) {
        pellucid_pdf::worker::run(&std::env::args().skip(2).collect::<Vec<_>>());
        return Ok(());
    }
    let mut urls = Vec::new();
    let mut dir = None;
    let mut uninstall = false;
    let mut private = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        // Nur im Debug-Bau, für Testfenster ohne eigene Umgebung: `--set PELLUCID_UI_DIR=C:\...`.
        #[cfg(debug_assertions)]
        if arg == "--set" {
            if let Some((name, value)) = args.next().as_deref().and_then(|a| a.split_once('=')) && (name.starts_with("PELLUCID_") || name.starts_with("WEBVIEW2_")) {
                // Hier läuft noch kein zweiter Thread.
                unsafe { std::env::set_var(name, value) }
            }
            continue;
        }
        if arg == "--data-dir" { dir = args.next().map(PathBuf::from) } else if arg == private::SWITCH { private = args.next() } else if arg == "--uninstall" { uninstall = true } else if !arg.starts_with("--") { urls.push(arg) }
    }
    let own_data = dir.is_some() || private.is_some();
    let dir = dir.unwrap_or_else(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(brand::ID));
    // Ab hier gilt nur noch der eigene Ordner des privaten Fensters. Sonst landete es im offenen normalen.
    let dir = if let Some(from) = private { private::enter(dir, from.parse().unwrap_or(0))? } else { dir };

    unsafe {
        if uninstall {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            update::uninstall(&dir);
            pellucid_pdf::host::uninstall();
            return Ok(());
        }
        // Ist dieser Datenordner schon offen, bekommt sein Fenster die Adresse. Andere Ordner laufen daneben.
        if single::hand_over(&dir, !own_data, &urls) { return Ok(()) }
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        if !private::on() && (update::offer(&dir, own_data, &urls) || !single::claim(&dir, !own_data, &urls) || update::attempt()) { return Ok(()) }
        window::register()?;
        browser::Browser::start(dir, urls, started)?;
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        ui_thread::uninstall();
        private::leave();
        update::after_quit();
    }
    Ok(())
}
