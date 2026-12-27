//! PDFs aus dem Netz. Pellucid sieht jede Seite an, sobald ihr Kopf da ist, und nimmt bei einem PDF den Inhalt selbst
//! entgegen. Die Anfrage bleibt die der Seite: Anmeldung, Formulardaten und Weiterleitungen gelten.
use base64::Engine;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc::{Sender, channel}};
use webview2_com::{DevToolsProtocolEventReceivedEventHandler, NavigationStartingEventHandler, Microsoft::Web::WebView2::Win32::*};
use windows::core::{Result, w};
use pellucid_pdf::stream::Stream;

use super::{Source, create, doc, http, launch, show};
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
    blobs(tab, web)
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
    // Nur die Seite selbst, ihr Rahmen heißt wie der Tab. Ein PDF in einem Rahmen bleibt dem eingebauten Viewer.
    // `Page.getFrameTree` hinge hier: Während der Navigation antwortet die Seite nicht.
    devtools(&web, "Target.getTargetInfo", &json!({}), move |info| {
        let info: Value = info.ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        if v["frameId"].is_null() || info["targetInfo"]["targetId"] != v["frameId"] { return go_on(&w, &v) }
        // Ein Verweis auf eine Datei dieses PCs: Die öffnet Pellucid selbst.
        if local {
            devtools(&w, "Fetch.failRequest", &json!({"requestId": v["requestId"], "errorReason": "Aborted"}), |_| {});
            return ui_thread::later(move |b| super::open(b, tab, &url));
        }
        let w2 = w.clone();
        devtools(&w, "Fetch.takeResponseBodyAsStream", &json!({"requestId": v["requestId"]}), move |r| {
            let stream = r.ok().and_then(|r| serde_json::from_str::<Value>(&r).ok()).and_then(|r| r["stream"].as_str().map(str::to_owned));
            let Some(stream) = stream else { return go_on(&w2, &v) };
            ui_thread::later(move |_| receive(tab, w2, v, stream));
        });
    });
}

/// Der Wechsel zur Anzeige bricht die Anfrage der Seite ab. Darum läuft sie erst zu Ende. Nur wenn das dauert und der Server
/// Teilstücke liefert, holt Pellucid den Rest selbst und zeigt das PDF schon währenddessen.
fn receive(tab: u32, web: ICoreWebView2, v: Value, handle: String) {
    let Ok(stream) = Stream::new() else { return stop_page(&web, &v) };
    stream.expect(total(&v));
    let (stream, taken) = (Arc::new(Mutex::new(stream)), Arc::new(AtomicBool::new(false)));
    let (tx, rx) = channel::<Option<String>>();
    let (into, over, order) = (stream.clone(), taken.clone(), v.clone());
    // Entpackt nebenbei, der Fenster-Thread reicht nur weiter.
    background(move || {
        let mut good = false;
        while let Ok(Some(json)) = rx.recv() {
            let v: Value = serde_json::from_str(&json).unwrap_or_default();
            let data = v["data"].as_str().unwrap_or_default();
            let bytes = if v["base64Encoded"] == true { base64::engine::general_purpose::STANDARD.decode(data).ok() } else { Some(data.as_bytes().to_vec()) };
            let Ok(mut s) = into.lock() else { return };
            if over.load(Ordering::Relaxed) { return }
            if !bytes.is_some_and(|d| s.push(&d)) { break }
            if v["eof"] == true { good = true; break }
        }
        {
            let Ok(s) = into.lock() else { return };
            if over.swap(true, Ordering::Relaxed) { return }
            s.finish(good);
        }
        // Abgebrochen hat die Seite selbst oder der Server. Dann bleibt der Tab, wo er ist.
        ui_thread::remote(move |b| if let Some(web) = web_of(b, tab) { if good { show_it(b, tab, &web, &order, into, Arc::default()) } else { stop_page(&web, &order) } });
    });
    pump(web.clone(), handle, taken.clone(), tx);
    if v["request"]["method"] == "GET" && header(&v, "accept-ranges").eq_ignore_ascii_case("bytes") && !mark(&v).is_empty() && total(&v) > 0 {
        ui_thread::after(700, move |b| if !taken.load(Ordering::Relaxed) { ahead(b, tab, web, v, stream, taken) });
    }
}
fn web_of(b: &Browser, tab: u32) -> Option<ICoreWebView2> { b.tab(tab).and_then(|t| t.view.as_ref()).map(|v| v.web.clone()) }
fn stop_page(web: &ICoreWebView2, v: &Value) { devtools(web, "Fetch.failRequest", &json!({"requestId": v["requestId"], "errorReason": "Aborted"}), |_| {}) }
fn show_it(b: &mut Browser, tab: u32, web: &ICoreWebView2, v: &Value, stream: Arc<Mutex<Stream>>, stop: Arc<AtomicBool>) {
    let url = format!("{}{}", v["request"]["url"].as_str().unwrap_or_default(), v["request"]["urlFragment"].as_str().unwrap_or_default());
    let only_here = v["request"]["method"] != "GET" || !url.starts_with("http");
    stop_page(web, v);
    let id = create(b, tab, &url, name(v, &url), only_here);
    if let Some(d) = doc(b, tab) { d.asked = true }
    launch(b, tab, id, move || Some(Source::Net { stream, stop, mark: Arc::default() }));
    show(b, tab);
}

/// Woran der Server erkennt, dass es noch dieselbe Datei ist.
fn mark(v: &Value) -> &str {
    let tag = header(v, "etag");
    if tag.is_empty() || tag.starts_with("W/") { header(v, "last-modified") } else { tag }
}
fn total(v: &Value) -> usize { if header(v, "content-encoding").is_empty() { header(v, "content-length").parse().unwrap_or(0) } else { 0 } }

/// Setzt die Übertragung selbst fort, mit den Cookies, die der Browser an dieselbe Adresse geschickt hat.
fn ahead(b: &mut Browser, tab: u32, web: ICoreWebView2, v: Value, stream: Arc<Mutex<Stream>>, taken: Arc<AtomicBool>) {
    let url = v["request"]["url"].as_str().unwrap_or_default().to_owned();
    if b.tab(tab).is_none() || !url.starts_with("http") { return }
    // Eine Erweiterung mit eigenem Proxy (VPN) lenkt nur den Browser um. Pellucid zeigte dem Server die echte Adresse.
    let manifests = crate::extensions::manifests(b);
    devtools(&web, "Network.getCookies", &json!({"urls": [url]}), move |r| {
        let Some(list) = r.ok().and_then(|r| serde_json::from_str::<Value>(&r).ok()) else { return };
        if let Some(cookies) = cookies(&v, &list["cookies"]) { background(move || if !crate::extensions::sets_proxy(&manifests) { resume(tab, &url, cookies, v, stream, taken) }) }
    });
}
/// Der Kopf `Cookie`, wenn er sicher derselbe ist wie bei der Anfrage der Seite. Von einer fremden Seite aus schickt der
/// Browser keine strengen Cookies mit, und geteilte gelten nur unter bestimmten Seiten. Gibt es solche, bleibt es bei seiner Übertragung.
fn cookies(v: &Value, list: &Value) -> Option<String> {
    let list = list.as_array()?;
    let from = v["request"]["headers"].as_object().and_then(|h| h.iter().find(|(k, _)| k.eq_ignore_ascii_case("referer"))).and_then(|(_, r)| r.as_str());
    let at_home = v["redirectedRequestId"].is_null() && from.and_then(origin).is_some_and(|o| Some(o) == v["request"]["url"].as_str().and_then(origin));
    if list.iter().any(|c| !c["partitionKey"].is_null() || !c["partitionKeyOpaque"].is_null() && c["partitionKeyOpaque"] != false || !at_home && c["sameSite"] == "Strict") { return None }
    Some(list.iter().filter_map(|c| Some(format!("{}={}", c["name"].as_str()?, c["value"].as_str()?))).collect::<Vec<_>>().join("; "))
}
fn resume(tab: u32, url: &str, cookies: String, v: Value, stream: Arc<Mutex<Stream>>, taken: Arc<AtomicBool>) {
    let Ok(from) = stream.lock().map(|s| s.len()) else { return };
    let all = total(&v);
    let range = format!("bytes={from}-");
    let mut headers = vec![("Range", range.as_str()), ("If-Range", mark(&v)), ("Accept-Encoding", "identity")];
    if !cookies.is_empty() { headers.push(("Cookie", &cookies)) }
    let sent = &v["request"]["headers"];
    for name in ["Referer", "Accept", "Accept-Language"] { if let Some(x) = sent[name].as_str() { headers.push((name, x)) } }
    let Ok(answer) = http::get(url, sent["User-Agent"].as_str().unwrap_or_default(), &headers) else { return };
    if answer.status() != 206 || answer.header("content-range") != format!("bytes {from}-{}/{all}", all.saturating_sub(1)) { return }
    let tag = answer.header("etag");
    if !tag.is_empty() && tag != header(&v, "etag") { return }
    // Ab hier gehört die Datei dieser Übertragung. Was die Seite inzwischen weiter geholt hat, wird übersprungen.
    let mut skip = {
        let Ok(s) = stream.lock() else { return };
        if taken.swap(true, Ordering::Relaxed) { return }
        s.len().saturating_sub(from)
    };
    let stop = Arc::new(AtomicBool::new(false));
    let (into, halt) = (stream.clone(), stop.clone());
    ui_thread::remote(move |b| if let Some(web) = web_of(b, tab) { show_it(b, tab, &web, &v, into, halt) } else { halt.store(true, Ordering::Relaxed) });
    let mut piece = vec![0; 64 << 10];
    let mut good = false;
    while !stop.load(Ordering::Relaxed) {
        let Some(n) = answer.read(&mut piece) else { break };
        let Ok(mut s) = stream.lock() else { return };
        if n == 0 { good = s.len() == all; break }
        let jump = skip.min(n);
        skip -= jump;
        if s.len() + n - jump > all || !s.push(piece.get(jump..n).unwrap_or_default()) { break }
    }
    if let Ok(s) = stream.lock() { s.finish(good) }
}

/// Ein `blob:` der Seite läuft an `Fetch` vorbei. Die Bytes gibt nur eine Seite her, die es noch hält: im selben Tab die
/// alte, bevor sie geht (`leaving`), in einem neuen die, die ihn geöffnet hat. Geht das nicht, zeigt es der eingebaute Viewer.
pub fn blob(b: &mut Browser, tab: u32, url: String, leaving: bool) {
    let Some((web, here)) = b.tab(tab).and_then(|t| Some((t.view.as_ref()?.web.clone(), t.url.clone()))) else { return };
    let here = if leaving { here } else { url.clone() };
    let w = web.clone();
    if b.pdf.plain.contains(&tab) || super::plain_test() { return pass(&w, tab, &here, &url) }
    let first = format!("fetch({}).then(r=>r.blob()).then(b=>b.type==='application/pdf'?(globalThis.pellucidPdf=b).size:0)", json!(url));
    evaluate(&web, &first, move |size| {
        let size = size.as_u64().filter(|n| (1..=pellucid_pdf::stream::MOST as u64).contains(n));
        match (size, Stream::new()) {
            (Some(size), Ok(stream)) => slice(w, tab, [here, url], stream, 0, size),
            _ => pass(&w, tab, &here, &url),
        }
    });
}
/// Überlässt das `blob:` dem eingebauten Viewer. Ist der Tab schon dort, zeigt der es bereits.
fn pass(web: &ICoreWebView2, tab: u32, here: &str, url: &str) {
    if here == url { return }
    PASS.with_borrow_mut(|p| p.insert(tab));
    evaluate(web, &format!("void(location.href={})", json!(url)), |_| {});
}
thread_local! {
    /// Tabs, deren nächstes `blob:` durchgeht: Es war kein PDF.
    static PASS: std::cell::RefCell<std::collections::HashSet<u32>> = Default::default();
}
/// Hält den Wechsel zu einem `blob:` derselben Seite an, bis klar ist, ob es ein PDF ist.
fn blobs(tab: u32, web: &ICoreWebView2) -> Result<()> {
    let mut token = 0;
    unsafe { web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |web, args| {
        let (Some(web), Some(args)) = (web, args) else { return Ok(()) };
        let url = text(|p| args.Uri(p));
        let passes = PASS.with_borrow_mut(|p| p.remove(&tab));
        let Some(of) = url.strip_prefix("blob:").and_then(origin) else { return Ok(()) };
        if passes || origin(&text(|p| web.Source(p))) != Some(of) { return Ok(()) }
        args.SetCancel(true)?;
        ui_thread::later(move |b| blob(b, tab, url, true));
        Ok(())
    })), &mut token) }
}
fn origin(url: &str) -> Option<&str> {
    let start = url.find("://").filter(|_| url.starts_with("http"))? + 3;
    url.get(..start + url.get(start..)?.find('/').unwrap_or(url.len() - start))
}
fn slice(web: ICoreWebView2, tab: u32, [here, url]: [String; 2], mut stream: Stream, from: u64, size: u64) {
    let get = format!("new Promise(y=>{{const f=new FileReader();f.onloadend=()=>y(String(f.result).split(',')[1]);f.readAsDataURL(pellucidPdf.slice({from},{}))}})", from + BLOB_PIECE);
    evaluate(&web, &get, move |data| background(move || {
        let bytes = data.as_str().and_then(|s| base64::engine::general_purpose::STANDARD.decode(s).ok()).filter(|b| !b.is_empty());
        let Some(bytes) = bytes.filter(|b| stream.push(b)) else {
            return ui_thread::remote(move |b| if let Some(v) = b.tab(tab).filter(|t| t.url == here).and_then(|t| t.view.as_ref()) { pass(&v.web, tab, &here, &url) });
        };
        let next = from + bytes.len() as u64;
        let done = next >= size;
        if done { stream.finish(true) }
        ui_thread::remote(move |b| {
            // Der Tab kann inzwischen weiter sein.
            let Some(web) = b.tab(tab).filter(|t| t.url == here).and_then(|t| t.view.as_ref()).map(|v| v.web.clone()) else { return };
            if !done { return slice(web, tab, [here, url], stream, next, size) }
            let id = create(b, tab, &url, super::name_of(&url), true);
            if let Some(d) = doc(b, tab) { d.asked = true }
            launch(b, tab, id, move || Some(Source::Net { stream: Arc::new(Mutex::new(stream)), stop: Arc::default(), mark: Arc::default() }));
            show(b, tab);
        });
    }));
}
const BLOB_PIECE: u64 = 4 << 20;
fn evaluate(web: &ICoreWebView2, script: &str, done: impl FnOnce(Value) + 'static) {
    devtools(web, "Runtime.evaluate", &json!({"expression": script, "awaitPromise": true, "returnByValue": true}), move |r| {
        let mut v: Value = r.ok().and_then(|r| serde_json::from_str(&r).ok()).unwrap_or_default();
        done(v["result"]["value"].take());
    });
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
    fn only_cookies_the_page_sent() {
        let ask = |from: &str| json!({"request": {"url": "https://a.at/x.pdf", "headers": {"Referer": from}}});
        let (lax, strict, split) = (json!([{"name": "a", "value": "1", "sameSite": "Lax"}, {"name": "b", "value": ""}]), json!([{"name": "s", "value": "1", "sameSite": "Strict"}]), json!([{"name": "p", "value": "1", "partitionKey": {"topLevelSite": "https://b.at"}}]));
        assert_eq!(cookies(&ask("https://b.at/"), &lax).as_deref(), Some("a=1; b="));
        assert_eq!((cookies(&ask("https://b.at/"), &strict), cookies(&ask("https://a.at/y"), &strict).as_deref()), (None, Some("s=1")));
        assert!(cookies(&json!({"request": {"url": "https://a.at/x.pdf", "headers": {}}}), &strict).is_none() && cookies(&ask("https://a.at/"), &split).is_none());
    }
    #[test]
    fn origins() {
        assert_eq!((origin("https://a.at:8/x/y"), origin("http://a.at"), origin("null/1")), (Some("https://a.at:8"), Some("http://a.at"), None));
    }
    #[test]
    fn names() {
        assert_eq!(name(&answer("", "inline; filename=\"a/b.pdf\""), ""), "a_b.pdf");
        assert_eq!(name(&answer("", "inline; filename=x.pdf; filename*=UTF-8''Gr%C3%BC%C3%9Fe.pdf"), ""), "Grüße.pdf");
        assert_eq!(name(&answer("", ""), "https://a.at/c.pdf"), "c.pdf");
    }
}
