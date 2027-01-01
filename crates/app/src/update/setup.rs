//! Einrichten und Entfernen ohne eigenen Installer: Die heruntergeladene exe legt sich selbst in den Programmordner.
//! Alles nur für diesen Benutzer, nichts braucht Administratorrechte.
use serde_json::json;
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS, HWND, LPARAM, WPARAM},
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile},
            LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW},
            Registry::*,
            Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
        },
        UI::{Controls::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{BOOL, HRESULT, Interface, PCWSTR, PWSTR, s, w},
};

use super::{Place, inside, manifest, program::{self, EXE, NEW}};
use crate::{brand, browser, page, wide, window};

const UNINSTALL: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
/// Gehört zur exe dazu, wenn jemand sie weitergibt.
const PAPERS: [(&str, &str); 4] = [
    ("LICENSE", include_str!("../../../../LICENSE")),
    ("NOTICE", include_str!("../../../../assets/lists/NOTICE")),
    ("LICENSE-GPL-3.0.txt", include_str!("../../../../assets/lists/LICENSE-GPL-3.0.txt")),
    ("LICENSE-CC-BY-SA-3.0.txt", include_str!("../../../../assets/lists/LICENSE-CC-BY-SA-3.0.txt")),
];

fn pick<'a>(de: &'a str, en: &'a str) -> &'a str { if browser::language().starts_with("de") { de } else { en } }

// ---- Einrichten

/// Bietet beim ersten Start von außerhalb des Programmordners an, sich einzurichten.
/// `true`: Dieser Prozess ist fertig, das eingerichtete Pellucid läuft oder der Mensch hat abgebrochen.
pub fn offer(place: &Place, data: &Path, urls: &[String]) -> bool {
    if inside(place) || from_target_folder() && !place.test { return false }
    let exe = place.dir.join(EXE);
    let there = exe.is_file();
    let found = installed_version(place).and_then(|v| manifest::version(&v));
    let declined = data.join("ohne-einrichten");
    if there && found.is_some_and(|v| v >= manifest::own_version()) { return open(place, data, urls) }
    if !there && declined.exists() { return false }

    let version = brand::VERSION;
    let (title, text, yes) = if there {
        (pick("Pellucid aktualisieren?", "Update Pellucid?").to_owned(),
         pick("Auf diesem PC ist schon ein älteres Pellucid eingerichtet. Deine Tabs, Lesezeichen und Einstellungen bleiben.", "An older version of Pellucid is installed on this PC. You’ll keep your tabs, bookmarks, and settings.").to_owned(),
         format!("{} {version}\n{}", pick("Aktualisieren auf", "Update to"), pick("Ersetzt das eingerichtete Pellucid.", "Replaces the installed version.")))
    } else {
        (pick("Pellucid auf diesem PC einrichten?", "Install Pellucid on this PC?").to_owned(),
         pick("Dafür braucht es kein Administratorkennwort. Entfernen kannst du es jederzeit unter „Installierte Apps“.", "You don’t need an administrator password. You can uninstall it any time under “Installed apps”.").to_owned(),
         pick("Einrichten\nMit Eintrag im Startmenü. Updates kommen von selbst, du bestätigst sie mit einem Klick.", "Install\nAdds Pellucid to the Start menu. Updates download automatically and install when you click.").to_owned())
    };
    let no = pick("Nur ausprobieren\nStartet ohne Einrichten. Updates lädst du dann selbst herunter.", "Try without installing\nYou’ll need to download updates yourself.");
    match ask(&title, &text, &[&yes, no], None) {
        Ok(Some((0, _))) => match install(place) {
            Ok(()) => open(place, data, urls),
            Err(why) => { failed(&why); false }
        },
        Ok(Some(_)) => {
            _ = fs::create_dir_all(data);
            _ = fs::write(declined, "");
            false
        }
        Ok(None) => true,
        // Ohne Dialog lieber ein Browser als gar nichts.
        Err(_) => false,
    }
}

/// Selbst gebaut und aus `target` gestartet: Dort liegt neben der exe der Ordner `deps`.
fn from_target_folder() -> bool {
    std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("deps").is_dir())).unwrap_or(true)
}

fn open(place: &Place, data: &Path, urls: &[String]) -> bool {
    let mut start = Command::new(place.dir.join(EXE));
    if place.test { start.arg("--data-dir").arg(data); }
    start.args(urls).spawn().is_ok()
}

/// Kopiert die laufende exe in den Programmordner und meldet sie bei Windows an.
pub fn install(place: &Place) -> Result<(), String> {
    let why = |e: std::io::Error| e.to_string();
    let dir = &place.dir;
    // Nur vorwärts, auch hier.
    let newer = installed_version(place).and_then(|v| manifest::version(&v)).is_some_and(|v| v > manifest::own_version());
    if newer && dir.join(EXE).is_file() { return Ok(()) }
    fs::create_dir_all(dir).map_err(why)?;
    let _lock = program::lock(dir, Duration::from_secs(3)).ok_or(pick("Der Programmordner ist gerade belegt.", "The program folder is in use."))?;
    // Lesen und schreiben statt kopieren: Sonst nähme die Kopie die Herkunftsmarke aus dem Internet mit und Windows fragte noch einmal.
    fs::write(dir.join(NEW), fs::read(std::env::current_exe().map_err(why)?).map_err(why)?).map_err(why)?;
    program::replace(dir, NEW, &program::free_name(dir)).map_err(why)?;
    program::set_stand(dir, &json!({"current": brand::VERSION})).map_err(why)?;
    for (name, text) in PAPERS { fs::write(dir.join(name), text).map_err(why)? }
    let exe = dir.join(EXE);
    shortcut(&exe, &menu_entry(place).ok_or(pick("Startmenü", "Couldn’t find the Start menu folder."))?).map_err(|e| e.message())?;
    register(place)?;
    if !place.test { page::moved(&exe) }
    Ok(())
}

fn menu_entry(place: &Place) -> Option<PathBuf> {
    let file = format!("{}.lnk", brand::NAME);
    if place.test { return Some(place.dir.join(file)) }
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None).ok()?;
        let folder = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as _));
        Some(PathBuf::from(folder?).join(file))
    }
}

fn shortcut(exe: &Path, link: &Path) -> windows::core::Result<()> {
    let (target, folder, file) = (wide(&exe.to_string_lossy()), wide(&exe.parent().unwrap_or(exe).to_string_lossy()), wide(&link.to_string_lossy()));
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shell.SetPath(PCWSTR(target.as_ptr()))?;
        shell.SetWorkingDirectory(PCWSTR(folder.as_ptr()))?;
        shell.cast::<IPersistFile>()?.Save(PCWSTR(file.as_ptr()), true)
    }
}

// ---- Eintrag unter „Installierte Apps“

fn entry(place: &Place) -> String { format!("{UNINSTALL}\\{}", place.id) }

fn installed_version(place: &Place) -> Option<String> {
    let (key, mut buffer, mut size) = (wide(&entry(place)), [0u16; 64], 128);
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), w!("DisplayVersion"), RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr() as _), Some(&mut size)) };
    (found == ERROR_SUCCESS).then(|| String::from_utf16_lossy(buffer.split(|c| *c == 0).next().unwrap_or_default()))
}

/// Nach jedem Update steht dort wieder die richtige Version. Fehlt der Eintrag, etwa nach `tools/installieren.ps1`, entsteht er.
pub fn refresh(place: &Place) {
    if installed_version(place).as_deref() != Some(brand::VERSION) { _ = register(place) }
}

fn register(place: &Place) -> Result<(), String> {
    let exe = place.dir.join(EXE);
    let size = fs::metadata(&exe).map_or(0, |m| m.len() / 1024) as u32;
    let exe = exe.to_string_lossy();
    let key = wide(&entry(place));
    let texts = [
        ("DisplayName", brand::NAME.to_owned()), ("DisplayVersion", brand::VERSION.to_owned()), ("Publisher", brand::NAME.to_owned()),
        ("DisplayIcon", format!("{exe},0")), ("InstallLocation", place.dir.to_string_lossy().into_owned()),
        ("UninstallString", format!("\"{exe}\" --uninstall")), ("URLInfoAbout", brand::HOME.to_owned()),
    ];
    for (name, text) in texts {
        let (name, text) = (wide(name), wide(&text));
        let done = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), REG_SZ.0, Some(text.as_ptr() as _), text.len() as u32 * 2) };
        if done != ERROR_SUCCESS { return Err(format!("{} {}", pick("Windows", "Windows error"), done.0)) }
    }
    for (name, number) in [("EstimatedSize", size), ("NoModify", 1), ("NoRepair", 1)] {
        let name = wide(name);
        _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), REG_DWORD.0, Some(&number as *const u32 as _), 4) };
    }
    Ok(())
}

// ---- Entfernen

/// `pellucid.exe --uninstall`, aufgerufen von Windows.
pub fn uninstall(place: &Place, data: &Path) {
    if !inside(place) { return }
    let question = ask(
        pick("Pellucid entfernen?", "Uninstall Pellucid?"),
        pick("Löscht das Programm und seinen Eintrag im Startmenü. Ist Pellucid noch offen, wird es dafür geschlossen.", "This deletes the app and its Start menu entry. If Pellucid is open, it will be closed."),
        &[pick("Entfernen", "Uninstall"), pick("Behalten", "Cancel")],
        Some(pick("Auch meine Daten endgültig löschen: Lesezeichen, Verlauf, Anmeldungen, Einstellungen und KI-Schlüssel", "Also permanently delete my data: bookmarks, history, sign-ins, settings, and AI keys")),
    );
    let Ok(Some((0, wipe))) = question else { return };
    if !close_windows(&place.dir) {
        return failed(pick("Pellucid läuft noch. Beende es und versuch es dann noch einmal.", "Pellucid is still running. Close it, then try again."));
    }

    let (left, last) = remove(place, data, wipe);

    let (title, text) = if left {
        (pick("Pellucid ist entfernt, ein Teil der Daten nicht", "Pellucid was uninstalled, but some data remains"),
         format!("{}\n{}", pick("Windows hält noch Dateien fest. Lösch diesen Ordner nach einem Neustart selbst:", "Some files are still in use. Restart your PC, then delete this folder yourself:"), data.display()))
    } else if wipe {
        (pick("Pellucid und deine Daten sind entfernt", "Pellucid and your data were removed"), String::new())
    } else {
        (pick("Pellucid ist entfernt", "Pellucid was uninstalled"), format!("{}\n{}", pick("Deine Daten liegen weiter hier:", "Your data is still here:"), data.display()))
    };
    _ = ask(title, &text, &[pick("Schließen", "Close")], None);

    const NO_WINDOW: u32 = 0x0800_0000;
    _ = Command::new("cmd.exe").raw_arg("/d /c ping -n 3 127.0.0.1 >nul & del /f /q \"%PELLUCID_REST%\" & rd \"%PELLUCID_ORDNER%\"")
        .env("PELLUCID_REST", last).env("PELLUCID_ORDNER", &place.dir).current_dir(std::env::temp_dir()).creation_flags(NO_WINDOW).spawn();
}

/// Räumt alles weg, was das Einrichten angelegt hat. Zurück: ob Daten liegen blieben, und die exe, die erst später gehen kann.
fn remove(place: &Place, data: &Path, wipe: bool) -> (bool, PathBuf) {
    let mut left = wipe && !remove_data(data);
    if !place.test {
        page::unregister();
        if wipe { left |= pellucid_ai::providers::forget_all().is_err() }
    }
    if let Some(link) = menu_entry(place) { _ = fs::remove_file(link) }
    let key = wide(&entry(place));
    unsafe { _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr())) };
    // Zuerst der Merker: Solange dort eine Probe steht, lässt `tidy` die alte Version liegen.
    _ = fs::remove_file(place.dir.join(program::STAND));
    program::tidy(&place.dir);
    for name in PAPERS.iter().map(|p| p.0).chain([NEW]) { _ = fs::remove_file(place.dir.join(name)) }

    // Sich selbst kann ein laufendes Programm nicht löschen, aber beiseitelegen. Den Rest erledigt cmd, sobald es beendet ist.
    let away = std::env::temp_dir().join(format!("pellucid-entfernt-{}.exe", std::process::id()));
    let exe = place.dir.join(EXE);
    let last = if fs::rename(&exe, &away).is_ok() { away } else { exe };
    _ = fs::remove_dir(&place.dir);
    (left, last)
}

/// WebView2 gibt seine Dateien erst kurz nach dem Fenster frei.
fn remove_data(data: &Path) -> bool {
    // Nur ein Ordner, den Pellucid angelegt hat.
    if !data.join("state.db").is_file() { return !data.exists() }
    let begin = Instant::now();
    loop {
        if fs::remove_dir_all(data).is_ok() || !data.exists() { return true }
        if begin.elapsed() > Duration::from_secs(15) { return false }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Bittet alle Fenster aus diesem Programmordner zu schließen. Laufende Downloads fragen dort selbst nach.
fn close_windows(dir: &Path) -> bool {
    let open = || window::all().into_iter().filter(|h| program_of(*h).is_some_and(|p| p.parent().is_some_and(|d| super::same(d, dir)))).collect::<Vec<_>>();
    for hwnd in open() { unsafe { _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) } }
    let begin = Instant::now();
    while !open().is_empty() {
        if begin.elapsed() > Duration::from_secs(20) { return false }
        std::thread::sleep(Duration::from_millis(200));
    }
    true
}

fn program_of(hwnd: HWND) -> Option<PathBuf> {
    let (mut pid, mut buffer, mut size) = (0, [0u16; 1024], 1024);
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let found = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut size);
        _ = CloseHandle(process);
        found.ok()?;
    }
    Some(String::from_utf16_lossy(buffer.get(..size as usize)?).into())
}

// ---- Dialog von Windows, vor dem ersten eigenen Fenster

fn failed(why: &str) { _ = ask(pick("Das hat nicht geklappt", "That didn’t work"), why, &[pick("Schließen", "Close")], None); }

/// Nummer des gedrückten Knopfs und ob das Kästchen angekreuzt ist. `None`: abgebrochen.
/// Bei mehreren Zeilen im Knopf erklärt die zweite den ersten Satz.
fn ask(title: &str, text: &str, buttons: &[&str], check: Option<&str>) -> windows::core::Result<Option<(usize, bool)>> {
    type Show = unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut BOOL) -> HRESULT;
    const FIRST: i32 = 100;
    let (caption, title, text, check) = (wide(brand::NAME), wide(title), wide(text), check.map(wide));
    let labels: Vec<_> = buttons.iter().map(|b| wide(b)).collect();
    let list: Vec<_> = labels.iter().zip(FIRST..).map(|(l, id)| TASKDIALOG_BUTTON { nButtonID: id, pszButtonText: PCWSTR(l.as_ptr()) }).collect();
    let mut flags = TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT;
    if buttons.iter().any(|b| b.contains('\n')) { flags = TDF_ALLOW_DIALOG_CANCELLATION | TDF_USE_COMMAND_LINKS }
    let (mut pressed, mut ticked) = (0, BOOL(0));
    unsafe {
        // Erst hier geladen, damit kein gewöhnlicher Start dafür zahlt.
        let library = LoadLibraryW(w!("comctl32.dll"))?;
        let show = GetProcAddress(library, s!("TaskDialogIndirect")).ok_or_else(windows::core::Error::from_thread)?;
        let show: Show = std::mem::transmute(show);
        let config = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            hInstance: GetModuleHandleW(None)?.into(),
            dwFlags: flags,
            pszWindowTitle: PCWSTR(caption.as_ptr()),
            // Das Programmsymbol, Nummer 1 aus build.rs.
            Anonymous1: TASKDIALOGCONFIG_0 { pszMainIcon: PCWSTR(1 as _) },
            pszMainInstruction: PCWSTR(title.as_ptr()),
            pszContent: PCWSTR(text.as_ptr()),
            cButtons: list.len() as u32,
            pButtons: list.as_ptr(),
            // Bei Endgültigem ist die harmlose Antwort vorgewählt.
            nDefaultButton: if check.is_some() { FIRST + 1 } else { FIRST },
            pszVerificationText: check.as_ref().map_or(PCWSTR::null(), |c| PCWSTR(c.as_ptr())),
            ..Default::default()
        };
        show(&config, &mut pressed, std::ptr::null_mut(), &mut ticked).ok()?;
    }
    Ok(usize::try_from(pressed - FIRST).ok().filter(|i| *i < buttons.len()).map(|i| (i, ticked.as_bool())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_and_removes_only_its_own() {
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
        let base = std::env::temp_dir().join(format!("pellucid-entfernen-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        let (dir, data) = (base.join("Programm"), base.join("Daten"));
        let place = Place { base: String::new(), key: [0; 32], dir: dir.clone(), id: "PellucidTestEntfernen", test: true };
        // Echter Installationsweg, mit eigener Verknüpfung im Testordner und eigenem Registrierungsschlüssel.
        let install_test = || {
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
            let result = install(&place);
            unsafe { CoUninitialize() }
            result.unwrap();
            assert!(dir.join(EXE).is_file() && menu_entry(&place).unwrap().is_file());
            assert!(PAPERS.iter().all(|(name, _)| dir.join(name).is_file()));
            assert_eq!(program::stand(&dir)["current"], brand::VERSION);
            assert_eq!(installed_version(&place).as_deref(), Some(brand::VERSION));
        };
        install_test();
        fs::create_dir_all(data.join("web")).unwrap();
        fs::write(data.join("state.db"), "").unwrap();

        // Ohne Häkchen bleiben die Daten, und eine fremde Datei im Ordner auch.
        fs::write(dir.join("fremd.txt"), "").unwrap();
        let (left, last) = remove(&place, &data, false);
        assert!(!left && last.is_file() && data.join("state.db").is_file());
        assert_eq!(fs::read_dir(&dir).unwrap().flatten().map(|f| f.file_name()).collect::<Vec<_>>(), ["fremd.txt"]);
        assert_eq!(installed_version(&place), None);
        fs::remove_file(last).unwrap();
        fs::remove_file(dir.join("fremd.txt")).unwrap();

        install_test();
        // Mitten in der Probe einer neuen Version entfernt: Auch dann bleibt keine alte liegen.
        for name in [NEW, "pellucid.alt.exe"] { fs::write(dir.join(name), "{}").unwrap() }
        program::set_stand(&dir, &json!({"trial": {"version": "9.0.0", "previous": "pellucid.alt.exe"}})).unwrap();
        let (left, last) = remove(&place, &data, true);
        assert!(!left && !data.exists() && !dir.exists());
        fs::remove_file(last).unwrap();

        // Ein Ordner, den Pellucid nicht angelegt hat, wird nie gelöscht.
        fs::create_dir_all(&data).unwrap();
        assert!(!remove_data(&data) && data.exists());
        fs::remove_dir_all(base).unwrap();
    }
}
