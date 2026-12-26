//! Unbenutzte Tabs anhalten. Nie bei Ton, Download, Aufnahme oder offener Frage.
use std::{collections::HashSet, time::Duration};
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

/// Läuft alle zwei Sekunden, schaut aber nur alle 20 genauer hin.
pub fn check(b: &mut Browser) {
    let open: Vec<u32> = b.tabs.iter().map(|t| t.id).collect();
    let s = &mut b.page.sleep;
    s.ticks += 1;
    if !s.ticks.is_multiple_of(10) { return }
    s.capturing.retain(|id| open.contains(id));
    let minutes = b.settings["sleep_minutes"].as_u64().unwrap_or(30);
    if minutes == 0 { return }
    let limit = Duration::from_secs(minutes * 60);
    let tired: Vec<u32> = b.tabs.iter()
        .filter(|t| !b.visible(t.id) && (t.last_used.elapsed() >= limit || b.groups.dozes(t.group)) && rests(b, t.id))
        .map(|t| t.id).collect();
    if tired.is_empty() { return }
    allowed_captures(b, move |b| for id in tired { nap(b, id) });
}

/// Tut dieser Tab gerade nichts, was beim Anhalten verloren ginge oder auffiele?
pub fn rests(b: &Browser, id: u32) -> bool {
    b.tab(id).is_some_and(|t| !t.napping && !t.audible && !t.loading && t.view.is_some())
        && !b.page.sleep.capturing.contains(&id) && !b.page.downloads.running_in(id) && !b.page.permissions.asked_by(id) && !b.page.dialogs.asked_by(id) && !crate::ai_bridge::acting(b, id) && !crate::mini::holds(b, id) && !crate::reader::speaking(b, id)
}

/// Fragt das Profil nach dauerhaft erlaubter Kamera und Mikrofon, dann geht es weiter.
pub fn allowed_captures(b: &Browser, then: impl FnOnce(&mut Browser) + 'static) {
    let Some(view) = b.tabs.iter().find_map(|t| t.view.as_ref()) else { return };
    let mut then = Some(then);
    unsafe {
        let Ok(profile) = view.web.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile4>()) else { return };
        _ = profile.GetNonDefaultPermissionSettings(&GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(move |_, list| {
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
    if b.visible(id) && !b.turbo.covered() || crate::ai_bridge::acting(b, id) || crate::mini::holds(b, id) { return }
    let Some(tab) = b.tab(id) else { return };
    // `host` enthält einen Port nur, wenn er vom Üblichen abweicht, genau wie die gespeicherte Herkunft.
    if b.page.sleep.trusted.contains(super::host(&tab.url)) { return }
    let Some(web) = tab.view.as_ref().and_then(|v| v.web.cast::<ICoreWebView2_3>().ok()) else { return };
    unsafe {
        _ = web.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(move |_, done| {
            if done { ui_thread::later(move |b| asleep(b, id)) }
            Ok(())
        })));
    }
}

fn asleep(b: &mut Browser, id: u32) {
    // Unter einem Spiel ist auch der vordere Tab nicht zu sehen.
    let active = b.visible(id) && !b.turbo.covered();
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
