//! Lesemodus. Erkennung und Aufbereitung: Readability von Mozilla, Version 0.6.0, unverändert (Apache-2.0).
//!
//! Die Ansicht liegt im Tab selbst, in einer eigenen JavaScript-Welt und einem geschlossenen Schattenbaum. Sie hat damit
//! genau die Rechte der Seite und keinen Weg zu den Befehlen der App. Zurück kommt nur, was `next()` meldet, und davon
//! werden nur Aussehen, Ton und Schließen gelesen.
//!
//! Ist die Einstellung aus, hängt nichts an den Tabs und kein Skript läuft.
use serde_json::{Value, json};
use std::collections::HashMap;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{BOOL, Interface, Result};

use crate::{ai_bridge::{self, devtools}, background, browser::Browser, ipc::Reply, pdf, ui_thread, view::View};

const WORLD: &str = "pellucid-lesen";
const DETECT: &str = concat!(include_str!("Readability-readerable.js"), "\n", include_str!("detect.js"));
const VIEW: &str = concat!(include_str!("Readability.js"), "\n", include_str!("view.js"));
const CSS: &str = include_str!("view.css");

#[derive(Default)]
pub struct State {
    hooks: HashMap<u32, Hook>,
    pages: HashMap<u32, Page>,
    /// Kennung für das nächste Dokument. Antworten zu einem älteren fallen weg.
    next: u64,
}
struct Hook { web: ICoreWebView2_2, source: i64, content: i64, done: i64 }
#[derive(Default)]
struct Page {
    nr: u64,
    article: bool,
    open: bool,
    busy: bool,
    speaking: bool,
    /// Kennung der eigenen Welt in diesem Dokument, sobald es sie gibt.
    world: Option<Value>,
    /// Die Ansicht ist dort schon geladen.
    loaded: bool,
}

/// Für die Schnellsuche: `Some(offen?)`, wenn es hier etwas zu lesen gibt.
pub fn state(b: &Browser, tab: u32) -> Option<bool> {
    b.reader.pages.get(&tab).filter(|p| wanted(b) && (p.article || p.open) && !ai_bridge::no_fullscreen(b, tab)).map(|p| p.open)
}
fn wanted(b: &Browser) -> bool { b.settings["reader"] == true }
/// Liest dieser Tab gerade vor? Dann darf er nicht einschlafen.
pub fn speaking(b: &Browser, tab: u32) -> bool { b.reader.pages.get(&tab).is_some_and(|p| p.speaking) }

pub fn attach(b: &mut Browser, tab: u32, view: &View) {
    if !wanted(b) || b.reader.hooks.contains_key(&tab) { return }
    let hook = || -> Result<Hook> {
        let web: ICoreWebView2_2 = view.web.cast()?;
        let (mut source, mut content, mut done) = (0, 0, 0);
        unsafe {
            web.add_SourceChanged(&SourceChangedEventHandler::create(Box::new(move |_, args| {
                let mut fresh = BOOL(1);
                if let Some(a) = args { a.IsNewDocument(&mut fresh)? }
                ui_thread::later(move |b| moved(b, tab, fresh.as_bool()));
                Ok(())
            })), &mut source)?;
            web.add_DOMContentLoaded(&DOMContentLoadedEventHandler::create(Box::new(move |_, _| {
                ui_thread::later(move |b| check(b, tab));
                Ok(())
            })), &mut content)?;
            web.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |_, _| {
                // Viele Seiten setzen ihren Text erst nach dem Laden ein.
                ui_thread::later(move |b| {
                    check(b, tab);
                    let nr = b.reader.pages.get(&tab).map(|p| p.nr);
                    ui_thread::after(1500, move |b| if b.reader.pages.get(&tab).map(|p| p.nr) == nr { check(b, tab) });
                });
                Ok(())
            })), &mut done)?;
        }
        Ok(Hook { web, source, content, done })
    };
    match hook() {
        Ok(hook) => _ = b.reader.hooks.insert(tab, hook),
        Err(e) => eprintln!("Lesemodus: {e}"),
    }
}

pub fn settings_changed(b: &mut Browser) {
    if wanted(b) != b.reader.hooks.is_empty() { return }
    if !wanted(b) {
        for id in b.reader.pages.keys().copied().collect::<Vec<_>>() { leave(b, id) }
        for h in std::mem::take(&mut b.reader).hooks.into_values() {
            unsafe {
                _ = h.web.remove_SourceChanged(h.source);
                _ = h.web.remove_DOMContentLoaded(h.content);
                _ = h.web.remove_NavigationCompleted(h.done);
            }
        }
        return;
    }
    let tabs = std::mem::take(&mut b.tabs);
    for t in &tabs { if let Some(v) = &t.view { attach(b, t.id, v) } }
    let open: Vec<u32> = tabs.iter().filter(|t| t.view.is_some()).map(|t| t.id).collect();
    b.tabs = tabs;
    for id in open { moved(b, id, true); check(b, id) }
}
pub fn closed(b: &mut Browser, tab: u32) {
    b.reader.hooks.remove(&tab);
    b.reader.pages.remove(&tab);
}
pub fn engine_gone(b: &mut Browser) { b.reader = Default::default() }

fn tell(b: &Browser, tab: u32) {
    let p = b.reader.pages.get(&tab);
    b.emit("reader", json!({"tab": tab, "article": p.is_some_and(|p| p.article), "open": p.is_some_and(|p| p.open)}));
}

/// Neue Adresse. Wechselt eine Seite sie selbst, bleibt das Dokument, der Artikel meistens nicht.
fn moved(b: &mut Browser, tab: u32, fresh: bool) {
    if !fresh {
        let same = move |b: &Browser| b.tab(tab).map(|t| t.url.split('#').next().unwrap_or_default().to_owned());
        let url = same(b);
        return ui_thread::after(700, move |b| if same(b) == url && b.reader.pages.get(&tab).is_some_and(|p| !p.open) {
            if let Some(p) = b.reader.pages.get_mut(&tab) { p.article = false }
            tell(b, tab);
            check(b, tab);
        });
    }
    b.reader.next += 1;
    let page = Page { nr: b.reader.next, ..Default::default() };
    if b.reader.pages.insert(tab, page).is_some_and(|p| p.article || p.open) { tell(b, tab) }
}

fn check(b: &mut Browser, tab: u32) {
    let web_page = b.tab(tab).is_some_and(|t| t.url.starts_with("http")) && !pdf::shows(b, tab);
    if !web_page || b.reader.pages.get(&tab).is_none_or(|p| p.article || p.open) { return }
    run(b, tab, DETECT.into(), false, move |b, answer| if answer == Value::Bool(true) && let Some(p) = b.reader.pages.get_mut(&tab) {
        p.article = true;
        tell(b, tab);
    });
}

/// Jemand ist kurz davor, den Lesemodus zu öffnen: die Maus auf dem Knopf oder die Schnellsuche offen.
pub fn prepare(b: &mut Browser, tab: u32) {
    if wanted(b) && b.reader.pages.get(&tab).is_some_and(|p| p.article && !p.open && !p.busy) && !ai_bridge::no_fullscreen(b, tab) {
        let js = script(b, tab, "prepare");
        run(b, tab, js, false, |_, _| {});
    }
}

/// Führt `js` in der eigenen Welt der Seite aus. Kommt nur zurück, solange dasselbe Dokument offen ist.
fn run(b: &mut Browser, tab: u32, js: String, wait: bool, done: impl FnOnce(&mut Browser, Value) + 'static) {
    let (Some(web), Some(nr)) = (b.tab(tab).and_then(|t| t.view.as_ref()).map(|v| v.web.clone()), b.reader.pages.get(&tab).map(|p| p.nr)) else { return };
    let parse = |r: std::result::Result<String, String>| r.ok().and_then(|j| serde_json::from_str::<Value>(&j).ok()).unwrap_or_default();
    let evaluate = move |web: &ICoreWebView2, world: Value| {
        // Kein vorgetäuschter Klick: Die Knöpfe der Ansicht drückt der Nutzer selbst.
        let params = json!({"expression": js, "contextId": world, "returnByValue": true, "awaitPromise": wait, "userGesture": false});
        devtools(web, "Runtime.evaluate", &params, move |r| {
            let failed = r.is_err();
            let answer = parse(r);
            ui_thread::later(move |b| if let Some(p) = b.reader.pages.get_mut(&tab).filter(|p| p.nr == nr) {
                if failed { (p.world, p.loaded) = (None, false) }
                if !answer["exceptionDetails"].is_null() { eprintln!("Lesemodus: {}", answer["exceptionDetails"]) }
                done(b, answer["result"]["value"].clone());
            });
        });
    };
    if let Some(world) = b.reader.pages.get(&tab).and_then(|p| p.world.clone()) { return evaluate(&web, world) }
    let web2 = web.clone();
    devtools(&web, "Page.getFrameTree", &json!({}), move |r| {
        let frame = parse(r)["frameTree"]["frame"]["id"].clone();
        let web3 = web2.clone();
        // Unter demselben Namen ist es jedes Mal dieselbe Welt.
        devtools(&web2, "Page.createIsolatedWorld", &json!({"frameId": frame, "worldName": WORLD}), move |r| {
            let world = parse(r)["executionContextId"].clone();
            evaluate(&web3, world.clone());
            ui_thread::later(move |b| if world.is_number() && let Some(p) = b.reader.pages.get_mut(&tab).filter(|p| p.nr == nr) { p.world = Some(world) });
        });
    });
}

/// Aufruf der Ansicht, beim ersten Mal samt ihrem Code.
fn script(b: &mut Browser, tab: u32, what: &str) -> String {
    let loaded = b.reader.pages.get_mut(&tab).is_some_and(|p| std::mem::replace(&mut p.loaded, true));
    format!("{}\npellucidReader.{what}({}, {}, {}, {})", if loaded { "" } else { VIEW }, json!(CSS), b.settings["reader_look"], b.german(), b.dark())
}

fn open(b: &mut Browser, tab: u32, reply: Reply) {
    let Some(page) = b.reader.pages.get_mut(&tab).filter(|p| p.article && !p.busy) else { return reply.send(Err("Kein Artikel".into())) };
    page.busy = true;
    let js = script(b, tab, "open");
    run(b, tab, js, false, move |b, answer| {
        let shown = answer["open"] == true;
        if let Some(p) = b.reader.pages.get_mut(&tab) {
            (p.busy, p.open) = (false, shown);
            // Lässt sich doch nichts herausholen, verspricht der Knopf nichts mehr.
            if !shown { p.article = false }
        }
        tell(b, tab);
        if shown {
            if b.active == tab { b.focus_page() }
            listen(b, tab);
        }
        reply.send(Ok(answer));
    });
}

/// Wartet auf die nächste Meldung der Ansicht.
fn listen(b: &mut Browser, tab: u32) {
    run(b, tab, "pellucidReader.next()".into(), true, move |b, news| {
        let Some(page) = b.reader.pages.get_mut(&tab) else { return };
        if news.is_null() { return }
        if let Some(on) = news["speaking"].as_bool() { page.speaking = on }
        if news["look"].is_object() { keep(b, news["look"].clone()) }
        if news["closed"] == true {
            if let Some(p) = b.reader.pages.get_mut(&tab) { (p.open, p.speaking) = (false, false) }
            return tell(b, tab);
        }
        listen(b, tab);
    });
}

/// Merkt sich das Aussehen. Der Datenspeicher prüft jeden Wert, bevor er ihn nimmt.
fn keep(b: &Browser, look: Value) {
    let store = b.store.clone();
    background(move || if let Ok(all) = store.set("reader_look", look) { ui_thread::remote(move |b| b.settings["reader_look"] = all["reader_look"].clone()) });
}

/// Schließt die Ansicht, etwa weil die KI auf der Seite arbeiten will.
pub fn leave(b: &mut Browser, tab: u32) {
    if b.reader.pages.get(&tab).is_some_and(|p| p.open) { run(b, tab, "globalThis.pellucidReader?.close()".into(), false, |_, _| {}) }
}

/// `reader.toggle` für den vorderen Tab, `reader.status` nach dem Neuladen der Oberfläche.
pub fn command(b: &mut Browser, cmd: &str, reply: Reply) {
    let tab = b.active;
    match cmd {
        "reader.status" => reply.send(Ok(b.reader.pages.iter().map(|(id, p)| json!({"tab": id, "article": p.article, "open": p.open})).collect())),
        "reader.toggle" if !wanted(b) => reply.send(Err("Der Lesemodus ist aus.".into())),
        "reader.toggle" if b.reader.pages.get(&tab).is_some_and(|p| p.open) => { leave(b, tab); reply.ok() }
        // Die KI sieht und bedient die Seite, nicht die Leseansicht darüber.
        "reader.toggle" if ai_bridge::no_fullscreen(b, tab) => reply.send(Err("Hier arbeitet gerade die KI.".into())),
        "reader.toggle" => open(b, tab, reply),
        "reader.prepare" => { prepare(b, tab); reply.ok() }
        _ => reply.send(Err("unbekannt".into())),
    }
}
