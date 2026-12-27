//! Verbindet das Schild mit den Webseiten-Views: Anfragen prüfen, Werbeflächen ausblenden, Scriptlets
//! rechtzeitig einspielen. Webseiten bekommen dabei keinen Kanal zur App: Skripte gehen nur hinein,
//! und was die App aus der Seite liest (Klassennamen), dient allein als Suchbegriff in den Listen.
use pellucid_shield::{Kind, Verdict, host};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Duration,
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{Foundation::HWND, UI::{Shell::SHCreateMemStream, WindowsAndMessaging::{KillTimer, SetTimer}}},
    core::{BOOL, HSTRING, Interface, PCWSTR, Result, w},
};

use crate::{background, browser::Browser, ipc::Reply, page, private, ui_thread, view::text, wide};

/// Jede Anfrage, die durch den Filter läuft, wartet auf den Fenster-Thread. Darum nur Arten, in denen
/// Werbung und Tracker wirklich stecken. Rahmen prüft `FrameNavigationStarting`, Hauptdokumente niemand.
const CONTEXTS: [COREWEBVIEW2_WEB_RESOURCE_CONTEXT; 8] = [
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_OTHER,
];

/// Zustand des Schilds für einen Tab.
#[derive(Default)]
pub struct Guard {
    /// Läuft der Filter gerade? Ohne Schild kostet eine Seite so gar nichts.
    filtering: Cell<bool>,
    /// Adresse des Hauptdokuments. Über einen Service Worker kommt es als gewöhnliche Anfrage herein.
    page: RefCell<String>,
    navigation: Cell<u64>,
    scripts: RefCell<Vec<Rc<Script>>>,
    /// Zählt Dokumente, damit späte Nachzügler nicht die nächste Seite treffen.
    document: Cell<u32>,
    hidden: RefCell<HashSet<String>>,
}

/// Ein registriertes Dokumentskript. Die Kennung kommt erst später von WebView2.
struct Script { hash: u64, id: RefCell<Option<String>>, gone: Cell<bool> }

impl Guard {
    /// Ein Tab bekommt nach dem Schlafen eine neue View, die weder Filter noch Skripte kennt.
    fn reset(&self) {
        self.filtering.set(false);
        self.scripts.borrow_mut().clear();
    }

    fn filter(&self, web: &ICoreWebView2, on: bool) {
        if self.filtering.replace(on) == on { return }
        if let Err(e) = filter(web, on) { eprintln!("Schild: {e}") }
    }

    /// Stellt Filter und Skripte auf die Seite `url` ein.
    fn apply(&self, web: &ICoreWebView2, shield: &pellucid_shield::Shield, url: &str) {
        let on = shield.active_for(url);
        self.filter(web, on);
        self.page.replace(url.split('#').next().unwrap_or_default().into());
        let script = if on { shield.document_script(url, false) } else { None };
        self.drop_scripts(web, script.as_ref().map(|s| s.0));
        if let Some((hash, source)) = script { self.add_script(web, hash, &source) }
    }

    fn add_script(&self, web: &ICoreWebView2, hash: u64, source: &str) {
        if self.scripts.borrow().iter().any(|s| s.hash == hash) { return }
        let script = Rc::new(Script { hash, id: RefCell::default(), gone: Cell::new(false) });
        self.scripts.borrow_mut().push(script.clone());
        let source = wide(source);
        let view = web.clone();
        unsafe {
            _ = web.AddScriptToExecuteOnDocumentCreated(PCWSTR(source.as_ptr()), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, id| {
                if script.gone.get() { _ = view.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(&id)) }
                *script.id.borrow_mut() = Some(id);
                Ok(())
            })));
        }
    }

    /// Entfernt alle Skripte bis auf das genannte.
    fn drop_scripts(&self, web: &ICoreWebView2, keep: Option<u64>) {
        self.scripts.borrow_mut().retain(|s| {
            if Some(s.hash) == keep { return true }
            s.gone.set(true);
            if let Some(id) = &*s.id.borrow() { unsafe { _ = web.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id)) } }
            false
        });
    }
}

/// Alle Quellen, also auch fremde Rahmen und Worker. Anders als die Doku sagt, meldet WebView2 (159)
/// Anfragen eines Service Workers nur dem Tab, der ihn benutzt, nicht jedem mit passendem Filter.
/// Lücke in WebView2: Anfragen aus einem fremden Rahmen in einem fremden Rahmen kommen gar nicht an,
/// dort greift nur die Prüfung der Rahmenadresse selbst.
fn filter(web: &ICoreWebView2, on: bool) -> Result<()> {
    let web = web.cast::<ICoreWebView2_22>()?;
    for context in CONTEXTS {
        let from = COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL;
        unsafe {
            if on { web.AddWebResourceRequestedFilterWithRequestSourceKinds(w!("*"), context, from)? }
            else { web.RemoveWebResourceRequestedFilterWithRequestSourceKinds(w!("*"), context, from)? }
        }
    }
    Ok(())
}

/// Dokument, das die Anfrage stellt. Der Referer nennt auch in fremden Rahmen den richtigen Ursprung,
/// WebView2 selbst kennt nur die Seite des Tabs.
fn source(request: &ICoreWebView2WebResourceRequest, page: impl FnOnce() -> String) -> String {
    let referer = unsafe { request.Headers() }.map(|h| text(|p| unsafe { h.GetHeader(w!("Referer"), p) })).unwrap_or_default();
    if referer.is_empty() { page() } else { referer }
}

/// Prüft eine Anfrage und beantwortet sie selbst, wenn sie geblockt wird.
fn answer(
    env: &ICoreWebView2Environment, guard: &Guard, shield: &pellucid_shield::Shield,
    args: &ICoreWebView2WebResourceRequestedEventArgs, page: impl FnOnce() -> String,
) -> Result<bool> {
    unsafe {
        let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
        args.ResourceContext(&mut context)?;
        let kind = match context {
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => Kind::Stylesheet,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => Kind::Image,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => Kind::Media,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => Kind::Script,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => Kind::Xhr,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => Kind::Ping,
            _ => Kind::Other,
        };
        let request = args.Request()?;
        let url = text(|p| request.Uri(p));
        if url == *guard.page.borrow() { return Ok(false) }
        let source = source(&request, page);
        let response = match shield.check(&url, &source, kind) {
            Verdict::Allow => return Ok(false),
            // Port 1 ist in Chromium gesperrt: Die Anfrage scheitert sofort und ohne Netz, so wie bei einer
            // Erweiterung. Eine eigene Antwort mit 403 gälte bei `fetch` dagegen als geladen.
            Verdict::Block => return request.SetUri(w!("https://127.0.0.1:1/")).map(|_| true),
            Verdict::Replace { mime, body } => {
                let head = wide(&format!("Content-Type: {mime}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *"));
                env.CreateWebResourceResponse(SHCreateMemStream(Some(&body)).as_ref(), 200, w!("OK"), PCWSTR(head.as_ptr()))?
            }
        };
        args.SetResponse(&response)?;
    }
    Ok(true)
}

thread_local! {
    /// Geblockt seit der letzten Meldung, je Tab.
    static PENDING: RefCell<HashMap<u32, u32>> = RefCell::default();
}

/// Sammelt und meldet höchstens zehnmal pro Sekunde.
fn count(tab: u32) {
    PENDING.with_borrow_mut(|p| {
        if p.is_empty() { unsafe { SetTimer(None, 0, 100, Some(flush)) }; }
        *p.entry(tab).or_default() += 1;
    });
}

unsafe extern "system" fn flush(_: HWND, _: u32, timer: usize, _: u32) {
    unsafe { _ = KillTimer(None, timer) };
    let counts = PENDING.take();
    ui_thread::later(move |b| b.blocked(counts));
}

/// Klassen und Kennungen, die es auf der Seite gibt.
const PRESENT: &str = "(()=>{const c=new Set,i=new Set;for(const e of document.querySelectorAll('[class],[id]')){for(const n of e.classList)c.add(n);if(e.id)i.add(e.id)}return[[...c],[...i]]})()";

impl Browser {
    /// Lädt die Listen und hält sie aktuell.
    pub fn start_shield(&self) {
        self.shield.set_enabled(self.settings["shield"] != false);
        let shield = self.shield.clone();
        background(move || {
            private::borrow_lists();
            if shield.enabled() { shield.load() }
            if private::on() { return }
            std::thread::sleep(Duration::from_secs(4 * 60));
            loop {
                if shield.enabled() && shield.due() && let Err(e) = shield.update() { eprintln!("Listen: {e}") }
                std::thread::sleep(Duration::from_secs(3 * 60 * 60));
            }
        });
    }

    /// Wirkt in offenen Tabs sofort, ohne Neuladen: Dort könnten Eingaben verloren gehen.
    pub fn switch_shield(&self, on: bool) {
        if self.shield.enabled() == on { return }
        self.shield.set_enabled(on);
        for tab in &self.tabs {
            if let Some(v) = &tab.view { tab.guard.apply(&v.web, &self.shield, &tab.url) }
        }
        if on && !self.shield.ready() {
            let shield = self.shield.clone();
            background(move || shield.load());
        }
    }

    /// Schild vor einen Tab.
    pub fn guard(&self, id: u32, web: &ICoreWebView2) -> Result<()> {
        let (Some(env), Some(tab)) = (self.env.clone(), self.tab(id)) else { return Ok(()) };
        tab.guard.reset();
        let mut token = 0;
        unsafe {
            let (guard, shield) = (tab.guard.clone(), self.shield.clone());
            web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |web, args| {
                let (Some(web), Some(args)) = (web, args) else { return Ok(()) };
                let mut navigation = 0;
                args.NavigationId(&mut navigation)?;
                guard.navigation.set(navigation);
                // Die Seite lädt erst weiter, wenn dieser Aufruf zurückkehrt. So ist das Skript vor ihr da.
                guard.apply(&web, &shield, &text(|p| args.Uri(p)));
                Ok(())
            })), &mut token)?;

            // Wurde daraus ein Download oder ein Abbruch, bleibt die alte Seite stehen und braucht ihren Stand zurück.
            let (guard, shield) = (tab.guard.clone(), self.shield.clone());
            web.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |web, args| {
                let (Some(web), Some(args)) = (web, args) else { return Ok(()) };
                let (mut ok, mut navigation) = (BOOL(0), 0);
                args.IsSuccess(&mut ok)?;
                args.NavigationId(&mut navigation)?;
                if !ok.as_bool() && navigation == guard.navigation.get() { guard.apply(&web, &shield, &text(|p| web.Source(p))) }
                Ok(())
            })), &mut token)?;

            let (guard, shield) = (tab.guard.clone(), self.shield.clone());
            web.add_FrameNavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |web, args| {
                let (Some(web), Some(args)) = (web, args) else { return Ok(()) };
                if !guard.filtering.get() { return Ok(()) }
                let url = text(|p| args.Uri(p));
                if shield.check(&url, &text(|p| web.Source(p)), Kind::Frame) != Verdict::Allow {
                    args.SetCancel(true)?;
                    count(id);
                } else if let Some((hash, source)) = shield.document_script(&url, true) {
                    guard.add_script(&web, hash, &source);
                }
                Ok(())
            })), &mut token)?;

            let (guard, shield) = (tab.guard.clone(), self.shield.clone());
            web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |web, args| {
                let (Some(web), Some(args)) = (web, args) else { return Ok(()) };
                if answer(&env, &guard, &shield, &args, || text(|p| web.Source(p)))? { count(id) }
                Ok(())
            })), &mut token)?;

            let guard = tab.guard.clone();
            web.add_ContentLoading(&ContentLoadingEventHandler::create(Box::new(move |_, _| {
                guard.document.set(guard.document.get().wrapping_add(1));
                guard.hidden.borrow_mut().clear();
                if !guard.filtering.get() { return Ok(()) }
                let document = guard.document.get();
                // Früh wegen des ersten Eindrucks, später noch wegen nachgeladener Kästen.
                background(move || for wait in [300, 700, 1500, 4000] {
                    std::thread::sleep(Duration::from_millis(wait));
                    ui_thread::remote(move |b| b.hide_ads(id, document));
                });
                Ok(())
            })), &mut token)?;
            let guard = tab.guard.clone();
            web.cast::<ICoreWebView2_2>()?.add_DOMContentLoaded(&DOMContentLoadedEventHandler::create(Box::new(move |_, _| {
                let document = guard.document.get();
                if guard.filtering.get() { ui_thread::later(move |b| b.hide_ads(id, document)) }
                Ok(())
            })), &mut token)?;
        }
        Ok(())
    }

    /// Blendet Werbeflächen aus, die an allgemeinen Klassennamen zu erkennen sind.
    fn hide_ads(&mut self, id: u32, document: u32) {
        let Some(tab) = self.tab(id).filter(|t| t.guard.document.get() == document) else { return };
        let Some(view) = &tab.view else { return };
        view.eval(PRESENT, move |b, json| {
            let Some(page) = b.tab(id).map(|t| t.url.clone()) else { return };
            let shield = b.shield.clone();
            background(move || {
                let (classes, ids) = serde_json::from_str::<(Vec<String>, Vec<String>)>(&json).unwrap_or_default();
                let found = shield.hide_present(&page, &classes, &ids);
                if found.is_empty() { return }
                ui_thread::remote(move |b| {
                    let Some(tab) = b.tab(id).filter(|t| t.guard.document.get() == document) else { return };
                    let new: Vec<_> = found.into_iter().filter(|s| tab.guard.hidden.borrow_mut().insert(s.clone())).collect();
                    let (Some(view), false) = (&tab.view, new.is_empty()) else { return };
                    let css = json!(pellucid_shield::hide(new));
                    view.eval(&format!("{{const s=new CSSStyleSheet();s.replaceSync({css});document.adoptedStyleSheets=[...document.adoptedStyleSheets,s]}}"), |_, _| {});
                });
            });
        });
    }

    fn blocked(&mut self, counts: HashMap<u32, u32>) {
        self.store.add_blocked(counts.values().map(|n| *n as u64).sum());
        let total = self.store.blocked_total();
        for (id, n) in counts {
            let Some(tab) = self.tab_mut(id) else { continue };
            tab.blocked += n;
            let count = tab.blocked;
            self.emit("blocked", json!({"tab": id, "count": count, "total": total}));
        }
    }
}

pub fn command(b: &mut Browser, cmd: &str, args: &Value, reply: Reply) {
    match cmd {
        "shield.info" => {
            let tab = b.tab(args["id"].as_u64().map_or(b.active, |v| v as u32));
            let url = tab.map_or("", |t| &t.url);
            reply.send(Ok(json!({
                "on": b.shield.active_for(url), "host": host(url), "blocked": tab.map_or(0, |t| t.blocked),
                "total": b.store.blocked_total(), "ready": b.shield.ready(), "updated": b.shield.updated(),
            })));
        }
        "shield.site" => {
            let site = args["host"].as_str().unwrap_or_default();
            let before: Vec<_> = b.tabs.iter().map(|t| b.shield.active_for(&t.url)).collect();
            b.shield.set_site(site, args["on"] == true);
            let shield = b.shield.clone();
            background(move || shield.save_sites());
            // Alle Tabs, für die sich etwas geändert hat, nicht nur den aktiven.
            let (mut woken, mut stale) = (vec![], vec![]);
            for (tab, before) in b.tabs.iter_mut().zip(before) {
                if b.shield.active_for(&tab.url) == before { continue }
                if tab.napping { page::rouse(tab); woken.push(tab.id) }
                stale.push(tab.id);
            }
            for id in stale { page::repost::reload(b, id, false, false) }
            for id in woken { b.emit_tab(id) }
            reply.ok();
        }
        "shield.update" => {
            let shield = b.shield.clone();
            background(move || reply.send(shield.update().map(|changed| json!({"changed": changed}))));
        }
        _ => reply.send(Err(format!("{cmd} gibt es nicht"))),
    }
}
