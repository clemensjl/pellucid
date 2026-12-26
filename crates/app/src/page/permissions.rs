//! Kamera, Mikrofon, Standort und Co. Ohne Antwort bleibt es bei Nein.
use serde_json::{Value, json};
use std::{cell::Cell, rc::Rc, time::{Duration, Instant}};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{Interface, PCWSTR, Result};

use crate::{browser::Browser, ipc::Reply, ui_thread, view::text, wide};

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

// ---- Gemerktes

struct Kept { kind: COREWEBVIEW2_PERMISSION_KIND, origin: String, allow: bool }

/// Alles, was das Profil sich gemerkt hat.
fn kept(web: &ICoreWebView2, done: impl FnOnce(Result<(ICoreWebView2Profile4, Vec<Kept>)>) + 'static) {
    let profile = web.cast::<ICoreWebView2_13>().and_then(|w| unsafe { w.Profile() }).and_then(|p| p.cast::<ICoreWebView2Profile4>());
    let profile = match profile { Ok(p) => p, Err(e) => return done(Err(e)) };
    // Antworten muss es genau einmal, auch wenn schon der Aufruf scheitert.
    let done = Rc::new(Cell::new(Some(done)));
    let (later, owner) = (done.clone(), profile.clone());
    let handler = GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(move |result, list| {
        let read = || unsafe {
            let (mut all, mut n) = (Vec::new(), 0);
            let Some(list) = list else { return Ok(all) };
            list.Count(&mut n)?;
            for i in 0..n {
                let item = list.GetValueAtIndex(i)?;
                let (mut kind, mut state) = (COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION, COREWEBVIEW2_PERMISSION_STATE_DEFAULT);
                item.PermissionKind(&mut kind)?;
                item.PermissionState(&mut state)?;
                all.push(Kept { kind, origin: text(|p| item.PermissionOrigin(p)), allow: state == COREWEBVIEW2_PERMISSION_STATE_ALLOW });
            }
            Ok(all)
        };
        if let Some(done) = later.take() { done(result.and_then(|_| read()).map(|all| (owner.clone(), all))) }
        Ok(())
    }));
    if let Err(e) = unsafe { profile.GetNonDefaultPermissionSettings(&handler) } && let Some(done) = done.take() { done(Err(e)) }
}

/// Schema und Host, ohne Pfad. So vergleicht auch WebView2.
fn origin(url: &str) -> Option<(&str, &str)> {
    Some((url.split_once("://")?.0, super::host(url))).filter(|o| !o.1.is_empty())
}

/// Danach fragt die Website wieder. `which` leer: alles.
fn reset(web: &ICoreWebView2, which: impl Fn(&Kept) -> bool + 'static, done: impl FnOnce(std::result::Result<(), String>) + 'static) {
    kept(web, move |all| {
        let (profile, mut all) = match all { Ok(all) => all, Err(e) => return done(Err(e.message())) };
        all.retain(which);
        if all.is_empty() { return done(Ok(())) }
        let (left, bad, done) = (Rc::new(Cell::new(all.len())), Rc::new(Cell::new(None)), Rc::new(Cell::new(Some(done))));
        for k in all {
            let (left, bad, done, name) = (left.clone(), bad.clone(), done.clone(), wide(&k.origin));
            let over = move |result: Result<()>| {
                if let Err(e) = result { bad.set(Some(e.message())) }
                left.set(left.get() - 1);
                if left.get() == 0 && let Some(done) = done.take() { done(bad.take().map_or(Ok(()), Err)) }
            };
            let again = over.clone();
            let handler = SetPermissionStateCompletedHandler::create(Box::new(move |result| { over(result); Ok(()) }));
            if let Err(e) = unsafe { profile.SetPermissionState(k.kind, PCWSTR(name.as_ptr()), COREWEBVIEW2_PERMISSION_STATE_DEFAULT, &handler) } { again(Err(e)) }
        }
    });
}

/// `permission.list` und `permission.forget`: das Gemerkte der Website in diesem Tab.
pub fn command(b: &mut Browser, tab: u32, cmd: &str, args: &Value, reply: Reply) {
    let Some(url) = b.tab(tab).map(|t| t.url.clone()) else { return reply.send(Ok(json!([]))) };
    let (forget, kind) = (cmd == "permission.forget", args["kind"].as_i64());
    super::web(b, move |_, web| {
        let web = match web { Ok(web) => web, Err(e) => return reply.send(Err(e.message())) };
        let here = move |k: &Kept| origin(&url).is_some_and(|o| origin(&k.origin) == Some(o));
        if !forget {
            return kept(&web, move |all| reply.send(all.map_err(|e| e.message()).map(|(_, all)| json!(all.iter().filter(|k| here(k)).map(|k| json!({"what": name(k.kind), "kind": k.kind.0, "allow": k.allow})).collect::<Vec<_>>()))));
        }
        reset(&web, move |k| here(k) && Some(k.kind.0 as i64) == kind, move |result| {
            // Wer Kamera oder Mikrofon dauerhaft durfte, durfte auch wach bleiben.
            ui_thread::later(|b| super::may_rest(b, |_| {}));
            reply.send(result.map(|_| Value::Null));
        });
    });
}
/// Für „Browserdaten löschen“.
pub fn forget_all(web: &ICoreWebView2, done: impl FnOnce(std::result::Result<(), String>) + 'static) { reset(web, |_| true, done) }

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
