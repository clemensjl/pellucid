//! Hält an, was eine Seite abschicken will, solange die KI handelt. Was etwas ändern kann, bestimmt `effect`,
//! ob es hinausdarf, der Nutzer. Eine angehaltene Anfrage hat den Rechner noch nicht verlassen.
//!
//! Nicht zu sehen sind hier Anfragen über WebSocket und solche aus einem fremden Rahmen in einem fremden Rahmen.
use pellucid_ai::effect::Sent;
use std::{cell::RefCell, collections::HashMap, sync::{Arc, atomic::{AtomicU32, Ordering}}};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{System::Com::{IStream, STREAM_SEEK_SET}, UI::Shell::SHCreateMemStream},
    core::{Interface, Result, w},
};

use super::host::Watch;
use crate::{browser::Browser, view::text};

/// Dahinter wartet der Fenster-Thread bei jeder Anfrage kurz. Bilder, Skripte und Schriften schicken nichts ab.
const CONTEXTS: [COREWEBVIEW2_WEB_RESOURCE_CONTEXT; 5] = [
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_OTHER,
];
/// Mehr steht nie in einer Frage.
const BODY: usize = 256 * 1024;

struct Held { tab: u32, args: ICoreWebView2WebResourceRequestedEventArgs, deferral: ICoreWebView2Deferral, document: bool }
thread_local! {
    /// Nur auf dem Fenster-Thread, dort gehören die Objekte von WebView2 hin.
    static HELD: RefCell<HashMap<u32, Held>> = RefCell::default();
}

pub fn install(watch: &Arc<Watch>, tab: u32, web: &ICoreWebView2) -> Result<i64> {
    let mut token = 0;
    let watch = watch.clone();
    unsafe {
        web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args { look(&watch, tab, args)? }
            Ok(())
        })), &mut token)?;
    }
    filter(web, true)?;
    Ok(token)
}
pub fn remove(web: &ICoreWebView2, token: i64) {
    _ = filter(web, false);
    unsafe { _ = web.remove_WebResourceRequested(token) };
}
/// Ein anderer Filtertext als beim Schild, sonst nähme das Entfernen des einen den anderen mit.
fn filter(web: &ICoreWebView2, on: bool) -> Result<()> {
    let web = web.cast::<ICoreWebView2_22>()?;
    for context in CONTEXTS {
        let from = COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL;
        unsafe {
            if on { web.AddWebResourceRequestedFilterWithRequestSourceKinds(w!("http*"), context, from)? }
            else { web.RemoveWebResourceRequestedFilterWithRequestSourceKinds(w!("http*"), context, from)? }
        }
    }
    Ok(())
}

fn look(watch: &Watch, tab: u32, args: ICoreWebView2WebResourceRequestedEventArgs) -> Result<()> {
    unsafe {
        let request = args.Request()?;
        let method = text(|p| request.Method(p));
        if matches!(method.as_str(), "GET" | "HEAD" | "OPTIONS") { return Ok(()) }
        let url = text(|p| request.Uri(p));
        // Schon vom Schild geblockt.
        if url.starts_with("https://127.0.0.1:1/") { return Ok(()) }
        let mime = request.Headers().map(|h| text(|p| h.GetHeader(w!("Content-Type"), p))).unwrap_or_default();
        let (body, whole) = request.Content().ok().map(|s| read(&s)).unwrap_or((vec![], true));
        let sent = Sent { method, url, mime, body, whole };
        if !sent.changes() { return Ok(()) }
        let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
        _ = args.ResourceContext(&mut context);
        match watch.sees(&sent) {
            Verdict::Pass => {}
            // Nebenbei verschickt und ohne Antwort: Davon merkt die Seite nichts, darum braucht es keine Frage.
            Verdict::Hold if context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => request.SetUri(w!("https://127.0.0.1:1/"))?,
            Verdict::Hold => {
                static NEXT: AtomicU32 = AtomicU32::new(1);
                let id = NEXT.fetch_add(1, Ordering::Relaxed);
                // Lässt sie sich nicht anhalten, geht sie nicht hinaus.
                let Ok(deferral) = args.GetDeferral() else { return request.SetUri(w!("https://127.0.0.1:1/")) };
                HELD.with_borrow_mut(|h| h.insert(id, Held { tab, args, deferral, document: context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT }));
                watch.held(id, sent);
            }
        }
    }
    Ok(())
}
pub enum Verdict { Pass, Hold }

/// Liest den Anfang des Inhalts und spult zurück.
fn read(stream: &IStream) -> (Vec<u8>, bool) {
    let mut body = Vec::new();
    let mut piece = vec![0u8; 16 * 1024];
    let mut whole = false;
    while body.len() < BODY {
        let mut n = 0;
        let hr = unsafe { stream.Read(piece.as_mut_ptr().cast(), piece.len() as u32, Some(&mut n)) };
        body.extend(piece.iter().take(n as usize));
        if hr.is_err() { break }
        if n == 0 { whole = true; break }
    }
    unsafe { _ = stream.Seek(0, STREAM_SEEK_SET, None) };
    (body, whole)
}

/// Schickt ab oder verwirft. Verworfenes sieht für die Seite aus wie eine gescheiterte Verbindung,
/// ein verworfenes Formular lässt sie stehen, wie sie ist.
pub fn release(b: &Browser, ids: &[u32], yes: bool) {
    for id in ids {
        // Erst herausnehmen: Das Abschließen kann das nächste Ereignis auslösen.
        let Some(held) = HELD.with_borrow_mut(|h| h.remove(id)) else { continue };
        if !yes { _ = refuse(b, &held) }
        unsafe { _ = held.deferral.Complete() };
        if !yes && held.document {
            // Ein Fenster, das nur für dieses Formular aufging, bliebe leer stehen.
            let tab = held.tab;
            crate::ui_thread::after(100, move |b| {
                let empty = b.tab(tab).and_then(|t| t.view.as_ref()).is_some_and(|v| matches!(text(|p| unsafe { v.web.Source(p) }).as_str(), "" | "about:blank"));
                if empty && b.tab(tab).is_some_and(|t| t.opener.is_some()) { b.close_unused(tab) }
            });
        }
    }
}
fn refuse(b: &Browser, held: &Held) -> Result<()> {
    unsafe {
        if held.document && let Some(env) = &b.env
            && let Ok(empty) = env.CreateWebResourceResponse(SHCreateMemStream(None).as_ref(), 204, w!("No Content"), w!(""))
            && held.args.SetResponse(&empty).is_ok() { return Ok(()) }
        held.args.Request()?.SetUri(w!("https://127.0.0.1:1/"))
    }
}
/// Die KI bedient diesen Tab nicht mehr: Was noch wartet, geht nicht hinaus.
pub fn drop_tab(b: &Browser, tab: u32) {
    let ids: Vec<u32> = HELD.with_borrow(|h| h.iter().filter(|(_, x)| x.tab == tab).map(|(id, _)| *id).collect());
    release(b, &ids, false);
}
