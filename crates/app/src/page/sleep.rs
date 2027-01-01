//! Unbenutzte Tabs anhalten. Nie bei Ton, Download, Aufnahme oder offener Frage.
use std::{cell::Cell, collections::HashSet, rc::Rc, time::Duration};
use crate::ipc::Reply;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

#[test]
fn memory_limits() {
    assert_eq!(budget(50, 8192), (5, 120));
    assert_eq!(budget(86, 8192), (3, 60));
    assert_eq!(budget(60, 900), (2, 20));
    assert_eq!(budget(94, 2048), (2, 20));
}

#[test]
fn only_oldest_excess_tabs() {
    let order = [(3, 10), (1, 80), (2, 50)];
    assert_eq!(oldest(order, 2), vec![1, 2]);
    assert!(oldest(order, 0).is_empty());
    assert_eq!(oldest(order, 8), vec![1, 2, 3]);
}
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{Interface, Result};

use crate::{browser::{Browser, Tab}, ui_thread, view::text};

#[derive(Default)]
pub struct Sleep {
    /// Tabs, die Kamera, Mikrofon oder Bildschirm benutzen könnten.
    capturing: HashSet<u32>,
    /// Websites mit dauerhaft erlaubter Kamera oder Mikrofon. Dort meldet WebView2 eine Aufnahme nicht mehr.
    trusted: HashSet<String>,
    ticks: u32,
}

impl Sleep {
    pub fn captures(&mut self, tab: u32) { self.capturing.insert(tab); }
}

pub fn watch(tab: u32, web: &ICoreWebView2) -> Result<()> {
    let mut token = 0;
    unsafe {
        web.cast::<ICoreWebView2_27>()?.add_ScreenCaptureStarting(&ScreenCaptureStartingEventHandler::create(Box::new(move |_, _| {
            ui_thread::later(move |b| b.page.sleep.captures(tab));
            Ok(())
        })), &mut token)
    }
}

/// Neues Dokument: Eine Aufnahme der alten Seite ist zu Ende.
pub fn left(b: &mut Browser, tab: u32) { b.page.sleep.capturing.remove(&tab); }

// Anzahl wacher Seiten und Mindestalter in Sekunden. Bei fehlender Messung normal bleiben.
fn budget(load: u32, free_mb: u64) -> (usize, u64) {
    if load >= 93 || free_mb < 1024 { (2, 20) }
    else if load >= 85 || free_mb < 2048 { (3, 60) }
    else { (5, 120) }
}

pub fn target() -> (usize, u64) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_err() { return (5, 120) }
    budget(m.dwMemoryLoad, m.ullAvailPhys >> 20)
}

fn oldest(ages: impl IntoIterator<Item = (u32, u64)>, excess: usize) -> Vec<u32> {
    let mut ages: Vec<_> = ages.into_iter().collect();
    ages.sort_unstable_by_key(|&(_, age)| std::cmp::Reverse(age));
    ages.into_iter().take(excess).map(|(id, _)| id).collect()
}

pub(super) fn awake(b: &Browser) -> usize {
    b.tabs.iter().filter(|t| !t.internal() && !t.napping && (t.view.is_some() || t.loading)).count()
}

pub(super) fn plan(b: &Browser) -> (usize, u64) {
    let (dynamic, age) = target();
    let fixed = b.settings["awake_limit"].as_u64().unwrap_or_default();
    (if (1..=100).contains(&fixed) { fixed as usize } else { dynamic }, age)
}

fn exception(host: &str, list: &serde_json::Value) -> bool {
    !host.is_empty() && list.as_array().is_some_and(|hosts| {
        hosts.iter().any(|v| v.as_str().is_some_and(|h| host.eq_ignore_ascii_case(h)))
    })
}

#[test]
fn exceptions_are_origins_without_scheme() {
    let hosts = serde_json::json!(["example.org", "localhost:8080"]);
    assert!(exception(super::host("https://Example.org/path"), &hosts));
    assert!(exception(super::host("http://localhost:8080/"), &hosts));
    assert!(!exception(super::host("https://example.org@example.net"), &hosts));
    assert!(!exception("notexample.org", &hosts));
    assert!(!exception("localhost:8081", &hosts));
}

pub fn defer_link(b: &Browser, url: &str) -> bool {
    b.settings["sleep_minutes"] != 0 && !exception(super::host(url), &b.settings["sleep_exceptions"]) && awake(b) >= plan(b).0
}

// WebView2 meldet userActivation auch ohne Benutzereingabe. Keine Feldinhalte erfassen.
pub const WATCH_EDITS: &str = r#"(() => {
  if (window !== top) return;
  let edited = false;
  Object.defineProperty(window, '__pellucidEdited', {get: () => edited});
  const mark = event => { if (event.isTrusted) edited = true; };
  for (const name of ['beforeinput','input','change','drop','paste','submit'])
    addEventListener(name, mark, true);
})()"#;

// Nur unveränderte Leseseiten. Bei unbekanntem Zustand bleibt die View erhalten.
const RELOADABLE: &str = r#"(() => {
  if (!document.hidden || document.readyState !== 'complete' || !navigator.onLine ||
      window.__pellucidEdited !== false || window.opener || window.frames.length ||
      window.onbeforeunload || scrollX || scrollY || document.designMode === 'on' ||
      document.querySelector('object,embed,[contenteditable],canvas')) return false;
  for (const media of document.querySelectorAll('audio,video'))
    if (!media.paused || media.currentTime || media.srcObject) return false;
  for (const el of document.querySelectorAll('input,textarea,option'))
    if (el.tagName === 'OPTION' ? el.selected !== el.defaultSelected && el.index !== 0 :
        el.value !== el.defaultValue || el.checked !== el.defaultChecked) return false;
  return true;
})()"#;

fn eligible(b: &Browser, t: &Tab) -> bool {
    !b.visible(t.id) && rests(b, t.id) && !t.pinned && !t.muted && !t.back && !t.forward
        && !t.veiled && t.error.is_null() && !t.open.under_way() && t.open.at(&t.url)
        && (t.url.starts_with("https://") || t.url.starts_with("http://"))
        && !super::repost::was_form(b, t.id) && !crate::pdf::shows(b, t.id) && !crate::pdf::coming(b, t.id)
        && !b.page.sleep.trusted.contains(super::host(&t.url))
}

fn trim(b: &mut Browser, limit: usize, age: u64) -> Vec<u32> {
    let candidates = b.tabs.iter().filter(|t| t.last_used.elapsed().as_secs() >= age && eligible(b, t))
        .map(|t| (t.id, t.last_used.elapsed().as_secs()));
    let ids = oldest(candidates, awake(b).saturating_sub(limit).min(4));
    for &id in &ids {
        let Some(t) = b.tab(id) else { continue };
        let Some(view) = &t.view else { continue };
        let stamp = (t.last_used, t.moves, t.url.clone(), view.web.clone());
        view.eval(RELOADABLE, move |b, result| {
            let Some(t) = b.tab(id) else { return };
            if b.settings["sleep_minutes"] == 0 || !eligible(b, t) || t.last_used != stamp.0
                || t.moves != stamp.1 || t.url != stamp.2 || !t.view.as_ref().is_some_and(|v| v.web == stamp.3) { return }
            if awake(b) <= limit || plan(b).0 != limit { return }
            // Bei Eingaben oder Medien bleibt der Seitenzustand im Speicher.
            if result != "true" { return nap(b, id) }
            let Some(t) = b.tab_mut(id) else { return };
            let view = t.view.take();
            t.open = Default::default();
            t.moves += 1;
            super::closing(b, id, view);
            b.emit_tab(id);
        });
    }
    ids
}

/// Läuft alle zwei Sekunden, schaut aber nur alle 20 genauer hin.
pub fn check(b: &mut Browser) {
    let s = &mut b.page.sleep;
    s.ticks += 1;
    if !s.ticks.is_multiple_of(10) { return }
    s.capturing.retain(|id| b.tabs.iter().any(|t| t.id == *id));
    let minutes = b.settings["sleep_minutes"].as_u64().unwrap_or(30);
    if minutes == 0 { return }
    let limit = Duration::from_secs(minutes * 60);
    let tired: Vec<u32> = b.tabs.iter()
        .filter(|t| !b.visible(t.id) && (t.last_used.elapsed() >= limit || b.groups.dozes(t.group)) && rests(b, t.id))
        .map(|t| t.id).collect();
    let (keep, age) = plan(b);
    // Bei jungen Tabs braucht es noch keine asynchrone Profilabfrage.
    if tired.is_empty() && (awake(b) <= keep || !b.tabs.iter().any(|t| !b.visible(t.id)
        && !t.napping && t.view.is_some() && t.last_used.elapsed().as_secs() >= age)) { return }
    allowed_captures(b, move |b| {
        if b.settings["sleep_minutes"] == 0 { return }
        let pending = if awake(b) > keep { trim(b, keep, age) } else { Vec::new() };
        for id in tired {
            if !pending.contains(&id) && rests(b, id) { nap(b, id) }
        }
    });
}

/// Tut dieser Tab gerade nichts, was beim Anhalten verloren ginge oder auffiele?
pub fn rests(b: &Browser, id: u32) -> bool {
    b.tab(id).is_some_and(|t| !t.napping && !t.audible && !t.loading && t.view.is_some()
        && !exception(super::host(&t.url), &b.settings["sleep_exceptions"]))
        && !b.page.sleep.capturing.contains(&id) && !b.page.downloads.running_in(id) && !b.page.permissions.asked_by(id) && !b.page.dialogs.asked_by(id) && !crate::ai_bridge::acting(b, id) && !crate::mini::holds(b, id) && !crate::reader::speaking(b, id)
}

/// Fragt das Profil nach dauerhaft erlaubter Kamera und Mikrofon, dann geht es weiter.
pub fn allowed_captures(b: &Browser, then: impl FnOnce(&mut Browser) + 'static) {
    let Some(view) = b.tabs.iter().find_map(|t| t.view.as_ref()) else { return };
    let mut then = Some(then);
    unsafe {
        let Ok(profile) = view.web.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile4>()) else { return };
        _ = profile.GetNonDefaultPermissionSettings(&GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(move |hr, list| {
            hr?;
            if list.is_none() { return Ok(()) }
            let mut trusted = HashSet::new();
            if let Some(list) = list {
                let mut n = 0;
                list.Count(&mut n)?;
                for i in 0..n {
                    let item = list.GetValueAtIndex(i)?;
                    let (mut kind, mut state) = (COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION, COREWEBVIEW2_PERMISSION_STATE_DEFAULT);
                    item.PermissionKind(&mut kind)?;
                    item.PermissionState(&mut state)?;
                    if state == COREWEBVIEW2_PERMISSION_STATE_ALLOW
                        && matches!(kind, COREWEBVIEW2_PERMISSION_KIND_CAMERA | COREWEBVIEW2_PERMISSION_KIND_MICROPHONE)
                    {
                        trusted.insert(super::host(&text(|p| item.PermissionOrigin(p))).to_owned());
                    }
                }
            }
            if let Some(then) = then.take() {
                ui_thread::later(move |b| { b.page.sleep.trusted = trusted; then(b) });
            }
            Ok(())
        })));
    }
}

pub fn nap(b: &mut Browser, id: u32) {
    suspend(b, id, None)
}

type Pending = Rc<Cell<Option<Reply>>>;

pub(super) fn manual(b: &Browser, id: u32, reply: Reply) {
    if b.visible(id) || !rests(b, id) { return reply.send(Ok(false.into())) }
    let pending = Rc::new(Cell::new(Some(reply)));
    let timeout = pending.clone();
    ui_thread::after(5000, move |_| {
        if let Some(reply) = timeout.take() { reply.send(Ok(false.into())) }
    });
    allowed_captures(b, move |b| {
        if let Some(reply) = pending.take() {
            pending.set(Some(reply));
            suspend(b, id, Some(pending));
        }
    })
}

fn suspend(b: &mut Browser, id: u32, pending: Option<Pending>) {
    if b.visible(id) && (pending.is_some() || !b.turbo.covered()) || !rests(b, id) { return }
    let Some(tab) = b.tab(id) else { return };
    // `host` enthält einen Port nur, wenn er vom Üblichen abweicht, genau wie die gespeicherte Herkunft.
    if b.page.sleep.trusted.contains(super::host(&tab.url)) { return }
    let Some(web) = tab.view.as_ref().and_then(|v| v.web.cast::<ICoreWebView2_3>().ok()) else { return };
    unsafe {
        let mut pending = pending;
        let original = web.clone();
        _ = web.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(move |hr, done| {
            let pending = pending.take();
            let original = original.clone();
            ui_thread::later(move |b| {
                let same = b.tab(id).and_then(|t| t.view.as_ref()?.web.cast::<ICoreWebView2_3>().ok()).is_some_and(|v| v == original);
                let ok = hr.is_ok() && done && same;
                if ok { asleep(b, id) }
                if let Some(reply) = pending.and_then(|p| p.take()) {
                    reply.send(Ok((ok && b.tab(id).is_some_and(|t| t.napping)).into()))
                }
            });
            Ok(())
        })));
    }
}

fn asleep(b: &mut Browser, id: u32) {
    // Unter einem Spiel ist auch der vordere Tab nicht zu sehen.
    let active = b.visible(id) && !b.turbo.covered() || !rests(b, id);
    let Some(tab) = b.tab_mut(id) else { return };
    tab.napping = true;
    // In der Zwischenzeit angeklickt? Dann gleich wieder wecken.
    if active { return rouse(tab) }
    memory(tab, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
    crate::pdf::asleep(b, id);
    b.emit_tab(id);
}

fn memory(tab: &Tab, level: COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL) {
    if let Some(web) = tab.view.as_ref().and_then(|v| v.web.cast::<ICoreWebView2_19>().ok()) { unsafe { _ = web.SetMemoryUsageTargetLevel(level) } }
}

pub fn rouse(tab: &mut Tab) {
    if !std::mem::take(&mut tab.napping) { return }
    memory(tab, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
    if let Some(web) = tab.view.as_ref().and_then(|v| v.web.cast::<ICoreWebView2_3>().ok()) { unsafe { _ = web.Resume() } }
}
