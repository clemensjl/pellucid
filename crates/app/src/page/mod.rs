//! Funktionen rund um die geladene Webseite. Je Thema ein Modul, hier die Verdrahtung.
pub mod default_app;
mod downloads;
pub mod dialogs;
mod entries;
mod failure;
pub mod menu;
mod permissions;
mod performance;
pub mod repost;
pub mod safety;
mod sleep;
mod spelling;

use serde_json::{Value, json};
use std::{
    collections::{HashMap, hash_map::Entry},
    cell::Cell,
    rc::Rc,
    sync::{Mutex, atomic::{AtomicU64, Ordering}},
    time::{Duration, Instant},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{BOOL, Interface, PCWSTR, Result};

use crate::{background, browser::{Browser, Tab}, extensions, groups, icons, ipc::Reply, mini, palette, pdf, preload, private, reader, ui_thread, view::View, wide};

pub use downloads::dialog_gone;

/// Was dieses Paket sich merkt. Hängt an `Browser::page`.
#[derive(Default)]
pub struct State {
    pub downloads: downloads::Downloads,
    permissions: permissions::Permissions,
    menu: menu::Menu,
    dialogs: dialogs::Dialogs,
    /// Je Tab, ob sein nächstes Neuladen ein Formular senden darf.
    gates: HashMap<u32, Rc<repost::Gate>>,
    sleep: sleep::Sleep,
    find: HashMap<u32, Find>,
    /// Zoom je Website in Prozent. 100 steht nicht drin.
    zoom: HashMap<String, u32>,
    /// Zoom, den wir der WebView zuletzt gegeben haben. Alles andere kam vom Mausrad.
    zoom_set: HashMap<u32, u32>,
    /// Eingebettete Rahmen je Tab, mit ihrer Kennung.
    frames: HashMap<u32, Vec<(u32, ICoreWebView2Frame2)>>,
    /// Letzter Neuaufbau nach einem Absturz der WebView2-Laufzeit.
    restarted: Option<Instant>,
    /// Unsichtbare View im Profil der Webseiten, siehe `web`.
    helper: Option<View>,
    helper_used: Option<Instant>,
    /// Erst wahr, wenn die gespeicherte Datei gelesen ist. Vorher wird nichts geschrieben.
    loaded: bool,
}

impl State {
    pub fn frames_of(&self, tab: u32) -> impl Iterator<Item = &ICoreWebView2Frame2> { self.frames.get(&tab).into_iter().flatten().map(|f| &f.1) }
}

struct Find { com: ICoreWebView2Find, text: String, waiting: Option<Reply>, asked: u32, told: (i32, i32) }

const TICK: u32 = 2000;

/// Einmal beim Start: Gemerktes laden, Takt anwerfen.
pub fn start(b: &Browser) {
    let file = b.dir.join("page.json");
    background(move || {
        let saved = std::fs::read(file).ok().and_then(|f| serde_json::from_slice::<Value>(&f).ok()).unwrap_or_default();
        ui_thread::remote(move |b| {
            for (host, percent) in saved["zoom"].as_object().into_iter().flatten() {
                if let Some(p) = percent.as_u64() { b.page.zoom.entry(host.clone()).or_insert(p as u32); }
            }
            b.page.downloads.restore(&saved["downloads"]);
            b.page.loaded = true;
            for id in b.tabs.iter().map(|t| t.id).collect::<Vec<_>>() { apply_zoom(b, id) }
        });
    });
    ui_thread::after(TICK, tick);
}

fn tick(b: &mut Browser) {
    ui_thread::after(TICK, tick);
    // Farbe ändert sich auch ohne Navigation, etwa beim Umschalten auf dunkel.
    if !b.minimized() && !b.turbo.covered() { measure_color(b, b.active) }
    permissions::expire(b);
    downloads::check(b);
    sleep::check(b);
    if b.page.find.is_empty() && b.page.frames.is_empty() && b.page.zoom_set.is_empty() { return }
    let open: std::collections::HashSet<u32> = b.tabs.iter().map(|t| t.id).collect();
    b.page.find.retain(|id, _| open.contains(id));
    b.page.frames.retain(|id, _| open.contains(id));
    b.page.zoom_set.retain(|id, _| open.contains(id));
}

/// Schreibt den Stand im Hintergrund. Ein älterer Stand überschreibt nie einen neueren.
fn save(b: &Browser) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    static WRITTEN: Mutex<u64> = Mutex::new(0);
    if !b.page.loaded || private::on() { return }
    let (file, nr) = (b.dir.join("page.json"), NEXT.fetch_add(1, Ordering::Relaxed));
    let data = json!({"zoom": b.page.zoom, "downloads": b.page.downloads.saved()}).to_string();
    background(move || {
        let mut written = WRITTEN.lock().unwrap();
        if *written > nr { return }
        *written = nr;
        let part = file.with_extension("part");
        if let Err(e) = std::fs::write(&part, data).and_then(|_| std::fs::rename(&part, &file)) { eprintln!("page.json: {e}") }
    });
}

/// Merkt sich in jedem Dokument den letzten Klick. Nur so ist nach einem Mittelklick sicher,
/// dass der neue Tab in den Hintergrund soll: Beim Ereignis ist die Taste längst losgelassen.
const LAST_CLICK: &str = r#"(() => {
  let last = null;
  const note = (e) => { if (e.isTrusted) last = [performance.now(), e.button === 1 || e.ctrlKey, e.shiftKey]; };
  addEventListener('click', note, true);
  addEventListener('auxclick', note, true);
  Object.defineProperty(window, Symbol.for('pellucid.click'), {
    value: () => last && performance.now() - last[0] < 3000 ? [last[1], last[2]] : null });
})()"#;
const ASK_CLICK: &str = "window[Symbol.for('pellucid.click')]?.()";

/// Überspringt die Überblendung beim Wechsel zwischen zwei Seiten derselben Website (`@view-transition`).
/// WebView2 hält dafür das Zeichnen an und löst es erst nach einem Zeitlimit von 300 ms wieder, die neue Seite
/// stünde also so lange fertig, aber unsichtbar da. Überblendungen innerhalb einer Seite bleiben.
const NO_PAGE_FADE: &str = r#"addEventListener('pageswap', ({ viewTransition: fade }) => {
  if (!fade) return;
  // Sonst meldet die Seite das Überspringen als unbehandelten Fehler.
  for (const p of [fade.ready, fade.finished]) p.catch(() => {});
  fade.skipTransition();
}, true)"#;

/// Manche Seiten sperren den Rechtsklick. Mit Umschalt kommt unser Menü trotzdem, wie in Firefox.
const OWN_MENU: &str = "addEventListener('contextmenu', (e) => { if (e.isTrusted && e.shiftKey && e.button === 2) e.stopImmediatePropagation(); }, true)";

/// Fragt den Rahmen, aus dem der neue Tab kommt. Antwort: `[Mittelklick oder Strg, Umschalt]` oder `null`.
pub fn ask_click(b: &Browser, tab: u32, args: &ICoreWebView2NewWindowRequestedEventArgs, done: impl FnOnce(&mut Browser, String) + 'static) {
    let mut frame = 0;
    let info = args.cast::<ICoreWebView2NewWindowRequestedEventArgs3>().and_then(|a| unsafe { a.OriginalSourceFrameInfo() });
    if let Ok(info) = info.and_then(|i| i.cast::<ICoreWebView2FrameInfo2>()) { unsafe { _ = info.FrameId(&mut frame) } }
    if let Some((_, frame)) = b.page.frames.get(&tab).and_then(|all| all.iter().find(|f| f.0 == frame)) {
        let (js, mut done) = (wide(ASK_CLICK), Some(done));
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |_, answer| {
            if let Some(done) = done.take() { ui_thread::later(move |b| done(b, answer)) }
            Ok(())
        }));
        unsafe { _ = frame.ExecuteScript(PCWSTR(js.as_ptr()), &handler) };
    } else if let Some(view) = b.tab(tab).and_then(|t| t.view.as_ref()) {
        view.eval(ASK_CLICK, done);
    }
}

fn watch_frames(tab: u32, web: &ICoreWebView2) -> Result<()> {
    let mut token = 0;
    unsafe {
        web.cast::<ICoreWebView2_4>()?.add_FrameCreated(&FrameCreatedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let frame = args.Frame()?;
            let (mut id, mut token) = (0, 0);
            frame.cast::<ICoreWebView2Frame5>()?.FrameId(&mut id)?;
            frame.add_Destroyed(&FrameDestroyedEventHandler::create(Box::new(move |_, _| {
                ui_thread::later(move |b| if let Some(all) = b.page.frames.get_mut(&tab) { all.retain(|f| f.0 != id) });
                Ok(())
            })), &mut token)?;
            let frame = frame.cast()?;
            ui_thread::later(move |b| b.page.frames.entry(tab).or_default().push((id, frame)));
            Ok(())
        })), &mut token)
    }
}

/// Wird für jede neue Webseiten-View einmal aufgerufen, bevor sie etwas lädt.
pub fn attach(b: &mut Browser, tab: u32, view: &View) {
    if let Err(e) = b.guard(tab, &view.web) { eprintln!("Schild: {e}") }
    if let Err(e) = watch(b, tab, view) { eprintln!("Seite: {e}") }
    if let Err(e) = downloads::watch(tab, &view.web) { eprintln!("Downloads: {e}") }
    if let Err(e) = permissions::watch(tab, &view.web) { eprintln!("Berechtigungen: {e}") }
    if let Err(e) = icons::watch(tab, &view.web) { eprintln!("Symbol: {e}") }
    if let Err(e) = safety::watch(tab, &view.web) { eprintln!("Verbindung: {e}") }
    if let Err(e) = menu::watch(menu::From::Tab(tab), &view.web) { eprintln!("Menü: {e}") }
    if let Err(e) = pdf::attach(b, tab, view) { eprintln!("PDF: {e}") }
}

fn watch(b: &Browser, tab: u32, view: &View) -> Result<()> {
    let web = &view.web;
    let mut token = 0;
    unsafe {
        for js in [LAST_CLICK, NO_PAGE_FADE, OWN_MENU, sleep::WATCH_EDITS] {
            let js = wide(js);
            web.AddScriptToExecuteOnDocumentCreated(PCWSTR(js.as_ptr()), None)?;
        }
        palette::watch(tab, web)?;
        failure::watch(tab, web)?;
        dialogs::watch(tab, web)?;
        watch_process(tab, web)?;
        watch_frames(tab, web)?;
        color_scheme(b, web);
        downloads::folder(b);

        let web8: ICoreWebView2_8 = web.cast()?;
        if b.tab(tab).is_some_and(|t| t.muted) { web8.SetIsMuted(true)? }
        web8.add_IsDocumentPlayingAudioChanged(&IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |web, _| {
            let mut on = BOOL(0);
            if let Some(web) = web.and_then(|w| w.cast::<ICoreWebView2_8>().ok()) { web.IsDocumentPlayingAudio(&mut on)? }
            ui_thread::later(move |b| b.page_says(tab, |t| t.audible = on.as_bool()));
            Ok(())
        })), &mut token)?;

        view.controller.add_ZoomFactorChanged(&ZoomFactorChangedEventHandler::create(Box::new(move |controller, _| {
            let mut factor = 1.0;
            if let Some(c) = controller { c.ZoomFactor(&mut factor)? }
            ui_thread::later(move |b| zoom_changed(b, tab, (factor * 100.0).round() as u32));
            Ok(())
        })), &mut token)?;

        web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, args| {
            if repost::stopped(args.as_ref()) { return Ok(()) }
            ui_thread::later(move |b| { permissions::left(b, tab); menu::left(b, tab); dialogs::left(b, tab) });
            Ok(())
        })), &mut token)?;
        web.add_SourceChanged(&SourceChangedEventHandler::create(Box::new(move |_, args| {
            let mut fresh = BOOL(0);
            if let Some(a) = args { a.IsNewDocument(&mut fresh)? }
            ui_thread::later(move |b| {
                if fresh.as_bool() {
                    sleep::left(b, tab);
                    preload::left(b, tab);
                    // Die Suche endet mit dem Dokument.
                    if let Some(f) = b.page.find.get_mut(&tab) { f.text.clear() }
                }
                apply_zoom(b, tab);
                measure_color(b, tab);
            });
            Ok(())
        })), &mut token)?;
        web.cast::<ICoreWebView2_2>()?.add_DOMContentLoaded(&DOMContentLoadedEventHandler::create(Box::new(move |_, _| {
            ui_thread::later(move |b| measure_color(b, tab));
            Ok(())
        })), &mut token)?;
        web.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |_, _| {
            ui_thread::later(move |b| measure_color(b, tab));
            Ok(())
        })), &mut token)?;
        sleep::watch(tab, web)
    }
}

/// Vergisst, was an der bisherigen Laufzeit hing.
pub fn engine_gone(b: &mut Browser) {
    b.pdf.forget_all();
    let state = &mut b.page;
    (state.find, state.zoom_set, state.frames) = Default::default();
    state.permissions = Default::default();
    state.menu = Default::default();
    state.dialogs = Default::default();
    state.gates = Default::default();
    state.downloads.engine_gone();
    state.helper = None;
    preload::engine_gone(b);
    reader::engine_gone(b);
    save(b);
}

/// Gibt eine View im Profil der Webseiten. Die Oberfläche hat ein eigenes, darum springt ohne offene Webseite
/// kurz eine unsichtbare ein.
pub fn web(b: &mut Browser, then: impl FnOnce(&mut Browser, Result<ICoreWebView2>) + 'static) {
    if let Some(web) = b.tabs.iter().find_map(|t| t.view.as_ref()).map(|v| v.web.clone()) { return then(b, Ok(web)) }
    helper(b, then);
}
fn helper(b: &mut Browser, then: impl FnOnce(&mut Browser, Result<ICoreWebView2>) + 'static) {
    const IDLE: Duration = Duration::from_secs(60);
    b.page.helper_used = Some(Instant::now());
    if let Some(web) = b.page.helper.as_ref().map(|v| v.web.clone()) { return then(b, Ok(web)) }
    let Some(env) = b.env.clone() else { return then(b, Err(windows::core::Error::empty())) };
    View::create(&env, b.hwnd, false, move |b, view| {
        let web = view.map(|v| {
            v.show(false);
            _ = downloads::watch_bubble(&v.web);
            color_scheme(b, &v.web);
            b.page.helper.insert(v).web.clone()
        });
        fn idle(b: &mut Browser) {
            if b.page.downloads.reviewing.is_some() || b.page.helper_used.is_some_and(|t| t.elapsed() < IDLE) { return ui_thread::after(10_000, idle) }
            b.page.helper = None;
        }
        idle(b);
        then(b, web);
    });
}

/// Auch für die Oberfläche: Stirbt ihr Prozess, lädt sie neu, statt schwarz zu bleiben.
pub fn watch_ui(web: &ICoreWebView2) {
    if let Err(e) = watch_process(UI, web) { eprintln!("Oberfläche: {e}") }
    if let Err(e) = downloads::watch_bubble(web) { eprintln!("Oberfläche: {e}") }
    watch_fields(menu::From::Bar, web);
}
/// Eingabefelder der Oberfläche bekommen dasselbe Menü. Überall sonst dort regelt das Skript den Rechtsklick.
fn watch_fields(from: menu::From, web: &ICoreWebView2) {
    let on = unsafe { web.Settings().and_then(|s| s.SetAreDefaultContextMenusEnabled(true)) };
    if let Err(e) = on.and_then(|_| menu::watch(from, web)) { eprintln!("Menü: {e}") }
}
pub fn watch_overlay(web: &ICoreWebView2) {
    if let Err(e) = watch_process(OVERLAY, web) { eprintln!("Overlay: {e}") }
    watch_fields(menu::From::Overlay, web);
}
/// Popup einer Erweiterung: Rechtsklick und Farben wie auf Webseiten.
pub fn watch_popup(b: &Browser, web: &ICoreWebView2) {
    color_scheme(b, web);
    if let Err(e) = menu::watch(menu::From::Popup, web).and_then(|_| dialogs::watch(dialogs::POPUP, web)) { eprintln!("Popup: {e}") }
}
pub fn watch_mini(web: &ICoreWebView2) {
    if let Err(e) = watch_process(MINI, web) { eprintln!("Mini-Player: {e}") }
}
/// Keine echten Tabs, deren Kennungen beginnen bei 1.
const UI: u32 = 0;
const OVERLAY: u32 = u32::MAX;
const MINI: u32 = u32::MAX - 1;

fn watch_process(tab: u32, web: &ICoreWebView2) -> Result<()> {
    let mut token = 0;
    unsafe {
        web.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED;
            if let Some(a) = args { a.ProcessFailedKind(&mut kind)? }
            match kind {
                // Trifft alle Views zugleich. Der erste Bericht baut neu auf, die übrigen kommen von alten Views.
                COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED if tab == UI => ui_thread::later(|b| {
                    engine_gone(b);
                    // Stürzt sie gleich wieder ab, hilft auch der nächste Versuch nicht.
                    if b.page.restarted.replace(Instant::now()).is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
                        return b.fatal(if b.german() { "WebView2 von Microsoft ist mehrmals hintereinander abgestürzt. Deine Tabs sind gespeichert. Starte Pellucid neu, und wenn das nicht hilft, den PC." }
                            else { "Microsoft WebView2 crashed several times in a row. Your tabs are saved. Restart Pellucid. If that doesn’t help, restart your PC." });
                    }
                    b.restart_engine();
                }),
                COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => ui_thread::later(move |b| {
                    if tab == OVERLAY { return b.overlay.reload() }
                    if tab == MINI { return mini::controls_gone(b) }
                    mini::forget(b, tab);
                    if tab == UI {
                        if let Some(ui) = &b.ui { _ = ui.web.Reload() }
                        return;
                    }
                    // Von ihr kommt kein fertiges Bild mehr.
                    if tab == b.active { crate::full::settle(b) }
                    permissions::left(b, tab);
                    b.patch(tab, |t| (t.loading, t.audible) = (false, false));
                    if pdf::page_gone(b, tab) { return }
                    b.emit("page.failed", json!({"tab": tab}));
                }),
                _ => {}
            }
            Ok(())
        })), &mut token)
    }
}

/// Webseiten und das Rechtsklick-Menü folgen der Hell/Dunkel-Wahl von Pellucid.
pub fn color_scheme(b: &Browser, web: &ICoreWebView2) {
    let scheme = match b.settings["theme"].as_str() {
        Some("dark") => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
        Some("light") => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
        _ => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
    };
    unsafe {
        if let Ok(profile) = web.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()) { _ = profile.SetPreferredColorScheme(scheme) }
    }
}

pub fn settings_changed(b: &Browser) {
    // Die Wahl gilt je Profil: einmal für die Oberfläche, einmal für alle Webseiten.
    for v in b.ui.iter().chain(b.tabs.iter().find_map(|t| t.view.as_ref())) { color_scheme(b, &v.web) }
    downloads::folder(b);
    for v in b.tabs.iter().filter_map(|t| t.view.as_ref()) { save_forms(&v.web, b.settings["save_passwords"] != false) }
}

/// Weckt einen schlafenden Tab. Vor jedem Zugriff auf seine Seite nötig, sonst antwortet sie nicht.
pub fn rouse(tab: &mut Tab) { sleep::rouse(tab) }
pub use sleep::{allowed_captures as may_rest, defer_link, nap, rests, target as memory_target};

/// Fragt eine Seite und alle ihre Rahmen. Wahr, sobald einer mit `true` antwortet.
pub fn ask_all(b: &Browser, tab: u32, js: &str, done: impl FnOnce(&mut Browser, bool) + 'static) {
    let Some(view) = b.tab(tab).and_then(|t| t.view.as_ref()) else { return };
    let frames: Vec<_> = b.page.frames.get(&tab).into_iter().flatten().map(|f| f.1.clone()).collect();
    let (open, yes, done) = (Rc::new(Cell::new(frames.len() + 1)), Rc::new(Cell::new(false)), Rc::new(Cell::new(Some(done))));
    let answer = move |b: &mut Browser, json: &str| {
        if json == "true" { yes.set(true) }
        open.set(open.get().saturating_sub(1));
        if open.get() == 0 && let Some(done) = done.take() { done(b, yes.get()) }
    };
    let code = wide(js);
    for frame in frames {
        let mut one = Some(answer.clone());
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |_, json| {
            if let Some(one) = one.take() { ui_thread::later(move |b| one(b, &json)) }
            Ok(())
        }));
        if unsafe { frame.ExecuteScript(PCWSTR(code.as_ptr()), &handler) }.is_err() {
            let one = answer.clone();
            ui_thread::later(move |b| one(b, "null"));
        }
    }
    view.eval(js, move |b, json| answer(b, &json));
}

/// Soll ein neuer Tab im Hintergrund aufgehen?
pub fn in_background(middle_or_ctrl: bool, shift: bool) -> bool { middle_or_ctrl && !shift }

pub use default_app::{moved, unregister};

/// Vor dem Beenden: Laufen noch Downloads, wird einmal gefragt. `true` heißt sofort beenden.
pub fn may_quit(b: &mut Browser) -> bool { downloads::may_quit(b) }

/// Der Tab geht zu. Lädt er gerade etwas herunter, lebt seine View unsichtbar bis zum Ende weiter.
pub fn closing(b: &mut Browser, tab: u32, view: Option<View>) {
    permissions::left(b, tab);
    menu::left(b, tab);
    dialogs::left(b, tab);
    pdf::closed(b, tab);
    // Alles, was an dieser View hing. Der Tab kann mit einer neuen weiterleben.
    if let Some(Find { waiting: Some(reply), .. }) = b.page.find.remove(&tab) { reply.send(Ok(json!({"current": 0, "total": 0}))) }
    preload::closed(b, tab);
    reader::closed(b, tab);
    b.page.zoom_set.remove(&tab);
    b.page.frames.remove(&tab);
    b.page.gates.remove(&tab);
    b.palette.mute.remove(&tab);
    let view = match view {
        Some(v) if extensions::called_lately(b) && !b.page.downloads.running_in(tab) => {
            v.show(false);
            v.navigate("about:blank");
            return extensions::let_go(b, v);
        }
        v => v,
    };
    downloads::closing(b, tab, view);
}

// ---- Farbe der Website

/// `theme-color`, sonst die wirkliche Farbe oben auf der Seite. Verändert nichts an der Seite.
const COLOR: &str = r#"(() => {
  const rgba = (c) => {
    let m = /^rgba?\((\d+), (\d+), (\d+)(?:, ([\d.]+))?\)$/.exec(c);
    if (m) return [+m[1], +m[2], +m[3], m[4] === undefined ? 1 : +m[4]];
    m = /^#([\da-f]{6})$/i.exec(c);
    if (m) { const n = parseInt(m[1], 16); return [n >> 16, n >> 8 & 255, n & 255, 1]; }
    if (!CSS.supports('color', c)) return null;
    const g = new OffscreenCanvas(1, 1).getContext('2d');
    g.fillStyle = c; g.fillRect(0, 0, 1, 1);
    const d = g.getImageData(0, 0, 1, 1).data;
    return [d[0], d[1], d[2], d[3] / 255];
  };
  const hex = (c) => '#' + c.slice(0, 3).map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');
  for (const m of document.querySelectorAll('meta[name="theme-color" i]')) {
    if (m.media && !matchMedia(m.media).matches) continue;
    const c = rgba(m.content.trim().toLowerCase());
    if (c && c[3] > 0.5) return hex(c);
  }
  if (!document.body) return '';
  const layers = [];
  let e = document.elementFromPoint(innerWidth / 2, 3) || document.body;
  for (; e; e = e.parentElement || e.getRootNode().host) {
    const c = rgba(getComputedStyle(e).backgroundColor);
    if (c && c[3] > 0) layers.push(c);
    if (c && c[3] === 1) break;
  }
  if (!layers.length || layers.at(-1)[3] < 1) {
    const body = rgba(getComputedStyle(document.body).backgroundColor);
    const scheme = getComputedStyle(document.documentElement).colorScheme;
    const dark = scheme.includes('dark') && (!scheme.includes('light') || matchMedia('(prefers-color-scheme: dark)').matches);
    layers.push(body && body[3] === 1 ? body : dark ? [18, 18, 18, 1] : [255, 255, 255, 1]);
  }
  return hex(layers.reduceRight((under, c) => under.map((v, i) => i < 3 ? v + (c[i] - v) * c[3] : 1)));
})()"#;

fn measure_color(b: &Browser, id: u32) {
    let Some(tab) = b.tab(id) else { return };
    let Some(view) = &tab.view else { return };
    if tab.napping { return }
    view.eval(COLOR, move |b, json| {
        let Ok(Value::String(color)) = serde_json::from_str(&json) else { return };
        let valid = color.len() == 7 && color.starts_with('#') && color[1..].bytes().all(|c| c.is_ascii_hexdigit());
        if valid && b.tab(id).is_some_and(|t| t.color != color) { b.patch(id, |t| t.color = color) }
    });
}

// ---- Zoom

const STEPS: [u32; 17] = [25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500];

fn step(now: u32, delta: i64) -> u32 {
    match delta {
        1.. => STEPS.into_iter().find(|s| *s > now).unwrap_or(500),
        0 => 100,
        _ => STEPS.into_iter().rev().find(|s| *s < now).unwrap_or(25),
    }
}

pub fn host(url: &str) -> &str {
    let Some((scheme, rest)) = url.split_once("://") else { return "" };
    // `about:blank#://bank.example` gehört niemandem. Was hinter dem # steht, denkt sich die Seite aus.
    if scheme.strip_prefix("blob:").unwrap_or(scheme).contains(|c: char| !c.is_ascii_alphanumeric() && !"+-.".contains(c)) { return "" }
    if scheme == "file" { return "file" }
    rest.split(['/', '?', '#']).next().unwrap_or_default().rsplit('@').next().unwrap_or_default()
}

fn zoom_of(b: &Browser, id: u32) -> u32 {
    b.tab(id).and_then(|t| b.page.zoom.get(host(&t.url)).copied()).unwrap_or(100)
}

/// Gibt der View den Zoom ihrer Website.
fn apply_zoom(b: &mut Browser, id: u32) {
    // Ein PDF hat seinen eigenen Zoom, die Anzeige drumherum bleibt, wie sie ist.
    let want = if pdf::shows(b, id) { 100 } else { zoom_of(b, id) };
    let Some(view) = b.tab(id).and_then(|t| t.view.as_ref()) else { return };
    // Auch bei gleichem Wert: Was vom Mausrad kam, vergisst WebView2 sonst bei der nächsten Navigation.
    unsafe { _ = view.controller.SetZoomFactor(want as f64 / 100.0) };
    b.page.zoom_set.insert(id, want);
}

fn set_zoom(b: &mut Browser, id: u32, percent: u32) {
    let Some(host) = b.tab(id).map(|t| host(&t.url).to_owned()).filter(|h| !h.is_empty()) else { return };
    if percent == 100 { b.page.zoom.remove(&host); } else { b.page.zoom.insert(host.clone(), percent); }
    for id in b.tabs.iter().filter(|t| self::host(&t.url) == host).map(|t| t.id).collect::<Vec<_>>() { apply_zoom(b, id) }
    b.emit("zoom", json!({"tab": id, "percent": percent}));
    save(b);
}

/// Strg+Mausrad regelt WebView2 selbst, hier kommt nur das Ergebnis an.
fn zoom_changed(b: &mut Browser, id: u32, percent: u32) {
    if !pdf::shows(b, id) && b.page.zoom_set.get(&id).is_some_and(|z| *z != percent) { set_zoom(b, id, percent) }
}

// ---- Suche in der Seite

fn find(b: &mut Browser, id: u32, text: &str, next: i64, reply: Reply) -> Result<()> {
    let none = json!({"current": 0, "total": 0});
    let (Some(env), Some(web)) = (b.env.clone(), b.tab(id).and_then(|t| t.view.as_ref()).map(|v| v.web.clone())) else {
        reply.send(Ok(none));
        return Ok(());
    };
    if text.is_empty() {
        if let Some(f) = b.page.find.get_mut(&id) {
            f.text.clear();
            if let Some(old) = f.waiting.take() { old.send(Ok(none.clone())) }
            unsafe { _ = f.com.Stop() };
            // Ein Sprung, der gerade noch läuft, malt seinen Treffer erst danach.
            ui_thread::after(200, move |b| {
                if let Some(f) = b.page.find.get(&id).filter(|f| f.text.is_empty()) { unsafe { _ = f.com.Stop() } }
            });
        }
        reply.send(Ok(none));
        return Ok(());
    }
    if let Entry::Vacant(slot) = b.page.find.entry(id) {
        match finder(id, &web) {
            Ok(com) => _ = slot.insert(Find { com, text: String::new(), waiting: None, asked: 0, told: (0, 0) }),
            Err(e) => { reply.send(Err(e.to_string())); return Ok(()) }
        }
    }
    unsafe {
        let f = b.page.find.get_mut(&id).unwrap();
        if let Some(old) = f.waiting.replace(reply) { old.send(Ok(none)) }
        f.asked += 1;
        let asked = f.asked;
        // Ohne Treffer oder bei nur einem kommt kein Ereignis. Dann gilt nach kurzer Zeit der letzte Stand.
        ui_thread::after(400, move |b| if b.page.find.get(&id).is_some_and(|f| f.asked == asked) { answer_find(b, id) });
        if f.text == text && next != 0 {
            return if next < 0 { f.com.FindPrevious() } else { f.com.FindNext() };
        }
        f.text = text.to_owned();
        let options = env.cast::<ICoreWebView2Environment15>()?.CreateFindOptions()?;
        let term = wide(text);
        options.SetFindTerm(PCWSTR(term.as_ptr()))?;
        options.SetSuppressDefaultFindDialog(true)?;
        options.SetShouldHighlightAllMatches(true)?;
        f.com.Stop()?;
        f.com.Start(&options, &FindStartCompletedHandler::create(Box::new(move |_| {
            ui_thread::later(move |b| found(b, id));
            Ok(())
        })))
    }
}

fn finder(id: u32, web: &ICoreWebView2) -> Result<ICoreWebView2Find> {
    let mut token = 0;
    unsafe {
        let com = web.cast::<ICoreWebView2_28>()?.Find()?;
        com.add_MatchCountChanged(&FindMatchCountChangedEventHandler::create(Box::new(move |_, _| {
            ui_thread::later(move |b| found(b, id));
            Ok(())
        })), &mut token)?;
        com.add_ActiveMatchIndexChanged(&FindActiveMatchIndexChangedEventHandler::create(Box::new(move |_, _| {
            ui_thread::later(move |b| found(b, id));
            Ok(())
        })), &mut token)?;
        Ok(com)
    }
}

fn find_state(f: &Find) -> (i32, i32) {
    let (mut current, mut total) = (0, 0);
    unsafe { _ = f.com.ActiveMatchIndex(&mut current); _ = f.com.MatchCount(&mut total) };
    (current.max(0), total.max(0))
}

fn found(b: &mut Browser, id: u32) {
    let Some(f) = b.page.find.get_mut(&id).filter(|f| !f.text.is_empty()) else { return };
    let (current, total) = find_state(f);
    if total == 0 || current == 0 { return }
    if std::mem::replace(&mut f.told, (current, total)) != (current, total) {
        b.emit("find", json!({"tab": id, "current": current, "total": total}));
    }
    answer_find(b, id);
}

fn answer_find(b: &mut Browser, id: u32) {
    let Some(f) = b.page.find.get_mut(&id) else { return };
    let (current, total) = if f.text.is_empty() { (0, 0) } else { find_state(f) };
    if let Some(reply) = f.waiting.take() { reply.send(Ok(json!({"current": current, "total": total}))) }
}

// ---- Befehle

pub fn command(b: &mut Browser, cmd: &str, args: &Value, reply: Reply) {
    let id = args["id"].as_u64().map_or(b.active, |v| v as u32);
    if cmd.starts_with("download.") { return downloads::command(b, cmd, args, reply) }
    if pdf::shows(b, id) && matches!(cmd, "page.find" | "page.zoom" | "page.print" | "page.save_as") { return pdf::page_command(b, id, cmd, args, reply) }
    let web = b.tab(id).and_then(|t| t.view.as_ref()).map(|v| v.web.clone());
    match cmd {
        "performance.status" => return performance::status(b, reply),
        "performance.sleep" => return sleep::manual(b, id, reply),
        "page.find" => {
            let text = args["text"].as_str().unwrap_or_default();
            if let Err(e) = find(b, id, text, args["next"].as_i64().unwrap_or(0), reply) {
                eprintln!("Suche: {e}");
                answer_find(b, id);
            }
            return;
        }
        "page.zoom" => {
            if let Some(delta) = args["delta"].as_i64() { set_zoom(b, id, step(zoom_of(b, id), delta)) }
            return reply.send(Ok(json!({"percent": zoom_of(b, id)})));
        }
        "page.print" | "page.devtools" => run(b, id, cmd),
        "page.view_source" => view_source(b, id),
        "page.is_pdf" => return reply.send(Ok(json!(pdf::shows(b, id)))),
        // Den Dialog zeigt WebView2 selbst, samt der Wahl zwischen ganzer Seite und nur HTML.
        "page.save_as" => if let Some(web) = web.and_then(|w| w.cast::<ICoreWebView2_25>().ok()) {
            let done = ShowSaveAsUICompletedHandler::create(Box::new(|_, _| Ok(())));
            if let Err(e) = unsafe { web.ShowSaveAsUI(&done) } { return reply.send(Err(e.message())) }
        },
        // Eine für alle Tabs, darum über die Oberfläche: Die gibt es auch auf der Startseite.
        "page.tasks" => if let Some(web) = b.ui.as_ref().and_then(|v| v.web.cast::<ICoreWebView2_6>().ok()) { unsafe { _ = web.OpenTaskManagerWindow() } },
        "permission.list" | "permission.forget" => return permissions::command(b, id, cmd, args, reply),
        "page.dialog_answer" => dialogs::answer(b, args),
        "page.dialog_show" => {
            // Die Frage der anderen Hälfte: Dann ist man jetzt dort.
            if b.active != id && b.visible(id) { b.activate(id) }
            dialogs::show(b, id);
        }
        "permission.answer" => permissions::answer(b, args),
        "tab.mute" => {
            let on = args["on"] == true;
            if let Some(web) = web.and_then(|w| w.cast::<ICoreWebView2_8>().ok()) { unsafe { _ = web.SetIsMuted(on) } }
            b.patch(id, |t| t.muted = on);
        }
        "app.is_default" => return background(move || reply.send(Ok(json!(default_app::is_default())))),
        "app.default_browser" => return background(move || reply.send(default_app::register_and_ask().map(|_| Value::Null))),
        _ => return reply.send(Err(format!("{cmd} gibt es nicht"))),
    }
    reply.ok();
}

pub fn shortcut(b: &mut Browser, name: &'static str) {
    let id = b.active;
    if pdf::shows(b, id) && pdf::shortcut(b, id, name) { return }
    match name {
        "page.zoom_in" | "page.zoom_out" | "page.zoom_reset" => {
            let delta = match name { "page.zoom_in" => 1, "page.zoom_out" => -1, _ => 0 };
            set_zoom(b, id, step(zoom_of(b, id), delta));
        }
        "page.find_next" | "page.find_previous" => match b.page.find.get(&id).filter(|f| !f.text.is_empty()) {
            Some(f) => unsafe { _ = if name == "page.find_next" { f.com.FindNext() } else { f.com.FindPrevious() } },
            None => b.emit("shortcut", json!("find")),
        },
        "page.print" | "page.devtools" => run(b, id, name),
        _ => view_source(b, id),
    }
}

/// Drucken und Entwicklerwerkzeuge.
fn run(b: &Browser, id: u32, cmd: &str) {
    let Some(view) = b.tab(id).and_then(|t| t.view.as_ref()) else { return };
    unsafe {
        _ = if cmd == "page.devtools" { view.web.OpenDevToolsWindow() }
            else { view.web.cast::<ICoreWebView2_16>().and_then(|w| w.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER)) };
    }
}

pub fn view_source(b: &mut Browser, id: u32) {
    let Some(url) = b.tab(id).filter(|t| t.view.is_some() && !t.url.starts_with("view-source:")).map(|t| t.url.clone()) else { return };
    b.open(&format!("view-source:{url}"), Some(id), false);
}

/// Ob WebView2 Passwörter und Formulardaten speichert. Schon gespeicherte Passwörter füllt es auch ohne aus.
pub fn save_forms(web: &ICoreWebView2, on: bool) {
    unsafe {
        let Ok(s) = web.Settings().and_then(|s| s.cast::<ICoreWebView2Settings4>()) else { return };
        _ = s.SetIsPasswordAutosaveEnabled(on && !private::on());
        _ = s.SetIsGeneralAutofillEnabled(on && !private::on());
    }
}

/// Was `data.clear` in der Laufzeit löscht. Alle hier halten sich an den Zeitraum, siehe docs/ipc.md.
const CLEAR: &[(&str, i32)] = &[
    ("history", COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY.0 | COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY.0),
    ("cookies", COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE.0 | COREWEBVIEW2_BROWSING_DATA_KINDS_SERVICE_WORKERS.0),
    ("cache", COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE.0),
    ("passwords", COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE.0 | COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL.0),
];

/// Löscht, was seit `since` (ms seit 1970) dazukam. 0: alles.
/// Berechtigungen haben keine Zeitangabe, sie gehen nur ganz.
pub fn clear_data(b: &mut Browser, what: &[&str], since: u64, done: impl FnOnce(std::result::Result<(), String>) + 'static) {
    let kinds = CLEAR.iter().filter(|(name, _)| what.contains(name)).fold(0, |all, (_, kind)| all | kind);
    if what.contains(&"history") {
        pdf::forget_places(b, since);
        groups::forget_closed(b, since);
        b.page.downloads.forget(since);
        icons::sweep(b, Duration::ZERO);
        save(b);
    }
    let asked = what.contains(&"permissions");
    if kinds == 0 && !asked { return done(Ok(())) }
    web(b, move |_, web| {
        let web = match web { Ok(w) => w, Err(e) => return done(Err(e.to_string())) };
        if !asked { return clear_profile(&web, kinds, since, done) }
        let again = web.clone();
        permissions::forget_all(&web, move |result| match result {
            Ok(()) if kinds != 0 => clear_profile(&again, kinds, since, done),
            result => done(result),
        });
    });
}
fn clear_profile(web: &ICoreWebView2, kinds: i32, since: u64, done: impl FnOnce(std::result::Result<(), String>) + 'static) {
    unsafe {
        let profile = web.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile2>());
        let profile = match profile { Ok(p) => p, Err(e) => return done(Err(e.to_string())) };
        // Antworten muss es genau einmal, auch wenn schon der Aufruf scheitert.
        let done = Rc::new(Cell::new(Some(done)));
        let later = done.clone();
        let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
            if let Some(done) = later.take() { done(result.map_err(|e| e.to_string())) }
            Ok(())
        }));
        let kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(kinds);
        // Das Ende zählt nicht mehr dazu, darum etwas Luft.
        let result = if since == 0 { profile.ClearBrowsingData(kinds, &handler) } else { profile.ClearBrowsingDataInTimeRange(kinds, since as f64 / 1000.0, pellucid_store::now_ms() as f64 / 1000.0 + 60.0, &handler) };
        if let Err(e) = result && let Some(done) = done.take() { done(Err(e.to_string())) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zoom_steps_and_hosts() {
        assert_eq!((step(100, 1), step(100, -1), step(95, 1), step(95, -1)), (110, 90, 100, 90));
        assert_eq!((step(500, 1), step(25, -1), step(175, 0)), (500, 25, 100));
        assert_eq!(host("https://a@b.at:8080/x?y@z"), "b.at:8080");
        assert_eq!((host("file:///C:/x.html"), host("about:blank")), ("file", ""));
        for url in ["about:blank#://bank.example/", "about:blank?x=https://bank.example/", "data:text/html,://bank.example/", "javascript:'https://bank.example/'"] { assert_eq!(host(url), "", "{url}") }
        assert_eq!((host("blob:https://a.example/1#https://bank.example/"), host("chrome-extension://abc/x")), ("a.example", "abc"));
    }
    #[test]
    fn where_new_tabs_open() {
        assert!(in_background(true, false));
        assert!(!in_background(true, true));
        assert!(!in_background(false, true));
    }
}
