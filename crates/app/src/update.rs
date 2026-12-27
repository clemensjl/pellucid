//! Pellucid hält sich selbst aktuell: im Hintergrund prüfen und laden, eingesetzt wird erst auf einen Klick.
//! Drei Teile: `manifest` (wem wir glauben), `program` (Programmordner), `setup` (Einrichten und Entfernen).
//! Stand und Befehle für die Oberfläche: `docs/ipc.md`.
mod manifest;
mod program;
mod setup;

use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, SystemTime},
};
use windows::{Win32::{Foundation::HWND, UI::WindowsAndMessaging::*}, core::PCWSTR};

use crate::{ai_bridge, background, brand, browser::Browser, import_bridge, ipc::Reply, single, ui_thread, wide};
use manifest::Manifest;

/// Nach dem ersten Bild, damit der Start nichts davon merkt.
const FIRST_LOOK: u32 = 20_000;
const TICK: u32 = 10 * 60_000;
/// Abstand zwischen zwei Anfragen, auch über Neustarts hinweg. Nach einem Fehlschlag früher.
const EVERY: u64 = 6 * 3_600_000;
const RETRY: u64 = 30 * 60_000;

/// Woher Updates kommen und wohin sie gehen.
#[derive(Clone)]
struct Place {
    base: String,
    key: [u8; 32],
    dir: PathBuf,
    /// Name des Eintrags unter „Installierte Apps“.
    id: &'static str,
    test: bool,
}
static PLACE: OnceLock<Place> = OnceLock::new();

impl Place {
    fn new(data: &Path) -> Self {
        let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Programs").join(brand::ID);
        let key = manifest::unhex(include_str!("../../../assets/update-key.pub")).unwrap_or_default();
        #[allow(unused_mut)]
        let mut place = Self { base: format!("{}/releases", brand::HOME), key, dir, id: brand::ID, test: false };
        // Nur im Entwicklerbau: andere Quelle, anderer Schlüssel, anderer Programmordner. Siehe docs/update.md.
        #[cfg(debug_assertions)]
        if let Some(t) = std::fs::read(data.join("update-test.json")).ok().and_then(|f| serde_json::from_slice::<Value>(&f).ok()) {
            place = Self {
                base: t["base"].as_str().unwrap_or_default().into(), dir: t["program"].as_str().unwrap_or_default().into(),
                key: t["key"].as_str().and_then(manifest::unhex).unwrap_or_default(), id: "PellucidTest", test: true,
            };
        }
        _ = data;
        place
    }
}
fn place() -> &'static Place { PLACE.get_or_init(|| Place::new(Path::new(""))) }

pub fn same(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| p.to_string_lossy().to_lowercase();
    plain(a) == plain(b) || a.canonicalize().is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b))
}
/// Läuft dieses Programm aus dem Programmordner? Nur dort tauscht es sich selbst.
fn inside(place: &Place) -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case(program::EXE)) && exe.parent().is_some_and(|d| same(d, &place.dir)))
}

// ---- Vor dem ersten Fenster

/// `pellucid.exe --uninstall`
pub fn uninstall(data: &Path) { setup::uninstall(PLACE.get_or_init(|| Place::new(data)), data) }

/// `true`: Ein anderes Pellucid hat übernommen, dieser Prozess ist fertig.
pub fn offer(data: &Path, own_data: bool, urls: &[String]) -> bool {
    let place = PLACE.get_or_init(|| Place::new(data));
    !inside(place) && (!own_data || place.test) && setup::offer(place, data, urls)
}

/// `true`: Diese Version ist hier zu oft nicht gestartet, die alte übernimmt. Erst fragen, wenn der Datenordner uns gehört,
/// sonst zählte jeder weitere Klick aufs Symbol als Fehlstart. Kostet im Normalfall einen Dateizugriff.
pub fn attempt() -> bool {
    let place = place();
    inside(place) && program::attempt(&place.dir) && std::process::Command::new(place.dir.join(program::EXE)).args(std::env::args_os().skip(1)).spawn().is_ok()
}

/// Nach einem Update kommen die Tabs wieder, auch wenn sie es sonst nicht sollen.
pub fn restarted() -> bool { std::env::args().any(|a| a == RESTARTED) }
const RESTARTED: &str = "--updated";

/// Wird nach dem Ende des letzten Fensters gestartet.
static NEXT: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn after_quit() {
    let Some(exe) = NEXT.lock().ok().and_then(|mut n| n.take()) else { return };
    // Sonst wartet die neue Version beim Start auf die Datenbank.
    import_bridge::wait_end(Duration::from_secs(10));
    single::release();
    let mut args = vec![RESTARTED.to_owned()];
    let mut own = std::env::args().skip_while(|a| a != "--data-dir").take(2).collect::<Vec<_>>();
    args.append(&mut own);
    program::start_and_watch(exe, args);
}

// ---- Zustand im laufenden Browser

#[derive(Default, Clone, Copy, PartialEq)]
enum Phase {
    #[default]
    None,
    Checking,
    Loading,
    /// Geladen und geprüft, ein Neustart genügt.
    Ready,
    /// Neue Version da, aber dieses Pellucid kann sich nicht selbst tauschen.
    Manual,
    Installing,
}

#[derive(Default)]
pub struct State {
    phase: Phase,
    offer: Option<Manifest>,
    progress: f64,
    /// "offline", "missing" (nichts veröffentlicht), "invalid" (Unterschrift), "damaged" (Prüfsumme), "folder" (Programmordner), "setup"
    error: &'static str,
    checked: u64,
    due: u64,
    /// Ein Prüflauf ist unterwegs.
    busy: bool,
    started: bool,
    /// Der Mensch will den Neustart.
    wanted: bool,
    /// Die neue Version liegt schon an ihrem Platz.
    swapped: bool,
    asking: bool,
}

fn now() -> u64 { SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }

fn status(b: &Browser) -> Value {
    let u = &b.update;
    let phase = match u.phase {
        Phase::None => "none", Phase::Checking => "checking", Phase::Loading => "loading",
        Phase::Ready => "ready", Phase::Manual => "manual", Phase::Installing => "installing",
    };
    json!({
        "phase": phase, "current": brand::VERSION, "version": u.offer.as_ref().map(Manifest::name), "notes": u.offer.as_ref().map(Manifest::notes),
        "progress": u.progress, "error": u.error, "checked": u.checked, "portable": !inside(place()),
        "bad": program::bad(&place().dir), "back": restarted() && program::bad(&place().dir).is_some(),
        "url": format!("{}/latest", place().base),
    })
}
fn tell(b: &Browser) { b.emit("update", status(b)) }

/// Das erste Bild ist da. Läuft nur einmal, auch wenn die Oberfläche neu lädt.
pub fn painted(b: &mut Browser) {
    if std::mem::replace(&mut b.update.started, true) { return }
    let place = place();
    if inside(place) {
        background(move || {
            program::settled(&place.dir);
            setup::refresh(place);
            // Die alte Version wartet noch auf dieses Bild und gibt ihre Datei erst danach frei.
            std::thread::sleep(Duration::from_secs(10));
            program::tidy(&place.dir);
        });
    }
    ui_thread::after(if place.test { 3000 } else { FIRST_LOOK }, tick);
}

fn tick(b: &mut Browser) {
    ui_thread::after(TICK, tick);
    if b.settings["auto_update"] != false && now() >= b.update.due { look(b, false) }
}

/// Prüft und lädt. `by_hand`: sofort und auch eine Version, die hier schon einmal nicht gestartet ist.
fn look(b: &mut Browser, by_hand: bool) {
    let u = &mut b.update;
    if u.busy || u.wanted || u.swapped { return }
    u.busy = true;
    if by_hand {
        (u.phase, u.error) = (Phase::Checking, "");
        tell(b);
    }
    let file = b.dir.join("update.json");
    background(move || {
        let found = search(place(), &file, by_hand);
        ui_thread::remote(move |b| {
            let u = &mut b.update;
            u.busy = false;
            // Mitten im Einsetzen zählt nur dessen Ausgang. Der nächste Prüflauf findet die Antwort im Zwischenspeicher.
            if u.phase == Phase::Installing { return }
            u.checked = found.checked;
            u.due = if found.error.is_empty() { found.checked + EVERY } else if found.error == "missing" { now() + EVERY } else { now() + RETRY };
            // Ohne Netz bleibt gültig, was schon bereitliegt.
            if !matches!(found.error, "offline" | "missing") || matches!(u.phase, Phase::Checking | Phase::Loading) { (u.phase, u.offer) = (found.phase, found.offer) }
            u.error = found.error;
            tell(b);
        });
    });
}

struct Found { phase: Phase, offer: Option<Manifest>, error: &'static str, checked: u64 }

fn search(place: &Place, file: &Path, by_hand: bool) -> Found {
    // Die letzte Antwort gilt weiter, bis die nächste fällig ist. Geprüft wird sie jedes Mal neu.
    let last: Value = std::fs::read(file).ok().and_then(|f| serde_json::from_slice(&f).ok()).unwrap_or_default();
    let (before, now) = (last["checked"].as_u64().unwrap_or(0), now());
    let fresh = !by_hand && before <= now && now - before < EVERY;
    let (fetched, offline) = if fresh { (None, "") } else {
        match manifest::fetch_text(&format!("{}/latest/download/update.json", place.base)) {
            Ok(text) => (Some(text), ""),
            Err(why) => (None, why),
        }
    };
    let checked = if fetched.is_some() { now } else { before };
    let answer = fetched.as_deref().or(last["answer"].as_str());
    let nothing = |error| Found { phase: Phase::None, offer: None, error, checked };

    let Some(answer) = answer else { return nothing(offline) };
    let Some(offer) = manifest::open(answer, &place.key) else { return nothing(if offline.is_empty() { "invalid" } else { offline }) };
    if fetched.is_some() { _ = std::fs::write(file, json!({"checked": checked, "answer": answer}).to_string()) }
    // Nur vorwärts.
    if offer.version <= manifest::own_version() { return nothing(offline) }
    if !by_hand && program::bad(&place.dir).as_deref() == Some(&offer.name()) { return nothing(offline) }
    let done = |phase, error, offer| Found { phase, offer: Some(offer), error, checked };
    if !inside(place) || manifest::own_version() < offer.oldest { return done(Phase::Manual, offline, offer) }
    if program::already(&place.dir).is_some_and(|v| v >= offer.version) { return done(Phase::Ready, offline, offer) }
    match load(place, &offer) {
        Ok(()) => done(Phase::Ready, offline, offer),
        // Kein Schreibrecht: Dann bleibt der Weg über den Browser.
        Err("folder") => done(Phase::Manual, "folder", offer),
        Err(why) => done(Phase::None, why, offer),
    }
}

fn load(place: &Place, offer: &Manifest) -> Result<(), &'static str> {
    let (new, part) = (place.dir.join(program::NEW), place.dir.join(program::PART));
    // Lädt gerade ein anderes Profil, ist das Warten darauf der schnellere Weg.
    let _lock = program::lock(&place.dir, Duration::from_secs(120)).ok_or("folder")?;
    if offer.fits(&new) { return Ok(()) }
    _ = std::fs::remove_file(&new);
    let shown = offer.clone();
    let progress = move |share: f64| {
        let offer = shown.clone();
        ui_thread::remote(move |b| {
            if !b.update.busy { return }
            (b.update.phase, b.update.progress, b.update.offer) = (Phase::Loading, share, Some(offer));
            tell(b);
        });
    };
    progress(0.0);
    let result = manifest::fetch_file(&format!("{}/download/v{}/{}", place.base, offer.name(), program::EXE), offer.size, &part, progress)
        .and_then(|_| if offer.fits(&part) { Ok(()) } else { Err("damaged") })
        .and_then(|_| std::fs::rename(&part, &new).map_err(|_| "folder"));
    if result.is_err() { _ = std::fs::remove_file(part) }
    result
}

// ---- Einsetzen

pub fn command(b: &mut Browser, cmd: &str, reply: Reply) {
    match cmd {
        "update.status" => return reply.send(Ok(status(b))),
        "update.check" => look(b, true),
        "update.install" => if b.update.phase == Phase::Ready { restart(b, go) },
        "update.setup" => if !inside(place()) { restart(b, set_up) },
        _ => return reply.send(Err(format!("{cmd} gibt es nicht"))),
    }
    reply.ok();
}

/// Erst KI und Übernahme aus einem anderen Browser, dann die Downloads (`page::may_quit`), dann der Tausch in `before_quit`.
fn restart(b: &mut Browser, go: fn(&mut Browser)) {
    if b.update.wanted || b.update.asking { return }
    let (ai, import) = (ai_bridge::running(b) > 0, import_bridge::busy());
    if !ai && !import { return go(b) }
    b.update.asking = true;
    let text = match (b.german(), import) {
        (true, false) => "Die KI arbeitet noch an einem Auftrag, der dann abbricht. Trotzdem neu starten?",
        (false, false) => "The AI is still working on a task. Restarting will stop it. Restart anyway?",
        (true, true) => "Die Übernahme aus dem anderen Browser läuft noch und bricht dann ab. Trotzdem neu starten?",
        (false, true) => "Pellucid is still importing from another browser. Restarting will cancel the import. Restart anyway?",
    };
    let (hwnd, text, title) = (b.hwnd.0 as isize, wide(text), wide(brand::NAME));
    background(move || {
        let answer = unsafe { MessageBoxW(Some(HWND(hwnd as _)), PCWSTR(text.as_ptr()), PCWSTR(title.as_ptr()), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) };
        ui_thread::remote(move |b| {
            b.update.asking = false;
            if answer == IDYES { go(b) }
        });
    });
}

pub fn go(b: &mut Browser) {
    b.update.wanted = true;
    b.quit();
}

/// Hält einen schon beschlossenen Neustart an. `false`: Es war keiner.
pub fn hold(b: &mut Browser) -> bool {
    if !b.update.wanted { return false }
    stay(b);
    true
}
/// Beim Beenden doch geblieben.
pub fn stay(b: &mut Browser) {
    let u = &mut b.update;
    u.wanted = false;
    // Nach dem Einrichten wartet keine neue Version. Dieses Pellucid sucht weiter und bietet das Einrichten wieder an.
    if u.phase != Phase::Ready { u.swapped = false }
    tell(b);
}

/// Aus `Browser::quit`, wenn nichts mehr dagegenspricht. `true`: Der Tausch läuft noch, `quit` kommt danach wieder.
pub fn before_quit(b: &mut Browser) -> bool {
    let u = &mut b.update;
    if !u.wanted { return false }
    if u.swapped {
        if let Ok(mut next) = NEXT.lock() { *next = Some(place().dir.join(program::EXE)) }
        return false;
    }
    if u.phase == Phase::Installing { return true }
    let Some(offer) = u.offer.clone() else { u.wanted = false; return true };
    u.phase = Phase::Installing;
    tell(b);
    background(move || {
        let result = program::swap(&place().dir, &offer);
        ui_thread::remote(move |b| finish(b, result, Phase::Ready, Phase::None));
    });
    true
}

fn finish(b: &mut Browser, result: Result<(), &'static str>, done: Phase, otherwise: Phase) {
    let u = &mut b.update;
    match result {
        Ok(()) => {
            (u.swapped, u.phase) = (true, done);
            b.quit();
        }
        Err(why) => {
            (u.wanted, u.phase, u.error, u.due) = (false, otherwise, why, now() + RETRY);
            // Das Ja zum Abbrechen der Downloads galt nur diesem Neustart.
            b.page.downloads.quit_confirmed = false;
            tell(b);
        }
    }
}

/// Aus den Einstellungen eines nicht eingerichteten Pellucid. Danach läuft das eingerichtete weiter.
fn set_up(b: &mut Browser) {
    // Ein laufender Prüflauf meldet sich nicht mehr, „wird geprüft“ bliebe sonst stehen.
    let before = if b.update.phase == Phase::Manual { Phase::Manual } else { Phase::None };
    b.update.phase = Phase::Installing;
    b.update.wanted = true;
    tell(b);
    background(move || {
        unsafe { _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let result = setup::install(place()).map_err(|_| "setup");
        ui_thread::remote(move |b| finish(b, result, before, before));
    });
}
