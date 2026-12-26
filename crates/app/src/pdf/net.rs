//! PDFs aus dem Netz. Pellucid sieht jede Seite an, sobald ihr Kopf da ist, und nimmt bei einem PDF den Inhalt selbst
//! entgegen. Die Anfrage bleibt die der Seite: Anmeldung, Formulardaten und Weiterleitungen gelten.
use base64::Engine;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc::{Sender, channel}};
use webview2_com::{DevToolsProtocolEventReceivedEventHandler, Microsoft::Web::WebView2::Win32::*};
use windows::core::{Result, w};

use super::{Source, create, doc, launch, show};
use crate::{ai_bridge::devtools, background, browser::Browser, ui_thread, view::text};

const PIECE: u32 = 512 << 10;

pub fn attach(tab: u32, web: &ICoreWebView2) -> Result<()> {
    let mut token = 0;
    unsafe {
        web.GetDevToolsProtocolEventReceiver(w!("Fetch.requestPaused"))?.add_DevToolsProtocolEventReceived(&DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |web, args| {
            let (Some(web), Some(args)) = (web, args) else { return Ok(()) };
            let v: Value = serde_json::from_str(&text(|p| args.ParameterObjectAsJson(p))).unwrap_or_default();
            if is_pdf(&v) { ui_thread::later(move |b| take(b, tab, web, v)) } else { go_on(&web, &v) }
            Ok(())
        })), &mut token)?;
    }
    // Nur ganze Seiten, erst mit der Antwort. Bilder, Skripte und Daten laufen daran vorbei.
    devtools(web, "Fetch.enable", &json!({"patterns": [{"urlPattern": "*", "resourceType": "Document", "requestStage": "Response"}]}), |_| {});
    Ok(())
}
fn go_on(web: &ICoreWebView2, v: &Value) { devtools(web, "Fetch.continueRequest", &json!({"requestId": v["requestId"]}), |_| {}) }

fn header<'a>(v: &'a Value, name: &str) -> &'a str {
    v["responseHeaders"].as_array().into_iter().flatten().find(|h| h["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name))).and_then(|h| h["value"].as_str()).unwrap_or_default()
}
fn is_pdf(v: &Value) -> bool {
    let kind = header(v, "content-type").split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    v["responseStatusCode"] == 200 && matches!(kind.as_str(), "application/pdf" | "application/x-pdf" | "text/pdf")
        && !header(v, "content-disposition").trim_start().to_ascii_lowercase().starts_with("attachment")
        && header(v, "content-length").parse::<usize>().unwrap_or(0) <= pellucid_pdf::stream::MOST
        && !v["request"]["url"].as_str().is_some_and(super::is_viewer)
}
/// Name aus `Content-Disposition`, sonst aus der Adresse.
fn name(v: &Value, url: &str) -> String {
    let all = header(v, "content-disposition");
    let get = |key: &str| all.split(';').map(str::trim).find_map(|p| p.get(..key.len()).filter(|k| k.eq_ignore_ascii_case(key)).and(p.get(key.len()..))).map(|s| s.trim_matches('"').to_owned());
    let given = get("filename*=").and_then(|s| s.split_once("''").map(|(_, n)| super::unescape(n))).or_else(|| get("filename="));
    given.map(|n| n.replace(['/', '\\'], "_")).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| super::name_of(url))
}

fn take(b: &mut Browser, tab: u32, web: ICoreWebView2, v: Value) {
    if b.pdf.plain.remove(&tab) || super::plain_test() || b.tab(tab).is_none() { return go_on(&web, &v) }
    let url = v["request"]["url"].as_str().unwrap_or_default().to_owned();
    let local = super::file_of(&url).is_some();
    let w = web.clone();
    // Nur die Seite selbst. Ein PDF in einem Rahmen bleibt dem eingebauten Viewer.
    devtools(&web, "Page.getFrameTree", &json!({}), move |tree| {
        let tree: Value = tree.ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        if v["frameId"].is_null() || tree["frameTree"]["frame"]["id"] != v["frameId"] { return go_on(&w, &v) }
        // Ein Verweis auf eine Datei dieses PCs: Die öffnet Pellucid selbst.
        if local {
            devtools(&w, "Fetch.failRequest", &json!({"requestId": v["requestId"], "errorReason": "Aborted"}), |_| {});
            return ui_thread::later(move |b| super::open(b, tab, &url));
        }
        let w2 = w.clone();
        devtools(&w, "Fetch.takeResponseBodyAsStream", &json!({"requestId": v["requestId"]}), move |r| {
            let stream = r.ok().and_then(|r| serde_json::from_str::<Value>(&r).ok()).and_then(|r| r["stream"].as_str().map(str::to_owned));
            let Some(stream) = stream else { return go_on(&w2, &v) };
            ui_thread::later(move |b| receive(b, tab, w2, v, stream));
        });
    });
}

fn receive(b: &mut Browser, tab: u32, web: ICoreWebView2, v: Value, handle: String) {
    let url = format!("{}{}", v["request"]["url"].as_str().unwrap_or_default(), v["request"]["urlFragment"].as_str().unwrap_or_default());
    let only_here = v["request"]["method"] != "GET" || !url.starts_with("http");
    let id = create(b, tab, &url, name(&v, &url), only_here);
    if let Some(d) = doc(b, tab) { d.asked = true }
    let stop = Arc::new(AtomicBool::new(false));
    let Ok(stream) = pellucid_pdf::stream::Stream::new() else { return go_on(&web, &v) };
    let stream = Arc::new(Mutex::new(stream));
    let (tx, rx) = channel::<Option<String>>();
    let (into, halt) = (stream.clone(), stop.clone());
    // Entpackt nebenbei, der Fenster-Thread reicht nur weiter.
    background(move || {
        let mut good = false;
        while let Ok(Some(json)) = rx.recv() {
            let v: Value = serde_json::from_str(&json).unwrap_or_default();
            let data = v["data"].as_str().unwrap_or_default();
            let bytes = if v["base64Encoded"] == true { base64::engine::general_purpose::STANDARD.decode(data).ok() } else { Some(data.as_bytes().to_vec()) };
            if !bytes.is_some_and(|d| into.lock().is_ok_and(|mut s| s.push(&d))) { halt.store(true, Ordering::Relaxed); break }
            if v["eof"] == true { good = true; break }
        }
        if let Ok(s) = into.lock() { s.finish(good) }
    });
    pump(web.clone(), handle, stop.clone(), tx);
    devtools(&web, "Fetch.failRequest", &json!({"requestId": v["requestId"], "errorReason": "Aborted"}), |_| {});
    launch(b, tab, id, move || Some(Source::Net { stream, stop }));
    show(b, tab);
}

/// Holt Stück für Stück. Endet mit der Datei, einem Fehler oder dem Tab.
fn pump(web: ICoreWebView2, handle: String, stop: Arc<AtomicBool>, tx: Sender<Option<String>>) {
    let w = web.clone();
    devtools(&web, "IO.read", &json!({"handle": handle, "size": PIECE}), move |r| {
        let json = r.map_err(|e| eprintln!("PDF: {e}")).ok();
        let last = json.as_ref().is_none_or(|j| j.get(j.len().saturating_sub(48)..).is_none_or(|end| end.contains("\"eof\":true")) || j.get(..48).is_some_and(|s| s.contains("\"eof\":true")));
        if tx.send(json).is_err() || last || stop.load(Ordering::Relaxed) {
            return devtools(&w, "IO.close", &json!({"handle": handle}), |_| {});
        }
        pump(w, handle, stop, tx);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn answer(kind: &str, how: &str) -> Value { json!({"responseStatusCode": 200, "request": {"url": "https://a.at/x"}, "responseHeaders": [{"name": "Content-Type", "value": kind}, {"name": "content-disposition", "value": how}]}) }
    #[test]
    fn only_pdfs_meant_to_be_shown() {
        assert!(is_pdf(&answer("application/PDF; charset=binary", "inline; filename=a.pdf")));
        assert!(!is_pdf(&answer("application/pdf", "Attachment; filename=a.pdf")));
        assert!(!is_pdf(&answer("text/html", "")));
    }
    #[test]
    fn names() {
        assert_eq!(name(&answer("", "inline; filename=\"a/b.pdf\""), ""), "a_b.pdf");
        assert_eq!(name(&answer("", "inline; filename=x.pdf; filename*=UTF-8''Gr%C3%BC%C3%9Fe.pdf"), ""), "Grüße.pdf");
        assert_eq!(name(&answer("", ""), "https://a.at/c.pdf"), "c.pdf");
    }
}
