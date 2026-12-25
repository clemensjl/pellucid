//! Kamera, Mikrofon, Standort und Co. Ohne Antwort bleibt es bei Nein.
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{Interface, Result};

use crate::{browser::Browser, ui_thread, view::text};

#[derive(Default)]
pub struct Permissions { open: Vec<Request>, next: u64 }

struct Request {
    id: u64,
    tab: u32,
    capture: bool,
    asked: Instant,
    args: ICoreWebView2PermissionRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}

/// So lange bleibt eine Frage offen.
const PATIENCE: Duration = Duration::from_secs(120);

impl Permissions {
    pub fn asked_by(&self, tab: u32) -> bool { self.open.iter().any(|r| r.tab == tab) }
}

fn name(kind: COREWEBVIEW2_PERMISSION_KIND) -> &'static str {
    match kind {
        COREWEBVIEW2_PERMISSION_KIND_CAMERA => "camera",
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "microphone",
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "location",
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "notifications",
        COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS => "sensors",
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "clipboard",
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => "downloads",
        COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => "files",
        COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS => "fonts",
        COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES => "midi",
        COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT => "windows",
        _ => "other",
    }
}

pub fn watch(tab: u32, web: &ICoreWebView2) -> Result<()> {
    let mut token = 0;
    unsafe {
        web.add_PermissionRequested(&PermissionRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION;
            args.PermissionKind(&mut kind)?;
            // Autoplay regelt die Engine nach ihrer Vorgabe, danach fragt kein Browser.
            if kind == COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY { return Ok(()) }
            // Bis zur Antwort gilt Nein, auch wenn hier etwas schiefgeht.
            args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
            args.cast::<ICoreWebView2PermissionRequestedEventArgs3>()?.SetSavesInProfile(false)?;
            let deferral = args.GetDeferral()?;
            ui_thread::later(move |b| ask(b, tab, kind, args, deferral));
            Ok(())
        })), &mut token)
    }
}

fn ask(b: &mut Browser, tab: u32, kind: COREWEBVIEW2_PERMISSION_KIND, args: ICoreWebView2PermissionRequestedEventArgs, deferral: ICoreWebView2Deferral) {
    if b.tab(tab).is_none() { return unsafe { _ = deferral.Complete() } }
    let p = &mut b.page.permissions;
    p.next += 1;
    let id = p.next;
    let host = super::host(&text(|p| unsafe { args.Uri(p) })).to_owned();
    let capture = matches!(kind, COREWEBVIEW2_PERMISSION_KIND_CAMERA | COREWEBVIEW2_PERMISSION_KIND_MICROPHONE);
    p.open.push(Request { id, tab, capture, asked: Instant::now(), args, deferral });
    b.emit("permission", json!({"request": id, "tab": tab, "host": host, "what": name(kind)}));
}

pub fn answer(b: &mut Browser, args: &Value) {
    let p = &mut b.page.permissions;
    let Some(i) = p.open.iter().position(|r| Some(r.id) == args["request"].as_u64()) else { return };
    let r = p.open.remove(i);
    let allow = args["allow"] == true;
    unsafe {
        _ = r.args.SetState(if allow { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY });
        if let Ok(a) = r.args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() { _ = a.SetSavesInProfile(args["remember"] == true) }
    }
    if allow && r.capture { b.page.sleep.captures(r.tab) }
    finish(b, r);
}

fn finish(b: &Browser, r: Request) {
    unsafe { _ = r.deferral.Complete() };
    b.emit("permission.done", json!({"request": r.id, "tab": r.tab}));
}

fn deny(b: &mut Browser, which: impl Fn(&Request) -> bool) {
    let (gone, stay) = std::mem::take(&mut b.page.permissions.open).into_iter().partition(which);
    b.page.permissions.open = stay;
    for r in gone { finish(b, r) }
}

/// Neue Seite oder Tab zu: Die Frage hat sich erledigt.
pub fn left(b: &mut Browser, tab: u32) { deny(b, |r| r.tab == tab) }
pub fn expire(b: &mut Browser) { deny(b, |r| r.asked.elapsed() > PATIENCE) }
