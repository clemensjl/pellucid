//! Startet den PDF-Prozess und redet mit ihm. Er läuft in einem App-Container ohne jede Freigabe: kein Netz, keine
//! Dateien, keine Zwischenablage, keine Kindprozesse. Sein Job endet mit Pellucid.
use serde_json::Value;
use std::{
    ffi::c_void,
    io::Write,
    mem::size_of,
    os::windows::io::{FromRawHandle, OwnedHandle, AsRawHandle},
    path::Path,
    sync::mpsc::{Sender, channel},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, DUPLICATE_CLOSE_SOURCE, DUPLICATE_HANDLE_OPTIONS, DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE, HLOCAL, LocalFree},
        Security::{Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1}, Isolation::{CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName}, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES},
        Storage::FileSystem::{FILE_WRITE_DATA, SYNCHRONIZE},
        System::{JobObjects::*, Memory::{FILE_MAP_READ, FILE_MAP_WRITE}, Pipes::CreatePipe, StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS}, Threading::*},
    },
    core::{PCWSTR, PWSTR, Result, w},
};

use crate::worker;

pub enum Message {
    /// Für die Anzeige, unverändert weiterreichen.
    Page(String),
    /// Für den Browser.
    Host(Value),
    /// Der Prozess ist weg.
    Gone,
}

pub struct Worker { process: HANDLE, job: HANDLE, orders: Sender<Vec<u8>>, /** Bleibt belegt, solange der Prozess lebt. */ _room: Room }
// Handles gelten im ganzen Prozess.
unsafe impl Send for Worker {}

/// Läuft nach dem Start sicherheitshalber gedeckelt: Ein kleines PDF kann sich auf viele Gigabyte entpacken.
const MEMORY: usize = 3 << 30;

/// Ein eigener, leerer Desktop: Der Prozess sieht kein Fenster von Pellucid oder anderen Programmen. Den üblichen dürfen
/// App-Container auch nicht überall öffnen, dann scheitert schon `user32.dll`. Er bleibt bestehen, solange Pellucid läuft.
fn desktop() -> Option<&'static [u16]> {
    static NAME: std::sync::OnceLock<Option<Vec<u16>>> = std::sync::OnceLock::new();
    NAME.get_or_init(|| unsafe {
        let name = wide(&format!("PellucidPdf{}", std::process::id()));
        let mut allowed = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(w!("D:P(A;;GA;;;OW)(A;;GA;;;SY)(A;;0x1ff;;;AC)S:(ML;;NW;;;LW)"), SDDL_REVISION_1, &mut allowed, None).ok()?;
        let who = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: allowed.0, bInheritHandle: false.into() };
        let made = CreateDesktopW(PCWSTR(name.as_ptr()), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1ff, Some(&who));
        _ = LocalFree(Some(HLOCAL(allowed.0)));
        made.ok().map(|_| name)
    }).as_deref()
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// Prozesse im selben Container dürfen einander lesen und steuern. Darum bekommt jeder laufende einen für sich. Die Namen
/// wiederholen sich, so sammelt sich in Windows nichts an, und nur der erste Start je Name muss ihn anmelden.
const ROOMS: usize = 64;
fn room_name(nr: usize) -> Vec<u16> { wide(&format!("Pellucid.Pdf.{nr}")) }
/// Beim Entfernen von Pellucid.
pub fn uninstall() { for nr in 0..ROOMS { unsafe { _ = DeleteAppContainerProfile(PCWSTR(room_name(nr).as_ptr())) } } }

/// Belegter Container, frei mit dem Ende des Prozesses. Gemerkt ist die Kennung, sobald sie einmal geholt ist.
struct Room(usize);
struct Places { busy: [bool; ROOMS], sids: [usize; ROOMS] }
static PLACES: std::sync::Mutex<Places> = std::sync::Mutex::new(Places { busy: [false; ROOMS], sids: [0; ROOMS] });
impl Room {
    fn take() -> Result<(Room, PSID)> {
        // Unter der Sperre: Gleichzeitige Anmeldungen stören sich, dann startet kein Prozess.
        let mut all = PLACES.lock().map_err(|_| windows::core::Error::empty())?;
        let nr = all.busy.iter().position(|b| !b).ok_or_else(windows::core::Error::empty)?;
        if all.sids[nr] == 0 {
            let name = room_name(nr);
            let name = PCWSTR(name.as_ptr());
            all.sids[nr] = unsafe { CreateAppContainerProfile(name, w!("Pellucid PDF"), w!("Pellucid PDF"), None).or_else(|_| DeriveAppContainerSidFromAppContainerName(name)) }?.0 as usize;
        }
        all.busy[nr] = true;
        Ok((Room(nr), PSID(all.sids[nr] as _)))
    }
}
impl Drop for Room { fn drop(&mut self) { if let Ok(mut all) = PLACES.lock() { all.busy[self.0] = false } } }

const MITIGATIONS: u64 = 1 << 8 | 1 << 12 | 1 << 16 | 1 << 20 | 1 << 24 // zufällige Adressen, Abbruch bei kaputtem Heap, strenge Handles
    | 1 << 32 | 1 << 36 // keine Erweiterungspunkte, kein erzeugter Code
    | 1 << 48 | 1 << 52 | 1 << 56 | 1 << 60; // keine fremden Schriften über GDI, keine DLLs aus dem Netz oder mit niedriger Stufe

struct Attributes(Vec<usize>);
impl Attributes {
    fn new(count: u32) -> Result<Self> {
        unsafe {
            let mut size = 0;
            _ = InitializeProcThreadAttributeList(None, count, None, &mut size);
            let mut a = Attributes(vec![0; size.div_ceil(size_of::<usize>())]);
            InitializeProcThreadAttributeList(Some(a.list()), count, None, &mut size)?;
            Ok(a)
        }
    }
    fn list(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST { LPPROC_THREAD_ATTRIBUTE_LIST(self.0.as_mut_ptr() as *mut c_void) }
    /// `value` muss bis nach dem Prozessstart leben.
    fn set<T: ?Sized>(&mut self, kind: u32, value: &T) -> Result<()> {
        unsafe { UpdateProcThreadAttribute(self.list(), 0, kind as usize, Some(value as *const T as *const c_void), size_of_val(value), None, None) }
    }
}
impl Drop for Attributes { fn drop(&mut self) { unsafe { DeleteProcThreadAttributeList(self.list()) } } }

fn pipe() -> Result<(OwnedHandle, OwnedHandle)> {
    let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
    let inherit = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, bInheritHandle: true.into(), ..Default::default() };
    unsafe {
        CreatePipe(&mut read, &mut write, Some(&inherit), 1 << 16)?;
        Ok((OwnedHandle::from_raw_handle(read.0), OwnedHandle::from_raw_handle(write.0)))
    }
}

fn job() -> Result<HANDLE> {
    unsafe {
        let job = CreateJobObjectW(None, None)?;
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        limits.BasicLimitInformation.ActiveProcessLimit = 1;
        limits.ProcessMemoryLimit = MEMORY;
        let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS { UIRestrictionsClass: JOB_OBJECT_UILIMIT_DESKTOP | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS | JOB_OBJECT_UILIMIT_EXITWINDOWS | JOB_OBJECT_UILIMIT_GLOBALATOMS
            | JOB_OBJECT_UILIMIT_HANDLES | JOB_OBJECT_UILIMIT_READCLIPBOARD | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS | JOB_OBJECT_UILIMIT_WRITECLIPBOARD };
        let done = SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limits as *const _ as _, size_of_val(&limits) as u32)
            .and_then(|_| SetInformationJobObject(job, JobObjectBasicUIRestrictions, &ui as *const _ as _, size_of_val(&ui) as u32));
        if let Err(e) = done { _ = CloseHandle(job); return Err(e) }
        Ok(job)
    }
}

impl Worker {
    /// `tell` läuft auf einem eigenen Thread.
    pub fn spawn(exe: &Path, dll: &Path, tell: impl Fn(Message) + Send + 'static) -> Result<Worker> {
        let (child_in, our_out) = pipe()?;
        let (our_in, child_out) = pipe()?;
        let job = job()?;
        let result = Room::take().and_then(|(room, sid)| Ok((unsafe { Self::start(exe, dll, &child_in, &child_out, job, sid) }?, room)));
        drop((child_in, child_out));
        let (process, room) = match result { Ok(p) => p, Err(e) => { unsafe { _ = CloseHandle(job) }; return Err(e) } };

        let (orders, inbox) = channel::<Vec<u8>>();
        std::thread::spawn(move || {
            let mut pipe = std::fs::File::from(our_out);
            for order in inbox {
                if pipe.write_all(&(order.len() as u32).to_le_bytes()).and_then(|_| pipe.write_all(&order)).is_err() { return }
            }
        });
        std::thread::spawn(move || {
            let mut pipe = std::fs::File::from(our_in);
            while let Some(mut data) = worker::frame(&mut pipe, worker::ANSWER) {
                if data.is_empty() { break }
                let kind = data.remove(0);
                let Ok(text) = String::from_utf8(data) else { break };
                match kind {
                    b'J' => tell(Message::Page(text)),
                    _ => if let Ok(v) = serde_json::from_str(&text) { tell(Message::Host(v)) },
                }
            }
            tell(Message::Gone);
        });
        Ok(Worker { process, job, orders, _room: room })
    }

    unsafe fn start(exe: &Path, dll: &Path, input: &OwnedHandle, output: &OwnedHandle, job: HANDLE, sid: PSID) -> Result<HANDLE> {
        unsafe {
            let caps = SECURITY_CAPABILITIES { AppContainerSid: sid, ..Default::default() };
            let handles = [HANDLE(input.as_raw_handle()), HANDLE(output.as_raw_handle())];
            let mut a = Attributes::new(5)?;
            a.set(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &caps)?;
            a.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &handles)?;
            a.set(PROC_THREAD_ATTRIBUTE_JOB_LIST, &job)?;
            a.set(PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY, &MITIGATIONS)?;
            a.set(PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, &1u32)?;
            let startup = STARTUPINFOEXW { StartupInfo: STARTUPINFOW { cb: size_of::<STARTUPINFOEXW>() as u32, lpDesktop: PWSTR(desktop().map_or(std::ptr::null(), |d| d.as_ptr()) as _), ..Default::default() }, lpAttributeList: a.list() };
            let mut line = wide(&format!("\"{}\" {} {} {} \"{}\"", exe.display(), worker::SWITCH, handles[0].0 as usize, handles[1].0 as usize, dll.display()));
            // Nichts von der Umgebung des Browsers geht mit, dort können Schlüssel stehen.
            let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
            // Ohne diese Angabe startet Windows keinen App-Container. Es biegt sie dort auf dessen eigenen, leeren Ordner um.
            let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
            let environment: Vec<u16> = format!("LOCALAPPDATA={local}\0SystemRoot={root}\0windir={root}\0\0").encode_utf16().collect();
            let mut info = PROCESS_INFORMATION::default();
            let exe = wide(&exe.to_string_lossy());
            let result = CreateProcessW(PCWSTR(exe.as_ptr()), Some(PWSTR(line.as_mut_ptr())), None, None, true,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW, Some(environment.as_ptr() as _),
                PCWSTR(wide(&root).as_ptr()), &startup.StartupInfo, &mut info);
            result?;
            _ = CloseHandle(info.hThread);
            Ok(info.hProcess)
        }
    }

    pub fn send(&self, order: &Value) { self.send_raw(order.to_string()) }
    pub fn send_raw(&self, order: String) { _ = self.orders.send(order.into_bytes()); }
    pub fn pid(&self) -> u32 { unsafe { GetProcessId(self.process) } }
    #[cfg(test)]
    pub(crate) fn room(&self) -> String {
        // Die Kennung aus dem laufenden Prozess, nicht nur unsere Buchführung.
        use windows::Win32::Security::{Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_APPCONTAINER_INFORMATION, TOKEN_QUERY, TokenAppContainerSid};
        unsafe {
            let (mut token, mut n, mut data) = (HANDLE::default(), 0, [0u64; 32]);
            OpenProcessToken(self.process, TOKEN_QUERY, &mut token).unwrap();
            GetTokenInformation(token, TokenAppContainerSid, Some(data.as_mut_ptr() as _), 256, &mut n).unwrap();
            let mut text = PWSTR::null();
            ConvertSidToStringSidW((*(data.as_ptr() as *const TOKEN_APPCONTAINER_INFORMATION)).TokenAppContainer, &mut text).unwrap();
            _ = CloseHandle(token);
            text.to_string().unwrap()
        }
    }
    pub fn kill(&self) { unsafe { _ = TerminateJobObject(self.job, 1) } }

    fn give_with(&self, handle: HANDLE, access: u32, how: DUPLICATE_HANDLE_OPTIONS) -> u64 {
        let mut theirs = HANDLE::default();
        let ok = unsafe { DuplicateHandle(GetCurrentProcess(), handle, self.process, &mut theirs, access, false, how) }.is_ok();
        if ok { theirs.0 as usize as u64 } else { 0 }
    }
    /// Reicht eine offene Datei weiter, mit genau den Rechten, mit denen sie offen ist.
    pub fn give_file(&self, file: &std::fs::File) -> u64 { self.give_with(HANDLE(file.as_raw_handle()), 0, DUPLICATE_SAME_ACCESS) }
    /// Reicht eine Datei nur zum Schreiben weiter. Ohne Leserecht lässt sie sich auch nicht als Speicher einblenden, was
    /// `take_back` überleben würde.
    pub fn give_output(&self, file: &std::fs::File) -> u64 { self.give_with(HANDLE(file.as_raw_handle()), (FILE_WRITE_DATA | SYNCHRONIZE).0, DUPLICATE_HANDLE_OPTIONS(0)) }
    /// Nimmt ein weitergereichtes Handle wieder weg. Nur hier wird es geschlossen, sonst träfe es drüben ein neues mit derselben Nummer.
    pub fn take_back(&self, theirs: u64) {
        if theirs != 0 { unsafe { _ = DuplicateHandle(self.process, HANDLE(theirs as usize as _), HANDLE::default(), std::ptr::null_mut(), 0, false, DUPLICATE_CLOSE_SOURCE) } }
    }
    pub fn give_memory(&self, section: HANDLE, write: bool) -> u64 {
        self.give_with(section, if write { FILE_MAP_WRITE.0 } else { FILE_MAP_READ.0 }, DUPLICATE_HANDLE_OPTIONS(0))
    }
}
impl Drop for Worker {
    fn drop(&mut self) { unsafe { self.kill(); _ = WaitForSingleObject(self.process, 2000); _ = CloseHandle(self.job); _ = CloseHandle(self.process); } }
}
