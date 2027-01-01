//! Der Programmordner: tauschen, beobachten, zurückdrehen.
//! Eine laufende exe lässt sich nicht überschreiben, aber umbenennen. Darum rückt die alte zur Seite und bleibt,
//! bis die neue ihr erstes Bild gezeigt hat. `update.json` im selben Ordner hält fest, was gerade läuft:
//! `current` (zuletzt eingesetzte Version), `trial` (neue Version auf Probe), `bad` (ist hier nicht gestartet).
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Child, Command},
    thread::sleep,
    time::{Duration, Instant},
};

use super::manifest::{self, Manifest, version};
use crate::brand::VERSION;

pub const EXE: &str = "pellucid.exe";
pub const NEW: &str = "pellucid.neu.exe";
pub const PART: &str = "pellucid.neu.part";
const OLD: &str = "pellucid.alt";
const FAILED: &str = "pellucid.fehler.exe";
pub const STAND: &str = "update.json";
/// So oft darf die neue Version ohne erstes Bild enden, dann kommt die alte zurück.
const TRIES: u64 = 2;
const FIRST_PICTURE: Duration = Duration::from_secs(90);

pub fn stand(dir: &Path) -> Value {
    fs::read(dir.join(STAND)).ok().and_then(|f| serde_json::from_slice(&f).ok()).unwrap_or(Value::Null)
}
pub fn set_stand(dir: &Path, value: &Value) -> std::io::Result<()> {
    let part = dir.join("update.part");
    fs::write(&part, value.to_string())?;
    fs::rename(part, dir.join(STAND))
}

/// Immer nur eine Instanz lädt oder tauscht. Die Sperre endet mit dem Griff, auch nach einem Absturz.
pub fn lock(dir: &Path, wait: Duration) -> Option<File> {
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;
    let begin = Instant::now();
    loop {
        let file = OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).custom_flags(DELETE_ON_CLOSE).open(dir.join("update.lock"));
        if let Ok(file) = file { return Some(file) }
        if begin.elapsed() >= wait { return None }
        sleep(Duration::from_millis(100));
    }
}

/// Hat eine andere Instanz (anderes Profil) schon eine neuere Version eingesetzt? Dann reicht ein Neustart.
pub fn already(dir: &Path) -> Option<manifest::Version> {
    version(stand(dir)["current"].as_str()?).filter(|v| *v > manifest::own_version())
}

/// Setzt die geladene Version ein. Danach startet jeder neue Aufruf die neue, dieser Prozess läuft weiter.
pub fn swap(dir: &Path, m: &Manifest) -> Result<(), &'static str> {
    let _lock = lock(dir, Duration::from_secs(3)).ok_or("folder")?;
    if already(dir).is_some_and(|v| v >= m.version) { return Ok(()) }
    if !m.fits(&dir.join(NEW)) {
        _ = fs::remove_file(dir.join(NEW));
        return Err("damaged");
    }
    let before = stand(dir);
    let old = free_name(dir);
    // Zuerst der Merker: Bricht es danach ab, fehlt der Datei nur ihr Bezug, umgekehrt fehlte der Rückweg.
    set_stand(dir, &json!({"current": m.name(), "trial": {"version": m.name(), "starts": 0, "previous": old}})).map_err(|_| "folder")?;
    replace(dir, NEW, &old).map_err(|_| {
        _ = set_stand(dir, &before);
        "folder"
    })
}

/// `new` wird zu `pellucid.exe`, die bisherige zu `old`. Geht nur beides oder nichts.
pub fn replace(dir: &Path, new: &str, old: &str) -> std::io::Result<()> {
    let exe = dir.join(EXE);
    let had = exe.exists();
    if had { fs::rename(&exe, dir.join(old))? }
    fs::rename(dir.join(new), &exe).inspect_err(|_| if had { _ = fs::rename(dir.join(old), &exe) })
}

/// Die vorige alte Datei kann noch laufen und bleibt dann liegen.
pub fn free_name(dir: &Path) -> String {
    let names = (0..).map(|n| if n == 0 { format!("{OLD}.exe") } else { format!("{OLD}{n}.exe") });
    names.into_iter().find(|name| { let file = dir.join(name); _ = fs::remove_file(&file); !file.exists() }).unwrap_or_default()
}

/// Vor dem ersten Fenster. `true`: Diese Version ist zweimal ohne Bild geblieben, die alte liegt wieder an ihrem Platz.
pub fn attempt(dir: &Path) -> bool {
    let mut stand = stand(dir);
    if stand["trial"]["version"] != VERSION { return false }
    let starts = stand["trial"]["starts"].as_u64().unwrap_or(0);
    if starts >= TRIES { return roll_back(dir) }
    stand["trial"]["starts"] = json!(starts + 1);
    _ = set_stand(dir, &stand);
    false
}

pub fn roll_back(dir: &Path) -> bool {
    let stand = stand(dir);
    let trial = &stand["trial"];
    let previous = trial["previous"].as_str().unwrap_or_default();
    let usable = previous.starts_with(OLD) && !previous.contains(['/', '\\', ':']) && dir.join(previous).is_file();
    if !usable { return false }
    _ = fs::remove_file(dir.join(FAILED));
    if replace(dir, previous, FAILED).is_err() { return false }
    _ = set_stand(dir, &json!({"bad": trial["version"]}));
    true
}

/// Das erste Bild ist da: Die Probe ist bestanden.
pub fn settled(dir: &Path) {
    let stand = stand(dir);
    let trial = &stand["trial"];
    // Eine andere Instanz hat gerade getauscht, ihre Probe läuft noch. Ohne alte Datei kam es nie zum Tausch.
    if !trial.is_null() && trial["version"] != VERSION && dir.join(trial["previous"].as_str().unwrap_or_default()).is_file() { return }
    let mut next = json!({"current": VERSION});
    if let Some(bad) = bad(dir) { next["bad"] = json!(bad) }
    if stand != next { _ = set_stand(dir, &next) }
}

/// Neuere Version, die hier nicht gestartet ist.
pub fn bad(dir: &Path) -> Option<String> {
    let name = stand(dir)["bad"].as_str()?.to_owned();
    (version(&name)? > manifest::own_version()).then_some(name)
}

/// Räumt weg, was der letzte Tausch übrig ließ. Was noch läuft, bleibt bis zum nächsten Mal.
pub fn tidy(dir: &Path) {
    if !stand(dir)["trial"].is_null() { return }
    let Some(_lock) = lock(dir, Duration::ZERO) else { return };
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == FAILED || name == PART || name.starts_with(OLD) && name.ends_with(".exe") { _ = fs::remove_file(entry.path()) }
    }
}

/// Startet das Programm und bleibt ohne Fenster dabei, solange es auf Probe läuft. So kommt die alte Version auch dann
/// zurück, wenn die neue gar nicht erst anläuft und sich darum nicht selbst helfen kann.
pub fn start_and_watch(exe: PathBuf, args: Vec<String>) {
    let dir = exe.parent().unwrap_or(Path::new("")).to_owned();
    let on_trial = || !stand(&dir)["trial"].is_null();
    let start = || Command::new(&exe).args(&args).spawn();
    if !on_trial() { _ = start(); return }
    for _ in 0..TRIES {
        match start() {
            Ok(child) => if watch(child, on_trial) { return },
            // Ein Virenscanner kann die neue Datei kurz festhalten.
            Err(_) => sleep(Duration::from_secs(1)),
        }
    }
    if on_trial() { roll_back(&dir); }
    _ = start();
}

/// `true`: Bild ist da, oder das Fenster wurde geordnet geschlossen.
fn watch(mut child: Child, on_trial: impl Fn() -> bool) -> bool {
    let begin = Instant::now();
    while begin.elapsed() < FIRST_PICTURE {
        if !on_trial() { return true }
        if let Ok(Some(code)) = child.try_wait() { return code.success() }
        sleep(Duration::from_millis(200));
    }
    _ = child.kill();
    _ = child.wait();
    false
}

#[cfg(test)]
mod tests {
    use super::{*, manifest::tests::manifest};

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pellucid-update-{name}-{}", std::process::id()));
        _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(EXE), "alt").unwrap();
        dir
    }
    fn exe(dir: &Path) -> String { fs::read_to_string(dir.join(EXE)).unwrap() }

    #[test]
    #[ignore = "braucht das signierte Vorgänger-Release und den lokalen Release-Bau"]
    fn upgrade_from_release() {
        let previous = PathBuf::from(std::env::var_os("PELLUCID_PREVIOUS_DIR").unwrap());
        let candidate = PathBuf::from(std::env::var_os("PELLUCID_CANDIDATE").unwrap());
        let key = manifest::unhex(include_str!("../../../../assets/update-key.pub")).unwrap();
        let old = manifest::open(&fs::read_to_string(previous.join("update.json")).unwrap(), &key).unwrap();
        assert!(old.version < manifest::own_version() && old.fits(&previous.join(EXE)));
        let next = manifest(manifest::own_version(), &fs::read(&candidate).unwrap());
        let dir = folder("upgrade");
        fs::copy(previous.join(EXE), dir.join(EXE)).unwrap();
        for fail in [true, false] {
            set_stand(&dir, &json!({"current": old.name()})).unwrap();
            fs::copy(&candidate, dir.join(NEW)).unwrap();
            swap(&dir, &next).unwrap();
            assert!(next.fits(&dir.join(EXE)));
            assert!(!attempt(&dir));
            if fail {
                assert!(!attempt(&dir) && attempt(&dir));
                assert!(old.fits(&dir.join(EXE)));
            } else {
                settled(&dir);
                assert_eq!(stand(&dir), json!({"current": VERSION}));
                assert!(next.fits(&dir.join(EXE)));
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn swaps_only_what_fits() {
        let dir = folder("tausch");
        let m = manifest([9, 0, 0], b"neu");
        fs::write(dir.join(NEW), "net").unwrap();
        assert_eq!(swap(&dir, &m), Err("damaged"));
        assert_eq!((exe(&dir).as_str(), dir.join(NEW).exists(), stand(&dir)), ("alt", false, Value::Null));
        fs::write(dir.join(NEW), "neu").unwrap();
        let held = lock(&dir, Duration::ZERO).unwrap();
        assert!(lock(&dir, Duration::ZERO).is_none());
        drop(held);
        assert_eq!(swap(&dir, &m), Ok(()));
        assert_eq!(exe(&dir), "neu");
        assert_eq!(already(&dir), Some([9, 0, 0]));
        // Die zweite Instanz findet den Tausch schon vor.
        assert_eq!(swap(&dir, &m), Ok(()));
        // Die laufende alte Version räumt der Probe nichts weg.
        settled(&dir);
        tidy(&dir);
        assert!(dir.join("pellucid.alt.exe").exists());
        assert!(roll_back(&dir));
        assert_eq!((exe(&dir).as_str(), stand(&dir)), ("alt", json!({"bad": "9.0.0"})));
        settled(&dir);
        assert_eq!(stand(&dir), json!({"current": VERSION, "bad": "9.0.0"}));
        tidy(&dir);
        assert!(!dir.join(FAILED).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn third_start_without_picture_goes_back() {
        let dir = folder("probe");
        fs::write(dir.join("pellucid.alt.exe"), "vorher").unwrap();
        set_stand(&dir, &json!({"current": VERSION, "trial": {"version": VERSION, "starts": 0, "previous": "pellucid.alt.exe"}})).unwrap();
        assert!(!attempt(&dir) && !attempt(&dir));
        assert_eq!(exe(&dir), "alt");
        assert!(attempt(&dir));
        assert_eq!(exe(&dir), "vorher");
        // Ein fremder Pfad im Merker führt nirgendwohin.
        set_stand(&dir, &json!({"trial": {"version": VERSION, "starts": 2, "previous": "..\\x.exe"}})).unwrap();
        assert!(!attempt(&dir));
        fs::remove_dir_all(dir).unwrap();
    }
}
