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

#[derive(Default, PartialEq, Debug)]
struct Start { urls: Vec<String>, dir: Option<PathBuf>, uninstall: bool, private: Option<isize>, safe: bool }

impl Start {
    /// Nimmt nur an, was eine Adresse oder Datei ist. Alles andere fiele als Suche an die Suchmaschine, auch der Wert
    /// eines Schalters, den diese Version nicht kennt.
    fn read(args: impl IntoIterator<Item = String>) -> Self {
        let (mut start, mut args, mut value) = (Self::default(), args.into_iter().peekable(), false);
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
            // Hinter einem fremden Schalter zählt nur, was unverkennbar eine Adresse ist, nicht schon `name=wert.at`.
            let after = std::mem::take(&mut value);
            match arg.as_str() {
                "--data-dir" => start.dir = args.next().map(PathBuf::from),
                "--uninstall" => start.uninstall = true,
                // Die Nummer des normalen Fensters gibt nur Pellucid selbst mit, in einer Verknüpfung fehlt sie.
                private::SWITCH => start.private = Some(args.next_if(|a| a.parse::<isize>().is_ok()).and_then(|a| a.parse().ok()).unwrap_or(0)),
                "--safe-mode" => start.safe = true,
                "--timing" | "--updated" => {}
                _ if arg.starts_with('-') => value = !arg.contains('='),
                _ => if browser::is_address(&arg, after) { start.urls.push(arg) },
            }
        }
        start
    }
}

/// WinGet darf beim Upgrade den Paketordner ersetzen. Ein selbst entpacktes ZIP bleibt portabel.
fn portable_profile(exe: &std::path::Path) -> Option<PathBuf> {
    if !exe.file_name()?.eq_ignore_ascii_case("pellucid-portable.exe") { return None }
    let dir = exe.parent()?;
    let managed = dir.ancestors().any(|folder| {
        folder.ends_with(r"WinGet\Packages") || folder.file_name().is_some_and(|name| {
            let name = name.to_string_lossy().to_ascii_lowercase();
            name == "clemensjl.pellucid.portable" || name.starts_with("clemensjl.pellucid.portable_")
        })
    });
    if managed && let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return Some(PathBuf::from(local).join(r"Pellucid-WinGet\Profile"))
    }
    Some(dir.join("Profile"))
}

static SAFE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
fn safe_mode() -> bool { SAFE.get().copied().unwrap_or(false) }

fn main() -> windows::core::Result<()> {
    let started = std::time::Instant::now();
    // Der abgesicherte Prozess für PDFs. Er ist diese exe, macht aber nichts von dem, was hier folgt.
    if std::env::args().nth(1).as_deref() == Some(pellucid_pdf::worker::SWITCH) {
        pellucid_pdf::worker::run(&std::env::args().skip(2).collect::<Vec<_>>());
        return Ok(());
    }
    let Start { urls, dir, uninstall, private, safe } = Start::read(std::env::args().skip(1));
    _ = SAFE.set(safe);
    let dir = dir.or_else(|| std::env::current_exe().ok().and_then(|exe| portable_profile(&exe)));
    let usual = dir.is_none();
    let own_data = !usual || private.is_some();
    let dir = dir.unwrap_or_else(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(brand::ID));
    // Ab hier gilt nur noch der eigene Ordner des privaten Fensters. Sonst landete es im offenen normalen.
    let dir = if let Some(from) = private {
        let from = if from != 0 { from } else { single::running(&dir, usual).map_or(0, |h| h.0 as isize) };
        private::enter(dir, from)?
    } else { dir };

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_is_separate() {
        let exe = PathBuf::from(r"D:\Browser Test\Pellucid-Portable.EXE");
        assert_eq!(portable_profile(&exe), Some(PathBuf::from(r"D:\Browser Test\Profile")));
        assert!(portable_profile(&exe.with_file_name("pellucid.exe")).is_none());
        let expected = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join(r"Pellucid-WinGet\Profile");
        for dir in [r"D:\Tools\clemensjl.Pellucid.Portable_winget", r"C:\Program Files\WinGet\Packages\package"] {
            assert_eq!(portable_profile(&PathBuf::from(dir).join("pellucid-portable.exe")).as_ref(), Some(&expected));
        }
    }

    #[test]
    fn only_addresses_and_files_open() {
        let read = |all: &[&str]| Start::read(all.iter().map(|s| s.to_string()));
        assert!(read(&["--data-dir", "test", "--safe-mode"]).safe);
        assert!(!read(&["--data-dir", "--safe-mode"]).safe);
        for good in ["https://a.example/?q=--x", "orf.at", "localhost:3000", r"C:\Alte Seiten\a.html", r"\\nas\a.pdf", "pellucid:settings"] {
            assert_eq!(read(&["--timing", good]).urls, [good]);
        }
        for none in [&["--fremd"][..], &["--fremd=1"], &["-x"], &["--fremd", "NAME=--port=1"], &["--fremd", "name=wert.at"], &["geheime notiz"], &[""]] {
            assert_eq!(read(none), Start::default(), "{none:?}");
        }
        assert_eq!(read(&["--single-argument", "https://a.example/"]).urls, ["https://a.example/"]);
        assert_eq!(read(&["--fremd=1", "orf.at"]).urls, ["orf.at"]);
        // So startet das private Fenster. Verlöre es den Schalter, ginge ein normales auf.
        let hidden = read(&["--data-dir", "D:\\x", private::SWITCH, "4711", "https://a.example/"]);
        assert_eq!((hidden.private, hidden.dir, hidden.urls), (Some(4711), Some("D:\\x".into()), vec!["https://a.example/".into()]));
        // Von Hand oder in einer Verknüpfung, ohne Nummer.
        let by_hand = |rest: &[&str]| { let s = read(&[&[private::SWITCH], rest].concat()); (s.private, s.dir, s.urls) };
        assert_eq!(by_hand(&[]), (Some(0), None, vec![]));
        assert_eq!(by_hand(&["https://a.example/"]), (Some(0), None, vec!["https://a.example/".into()]));
        assert_eq!(by_hand(&["--data-dir", "D:\\x", "a.at"]), (Some(0), Some("D:\\x".into()), vec!["a.at".into()]));
        assert_eq!(read(&["https://a.example/", private::SWITCH]).private, Some(0));
        let all = read(&["--data-dir", "D:\\x", "a.at", "--uninstall", "b.at"]);
        assert_eq!((all.dir, all.uninstall, all.urls), (Some("D:\\x".into()), true, vec!["a.at".into(), "b.at".into()]));
    }
}
