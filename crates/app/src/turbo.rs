//! Turbo beim Spielen: Läuft ein Spiel im Vollbild, schlafen die Tabs und Pellucid tritt zurück.
//!
//! Das fremde Programm wird nie angefasst: Der Wechsel des vorderen Fensters kommt als Ereignis von Windows, Größe und
//! Prozessnummer stehen am Fenster, der Name in der Prozessliste und die Grafiklast in den Leistungsindikatoren von
//! Windows. Kein Handle auf den Prozess, kein Haken in ihm, kein Blick in seinen Speicher.
use serde_json::{Value, json};
use std::{cell::Cell, path::PathBuf, time::Duration};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, RECT},
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
        System::{
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
            Performance::*,
            ProcessStatus::{EmptyWorkingSet, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2},
            Threading::*,
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState},
            WindowsAndMessaging::*,
        },
    },
    core::{Interface, PCWSTR},
};

use crate::{background, browser::Browser, ipc::Reply, page, split, ui_thread, wide};

/// Nach einem Fensterwechsel wird so oft nachgesehen, in Sekunden Abstand. Spiele gehen erst nach dem Laden ins Vollbild.
/// Danach ist Ruhe bis zum nächsten Wechsel.
const LOOKS: [u32; 8] = [2, 3, 5, 10, 20, 40, 80, 160];
/// Ab dieser Last auf der Grafikkarte ist ein Vollbildfenster ein Spiel.
const LOAD: f64 = 25.0;
/// So lange darf kurz etwas anderes vorn sein, etwa ein Chat auf dem zweiten Bildschirm.
const GRACE: u32 = 4000;

#[derive(Default)]
pub struct State {
    hook: Option<Hook>,
    /// Zählt jeden Fensterwechsel mit. Ältere Prüfungen sind damit hinfällig.
    turn: u32,
    game: Option<Game>,
    /// Freigegebene Bytes beim letzten Mal.
    freed: u64,
    read: bool,
}
struct Hook(HWINEVENTHOOK);
impl Drop for Hook { fn drop(&mut self) { unsafe { _ = UnhookWinEvent(self.0) } } }

struct Game {
    window: isize,
    /// Der vordere Tab und die Oberfläche sind mit ausgeblendet, weil das Spiel sie verdeckt.
    covered: bool,
    /// Tabs, die der Turbo schlafen gelegt hat.
    slept: Vec<u32>,
}

impl State {
    pub fn on(&self) -> bool { self.game.is_some() }
    pub fn covered(&self) -> bool { self.game.as_ref().is_some_and(|g| g.covered) }
}

fn wanted(b: &Browser) -> bool { b.settings["turbo"] == true }
/// Ist dieser Tab gerade zu sehen? Die einzige Stelle, die das für den Turbo entscheidet.
fn seen(b: &Browser, tab: u32) -> bool { b.visible(tab) }
fn file(b: &Browser) -> PathBuf { b.dir.join("turbo.json") }

/// Beim Start und nach jeder Änderung der Einstellungen. Ist er aus, gibt es keinen Haken und keinen Zeitgeber.
pub fn settings_changed(b: &mut Browser) {
    if wanted(b) == b.turbo.hook.is_some() { return }
    b.turbo.turn = b.turbo.turn.wrapping_add(1);
    if !wanted(b) {
        end(b);
        b.turbo.hook = None;
        return;
    }
    let hook = unsafe { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(switched), 0, 0, WINEVENT_OUTOFCONTEXT) };
    b.turbo.hook = (!hook.is_invalid()).then_some(Hook(hook));
    if !std::mem::replace(&mut b.turbo.read, true) {
        let file = file(b);
        background(move || {
            let freed = std::fs::read(file).ok().and_then(|f| serde_json::from_slice::<Value>(&f).ok()).and_then(|v| v["freed"].as_u64()).unwrap_or(0);
            ui_thread::remote(move |b| if b.turbo.freed == 0 { b.turbo.freed = freed });
        });
    }
    front(b, unsafe { GetForegroundWindow() });
}

unsafe extern "system" fn switched(_: HWINEVENTHOOK, _: u32, window: HWND, _: i32, _: i32, _: u32, _: u32) {
    // Auf dem Test-Desktop öffnen auch andere Programme Fenster. Dort zählt nur, was `turbo.front` meldet.
    if !testing() { ui_thread::later(move |b| front(b, window)) }
}

/// Ein anderes Fenster ist vorn.
fn front(b: &mut Browser, window: HWND) {
    if !wanted(b) { return }
    b.turbo.turn = b.turbo.turn.wrapping_add(1);
    let turn = b.turbo.turn;
    if let Some(game) = &b.turbo.game {
        if game.window == window.0 as isize { return }
        if own(window) { return end(b) }
        // Zu oder nur kurz verlassen?
        let wait = if unsafe { IsWindow(Some(HWND(game.window as _))) }.as_bool() { GRACE } else { 1 };
        return ui_thread::after(wait, move |b| if b.turbo.turn == turn { end(b); front(b, unsafe { GetForegroundWindow() }) });
    }
    if !own(window) && !window.is_invalid() { look(turn, window, 0) }
}

/// Pellucid ist wieder da. Kommt zusätzlich zum Ereignis von Windows, damit nichts darauf wartet.
pub fn back(b: &mut Browser) { if b.turbo.on() { end(b) } }

fn look(turn: u32, window: HWND, step: usize) {
    let Some(wait) = LOOKS.get(step) else { return };
    ui_thread::after(wait * 1000, move |b| {
        if b.turbo.turn != turn || b.turbo.on() { return }
        if !fills_screen(window) { return look(turn, window, step + 1) }
        let target = window.0 as isize;
        background(move || {
            let game = is_game(HWND(target as _));
            ui_thread::remote(move |b| {
                if b.turbo.turn != turn || b.turbo.on() { return }
                if game { begin(b, HWND(target as _)) } else { look(turn, HWND(target as _), step + 1) }
            });
        });
    });
}

fn process(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}
fn own(window: HWND) -> bool { process(window) == std::process::id() }

/// Bedeckt das Fenster seinen ganzen Bildschirm samt Taskleiste?
fn fills_screen(window: HWND) -> bool {
    let (mut r, mut m) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
    unsafe {
        if !IsWindowVisible(window).as_bool() || GetWindowRect(window, &mut r).is_err() || !GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() { return false }
        let mut class = [0; 64];
        let n = GetClassNameW(window, &mut class).max(0) as usize;
        let class = String::from_utf16_lossy(class.get(..n).unwrap_or_default());
        // Desktop und Taskansicht sind genauso groß.
        if ["Progman", "WorkerW", "Shell_TrayWnd", "XamlExplorerHostIslandWindow", "MultitaskingViewFrame", "Windows.UI.Core.CoreWindow", "ForegroundStaging"].contains(&class.as_str()) { return false }
        // Ein maximiertes Fenster ragt über den Rand, hat aber eine Titelleiste.
        if GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 { return false }
    }
    let s = m.rcMonitor;
    r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom
}

/// Läuft auf einem eigenen Thread, die Messung dauert gut eine Sekunde.
fn is_game(window: HWND) -> bool {
    let pid = process(window);
    if pid == 0 || calm(&name(pid)) { return false }
    let exclusive = unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN);
    exclusive || graphics(pid) >= LOAD
}

/// Programme, die im Vollbild die Grafikkarte brauchen und trotzdem keine Spiele sind.
fn calm(name: &str) -> bool {
    const CALM: &[&str] = &["chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc", "pellucid", "msedgewebview2", "vlc", "mpv", "mpc-hc64", "mpc-hc", "mpc-be64", "wmplayer", "microsoft.media.player", "applicationframehost", "powerpnt", "mstsc", "vmconnect", "vmware", "virtualboxvm", "obs64", "teams", "ms-teams", "zoom", "discord", "spotify", "netflix", "explorer", "lockapp", "photos", "blender", "code", "devenv"];
    let name = name.to_lowercase();
    CALM.contains(&name.strip_suffix(".exe").unwrap_or(&name))
}

/// Name aus der Prozessliste von Windows, ohne den Prozess zu öffnen.
fn name(pid: u32) -> String {
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut found = String::new();
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
        let mut more = Process32FirstW(list, &mut entry).is_ok();
        while more {
            if entry.th32ProcessID == pid {
                found = String::from_utf16_lossy(entry.szExeFile.split(|c| *c == 0).next().unwrap_or_default());
                break;
            }
            more = Process32NextW(list, &mut entry).is_ok();
        }
        _ = CloseHandle(list);
    }
    found
}

/// Auslastung der Grafikkarte durch diesen Prozess in Prozent, wie im Task-Manager.
fn graphics(pid: u32) -> f64 {
    let (mut query, mut counter, mut total) = (PDH_HQUERY::default(), PDH_HCOUNTER::default(), 0.0);
    let path = wide(&format!("\\GPU Engine(pid_{pid}_*)\\Utilization Percentage"));
    unsafe {
        if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 { return 0.0 }
        if PdhAddEnglishCounterW(query, PCWSTR(path.as_ptr()), 0, &mut counter) == 0 && PdhCollectQueryData(query) == 0 {
            std::thread::sleep(Duration::from_millis(1200));
            if PdhCollectQueryData(query) == 0 {
                let (mut bytes, mut count) = (0, 0);
                PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, None);
                // Als Feld der Einträge angelegt, damit die Ausrichtung stimmt. Hinter ihnen stehen die Namen.
                let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); bytes as usize / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() + 1];
                if bytes > 0 && PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, Some(items.as_mut_ptr())) == 0 {
                    for item in items.iter().take(count as usize) {
                        let engine = item.szName.to_string().unwrap_or_default().to_lowercase();
                        // Video abspielen ist kein Spielen.
                        if item.FmtValue.CStatus == 0 && !engine.contains("video") && !engine.contains("copy") { total += item.FmtValue.Anonymous.doubleValue }
                    }
                }
            }
        }
        PdhCloseQuery(query);
    }
    total
}

// ---- Zurücktreten

/// Was der Nutzer angefangen hat zu schreiben, geht vor. `page::ask_all` fragt auch Rahmen anderer Websites.
const UNSAVED: &str = r#"(() => {
  const dirty = (doc) => {
    for (const el of doc.querySelectorAll('input, textarea')) {
      if (el.disabled || el.readOnly || ['hidden', 'submit', 'button', 'reset', 'image', 'search', 'range', 'color'].includes(el.type)) continue;
      // Viele Seiten füllen Felder selbst vor. `:user-…` passt nur, wenn der Nutzer dort etwas eingegeben hat.
      if (el !== doc.activeElement && !el.matches(':user-valid, :user-invalid')) continue;
      if (el.type === 'checkbox' || el.type === 'radio' ? el.checked !== el.defaultChecked : el.value !== el.defaultValue) return true;
    }
    if ([...doc.querySelectorAll('[contenteditable]:not([contenteditable="false"])')].some((el) => el.textContent.trim())) return true;
    for (const f of doc.querySelectorAll('iframe')) { try { if (f.contentDocument && dirty(f.contentDocument)) return true } catch {} }
    return false;
  };
  return dirty(document);
})()"#;

fn begin(b: &mut Browser, window: HWND) {
    if window != unsafe { GetForegroundWindow() } && !testing() { return }
    let same = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) == MonitorFromWindow(b.hwnd, MONITOR_DEFAULTTONEAREST) };
    // Auf dem zweiten Bildschirm bleibt die Seite zu sehen. Dann schlafen nur die Tabs dahinter.
    let covered = b.minimized() || same;
    b.turbo.game = Some(Game { window: window.0 as isize, covered, slept: vec![] });
    let turn = b.turbo.turn;
    let pids = family(b);
    let before = pids.clone();
    background(move || {
        let before = used(&before);
        ui_thread::remote(move |b| if b.turbo.on() { step_back(b, turn, covered, before, pids) });
    });
}

fn step_back(b: &mut Browser, turn: u32, covered: bool, before: u64, pids: Vec<u32>) {
    page::may_rest(b, move |b| {
        let ids: Vec<u32> = b.tabs.iter().map(|t| t.id).filter(|id| covered || !seen(b, *id)).filter(|id| page::rests(b, *id)).collect();
        for id in ids { page::ask_all(b, id, UNSAVED, move |b, unsaved| if !unsaved && b.turbo.on() { sleep(b, id) }) }
    });
    if covered {
        b.overlay.hide();
        if let Some(ui) = &b.ui { ui.show(false); low(&ui.web, true) }
        if let Some(web) = b.overlay.web() { low(web, true) }
    }
    priority(&pids, true);
    // Das Anhalten braucht einen Moment. Erst danach lohnt es, den eigenen Speicher abzugeben und zu messen.
    ui_thread::after(6000, move |b| if b.turbo.on() {
        let awake = b.tabs.iter().any(|t| t.view.is_some() && !t.napping && (covered || !seen(b, t.id)));
        let (all, file) = (family(b), file(b));
        background(move || {
            // Solange ein Tab wach bleibt, etwa für Musik, behalten die gemeinsamen Prozesse ihren Speicher.
            if covered && !awake { for pid in &all { with(*pid, PROCESS_QUERY_INFORMATION | PROCESS_SET_QUOTA, |p| unsafe { _ = EmptyWorkingSet(p) }) } }
            std::thread::sleep(Duration::from_secs(4));
            let freed = before.saturating_sub(used(&all));
            ui_thread::remote(move |b| if b.turbo.on() && b.turbo.turn == turn && freed > 0 {
                b.turbo.freed = freed;
                background(move || if let Err(e) = std::fs::write(&file, json!({"freed": freed}).to_string()) { eprintln!("turbo.json: {e}") });
            });
        });
    });
}

fn sleep(b: &mut Browser, id: u32) {
    let covered = b.turbo.covered();
    if seen(b, id) && !covered || !page::rests(b, id) { return }
    if let Some(v) = b.tab(id).and_then(|t| t.view.as_ref()) { v.show(false) }
    if let Some(g) = &mut b.turbo.game { g.slept.push(id) }
    page::nap(b, id);
}

/// Alles wie vorher. Was zu sehen ist, zuerst.
fn end(b: &mut Browser) {
    let Some(game) = b.turbo.game.take() else { return };
    priority(&family(b), false);
    if game.covered {
        if let Some(ui) = &b.ui { low(&ui.web, false) }
        if let Some(web) = b.overlay.web() { low(web, false) }
    }
    let front: Vec<u32> = b.tabs.iter().map(|t| t.id).filter(|id| seen(b, *id)).collect();
    for id in front { b.wake_view(id) }
    split::refresh(b);
    b.arrange();
    for id in game.slept { if let Some(t) = b.tab_mut(id) { page::rouse(t) } }
    b.changed();
}

fn low(web: &ICoreWebView2, on: bool) {
    let level = if on { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
    if let Ok(web) = web.cast::<ICoreWebView2_19>() { unsafe { _ = web.SetMemoryUsageTargetLevel(level) } }
}

/// Läuft dieser Prozess noch?
pub fn runs(pid: u32) -> bool {
    let mut on = false;
    with(pid, PROCESS_SYNCHRONIZE, |p| on = unsafe { WaitForSingleObject(p, 0) } == windows::Win32::Foundation::WAIT_TIMEOUT);
    on
}

/// Die eigenen Prozesse: Pellucid und die seiner WebView2-Laufzeit.
fn family(b: &Browser) -> Vec<u32> {
    let mut pids = vec![std::process::id()];
    if let Some(env) = b.env.as_ref().and_then(|e| e.cast::<ICoreWebView2Environment8>().ok()) {
        unsafe {
            let mut n = 0;
            let Ok(list) = env.GetProcessInfos() else { return pids };
            _ = list.Count(&mut n);
            for i in 0..n {
                let mut pid = 0;
                if list.GetValueAtIndex(i).and_then(|p| p.ProcessId(&mut pid)).is_ok() && pid > 0 { pids.push(pid as u32) }
            }
        }
    }
    pids
}
fn with(pid: u32, rights: PROCESS_ACCESS_RIGHTS, job: impl FnOnce(windows::Win32::Foundation::HANDLE)) {
    unsafe {
        let Ok(p) = OpenProcess(rights, false, pid) else { return };
        job(p);
        _ = CloseHandle(p);
    }
}
/// Arbeitsspeicher, den nur diese Prozesse belegen.
fn used(pids: &[u32]) -> u64 {
    pids.iter().map(|pid| {
        let sum = Cell::new(0);
        with(*pid, PROCESS_QUERY_LIMITED_INFORMATION, |p| {
            let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
            let mut m = PROCESS_MEMORY_COUNTERS_EX2 { cb: size, ..Default::default() };
            if unsafe { GetProcessMemoryInfo(p, &mut m as *mut _ as *mut _, size) }.is_ok() { sum.set(m.PrivateWorkingSetSize as u64) }
        });
        sum.get()
    }).sum()
}
/// Stellt die eigenen Prozesse hinter das Spiel. Was Chromium selbst schon niedriger eingestuft hat, bleibt so.
fn priority(pids: &[u32], back: bool) {
    let (from, to) = if back { (NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS) } else { (BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS) };
    for pid in pids {
        with(*pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION, |p| unsafe {
            if GetPriorityClass(p) == from.0 { _ = SetPriorityClass(p, to) }
        });
    }
}

/// Nur im Debug-Bau: Auf dem unsichtbaren Test-Desktop meldet Windows kein vorderes Fenster.
fn testing() -> bool { cfg!(debug_assertions) && std::env::var_os("PELLUCID_TURBO_TEST").is_some() }

/// `turbo.status` für die Zeile in den Einstellungen. `turbo.front {window}` gibt es nur zum Testen im Debug-Bau.
pub fn command(b: &mut Browser, cmd: &str, args: &Value, reply: Reply) {
    match cmd {
        "turbo.status" => reply.send(Ok(json!({"active": b.turbo.on(), "freed": b.turbo.freed}))),
        "turbo.front" if testing() => { front(b, HWND(args["window"].as_i64().unwrap_or(0) as _)); reply.ok() }
        _ => reply.send(Err("unbekannt".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browsers_and_players_are_no_games() {
        for name in ["chrome.exe", "VLC.exe", "msedge.exe", "explorer.exe"] { assert!(calm(name), "{name}") }
        for name in ["FortniteClient-Win64-Shipping.exe", "javaw.exe", "RDR2.exe", ""] { assert!(!calm(name), "{name}") }
    }

    #[test]
    fn own_process_is_found_and_measured() {
        let me = std::process::id();
        assert!(name(me).to_lowercase().starts_with("pellucid"));
        assert!(used(&[me]) > 0);
        assert_eq!(used(&[0]), 0);
    }
}
