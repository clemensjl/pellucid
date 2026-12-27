//! Privates Fenster: dieselbe exe noch einmal, mit einem Datenordner, den es nur für dieses Fenster gibt.
//!
//! Pellucid kennt je Prozess genau ein Fenster, einen Speicher und eine Laufzeit. Ein eigener Prozess trennt darum
//! alles auf einmal, statt an jeder Stelle, die etwas merkt, an eine Ausnahme zu denken. Drei Schichten:
//! Webseiten laufen im InPrivate-Modus von WebView2 (Cookies und Cache nur im Speicher), Einstellungen und
//! Lesezeichen liegen in einer Datenbank im Speicher (`Store::open_private`), und was die Laufzeit trotzdem auf die
//! Platte legt, steht in `<Datenordner>/private/<Kennung>/` und wird gelöscht: beim Schließen, nach einem Absturz
//! vom Fenster, das es geöffnet hat, sonst beim nächsten Start.
use serde_json::Value;
use std::{
    fs::{self, File, OpenOptions},
    io,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows::{
    Win32::{
        Foundation::{CloseHandle, GENERIC_WRITE, HANDLE, HWND, WAIT_OBJECT_0},
        System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject},
        UI::WindowsAndMessaging::*,
    },
    core::PCWSTR,
};

use crate::{background, brand, browser::Browser, ui_thread, wide, window};

/// `--private <Fenster>`, zusammen mit `--data-dir <Ordner des normalen Pellucid>`.
pub const SWITCH: &str = "--private";
const FOLDER: &str = "private";

struct Private {
    /// Datenordner des normalen Pellucid.
    home: PathBuf,
    dir: PathBuf,
    /// Das Fenster, das dieses geöffnet hat. Es erfährt von neuen Lesezeichen.
    from: isize,
}
static THIS: OnceLock<Private> = OnceLock::new();
/// Solange sie offen ist, räumt niemand den Ordner weg. Windows schließt und löscht sie auch nach einem Absturz.
static LOCK: Mutex<Option<File>> = Mutex::new(None);
/// Browser-Prozess der Laufzeit, als Handle. Erst wenn er weg ist, lässt sich sein Ordner löschen.
static ENGINE: Mutex<Option<isize>> = Mutex::new(None);

pub fn on() -> bool { THIS.get().is_some() }
/// Datenordner, in dem Lesezeichen bleiben.
pub fn home() -> Option<&'static Path> { THIS.get().map(|p| p.home.as_path()) }

/// Vor dem ersten Fenster: macht diesen Prozess zu einem privaten und gibt seinen Datenordner.
pub fn enter(home: PathBuf, from: isize) -> io::Result<PathBuf> {
    let dir = claim(&home)?;
    // Websites, auf denen der Schutz aus ist, gelten auch hier. Der Rest folgt im Hintergrund, siehe `borrow_lists`.
    _ = fs::create_dir_all(dir.join("shield"));
    _ = fs::copy(home.join("shield/sites.json"), dir.join("shield/sites.json"));
    _ = THIS.set(Private { home, dir: dir.clone(), from });
    Ok(dir)
}

fn claim(home: &Path) -> io::Result<PathBuf> {
    const DELETE: u32 = 0x0001_0000;
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;
    let all = home.join(FOLDER);
    let mut tries = 0;
    loop {
        fs::create_dir_all(&all)?;
        let name = format!("{}-{:x}", std::process::id(), pellucid_store::now_ms());
        // Erst die Sperre, dann der Ordner: Einer ohne Sperre gehört niemandem mehr.
        let lock = OpenOptions::new().access_mode(GENERIC_WRITE.0 | DELETE).create_new(true).share_mode(0).custom_flags(DELETE_ON_CLOSE).open(all.join(format!("{name}.lock")));
        match lock {
            Ok(lock) => {
                let dir = all.join(name);
                fs::create_dir(&dir)?;
                *LOCK.lock().unwrap() = Some(lock);
                return Ok(dir);
            }
            // Zwischen den beiden Zeilen kann ein anderer den leeren Sammelordner weggeräumt haben.
            Err(e) if tries == 5 => return Err(e),
            Err(_) => tries += 1,
        }
    }
}

/// Löscht die Ordner privater Fenster, die es nicht mehr gibt. `false`: Einer hängt noch. Hintergrund-Thread.
pub fn sweep(home: &Path) -> bool {
    let all = home.join(FOLDER);
    let mut clean = true;
    for dir in fs::read_dir(&all).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
        let lock = dir.with_extension("lock");
        match OpenOptions::new().write(true).share_mode(0).open(&lock) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            // Gesperrt: Das Fenster ist offen.
            Err(_) => continue,
            // Nach einem Stromausfall bleibt sie liegen.
            Ok(_) => {}
        }
        if fs::remove_dir_all(&dir).is_err() { clean = false } else { _ = fs::remove_file(lock) }
    }
    // Klappt nur, wenn er leer ist.
    _ = fs::remove_dir(all);
    clean
}
fn sweep_until_clean(home: &Path) {
    for _ in 0..40 {
        if sweep(home) { return }
        std::thread::sleep(Duration::from_millis(500));
    }
}
/// Nach dem ersten Bild, damit der Start nichts davon merkt.
pub fn painted(b: &Browser) {
    let home = home().unwrap_or(&b.dir).to_owned();
    background(move || if home.join(FOLDER).exists() { sweep_until_clean(&home) });
}

/// Fertig übersetzte Filterlisten des normalen Pellucid. Ohne sie dauert es Sekunden, bis der Schutz wirkt.
pub fn borrow_lists() {
    let Some(p) = THIS.get() else { return };
    for file in fs::read_dir(p.home.join("shield")).into_iter().flatten().flatten() {
        let name = file.file_name();
        let wanted = name.to_str().is_some_and(|n| n == "state.json" || n.ends_with(".gz") || n.ends_with(".dat"));
        if wanted { _ = fs::copy(file.path(), p.dir.join("shield").join(name)) }
    }
}

/// Merkt sich den Prozess, auf den `leave` wartet.
pub fn engine(web: &ICoreWebView2) {
    if !on() { return }
    let mut id = 0;
    let process = unsafe { web.BrowserProcessId(&mut id).and_then(|_| OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, id)) };
    if let Ok(new) = process && let Some(old) = ENGINE.lock().unwrap().replace(new.0 as isize) { unsafe { _ = CloseHandle(HANDLE(old as _)) } }
}

/// Nach dem letzten Fenster: wartet auf das Ende der Laufzeit und löscht den Ordner.
pub fn leave() {
    let Some(p) = THIS.get() else { return };
    if let Some(process) = ENGINE.lock().unwrap().take() {
        let process = HANDLE(process as _);
        unsafe {
            // Hängt sie, hält sie ihre Dateien fest. Zu sichern hat sie nichts mehr.
            if WaitForSingleObject(process, 5000) != WAIT_OBJECT_0 { _ = TerminateProcess(process, 1) }
            _ = CloseHandle(process);
        }
    }
    let begin = Instant::now();
    while fs::remove_dir_all(&p.dir).is_err() && p.dir.exists() && begin.elapsed() < Duration::from_secs(10) { std::thread::sleep(Duration::from_millis(100)) }
    LOCK.lock().unwrap().take();
    _ = fs::remove_dir(p.home.join(FOLDER));
}

/// Öffnet ein weiteres privates Fenster.
/// Mit `url` öffnet es gleich diese Seite.
pub fn open(b: &Browser, url: Option<String>) {
    let (home, from) = THIS.get().map_or_else(|| (b.dir.clone(), b.hwnd.0 as isize), |p| (p.home.clone(), p.from));
    let (german, owner) = (b.german(), b.hwnd.0 as isize);
    background(move || {
        let begin = Instant::now();
        let ended = std::env::current_exe().and_then(|exe| {
            let mut child = std::process::Command::new(exe).arg("--data-dir").arg(&home).args([SWITCH, &from.to_string()]).args(passed_on()).args(url).spawn()?;
            // Das neue Fenster darf nach vorn, auch wenn dieses gerade vorn ist.
            unsafe { _ = AllowSetForegroundWindow(child.id()) };
            child.wait()
        });
        // Auch nach einem Absturz ist der Ordner so nach Sekunden weg.
        sweep_until_clean(&home);
        if ended.is_ok_and(|s| s.success()) || begin.elapsed() > Duration::from_secs(5) { return }
        let text = wide(if german { "Das private Fenster konnte nicht starten. Vielleicht ist kein Platz mehr auf der Festplatte." } else { "The private window could not start. The disk may be full." });
        let title = wide(brand::NAME);
        unsafe { MessageBoxW(Some(HWND(owner as _)), PCWSTR(text.as_ptr()), PCWSTR(title.as_ptr()), MB_ICONWARNING) };
    });
}
/// Schalter für Testfenster gelten auch im privaten.
fn passed_on() -> Vec<String> { std::env::args().filter(|a| a == "--timing").collect() }

/// Was es hier nicht gibt: KI, Erweiterungen, Updates und Übernahme gehören zum normalen Fenster.
pub fn refuses(cmd: &str, args: &Value) -> bool {
    on() && (["ai.", "ext.", "update.", "import."].iter().any(|p| cmd.starts_with(p)) || cmd == "settings.set" && ["variant", "ai", "auto_update"].iter().any(|k| args["key"] == *k))
}

/// Lesezeichen bleiben: Eine Änderung geht auch in den Datenordner des normalen Pellucid. Hintergrund-Thread.
pub fn share_bookmark(args: &Value) -> Result<(), String> {
    let Some(p) = THIS.get() else { return Ok(()) };
    pellucid_store::share_bookmark(&p.home, args)?;
    let from = HWND(p.from as _);
    if window::is_main(from) { unsafe { _ = PostMessageW(Some(from), ui_thread::WM_BOOKMARKS, Default::default(), Default::default()) } }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_abandoned_folders_go() {
        let home = std::env::temp_dir().join(format!("pellucid-privat-{}", std::process::id()));
        _ = fs::remove_dir_all(&home);
        let open = claim(&home).unwrap();
        fs::write(open.join("a"), "x").unwrap();
        // Nach einem Absturz ist die Sperre weg, nach einem Stromausfall liegt sie noch da.
        for (name, lock) in [("1-a", false), ("2-b", true)] {
            fs::create_dir_all(home.join("private").join(name).join("web")).unwrap();
            if lock { fs::write(home.join(format!("private/{name}.lock")), "").unwrap() }
        }
        assert!(sweep(&home));
        assert!(open.join("a").exists());
        assert_eq!(fs::read_dir(home.join("private")).unwrap().count(), 2);
        LOCK.lock().unwrap().take();
        assert!(sweep(&home));
        assert!(!home.join("private").exists());
        _ = fs::remove_dir_all(home);
    }
}
