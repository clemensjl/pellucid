//! Ein Datenordner gehört immer zu genau einem Fenster. Zwei Prozesse darauf schrieben sich Sitzung und Datenbank kaputt.
//! Wer den Ordner hat, hält darin `lock` offen und schreibt die Nummer seines Fensters hinein. Die Sperre endet mit dem Prozess, auch nach einem Absturz.
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, Write},
    os::windows::fs::OpenOptionsExt,
    path::Path,
    sync::Mutex,
    thread::sleep,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{ERROR_SHARING_VIOLATION, HWND, LPARAM, WPARAM},
    System::DataExchange::COPYDATASTRUCT,
    UI::WindowsAndMessaging::*,
};

use crate::{brand, browser, update, wide, window};

const NAME: &str = "lock";
const SHARE_READ: u32 = 1;
const SHARE_ALL: u32 = 7;
/// Ein Pellucid, das gerade endet, schreibt noch. Eines, das gerade startet, hat gleich ein Fenster.
const PATIENCE: Duration = Duration::from_secs(30);

static HELD: Mutex<Option<File>> = Mutex::new(None);

/// `None`: Ein anderer Prozess hat den Ordner. Andere Fehler meldet später die Datenbank.
fn lock(dir: &Path) -> Option<Option<File>> {
    _ = fs::create_dir_all(dir);
    match OpenOptions::new().write(true).create(true).truncate(true).share_mode(SHARE_READ).open(dir.join(NAME)) {
        Ok(file) => Some(Some(file)),
        Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32) => None,
        Err(_) => Some(None),
    }
}

/// Nummer des Fensters, das der Besitzer hineingeschrieben hat. Nach seinem Ende bleibt sie stehen, darum prüft der Aufrufer sie.
fn noted(dir: &Path) -> Option<isize> {
    let mut text = String::new();
    OpenOptions::new().read(true).share_mode(SHARE_ALL).open(dir.join(NAME)).ok()?.take(32).read_to_string(&mut text).ok()?;
    text.parse().ok()
}

/// Das offene Fenster zu diesem Ordner.
pub fn running(dir: &Path, usual: bool) -> Option<HWND> {
    let all = window::all();
    if all.is_empty() { return None }
    // Eine alte Nummer kann Windows inzwischen neu vergeben haben. Nur eine gesperrte Datei ist aktuell.
    let own = if lock(dir).is_none() { noted(dir) } else { None };
    own.and_then(|n| all.iter().copied().find(|h| h.0 as isize == n))
        // In Vorabversionen gab es die Sperre nicht. Läuft so eine Version noch, bekommt sie die Adresse wie bisher. Ein privates Fenster bekommt nie eine.
        .or_else(|| all.into_iter().find(|h| usual && !update::restarted() && !window::marked(*h) && window::is_main(*h)))
}

/// `false`: Das Fenster ging inzwischen zu.
fn send(hwnd: HWND, urls: &[String]) -> bool {
    let nothing = [String::new()];
    unsafe {
        _ = AllowSetForegroundWindow(ASFW_ANY);
        for url in if urls.is_empty() { &nothing } else { urls } {
            let data = COPYDATASTRUCT { dwData: window::OPEN_URL, cbData: url.len() as u32, lpData: url.as_ptr() as _ };
            let taken = SendMessageW(hwnd, WM_COPYDATA, Some(WPARAM(0)), Some(LPARAM(&data as *const _ as isize)));
            if taken.0 == 0 && !IsWindow(Some(hwnd)).as_bool() { return false }
        }
    }
    true
}

/// Ist zu diesem Ordner schon ein Fenster offen, bekommt es die Adressen. `usual`: der gewöhnliche Ordner, nicht `--data-dir`.
pub fn hand_over(dir: &Path, usual: bool, urls: &[String]) -> bool {
    running(dir, usual).is_some_and(|hwnd| send(hwnd, urls))
}

/// Nimmt den Ordner in Besitz. `false`: Er gehört einem anderen Prozess, der die Adressen bekommen hat.
pub fn claim(dir: &Path, usual: bool, urls: &[String]) -> bool {
    let begin = Instant::now();
    loop {
        if let Some(file) = lock(dir) {
            if let Ok(mut held) = HELD.lock() { *held = file }
            return true;
        }
        if hand_over(dir, usual, urls) { return false }
        if begin.elapsed() > PATIENCE { break }
        sleep(Duration::from_millis(30));
    }
    let text = if browser::language().starts_with("de") { "Pellucid läuft schon, zeigt aber kein Fenster. Versuch es gleich noch einmal. Hilft das nicht, starte Windows neu." }
        else { "Pellucid is already running, but no window is open. Try again in a moment. If that doesn’t help, restart Windows." };
    let (text, title) = (wide(text), wide(brand::NAME));
    unsafe { MessageBoxW(None, windows::core::PCWSTR(text.as_ptr()), windows::core::PCWSTR(title.as_ptr()), MB_ICONINFORMATION) };
    false
}

/// Das Fenster steht. Ab jetzt finden es weitere Starts.
pub fn opened(hwnd: HWND) {
    window::mark(hwnd);
    let Ok(mut held) = HELD.lock() else { return };
    let Some(file) = held.as_mut() else { return };
    _ = file.rewind().and_then(|_| write!(file, "{}", hwnd.0 as isize));
}

/// Nach dem Ende des Fensters, bevor eine neue Version denselben Ordner öffnet.
pub fn release() {
    if let Ok(mut held) = HELD.lock() { *held = None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_has_one_owner() {
        let base = std::env::temp_dir().join(format!("pellucid-einzeln-{}", std::process::id()));
        let (dir, other) = (base.join("Daten"), base.join("Andere"));
        let mut first = lock(&dir).unwrap().unwrap();
        assert_eq!(noted(&dir), None);
        write!(first, "4711").unwrap();
        assert_eq!(noted(&dir), Some(4711));
        // Derselbe Ordner, anders geschrieben.
        for same in [base.join("Daten\\"), base.join("Andere\\..\\DATEN")] {
            fs::create_dir_all(&other).unwrap();
            assert!(lock(&same).is_none(), "{same:?}");
        }
        assert!(lock(&other).is_some());
        drop(first);
        assert!(lock(&dir).unwrap().is_some());
        // Was der vorige hineingeschrieben hat, gilt nicht mehr.
        assert_eq!(noted(&dir), None);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn only_one_of_many_at_once() {
        let dir = std::env::temp_dir().join(format!("pellucid-gleichzeitig-{}", std::process::id()));
        let gate = std::sync::Barrier::new(16);
        let got = std::thread::scope(|s| {
            let all: Vec<_> = (0..16).map(|_| s.spawn(|| { gate.wait(); lock(&dir) })).collect();
            all.into_iter().filter_map(|t| t.join().unwrap()).map(Option::unwrap).collect::<Vec<_>>()
        });
        assert_eq!(got.len(), 1);
        drop(got);
        fs::remove_dir_all(dir).unwrap();
    }
}
