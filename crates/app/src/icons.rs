//! Symbole der Websites, als eigene Kopie. Früher holte die Oberfläche sie selbst von der Website, auch für schlafende
//! Tabs und schon beim Start. Jetzt kommt das Bild von der offenen Seite und liegt danach in `<Daten>/icons`.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{System::Com::IStream, UI::Shell::SHCreateMemStream},
    core::{Interface, PCWSTR, Result, w},
};

use crate::{ai_bridge::devtools, assets, background, browser::Browser, ui_thread, view::text, wide, window};

const PLACE: &str = "/icon/";
/// Was größer ist, ist kein Symbol.
const MOST: usize = 256 << 10;
/// So lange bleibt eine Kopie, die kein Tab mehr zeigt. So oft wird auch nachgesehen: Manche Seiten zählen in ihrem Symbol mit.
const KEEP: Duration = Duration::from_secs(3600);

static DIR: OnceLock<PathBuf> = OnceLock::new();
type Waiting = (ICoreWebView2WebResourceRequestedEventArgs, ICoreWebView2Deferral, ICoreWebView2Environment);
thread_local! { static WAITING: RefCell<(u64, HashMap<u64, Waiting>)> = RefCell::default() }

/// Name der Datei, wenn `path` wirklich eine Kopie von hier meint.
fn file(path: &str) -> Option<&str> {
    path.strip_prefix(PLACE).filter(|n| n.split_once('.').is_some_and(|(h, kind)| h.len() == 16 && h.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) && mime(kind).is_some()))
}
fn mime(kind: &str) -> Option<&'static str> {
    Some(match kind { "png" => "image/png", "ico" => "image/x-icon", "gif" => "image/gif", "jpg" => "image/jpeg", "webp" => "image/webp", "svg" => "image/svg+xml", _ => return None })
}
/// Aus der Sitzung. Adressen im Netz, wie sie in Vorabversionen dort standen, zählen nicht: Dann steht der Buchstabe da, bis die Seite wieder offen war.
pub fn saved(tab: &Value) -> String { tab["favicon"].as_str().filter(|p| file(p).is_some()).unwrap_or_default().into() }

pub fn start(dir: &Path) {
    _ = DIR.set(dir.join("icons"));
    ui_thread::after(60_000, tidy);
}
fn tidy(b: &mut Browser) {
    sweep(b, KEEP);
    ui_thread::after(KEEP.as_millis() as u32, tidy);
}

pub fn watch(tab: u32, web: &ICoreWebView2) -> Result<()> {
    let Ok(web) = web.cast::<ICoreWebView2_15>() else { return Ok(()) };
    let mut token = 0;
    unsafe {
        web.add_FaviconChanged(&FaviconChangedEventHandler::create(Box::new(move |web, _| {
            let Some(web) = web.and_then(|w| w.cast::<ICoreWebView2_15>().ok()) else { return Ok(()) };
            let from = text(|p| web.FaviconUri(p));
            ui_thread::later(move |b| changed(b, tab, web, from));
            Ok(())
        })), &mut token)
    }
}

fn changed(b: &mut Browser, tab: u32, web: ICoreWebView2_15, from: String) {
    let Some(t) = b.tab_mut(tab) else { return };
    t.icon_from = from.clone();
    if from.is_empty() { return b.page_says(tab, |t| t.favicon.clear()) }
    // `GetFavicon` gibt immer 16 Pixel. Auf vergrößerten Bildschirmen wäre das unscharf, dort hilft das Original.
    if window::scale(b.hwnd) <= 1.0 { return small(tab, web, from) }
    let page = web.clone();
    original(&web, &from.clone(), move |bytes| match bytes {
        Some(bytes) => put(tab, from, bytes),
        None => small(tab, page, from),
    });
}
fn small(tab: u32, web: ICoreWebView2_15, from: String) {
    let handler = GetFaviconCompletedHandler::create(Box::new(move |result, stream| {
        put(tab, from, result.ok().and(stream).and_then(|s| read(&s)).unwrap_or_default());
        Ok(())
    }));
    unsafe { _ = web.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &handler) }
}
fn put(tab: u32, from: String, bytes: Vec<u8>) {
    background(move || {
        let name = keep(&bytes);
        // Inzwischen kann die Seite schon ein anderes haben.
        ui_thread::remote(move |b| if b.tab(tab).is_some_and(|t| t.icon_from == from) { b.page_says(tab, |t| t.favicon = name) });
    });
}

/// Das Bild, wie die offene Seite es gerade geladen hat, meist aus ihrem Zwischenspeicher. Verbietet sie es, gibt es `None`.
fn original(web: &ICoreWebView2, from: &str, done: impl FnOnce(Option<Vec<u8>>) + 'static) {
    fn parts(web: ICoreWebView2, handle: Value, mut all: Vec<u8>, done: impl FnOnce(Option<Vec<u8>>) + 'static) {
        let next = web.clone();
        devtools(&web, "IO.read", &json!({"handle": handle, "size": MOST}), move |r| {
            let v: Value = serde_json::from_str(&r.unwrap_or_default()).unwrap_or_default();
            let part = v["data"].as_str().and_then(|d| if v["base64Encoded"] == true { STANDARD.decode(d).ok() } else { Some(d.as_bytes().to_vec()) });
            let end = v["eof"] == true;
            all.extend(part.unwrap_or_default());
            if !end && v["data"].is_string() && all.len() <= MOST { return parts(next, handle, all, done) }
            devtools(&next, "IO.close", &json!({"handle": handle}), |_| {});
            done(Some(all).filter(|b| end && b.len() <= MOST && kind(b).is_some()));
        });
    }
    if !from.starts_with("https://") && !from.starts_with("http://") { return done(None) }
    let (web, from) = (web.clone(), from.to_owned());
    devtools(&web.clone(), "Page.getFrameTree", &json!({}), move |r| {
        let v: Value = serde_json::from_str(&r.unwrap_or_default()).unwrap_or_default();
        let ask = json!({"frameId": v["frameTree"]["frame"]["id"], "url": from, "options": {"disableCache": false, "includeCredentials": false}});
        devtools(&web.clone(), "Network.loadNetworkResource", &ask, move |r| {
            let v: Value = serde_json::from_str(&r.unwrap_or_default()).unwrap_or_default();
            let handle = v["resource"]["stream"].clone();
            if handle.is_string() { parts(web, handle, vec![], done) } else { done(None) }
        });
    });
}

/// Endung und Art eines Bildes nach seinem Inhalt, nicht nach dem, was die Website behauptet.
fn kind(bytes: &[u8]) -> Option<&'static str> {
    const STARTS: [(&[u8], &str); 5] = [(b"\x89PNG", "png"), (b"\0\0\x01\0", "ico"), (b"GIF8", "gif"), (b"\xff\xd8\xff", "jpg"), (b"RIFF", "webp")];
    if let Some((_, kind)) = STARTS.iter().find(|(start, _)| bytes.starts_with(start)) { return Some(kind) }
    let head = String::from_utf8_lossy(bytes.get(..bytes.len().min(1024))?).into_owned();
    let head = head.trim_start_matches('\u{feff}').trim_start();
    (head.starts_with('<') && head.contains("<svg")).then_some("svg")
}

fn read(stream: &IStream) -> Option<Vec<u8>> {
    let mut bytes = vec![0; MOST + 1];
    let mut n = 0;
    while n < bytes.len() {
        let mut got = 0;
        let room = bytes.get_mut(n..)?;
        if unsafe { stream.Read(room.as_mut_ptr() as _, room.len() as u32, Some(&mut got)) }.is_err() { return None }
        if got == 0 { break }
        n += got as usize;
    }
    bytes.truncate(n);
    (n <= MOST).then_some(bytes)
}

/// Legt das Bild ab und gibt seine Adresse in der Oberfläche. Leer, wenn es keins ist.
fn keep(bytes: &[u8]) -> String {
    let (Some(dir), Some(kind)) = (DIR.get(), kind(bytes)) else { return String::new() };
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    let name = format!("{:016x}.{kind}", hash.finish());
    // Erst fertig schreiben, dann benennen: Ein halbes Bild bliebe sonst für immer. Neu geschrieben ist es auch wieder frisch für `sweep`.
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = TURN.lock();
    let new = dir.join("neu.tmp");
    let done = fs::create_dir_all(dir).and_then(|_| fs::write(&new, bytes)).and_then(|_| fs::rename(&new, dir.join(&name)));
    if done.is_ok() { format!("{PLACE}{name}") } else { String::new() }
}

/// Anfrage der Oberfläche nach einer Kopie. Die Platte liest ein anderer Thread. `false`: Sie meint etwas anderes.
pub fn serve(uri: &str, args: &ICoreWebView2WebResourceRequestedEventArgs, env: &ICoreWebView2Environment) -> Result<bool> {
    let Some(name) = uri.strip_prefix(assets::ORIGIN.trim_end_matches('/')).and_then(file).map(str::to_owned) else { return Ok(false) };
    let deferral = unsafe { args.GetDeferral()? };
    let id = WAITING.with_borrow_mut(|(last, all)| { *last += 1; all.insert(*last, (args.clone(), deferral, env.clone())); *last });
    let mime = name.split_once('.').and_then(|(_, kind)| mime(kind)).unwrap_or("image/png");
    background(move || {
        let bytes = DIR.get().and_then(|d| fs::read(d.join(name)).ok());
        ui_thread::remote(move |_| {
            let Some((args, deferral, env)) = WAITING.with_borrow_mut(|w| w.1.remove(&id)) else { return };
            let head = wide(&format!("Content-Type: {mime}\r\nCache-Control: max-age=31536000, immutable\r\nX-Content-Type-Options: nosniff"));
            unsafe {
                let stream = bytes.as_ref().and_then(|b| SHCreateMemStream(Some(b)));
                let status = if stream.is_some() { 200 } else { 404 };
                if let Ok(answer) = env.CreateWebResourceResponse(stream.as_ref(), status, w!("OK"), PCWSTR(head.as_ptr())) { _ = args.SetResponse(&answer) }
                _ = deferral.Complete();
            }
        });
    });
    Ok(true)
}

/// Räumt Kopien weg, die kein Tab mehr zeigt. `age` null: alle davon, sonst verraten sie nach „Verlauf löschen“, wo du warst.
pub fn sweep(b: &Browser, age: Duration) {
    let Some(dir) = DIR.get() else { return };
    let used: HashSet<String> = b.tabs.iter().map(|t| t.favicon.clone()).chain(b.groups.icons()).chain(b.closed.iter().flat_map(|c| c.icons())).filter_map(|p| file(&p).map(str::to_owned)).collect();
    background(move || clean(dir, &used, age));
}
fn clean(dir: &Path, used: &HashSet<String>, age: Duration) {
    for f in fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().unwrap_or_default() >= age);
        if old && !used.contains(f.file_name().to_string_lossy().as_ref()) { _ = fs::remove_file(f.path()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_own_copies_count() {
        assert_eq!(saved(&json!({"favicon": "/icon/0123456789abcdef.png"})), "/icon/0123456789abcdef.png");
        for bad in ["https://a.example/favicon.ico", "http://a.example/i.png", "data:image/png;base64,AA", "/icon/../state.db", "/icon/0123456789abcde/.png", "/icon/0123456789ABCDEF.png", "/icon/0123456789abcdef.html", "/icon/0123456789abcdef.png.svg", ""] {
            assert_eq!(saved(&json!({"favicon": bad})), "", "{bad}");
        }
    }

    #[test]
    fn the_content_says_what_it_is() {
        assert_eq!((kind(b"\x89PNG\r\n"), kind(b"\0\0\x01\0\x02"), kind(b"RIFF1234WEBP")), (Some("png"), Some("ico"), Some("webp")));
        assert_eq!((kind(b"<?xml version='1.0'?>\n<svg xmlns='a'>"), kind("\u{feff} <svg/>".as_bytes())), (Some("svg"), Some("svg")));
        assert_eq!((kind(b"<!doctype html><p>Fehler"), kind(b"PK\x03\x04"), kind(b"")), (None, None, None));
    }

    #[test]
    fn sweeping_keeps_what_tabs_show() {
        let dir = std::env::temp_dir().join(format!("pellucid-symbole-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for n in ["a.png", "b.png"] { fs::write(dir.join(n), "x").unwrap() }
        let used = HashSet::from(["a.png".to_owned()]);
        clean(&dir, &used, KEEP);
        let young = fs::read_dir(&dir).unwrap().count();
        clean(&dir, &used, Duration::ZERO);
        let left: Vec<_> = fs::read_dir(&dir).unwrap().flatten().map(|f| f.file_name()).collect();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!((young, left), (2, vec!["a.png".into()]));
    }
}
