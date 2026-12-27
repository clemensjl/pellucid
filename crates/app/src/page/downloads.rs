//! Eigene Downloadverwaltung statt der Edge-Blase. SmartScreen prüft weiter mit.
use serde_json::{Value, json};
use std::{cell::Cell, os::windows::{ffi::OsStrExt, fs::OpenOptionsExt}, path::{Path, PathBuf}, rc::Rc, sync::{LazyLock, Mutex, atomic::{AtomicBool, Ordering}}, time::{Duration, Instant, SystemTime}};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Storage::FileSystem::{FILE_ADD_FILE, FILE_ADD_SUBDIRECTORY, FILE_FLAG_BACKUP_SEMANTICS},
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::{Shell::{Common::ITEMIDLIST, FOLDERID_Downloads, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath, SHOpenFolderAndSelectItems, SHParseDisplayName, ShellExecuteW}, WindowsAndMessaging::*},
    },
    core::{BOOL, IUnknown, Interface, PCWSTR, Result, w},
};

use crate::{background, brand, browser::{Browser, START}, file_dialog::{self, Ask}, ipc::Reply, ui_thread, view::{View, text}, wide};

#[derive(Default)]
pub struct Downloads {
    /// Neueste zuerst.
    list: Vec<Download>,
    /// Zuletzt aus der Liste genommen und wo er stand, für `download.restore`.
    removed: Option<(usize, Download)>,
    next: u64,
    /// Views geschlossener Tabs, deren Download noch läuft. Mit der View würde er abbrechen.
    kept: Vec<(u32, View)>,
    pub quit_confirmed: bool,
    /// Warten auf eine Antwort im Speichern-Dialog.
    asked: Vec<Asked>,
    /// Zuletzt an WebView2 gegebener Ordner.
    folder: Option<PathBuf>,
    /// Der eingestellte Ordner und wohin wirklich gespeichert wird, seit wann geprüft.
    place: Option<(PathBuf, PathBuf, Instant)>,
    /// Diesen Ordner prüft gerade ein Hintergrund-Thread.
    checking: Option<PathBuf>,
    asking: bool,
    /// Von vorn begonnene: der Hilfstab und der alte Eintrag, den der neue Download ersetzt.
    again: Vec<(u32, u64)>,
    /// Hier ist die Rückfrage von WebView2 offen, siehe `check`.
    pub reviewing: Option<ICoreWebView2_9>,
}

struct Asked { id: u64, tab: u32, empty: bool, path: PathBuf, args: ICoreWebView2DownloadStartingEventArgs, op: ICoreWebView2DownloadOperation, deferral: ICoreWebView2Deferral }

/// Einstellung `download_ask`. Als Schalter außerhalb, weil WebView2 die Antwort sofort will.
static ASK: AtomicBool = AtomicBool::new(false);
/// Was gerade über „… speichern unter“ im Rechtsklickmenü läuft. Dort hat WebView2 schon nach dem Ort gefragt.
/// Dazu, wann der Dialog zuging: Kommt danach kein Download, hat der Nutzer abgebrochen.
static PLACED: Mutex<(String, Option<Instant>)> = Mutex::new((String::new(), None));
/// So schnell folgt auf ein „Speichern“ der Download.
const FOLLOWS: Duration = Duration::from_secs(2);
pub fn placed(url: &str) { *PLACED.lock().unwrap_or_else(|e| e.into_inner()) = (url.into(), None) }
/// Das Hauptfenster nimmt wieder Eingaben an, also ist ein Dialog davor zu.
pub fn dialog_gone() {
    let mut placed = PLACED.lock().unwrap_or_else(|e| e.into_inner());
    if !placed.0.is_empty() { placed.1.get_or_insert_with(Instant::now); }
}
/// Gilt für genau diese Adresse und nur einmal.
fn take_placed(url: &str) -> bool {
    let mut placed = PLACED.lock().unwrap_or_else(|e| e.into_inner());
    if placed.0.is_empty() || placed.0 != url { return false }
    let late = placed.1.is_some_and(|gone| gone.elapsed() > FOLLOWS);
    *placed = Default::default();
    !late
}

struct Download {
    id: u64,
    path: PathBuf,
    url: String,
    received: i64,
    total: i64,
    state: &'static str,
    /// Alles ist da, aber SmartScreen kennt die Datei nicht und wartet auf ein Ja oder Nein.
    unknown: bool,
    /// Liegt hier, weil der eingestellte Ordner nicht ging. Sonst leer.
    instead: String,
    /// Beginn in ms seit 1970.
    time: u64,
    live: Option<(ICoreWebView2DownloadOperation, u32)>,
}

const KEEP: usize = 200;

impl Download {
    fn json(&self) -> Value {
        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
        json!({"id": self.id, "name": name, "url": self.url, "received": self.received, "total": self.total, "state": self.state, "unknown": self.unknown, "instead": self.instead, "time": self.time})
    }
    fn active(&self) -> bool { matches!(self.state, "running" | "paused") }

    /// Liest den Stand aus der laufenden Übertragung.
    fn refresh(&mut self) {
        let Some((op, _)) = &self.live else { return };
        let (mut received, mut total) = (0, 0);
        let mut state = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
        let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE;
        unsafe {
            _ = op.BytesReceived(&mut received);
            _ = op.TotalBytesToReceive(&mut total);
            _ = op.State(&mut state);
            _ = op.InterruptReason(&mut reason);
        }
        (self.received, self.total) = (received, total.max(0));
        self.state = match state {
            COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => "done",
            COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED => "paused",
            COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED => "failed",
            _ => "running",
        };
        if self.state == "done" { self.total = received }
        self.unknown &= self.state == "running";
    }
}

impl Downloads {
    pub fn saved(&self) -> Value {
        self.list.iter().take(KEEP).map(|d| {
            let mut v = d.json();
            v["path"] = json!(d.path);
            v
        }).collect()
    }
    /// Was beim letzten Beenden noch lief, ist abgebrochen.
    pub fn restore(&mut self, saved: &Value) {
        for d in saved.as_array().into_iter().flatten() {
            self.next += 1;
            self.list.push(Download {
                id: self.next,
                path: d["path"].as_str().unwrap_or_default().into(),
                url: d["url"].as_str().unwrap_or_default().into(),
                received: d["received"].as_i64().unwrap_or(0),
                total: d["total"].as_i64().unwrap_or(0),
                state: if d["state"] == "done" { "done" } else { "failed" },
                unknown: false,
                instead: d["instead"].as_str().unwrap_or_default().into(),
                time: d["time"].as_u64().unwrap_or(0),
                live: None,
            });
        }
    }
    /// Die Laufzeit ist abgestürzt, mit ihr alle Übertragungen.
    pub fn engine_gone(&mut self) {
        self.kept.clear();
        self.reviewing = None;
        self.asked.clear();
        self.folder = None;
        for d in &mut self.list {
            d.live = None;
            d.unknown = false;
            if d.active() { d.state = "failed" }
        }
    }
    /// Nimmt aus der Liste, was seit `since` (ms seit 1970) begann. Laufende bleiben, die Dateien auch.
    pub fn forget(&mut self, since: u64) {
        self.list.retain(|d| d.active() || d.time < since);
        self.removed = None;
    }
    fn json(&self) -> Value { self.list.iter().map(Download::json).collect() }
    fn find(&mut self, id: u64) -> Option<&mut Download> { self.list.iter_mut().find(|d| d.id == id) }
    /// `(id, Name, Adresse, fertig)` für die Schnellsuche.
    pub fn names(&self) -> impl Iterator<Item = (u64, String, String, bool)> {
        self.list.iter().map(|d| (d.id, d.path.file_name().unwrap_or_default().to_string_lossy().into_owned(), d.url.clone(), d.state == "done"))
    }
    pub fn running(&self) -> bool { self.list.iter().any(Download::active) }
    pub fn running_in(&self, tab: u32) -> bool {
        self.asked.iter().any(|a| a.tab == tab) || self.list.iter().any(|d| d.active() && d.live.as_ref().is_some_and(|l| l.1 == tab))
    }
}

/// Programme und Skripte. Nur bei ihnen kann SmartScreen nachfragen, und das geht nicht über die API,
/// sondern nur in der Blase von WebView2. Darum bleibt sie dort im Spiel, aber zu, bis sie gebraucht wird.
fn risky(path: &Path) -> bool {
    const KINDS: &[&str] = &[
        "exe", "msi", "msix", "msixbundle", "appx", "appxbundle", "appinstaller", "com", "scr", "pif", "cpl", "bat", "cmd", "ps1", "vbs", "vbe",
        "js", "jse", "wsf", "wsh", "hta", "msc", "msp", "mst", "reg", "lnk", "url", "jar", "dll", "sys", "iso", "img", "vhd", "vhdx",
        "zip", "7z", "rar", "cab", "gadget", "application", "xll",
    ];
    path.extension().is_some_and(|e| KINDS.iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// Hält die Edge-Blase zu, außer dort, wo gerade die Rückfrage zu einer Datei offen ist.
pub fn watch_bubble(web: &ICoreWebView2) -> Result<()> {
    let mut token = 0;
    unsafe {
        web.cast::<ICoreWebView2_9>()?.add_IsDefaultDownloadDialogOpenChanged(&IsDefaultDownloadDialogOpenChangedEventHandler::create(Box::new(move |web, _| {
            let mut open = BOOL(0);
            let Some(web) = web.and_then(|w| w.cast::<ICoreWebView2_9>().ok()) else { return Ok(()) };
            web.IsDefaultDownloadDialogOpen(&mut open)?;
            ui_thread::later(move |b| {
                let reviewing = &mut b.page.downloads.reviewing;
                let here = reviewing.as_ref().is_some_and(|r| r.cast::<IUnknown>() == web.cast::<IUnknown>());
                match (open.as_bool(), here) {
                    (true, false) => _ = web.CloseDefaultDownloadDialog(),
                    (false, true) => *reviewing = None,
                    _ => {}
                }
            });
            Ok(())
        })), &mut token)
    }
}

pub fn watch(tab: u32, web: &ICoreWebView2) -> Result<()> {
    watch_bubble(web)?;
    let mut token = 0;
    unsafe {
        web.cast::<ICoreWebView2_4>()?.add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(move |web, args| {
            let Some(args) = args else { return Ok(()) };
            let op = args.DownloadOperation()?;
            let path = PathBuf::from(text(|p| args.ResultFilePath(p)));
            args.SetHandled(!risky(&path))?;
            // Steht dann abgebrochen in der Liste, dort kann der Nutzer ihn selbst starten.
            let uninvited = crate::ai_bridge::uninvited(tab);
            if uninvited { args.SetCancel(true)? }
            // Ein Tab, der nur für diesen Download aufging, hat nie eine Seite gezeigt.
            let empty = web.is_some_and(|w| matches!(text(|p| w.Source(p)).as_str(), "" | "about:blank"));
            let placed = take_placed(&text(|p| op.Uri(p)));
            if !uninvited && !placed && ASK.load(Ordering::Relaxed) {
                let deferral = args.GetDeferral()?;
                ui_thread::later(move |b| choose(b, Asked { id: 0, tab, empty, path, args, op, deferral }));
            } else {
                ui_thread::later(move |b| started(b, tab, op, path, empty, placed));
            }
            Ok(())
        })), &mut token)
    }
}

/// Fragt nach Ort und Namen. Bis zur Antwort hält WebView2 die Übertragung an.
fn choose(b: &mut Browser, mut asked: Asked) {
    let list = &mut b.page.downloads;
    list.next += 1;
    asked.id = list.next;
    let (id, path) = (asked.id, asked.path.clone());
    list.asked.push(asked);
    let (owner, title) = (b.hwnd.0 as isize, if b.german() { "Speichern unter" } else { "Save as" });
    background(move || {
        // Gleichzeitig gestartete kommen nacheinander dran, sonst liegen die Dialoge übereinander.
        static ONE: Mutex<()> = Mutex::new(());
        let turn = ONE.lock().unwrap_or_else(|e| e.into_inner());
        // Der Dialog beginnt nur in einem Ordner, den es gibt. WebView2 legt ihn sonst selbst erst beim Speichern an.
        if let Some(dir) = path.parent() { _ = std::fs::create_dir_all(dir) }
        let picked = file_dialog::ask(owner, title, Ask::Save(&path));
        drop(turn);
        ui_thread::remote(move |b| {
            let list = &mut b.page.downloads.asked;
            let Some(a) = list.iter().position(|a| a.id == id).map(|i| list.remove(i)) else { return };
            unsafe {
                match &picked {
                    Some(path) => {
                        let wide = wide_path(path);
                        _ = a.args.SetResultFilePath(PCWSTR(wide.as_ptr()));
                        _ = a.args.SetHandled(!risky(path) && !risky(&a.path));
                    }
                    None => _ = a.args.SetCancel(true),
                }
                _ = a.deferral.Complete();
            }
            match picked {
                Some(path) => started(b, a.tab, a.op, path, a.empty, true),
                // Nie begonnen, also auch nichts für die Liste.
                None => {
                    b.page.downloads.again.retain(|(tab, _)| *tab != a.tab);
                    drop_empty(b, a.tab, a.empty);
                    release(b);
                }
            }
        });
    });
}

/// Gibt WebView2 den eingestellten Ordner. Leer heißt: der Downloads-Ordner von Windows.
/// WebView2 sieht dabei auf der Platte nach, bei einem Netzlaufwerk ohne Antwort 20 Sekunden lang. Darum erst nach der Prüfung.
pub fn folder(b: &Browser) {
    ASK.store(b.settings["download_ask"] == true, Ordering::Relaxed);
    ui_thread::later(|b| look(b, false));
}
/// Prüft im Hintergrund, ob sich im eingestellten Ordner speichern lässt. `again`: auch, wenn es zuletzt ging.
fn look(b: &mut Browser, again: bool) {
    let dir = target(b);
    let d = &mut b.page.downloads;
    if let Some((wish, real, when)) = &d.place && *wish == dir {
        let due = again || wish != real;
        if !due || when.elapsed() < Duration::from_secs(30) { return hand_over(b) }
    }
    if d.checking.as_ref() == Some(&dir) { return }
    d.checking = Some(dir.clone());
    background(move || {
        let place = place(&dir);
        ui_thread::remote(move |b| {
            b.page.downloads.checking.take_if(|c| *c == dir);
            settle(b, dir, place);
        });
    });
}
fn settle(b: &mut Browser, dir: PathBuf, place: Option<PathBuf>) {
    // Inzwischen kann ein anderer eingestellt sein.
    if target(b) != dir { return }
    b.page.downloads.place = place.map(|real| (dir, real, Instant::now()));
    hand_over(b);
}
fn hand_over(b: &mut Browser) {
    let Some(real) = b.page.downloads.place.as_ref().map(|p| p.1.clone()).filter(|real| b.page.downloads.folder.as_ref() != Some(real)) else { return };
    // Ohne offene Website übernimmt ihn die nächste.
    let Some(view) = b.tabs.iter().find_map(|t| t.view.as_ref()) else { return };
    let path = wide_path(&real);
    let set = || -> Result<()> { unsafe { view.web.cast::<ICoreWebView2_13>()?.Profile()?.SetDefaultDownloadFolderPath(PCWSTR(path.as_ptr())) } };
    match set() {
        Ok(()) => b.page.downloads.folder = Some(real),
        Err(e) => eprintln!("Downloadordner: {e}"),
    }
}
/// Wohin wirklich gespeichert wird, soweit schon geprüft.
fn now(b: &Browser) -> PathBuf {
    let dir = target(b);
    match &b.page.downloads.place { Some((wish, real, _)) if *wish == dir => real.clone(), _ => dir }
}
/// Der Ordner, falls dieser Download nicht im eingestellten liegt. Zählt auch, solange die Prüfung noch läuft.
fn instead(wish: &Path, path: &Path) -> Option<String> {
    let real = path.parent()?;
    let same = |a: &Path, b: &Path| a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase();
    (!same(real, wish)).then(|| real.to_string_lossy().into_owned())
}

static WINDOWS: LazyLock<PathBuf> = LazyLock::new(|| unsafe {
    let Ok(path) = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DONT_VERIFY, None) else { return PathBuf::new() };
    let dir = path.to_hstring().to_os_string();
    CoTaskMemFree(Some(path.0 as _));
    dir.into()
});
fn target(b: &Browser) -> PathBuf {
    match b.settings["download_dir"].as_str().unwrap_or_default() { "" => WINDOWS.clone(), dir => Path::new(dir).components().collect() }
}
/// Der Ordner selbst, sonst der von Windows, sonst keiner. Kann lange dauern, nur im Hintergrund.
fn place(dir: &Path) -> Option<PathBuf> { [dir, &WINDOWS].into_iter().find(|d| open_to_us(d)).map(Into::into) }
/// Darf man hier speichern? Fragt nur nach den Rechten und legt nichts an. Fehlt der Ordner, zählt der nächste darüber: WebView2 legt ihn an.
fn open_to_us(dir: &Path) -> bool {
    let ask = |dir: &Path, right: u32| std::fs::OpenOptions::new().access_mode(right).share_mode(7).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(dir);
    if dir.is_file() { return false }
    match ask(dir, FILE_ADD_FILE.0) {
        Ok(_) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => dir.ancestors().skip(1).find(|d| d.exists()).is_some_and(|d| d.is_dir() && ask(d, FILE_ADD_SUBDIRECTORY.0).is_ok()),
        Err(_) => false,
    }
}
/// Speichert zur Probe eine leere Datei, die gleich wieder verschwindet. Nur, wenn jemand den Ordner gerade ausgesucht hat.
fn takes_files(dir: &Path) -> bool {
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;
    let probe = dir.join(format!("~{}-{}.tmp", brand::ID, std::process::id()));
    std::fs::OpenOptions::new().write(true).create_new(true).custom_flags(DELETE_ON_CLOSE).open(probe).is_ok()
}

fn started(b: &mut Browser, tab: u32, op: ICoreWebView2DownloadOperation, path: PathBuf, empty: bool, chosen: bool) {
    // Fällt der Ordner erst jetzt aus, weiß es wenigstens der nächste Download.
    look(b, true);
    let instead = instead(&target(b), &path).filter(|_| !chosen).unwrap_or_default();
    let list = &mut b.page.downloads;
    // Der neue Anlauf übernimmt Nummer und Platz des alten Eintrags.
    let old = list.again.iter().position(|a| a.0 == tab).map(|i| list.again.remove(i).1).and_then(|old| list.list.iter().position(|d| d.id == old));
    let id = if let Some(at) = old { list.list.remove(at).id } else { list.next += 1; list.next };
    let mut url = text(|p| unsafe { op.Uri(p) });
    // Eingebettete Dateien tragen ihren ganzen Inhalt in der Adresse.
    if url.starts_with("data:") { url = "data:".into() }
    if let Err(e) = follow(id, &op) { eprintln!("Download: {e}") }
    let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    list.list.insert(0, Download { id, path, url, received: 0, total: 0, state: "running", unknown: false, instead, time, live: Some((op, tab)) });
    list.list.truncate(KEEP.max(list.list.iter().rposition(Download::active).map_or(0, |i| i + 1)));
    changed(b, id);
    super::save(b);
    drop_empty(b, tab, empty);
}

fn drop_empty(b: &mut Browser, tab: u32, empty: bool) {
    let Some(view) = b.tab(tab).and_then(|t| t.view.as_ref()).filter(|_| empty) else { return };
    // Manche Seite füllt ein leeres Fenster per Skript, etwa mit einem Bericht zum Speichern. Der bleibt offen.
    view.eval("!document.body?.hasChildNodes()", move |b, unused| {
        if unused != "true" || b.tab(tab).is_none() { return }
        // In einen frischen Tab getippte Adresse: zurück zur Startseite. Sonst war der Tab nur Mittel zum Zweck.
        let typed = b.tab(tab).is_some_and(|t| t.opener.is_none() && !t.outside);
        if b.active == tab && (typed || b.tabs.len() == 1) { return b.go(tab, START) }
        // Kam der Link aus einem anderen Programm, ist danach wieder der Tab von vorher dran.
        if b.active == tab && b.tab(tab).is_some_and(|t| t.outside) && let Some(id) = b.palette.before(tab, |id| b.tab(id).is_some()) { b.select(id) }
        b.close_unused(tab)
    });
}

/// Fortschritt höchstens viermal je Sekunde melden, Zustandswechsel sofort.
fn follow(id: u64, op: &ICoreWebView2DownloadOperation) -> Result<()> {
    let last = Rc::new(Cell::new(Instant::now()));
    let mut token = 0;
    unsafe {
        op.add_BytesReceivedChanged(&BytesReceivedChangedEventHandler::create(Box::new(move |_, _| {
            if last.get().elapsed() >= Duration::from_millis(250) {
                last.set(Instant::now());
                ui_thread::later(move |b| changed(b, id));
            }
            Ok(())
        })), &mut token)?;
        op.add_StateChanged(&StateChangedEventHandler::create(Box::new(move |_, _| {
            ui_thread::later(move |b| {
                changed(b, id);
                super::save(b);
                release(b);
            });
            Ok(())
        })), &mut token)
    }
}

fn changed(b: &mut Browser, id: u64) {
    let Some(d) = b.page.downloads.find(id) else { return };
    d.refresh();
    if d.state == "done" { d.live = None }
    let data = d.json();
    b.emit("download", data);
}

/// Schließt Views, die nur noch für einen Download da waren.
fn release(b: &mut Browser) {
    let mut kept = std::mem::take(&mut b.page.downloads.kept);
    kept.retain(|(tab, _)| b.page.downloads.running_in(*tab));
    b.page.downloads.kept = kept;
}

pub fn closing(b: &mut Browser, tab: u32, view: Option<View>) {
    let Some(view) = view else { return };
    if !b.page.downloads.running_in(tab) { return }
    view.show(false);
    // Ton und Skripte der Seite enden trotzdem.
    view.navigate("about:blank");
    b.page.downloads.kept.push((tab, view));
}

pub fn may_quit(b: &mut Browser) -> bool {
    let hwnd = b.hwnd.0 as isize;
    let german = b.german();
    let d = &mut b.page.downloads;
    let running = d.list.iter().filter(|d| d.active()).count();
    if d.quit_confirmed || running == 0 { return true }
    if std::mem::replace(&mut d.asking, true) { return false }
    let message = match (german, running) {
        (true, 1) => "Ein Download ist noch nicht fertig und bricht dann ab. Trotzdem beenden?".into(),
        (true, n) => format!("{n} Downloads sind noch nicht fertig und brechen dann ab. Trotzdem beenden?"),
        (false, 1) => "A download is still in progress and will be canceled. Exit anyway?".into(),
        (false, n) => format!("{n} downloads are still in progress and will be canceled. Exit anyway?"),
    };
    // Auf eigenem Thread, damit der Download und die Anzeige dahinter weiterlaufen.
    background(move || {
        let (message, title) = (wide(&message), wide(brand::NAME));
        let owner = windows::Win32::Foundation::HWND(hwnd as _);
        let answer = unsafe { MessageBoxW(Some(owner), PCWSTR(message.as_ptr()), PCWSTR(title.as_ptr()), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) };
        ui_thread::remote(move |b| {
            b.page.downloads.asking = false;
            if answer == IDYES {
                b.page.downloads.quit_confirmed = true;
                b.quit();
            } else {
                crate::update::stay(b);
            }
        });
    });
    false
}

/// Alle zwei Sekunden: Letzten Stand nachreichen, den die Drosselung verschluckt hat. Ist eine Datei ganz da und trotzdem nicht fertig, wartet SmartScreen auf eine Antwort.
pub fn check(b: &mut Browser) {
    let moved: Vec<u64> = b.page.downloads.list.iter_mut().filter(|d| d.active() && d.live.is_some()).filter_map(|d| {
        let before = (d.received, d.state);
        d.refresh();
        (before != (d.received, d.state)).then_some(d.id)
    }).collect();
    for id in moved { changed(b, id) }
    // Beantwortet: Die Blase hat ihren Zweck erfüllt.
    let d = &mut b.page.downloads;
    if !d.list.iter().any(|d| d.unknown) && let Some(web) = d.reviewing.take() { unsafe { _ = web.CloseDefaultDownloadDialog() } }
    let stuck: Vec<u64> = b.page.downloads.list.iter_mut()
        .filter(|d| d.live.is_some() && d.state == "running" && !d.unknown && risky(&d.path) && d.total > 0 && d.received >= d.total)
        .map(|d| { d.unknown = true; d.id }).collect();
    if stuck.is_empty() { return }
    // Erst beim nächsten Mal melden, die Prüfung selbst dauert einen Moment.
    ui_thread::after(2500, move |b| {
        let mut ask = false;
        for id in stuck {
            changed(b, id);
            ask |= b.page.downloads.find(id).is_some_and(|d| d.unknown);
        }
        if ask { review(b) }
    });
}

/// Zeigt die Rückfrage von WebView2 zu einer Datei, die SmartScreen nicht kennt.
fn review(b: &mut Browser) {
    let shown = b.tab(b.active).and_then(|t| t.view.as_ref()).map(|v| v.web.clone());
    let open = |b: &mut Browser, web: ICoreWebView2| if let Ok(web) = web.cast::<ICoreWebView2_9>() {
        b.page.downloads.reviewing = Some(web.clone());
        unsafe { _ = web.OpenDefaultDownloadDialog() };
    };
    if let Some(web) = shown { return open(b, web) }
    // Auf der Startseite gibt es keine Webseite. Die Rückfrage braucht aber eine sichtbare View im selben Profil.
    super::helper(b, move |b, web| {
        let Ok(web) = web else { return };
        if let Some(h) = &b.page.helper {
            let mut strip = crate::window::client(b.hwnd);
            strip.top = (b.top * crate::window::scale(b.hwnd)).round() as i32;
            strip.bottom = strip.top + 1;
            h.bounds(strip);
            h.show(true);
        }
        open(b, web);
    });
}

pub fn command(b: &mut Browser, cmd: &str, args: &Value, reply: Reply) {
    if cmd == "download.review" { review(b); return reply.ok() }
    if cmd == "download.dir" { return reply.send(Ok(json!(target(b)))) }
    if cmd == "download.away" {
        let dir = target(b);
        return background(move || {
            let place = place(&dir);
            ui_thread::remote(move |b| {
                let away = place.as_ref().filter(|p| **p != dir).map(|p| json!(p));
                settle(b, dir, place);
                reply.send(Ok(away.unwrap_or_default()));
            });
        });
    }
    if cmd == "download.choose" {
        let (owner, now, title) = (b.hwnd.0 as isize, now(b), if b.german() { "Ordner für Downloads" } else { "Choose download folder" });
        return background(move || {
            let dir = file_dialog::ask(owner, title, Ask::Folder(&now));
            if dir.as_ref().is_some_and(|d| !takes_files(d)) { return reply.send(Err("err.dl_place".into())) }
            ui_thread::remote(move |b| match dir {
                Some(dir) => crate::data::command(b, "settings.set", &json!({"key": "download_dir", "value": dir}), reply),
                None => reply.ok(),
            });
        });
    }
    if cmd == "download.list" { return reply.send(Ok(b.page.downloads.json())) }
    // Ohne Nummer: der Ordner, in dem Downloads landen.
    if cmd == "download.folder" && args["id"].is_null() {
        let dir = now(b);
        return background(move || reply.send(open_folder(&dir).map(|_| Value::Null)));
    }
    let id = args["id"].as_u64().unwrap_or(0);
    if cmd == "download.restore" {
        let d = &mut b.page.downloads;
        if let Some((at, gone)) = d.removed.take_if(|r| r.1.id == id) { d.list.insert(at.min(d.list.len()), gone) }
        super::save(b);
        return reply.send(Ok(b.page.downloads.json()));
    }
    let Some(d) = b.page.downloads.find(id) else { return reply.send(Err("err.dl_gone".into())) };
    let op = d.live.as_ref().map(|l| l.0.clone());
    match cmd {
        "download.open" | "download.folder" => {
            if cmd == "download.open" && d.state != "done" { return reply.send(Err("err.dl_running".into())) }
            let (path, folder) = (d.path.clone(), cmd == "download.folder");
            return background(move || reply.send(if folder { reveal(&path) } else { open(&path) }.map(|_| Value::Null)));
        }
        "download.pause" => if let Some(op) = op { unsafe { _ = op.Pause() } },
        "download.resume" => {
            let mut can = BOOL(0);
            if let Some(op) = &op { unsafe { _ = op.CanResume(&mut can) } }
            if let Some(op) = op.filter(|_| can.as_bool()) {
                unsafe { _ = op.Resume() };
            } else if d.state == "failed" && let Err(e) = restart(b, id) {
                return reply.send(Err(e.into()));
            }
        }
        "download.cancel" => if let Some(op) = op { unsafe { _ = op.Cancel() } },
        "download.remove" => {
            if let Some(op) = op.filter(|_| d.active()) { unsafe { _ = op.Cancel() } }
            let d = &mut b.page.downloads;
            if let Some(at) = d.list.iter().position(|d| d.id == id) {
                let mut gone = d.list.remove(at);
                if gone.active() { gone.state = "failed" }
                (gone.live, gone.unknown) = (None, false);
                d.removed = Some((at, gone));
            }
            super::save(b);
            release(b);
        }
        _ => return reply.send(Err(format!("{cmd} gibt es nicht"))),
    }
    changed(b, id);
    reply.send(Ok(b.page.downloads.json()));
}

/// Lässt sich eine Übertragung nicht fortsetzen, beginnt sie von vorn. Der alte Eintrag bleibt, bis der neue Download wirklich läuft.
fn restart(b: &mut Browser, id: u64) -> std::result::Result<(), &'static str> {
    let url = b.page.downloads.find(id).map(|d| d.url.clone()).unwrap_or_default();
    if !url.starts_with("https://") && !url.starts_with("http://") { return Err("err.dl_again") }
    // Wie ein Klick auf den Link: Ein leerer Hilfstab lädt und schließt sich, sobald der Download steht.
    let from = b.active;
    let tab = b.open(&url, Some(from), true);
    b.page.downloads.again.retain(|(_, old)| *old != id);
    b.page.downloads.again.push((tab, id));
    Ok(())
}

fn wide_path(path: &Path) -> Vec<u16> { path.as_os_str().encode_wide().chain([0]).collect() }

/// Nur auf ausdrücklichen Klick. Bei Programmen fragt Windows über die Herkunftsmarke der Datei selbst nach.
fn open(path: &Path) -> std::result::Result<(), String> {
    if !path.is_file() { return Err("err.dl_moved".into()) }
    let file = wide_path(path);
    let folder = wide_path(path.parent().unwrap_or(path));
    let result = with_com(|| unsafe { ShellExecuteW(None, w!("open"), PCWSTR(file.as_ptr()), None, PCWSTR(folder.as_ptr()), SW_SHOWNORMAL) }.0 as isize);
    // 31: kein Programm zugeordnet. Dann fragt Windows, womit geöffnet werden soll.
    match result {
        33.. => Ok(()),
        31 => {
            with_com(|| unsafe { ShellExecuteW(None, w!("openas"), PCWSTR(file.as_ptr()), None, None, SW_SHOWNORMAL) });
            Ok(())
        }
        _ => Err("err.dl_open".into()),
    }
}

fn open_folder(dir: &Path) -> std::result::Result<(), String> {
    // Ein gewählter Ordner entsteht sonst erst mit dem ersten Download.
    _ = std::fs::create_dir_all(dir);
    let path = wide_path(dir);
    let result = with_com(|| unsafe { ShellExecuteW(None, w!("open"), PCWSTR(path.as_ptr()), None, None, SW_SHOWNORMAL) }.0 as isize);
    if result > 32 { Ok(()) } else { Err("err.dl_folder".into()) }
}

fn reveal(path: &Path) -> std::result::Result<(), String> {
    // Ist die Datei weg oder noch unfertig, wenigstens den Ordner zeigen.
    let target = if path.exists() { path } else { path.parent().unwrap_or(path) };
    let target = wide_path(target);
    with_com(|| unsafe {
        let mut item: *mut ITEMIDLIST = std::ptr::null_mut();
        SHParseDisplayName(PCWSTR(target.as_ptr()), None, &mut item, 0, None)?;
        let result = SHOpenFolderAndSelectItems(item, None, 0);
        CoTaskMemFree(Some(item as _));
        result
    }).map_err(|_| "err.dl_folder".into())
}

fn with_com<T>(f: impl FnOnce() -> T) -> T {
    unsafe {
        let ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = f();
        if ready { CoUninitialize() }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_by_menu_is_not_asked_twice() {
        placed("https://a.at/bild.png");
        assert!(!take_placed("https://a.at/anderes.png"));
        assert!(take_placed("https://a.at/bild.png"));
        assert!(!take_placed("https://a.at/bild.png"), "gilt nur einmal");
        placed("");
        assert!(!take_placed(""));
        // Abgebrochen: Der nächste Download derselben Adresse fragt wieder.
        placed("https://a.at/bild.png");
        PLACED.lock().unwrap().1 = Instant::now().checked_sub(FOLLOWS * 2);
        assert!(!take_placed("https://a.at/bild.png"));
        placed("https://a.at/bild.png");
        dialog_gone();
        assert!(take_placed("https://a.at/bild.png"), "gleich nach dem Speichern");
    }

    #[test]
    fn a_download_elsewhere_says_where() {
        assert_eq!(instead(Path::new(r"C:\Laden"), Path::new(r"c:\laden\a.txt")), None);
        assert_eq!(instead(Path::new(r"\\nas\frei"), Path::new(r"C:\Downloads\a.txt")).as_deref(), Some(r"C:\Downloads"));
    }
    #[test]
    fn a_folder_that_takes_no_files_is_replaced() {
        let dir = std::env::temp_dir().join(format!("pellucid-ordner-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("datei");
        std::fs::write(&file, "x").unwrap();
        let free = ('D'..='Z').map(|c| PathBuf::from(format!("{c}:\\"))).find(|d| !d.exists()).unwrap();
        // Ausdrücklich gesperrt: Einen Systemordner dürften Administratoren beschreiben.
        let locked = dir.with_extension("zu");
        std::fs::create_dir_all(&locked).unwrap();
        assert!(std::process::Command::new("icacls").arg(&locked).args(["/deny", "*S-1-1-0:(WD,AD)", "/q"]).output().unwrap().status.success());
        // Fehlt er nur, entsteht er mit dem ersten Download, vorher nicht.
        assert_eq!((open_to_us(&dir), open_to_us(&dir.join(r"neu\tief")), dir.join("neu").exists()), (true, true, false));
        for bad in [free.join("Laden"), file.clone(), file.join("darin"), locked.clone()] { assert!(!open_to_us(&bad), "{bad:?}") }
        assert_eq!(place(&dir), Some(dir.clone()));
        assert_ne!(place(&free.join("Laden")), Some(free.join("Laden")));
        assert!(takes_files(&dir) && !takes_files(&locked));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "die Probe bleibt nicht liegen");
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&locked).unwrap();
    }
}
