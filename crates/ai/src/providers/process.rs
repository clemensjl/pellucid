//! Fremde Programme finden und eingesperrt starten: ohne Fenster, in leerem Ordner,
//! in einem Job, der beim Abbruch auch alle Unterprozesse beendet.
use super::nonce;
use crate::Cancel;
use std::{
    collections::HashSet,
    ffi::OsString,
    io::{BufRead, BufReader, Read, Write},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, mpsc::{Receiver, RecvTimeoutError, Sender, channel}},
    time::{Duration, Instant},
};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::*;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_LINE: u64 = 32 * 1024 * 1024;

/// Ein gefundenes Programm. `first` steht vor allen anderen Argumenten (das Skript bei `node`).
#[derive(Clone)]
pub struct Program { exe: PathBuf, first: Option<PathBuf> }

/// Sucht im PATH und an den üblichen Orten. npm-Starter (`.cmd`) werden aufgelöst,
/// damit keine Eingabeaufforderung dazwischen liegt, die Argumente umdeutet.
pub fn find(name: &str) -> Option<Program> {
    let mut folders: Vec<PathBuf> = std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect()).unwrap_or_default();
    if let Some(home) = std::env::home_dir() { folders.extend([home.join(".local/bin"), home.join(".bun/bin"), home.join("scoop/shims")]); }
    if let Some(roaming) = std::env::var_os("APPDATA") { folders.push(PathBuf::from(roaming).join("npm")); }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        folders.extend([local.join("Programs").join(name), local.join("pnpm"), local.join("Volta/bin"), local.join("Microsoft/WinGet/Links")]);
    }
    if let Some(files) = std::env::var_os("ProgramFiles") { folders.push(PathBuf::from(files).join("nodejs")); }
    let mut seen = HashSet::new();
    // Relative Einträge fallen weg: Aus dem Arbeitsordner wird nie etwas gestartet.
    folders.retain(|folder| folder.is_absolute() && seen.insert(folder.clone()));
    folders.iter().find_map(|folder| {
        let exe = folder.join(format!("{name}.exe"));
        if exe.is_file() { return Some(Program { exe, first: None }); }
        let shim = folder.join(format!("{name}.cmd"));
        if shim.is_file() { resolve_shim(&shim) } else { None }
    })
}

/// Liest aus einem npm-Starter, was er startet: ein Programm oder ein Skript für `node`.
fn resolve_shim(shim: &Path) -> Option<Program> {
    let text = std::fs::read_to_string(shim).ok()?;
    let folder = shim.parent()?;
    let target = text.split('"')
        .filter_map(|piece| piece.strip_prefix("%dp0%\\").or_else(|| piece.strip_prefix("%~dp0\\")))
        .filter(|piece| !piece.eq_ignore_ascii_case("node.exe"))
        .map(|piece| folder.join(piece))
        .rfind(|path| path.is_file())?;
    match target.extension()?.to_str()? {
        "exe" => Some(Program { exe: target, first: None }),
        "js" | "cjs" | "mjs" => {
            let beside = folder.join("node.exe");
            let node = if beside.is_file() { beside } else { find("node")?.exe };
            Some(Program { exe: node, first: Some(target) })
        }
        _ => None,
    }
}

impl Program {
    /// Der Befehl ohne Fenster und ohne Umgebungsvariablen mit `prefix`, außer denen in `keep`.
    /// Eine Sitzung rund um Pellucid (Terminal in einem Editor, anderer Agent) färbt so nicht ab.
    pub fn command(&self, prefix: &str, keep: &[&str]) -> Command {
        let mut command = Command::new(&self.exe);
        command.args(&self.first).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        for (name, _) in std::env::vars_os() {
            let upper = name.to_string_lossy().to_ascii_uppercase();
            if upper.starts_with(prefix) && !keep.iter().any(|keep| upper.starts_with(keep)) { command.env_remove(&name); }
        }
        // Hilfsprogramme liegen oft daneben, und eine per Startmenü gestartete App hat mitunter einen kurzen PATH.
        if let Some(folder) = self.exe.parent() {
            let mut path = OsString::from(folder);
            if let Some(old) = std::env::var_os("PATH") { path.push(";"); path.push(old); }
            command.env("PATH", path);
        }
        command.env("NO_COLOR", "1");
        command
    }
}

/// Führt einen kurzen Statusbefehl aus. `None`: nicht startbar oder zu langsam.
pub fn ask(mut command: Command, limit: Duration, cancel: &Cancel) -> Option<(bool, String)> {
    let start = Instant::now();
    let mut running = Running::start(command.stdout(Stdio::piped())).ok()?;
    let mut out = String::new();
    loop {
        if cancel.stopped() { return None }
        match running.lines.recv_timeout(limit.checked_sub(start.elapsed())?.min(Duration::from_millis(50))) {
            Ok(line) => out.push_str(&line),
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
    loop {
        if let Ok(Some(status)) = running.child.try_wait() { return Some((status.success(), out)); }
        if start.elapsed() > limit { return None; }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Fragt `check` nach der Anmeldung, wartet aber höchstens `limit`. Auf einem ausgelasteten Rechner
/// brauchen die Programme länger; dann gilt die letzte bekannte Antwort, und die neue zählt beim nächsten Mal.
pub fn signed_in_within(name: &'static str, limit: Duration, check: impl FnOnce() -> Option<bool> + Send + 'static) -> Option<bool> {
    static LAST: Mutex<Vec<(&str, bool)>> = Mutex::new(Vec::new());
    let (send, receive) = channel();
    std::thread::spawn(move || {
        let Some(answer) = check() else { return };
        if let Ok(mut last) = LAST.lock() {
            last.retain(|(known, _)| *known != name);
            last.push((name, answer));
        }
        let _ = send.send(answer);
    });
    receive.recv_timeout(limit).ok()
        .or_else(|| LAST.lock().ok()?.iter().find(|(known, _)| *known == name).map(|(_, answer)| *answer))
}

pub enum Next { Line(String), End, Silent, Stopped }

/// Ein laufendes Programm. Beim Fallenlassen endet es samt allen Unterprozessen.
pub struct Running {
    child: Child,
    job: Job,
    lines: Receiver<String>,
    input: Option<Sender<Vec<u8>>>,
    errors: Arc<Mutex<String>>,
}

impl Running {
    pub fn start(command: &mut Command) -> std::io::Result<Self> {
        let job = Job::new()?;
        let mut child = command.spawn()?;
        if let Err(error) = job.add(&child) {
            let _ = child.kill();
            return Err(error);
        }
        let (send, lines) = channel();
        if let Some(stdout) = child.stdout.take() {
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stdout);
                loop {
                    let mut line = Vec::new();
                    match (&mut reader).take(MAX_LINE).read_until(b'\n', &mut line) {
                        Ok(read) if read > 0 => if send.send(String::from_utf8_lossy(&line).into_owned()).is_err() { return },
                        _ => return,
                    }
                }
            });
        }
        let errors = Arc::new(Mutex::new(String::new()));
        if let Some(mut stderr) = child.stderr.take() {
            let errors = errors.clone();
            std::thread::spawn(move || {
                let mut first = Vec::new();
                let _ = (&mut stderr).take(8192).read_to_end(&mut first);
                if let Ok(mut errors) = errors.lock() { *errors = String::from_utf8_lossy(&first).into_owned(); }
                // Weiterlesen, sonst bleibt das Programm an der vollen Leitung hängen.
                let _ = std::io::copy(&mut stderr, &mut std::io::sink());
            });
        }
        let input = child.stdin.take().map(|mut stdin| {
            let (send, receive) = channel::<Vec<u8>>();
            std::thread::spawn(move || {
                for bytes in receive { if stdin.write_all(&bytes).and_then(|()| stdin.flush()).is_err() { return } }
            });
            send
        });
        Ok(Self { child, job, lines, input, errors })
    }

    pub fn send(&self, mut line: String) {
        line.push('\n');
        if let Some(input) = &self.input { let _ = input.send(line.into_bytes()); }
    }
    /// Schließt die Eingabe, sobald alles geschrieben ist.
    pub fn close_input(&mut self) { self.input = None; }

    pub fn next(&self, cancel: &Cancel, silence: Duration) -> Next {
        let start = Instant::now();
        loop {
            if cancel.stopped() { return Next::Stopped; }
            match self.lines.recv_timeout(Duration::from_millis(40)) {
                Ok(line) => return Next::Line(line),
                Err(RecvTimeoutError::Disconnected) => return Next::End,
                Err(RecvTimeoutError::Timeout) if start.elapsed() > silence => return Next::Silent,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// Anfang der Fehlerausgabe. Nur zum Einordnen, nie zum Anzeigen: Dort kann alles stehen.
    pub fn errors(&self) -> String {
        std::thread::sleep(Duration::from_millis(50));
        self.errors.lock().map(|errors| errors.clone()).unwrap_or_default()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.job.end();
        // Erst wenn der Prozess weg ist, lässt sich sein Arbeitsordner löschen.
        let _ = self.child.wait();
    }
}

struct Job(HANDLE);
// SAFETY: Ein Handle auf ein Job-Objekt darf aus jedem Thread benutzt werden.
unsafe impl Send for Job {}
impl Job {
    fn new() -> std::io::Result<Self> {
        // SAFETY: ohne Namen und mit Standardrechten; das Ergebnis wird geprüft.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() { return Err(std::io::Error::last_os_error()); }
        let job = Self(handle);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: Zeiger und Größe gehören zu `limits`, das den Aufruf überlebt.
        let set = unsafe {
            SetInformationJobObject(handle, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32)
        };
        if set == 0 { Err(std::io::Error::last_os_error()) } else { Ok(job) }
    }
    fn add(&self, child: &Child) -> std::io::Result<()> {
        // SAFETY: beide Handles leben, solange ihre Besitzer leben.
        if unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle()) } == 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
    }
    fn end(&self) {
        // SAFETY: Das Handle ist bis `drop` gültig. Beendet nur Prozesse in diesem Job.
        unsafe { TerminateJobObject(self.0, 1); }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: gehört uns und wird genau einmal geschlossen.
        unsafe { CloseHandle(self.0); }
    }
}

/// Eigener Ordner für einen Aufruf: `work` bleibt leer, daneben liegen unsere Dateien. Wird danach gelöscht.
pub struct Scratch(PathBuf);
impl Scratch {
    pub fn new() -> std::io::Result<Self> {
        let scratch = Self(std::env::temp_dir().join(format!("pellucid-{}", nonce())));
        std::fs::create_dir_all(scratch.work())?;
        Ok(scratch)
    }
    pub fn work(&self) -> PathBuf { self.0.join("work") }
    pub fn file(&self, name: &str, text: &str) -> std::io::Result<PathBuf> {
        let path = self.0.join(name);
        std::fs::write(&path, text)?;
        Ok(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        // Windows gibt Ordner beendeter Prozesse mitunter erst kurz darauf frei.
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() { return }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
