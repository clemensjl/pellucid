//! Augen und Hände der KI: setzt `PageHost` über die WebView um.
//! Skripte laufen in einer eigenen Welt neben der Seite, Klicks und Tasten sind echte Eingaben über DevTools.
//! Gewartet wird nur auf Hintergrund-Threads, der Fenster-Thread nimmt bloß Aufträge an.
use pellucid_ai::{Action, Cancel, Element, Error, PageHost, Result, Snapshot, TabInfo, guard::{self, Site}};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    sync::{Arc, Mutex, mpsc::{Receiver, RecvTimeoutError, channel}},
    time::{Duration, Instant},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{BOOL, PCWSTR};

use crate::{browser::Browser, ui_thread, view::{View, text}, wide};

pub const WORLD: &str = "pellucid";
pub const SELECTION: &str = include_str!("selection.js");
const PAGE: &str = include_str!("page.js");

const HANGS: &str = "The page does not respond. A dialog may be open that only the user can answer.";

fn other(message: &str) -> Error { Error::new("other", message) }

pub struct Host {
    pub cancel: Cancel,
    /// Nur zum Aufräumen beim Wechsel zu Lite: darf auch dann noch in die Seite.
    pub cleanup: bool,
}

/// Beobachtet die Navigation eines Tabs, solange die KI ihn bedient.
#[derive(Default)]
pub struct Watch { state: Mutex<Moves> }
#[derive(Default)]
struct Moves { fence: Option<Vec<Site>>, blocked: Option<String>, loading: HashSet<u64>, started: u32, failed: bool }

impl Watch {
    /// Hängt sich an die View. Der Zaun greift im Ereignis selbst, also bevor eine Anfrage hinausgeht.
    pub fn install(view: &View) -> windows::core::Result<(Arc<Watch>, [i64; 2])> {
        let watch = Arc::new(Watch::default());
        let (mut start, mut end) = (0, 0);
        unsafe {
            let w = watch.clone();
            view.web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let (url, mut id) = (text(|p| args.Uri(p)), 0);
                args.NavigationId(&mut id)?;
                let mut m = w.state.lock().unwrap();
                m.started += 1;
                m.failed = false;
                m.loading.insert(id);
                if m.fence.as_ref().is_some_and(|f| !guard::inside(f, &url)) {
                    args.SetCancel(true)?;
                    m.blocked = Some(url);
                }
                Ok(())
            })), &mut start)?;
            let w = watch.clone();
            view.web.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let (mut id, mut good) = (0, BOOL(0));
                args.NavigationId(&mut id)?;
                args.IsSuccess(&mut good)?;
                let mut m = w.state.lock().unwrap();
                m.loading.remove(&id);
                m.failed = !good.as_bool();
                Ok(())
            })), &mut end)?;
        }
        Ok((watch, [start, end]))
    }
}

impl Watch {
    pub fn fence(&self, allowed: Option<&[Site]>) {
        let mut m = self.state.lock().unwrap();
        m.fence = allowed.map(<[_]>::to_vec);
        m.blocked = None;
    }
}

/// Ruft eine DevTools-Methode auf. Nur auf dem Fenster-Thread.
pub fn devtools(web: &ICoreWebView2, method: &str, params: &Value, done: impl FnOnce(std::result::Result<String, String>) + 'static) {
    let (method, params) = (wide(method), wide(&params.to_string()));
    let mut done = Some(done);
    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, json| {
        if let Some(done) = done.take() { done(hr.map(|_| json).map_err(|e| e.message())) }
        Ok(())
    }));
    unsafe { _ = web.CallDevToolsProtocolMethod(PCWSTR(method.as_ptr()), PCWSTR(params.as_ptr()), &handler) };
}

impl Host {
    pub fn new(cancel: Cancel) -> Self { Self { cancel, cleanup: false } }

    /// Zum Wegräumen nach einer Aktion, wirkt auch nach Stopp.
    fn release() -> Host { Host { cancel: Cancel::default(), cleanup: true } }

    fn wait<T>(&self, rx: Receiver<T>, limit: Duration) -> Result<T> {
        let start = Instant::now();
        loop {
            self.cancel.check()?;
            match rx.recv_timeout(Duration::from_millis(30)) {
                Ok(v) => return Ok(v),
                Err(RecvTimeoutError::Disconnected) => { self.cancel.check()?; return Err(other("The browser did not carry this out.")) }
                Err(RecvTimeoutError::Timeout) if start.elapsed() > limit => return Err(other(HANGS)),
                _ => {}
            }
        }
    }
    fn pause(&self, ms: u64) -> Result<()> {
        std::thread::sleep(Duration::from_millis(ms));
        self.cancel.check()
    }

    /// Läuft auf dem Fenster-Thread. Nach Stopp oder in Lite passiert dort nichts mehr, auch wenn der Auftrag schon wartete.
    fn ui<T: Send + 'static>(&self, job: impl FnOnce(&mut Browser) -> T + Send + 'static) -> Result<T> {
        let (tx, rx) = channel();
        let (cancel, cleanup) = (self.cancel.clone(), self.cleanup);
        ui_thread::remote(move |b| if !cancel.stopped() && (cleanup || super::enabled(b)) { _ = tx.send(job(b)) });
        self.wait(rx, Duration::from_secs(10))
    }
    /// Wie `ui`, aber mit der WebView des Tabs.
    fn view<T: Send + 'static>(&self, tab: u32, job: impl FnOnce(&View) -> T + Send + 'static) -> Result<T> {
        self.ui(move |b| b.tab(tab).map(|t| t.view.as_ref().map(job)))?
            .ok_or(Error::new("gone", "Der Tab wurde geschlossen."))?.ok_or(other("The page is not loaded."))
    }

    fn call(&self, tab: u32, method: &'static str, params: Value) -> Result<Value> { self.call_for(12, tab, method, params) }
    fn call_for(&self, seconds: u64, tab: u32, method: &'static str, params: Value) -> Result<Value> {
        let (tx, rx) = channel();
        self.view(tab, move |v| devtools(&v.web, method, &params, move |r| _ = tx.send(r)))?;
        let json = self.wait(rx, Duration::from_secs(seconds))?.map_err(|e| other(&e))?;
        Ok(serde_json::from_str(&json).unwrap_or_default())
    }

    /// Wertet einen Ausdruck in der eigenen Welt der Seite aus.
    fn world(&self, tab: u32, expression: &str) -> Result<Value> {
        self.run(tab, &format!("{SELECTION}\n{PAGE}\n({expression})"))
    }
    fn run(&self, tab: u32, source: &str) -> Result<Value> {
        let mut last = other("The page is not ready.");
        for _ in 0..4 {
            let once = || {
                let tree = self.call(tab, "Page.getFrameTree", json!({}))?;
                let world = self.call(tab, "Page.createIsolatedWorld", json!({"frameId": tree["frameTree"]["frame"]["id"], "worldName": WORLD}))?;
                self.call(tab, "Runtime.evaluate", json!({"expression": source, "contextId": world["executionContextId"], "returnByValue": true}))
            };
            match once() {
                Ok(v) if v["exceptionDetails"].is_null() => return Ok(v["result"]["value"].clone()),
                Ok(v) => last = other(v["exceptionDetails"]["exception"]["description"].as_str().unwrap_or("The page script failed.").lines().next().unwrap_or_default()),
                Err(e) if matches!(e.kind, "stopped" | "gone") || e.message == HANGS => return Err(e),
                // Die Seite hat gerade gewechselt, dann gibt es die Welt nicht mehr.
                Err(e) => last = e,
            }
            self.pause(150)?;
        }
        Err(last)
    }
    /// Wie `world`, macht aber aus `{err}` einen Fehler.
    fn hand(&self, tab: u32, expression: &str) -> Result<Value> {
        let v = self.world(tab, expression)?;
        let why = match v["err"].as_str() {
            None => return Ok(v),
            Some("gone") => "The element is no longer on the page.",
            Some("covered") => "The element is covered or not visible. Close what lies on top of it first.",
            Some("changed") => "The element changed. Nothing was done.",
            Some("forbidden") => "This field is off limits. The user has to fill it.",
            Some("focus") => "The page does not let this field be focused.",
            Some("rejected") => "The field did not accept the text. Nothing was sent.",
            Some("option") => "There is no such option.",
            Some("missing") => "Die Stelle ist auf der Seite nicht mehr zu finden.",
            Some("selection") => "Die Markierung gibt es nicht mehr.",
            Some(_) => "This did not work.",
        };
        Err(other(why))
    }

    /// Sorgt dafür, dass der Tab geladen ist. Ruhende Tabs werden geweckt.
    fn ready(&self, tab: u32) -> Result<()> {
        let start = Instant::now();
        loop {
            let state = self.ui(move |b| {
                b.wake(tab);
                // Im Hintergrund geladene Tabs hatten noch nie eine Größe.
                if b.active != tab && let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) { b.place(v) }
                b.tab(tab).map(|t| t.view.is_some() && !t.loading)
            })?;
            match state {
                None => return Err(Error::new("gone", "Der Tab wurde geschlossen.")),
                Some(true) => return Ok(()),
                // Eine Seite, die ewig lädt, ist trotzdem meist schon lesbar.
                Some(false) if start.elapsed() > Duration::from_secs(12) => return Ok(()),
                _ => self.pause(80)?,
            }
        }
    }

    fn watch(&self, tab: u32) -> Result<Arc<Watch>> {
        self.ui(move |b| super::watch(b, tab))?.ok_or(other("The page is not loaded."))
    }

    /// Wartet, bis Navigation und Umbauten der Seite zur Ruhe kommen.
    fn settle(&self, tab: u32, watch: &Watch, before: u32, expect: bool) -> Result<()> {
        let start = Instant::now();
        loop {
            self.pause(60)?;
            let (moving, started, failed) = {
                let mut m = watch.state.lock().unwrap();
                if let Some(url) = m.blocked.take() { return Err(Error::new("fenced", url)) }
                (!m.loading.is_empty(), m.started != before, m.failed)
            };
            let t = start.elapsed().as_millis();
            if moving && t < 20_000 { continue }
            if t < if expect && !started { 1500 } else { 250 } { continue }
            if started && failed { return Err(other("The page could not be loaded.")) }
            if t > 7_000 { return Ok(()) }
            let q = self.world(tab, "__pl.quiet()")?;
            if q["ready"] == true && (q["done"] == true || t > 4_000) && q["idle"].as_f64().unwrap_or(0.0) > 300.0 { return Ok(()) }
        }
    }

    fn mouse(&self, tab: u32, kind: &str, x: f64, y: f64) -> Result<()> {
        let down = kind == "mousePressed";
        // Beim Loslassen kann die Seite eine Rückfrage zeigen, die der Nutzer in Ruhe beantwortet.
        self.call_for(if kind == "mouseReleased" { 90 } else { 12 }, tab, "Input.dispatchMouseEvent", json!({
            "type": kind, "x": x, "y": y, "button": if kind == "mouseMoved" { "none" } else { "left" }, "buttons": down as u8, "clickCount": (kind != "mouseMoved") as u8,
        })).map(|_| ())
    }

    fn click(&self, tab: u32, r: u32) -> Result<()> {
        let p = self.hand(tab, &format!("__pl.aim({r})"))?;
        let (x, y) = (p["x"].as_f64().unwrap_or(-1.0), p["y"].as_f64().unwrap_or(-1.0));
        let result = (|| {
            self.mouse(tab, "mouseMoved", x, y)?;
            self.mouse(tab, "mousePressed", x, y)?;
            // Erst loslassen, wenn der Druck nachweislich beim richtigen Element ankam. Ein untergeschobener Rahmen bekommt so nie einen ganzen Klick.
            Ok(self.world(tab, "__pl.pressed()")?["ok"] == true)
        })();
        let good = matches!(result, Ok(true)) && !self.cancel.stopped();
        if good {
            let released = self.mouse(tab, "mouseReleased", x, y);
            released.and(self.disarm(tab))
        } else {
            // Daneben loslassen, auch nach Stopp, sonst bliebe die Taste in der Seite gedrückt.
            _ = Self::release().mouse(tab, "mouseReleased", -10.0, -10.0);
            _ = Self::release().world(tab, "__pl.disarm()");
            Err(result.err().unwrap_or(other("The page changed under the click. Nothing was clicked.")))
        }
    }

    fn write_into(&self, tab: u32, r: u32, text: &str, submit: bool) -> Result<()> {
        let quoted = Value::from(text).to_string();
        let result = (|| {
            if self.hand(tab, &format!("__pl.write({r}, {quoted})"))?["set"] == true {
                if self.hand(tab, &format!("__pl.set({r}, {quoted})"))?["ok"] != true { return Err(other("The field did not accept this value. Dates need the form 2026-12-31, times 14:30.")) }
                return Ok(());
            }
            if submit && self.hand(tab, &format!("__pl.enter({r})"))?["key"] == true {
                let key = |kind: &str, text: &str| json!({"type": kind, "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13, "nativeVirtualKeyCode": 13, "text": text});
                self.call_for(90, tab, "Input.dispatchKeyEvent", key("keyDown", "\r"))?;
                self.call(tab, "Input.dispatchKeyEvent", key("keyUp", ""))?;
            }
            Ok(())
        })();
        result.and(self.disarm(tab))
    }

    /// Ist die Seite nach der Eingabe schon eine andere, kam sie an.
    fn disarm(&self, tab: u32) -> Result<()> {
        match Self::release().world(tab, "__pl.disarm()") {
            Ok(v) if v["bad"] == true => Err(other("The page changed under the input. It was stopped.")),
            _ => self.cancel.check(),
        }
    }

    /// Springt zur Textstelle und hebt sie hervor.
    pub fn jump(&self, tab: u32, quote: &str) -> Result<()> {
        self.ready(tab)?;
        self.hand(tab, &format!("__pl.jump({})", Value::from(quote))).map(|_| ())
    }
    /// Ersetzt den Text, den der Nutzer in einem Feld markiert hat.
    pub fn replace(&self, tab: u32, text: &str) -> Result<()> {
        self.hand(tab, &format!("__pl.replace({})", Value::from(text))).map(|_| ())
    }
    /// Nimmt das Skript aus der Seite, ohne dafür neues zu laden.
    pub fn quit_page(&self, tab: u32) { _ = self.run(tab, "globalThis.__pl?.off()"); }

    fn snap(&self, tab: u32, call: &str) -> Result<Snapshot> {
        self.ready(tab)?;
        serde_json::from_value(self.world(tab, call)?).map_err(|_| other("The page could not be read."))
    }
}

impl PageHost for Host {
    fn tabs(&self) -> Vec<TabInfo> {
        self.ui(|b| b.tabs.iter().map(|t| TabInfo { id: t.id, title: t.title.clone(), url: t.url.clone(), active: t.id == b.active }).collect()).unwrap_or_default()
    }
    fn url(&self, tab: u32) -> Result<String> {
        self.ui(move |b| b.tab(tab).map(|t| t.view.as_ref().map_or(t.url.clone(), |v| text(|p| unsafe { v.web.Source(p) }))))?
            .ok_or(Error::new("gone", "Der Tab wurde geschlossen."))
    }
    fn read(&self, tab: u32) -> Result<Snapshot> {
        let page = self.snap(tab, "__pl.read()")?;
        if page.text.trim().is_empty() { return Err(other("Auf dieser Seite ist kein lesbarer Text.")) }
        Ok(page)
    }
    fn snapshot(&self, tab: u32) -> Result<Snapshot> { self.snap(tab, "__pl.look()") }
    fn inspect(&self, tab: u32, r: u32) -> Result<Element> {
        serde_json::from_value(self.hand(tab, &format!("__pl.inspect({r})"))?).map_err(|_| other("The element could not be read."))
    }
    fn fence(&self, tab: u32, allowed: Option<&[Site]>) -> Result<()> {
        // Leere Tabs bekommen ihre WebView erst beim Navigieren, dort wird der Zaun noch einmal gesetzt.
        if allowed.is_some() {
            self.ui(move |b| if b.tab(tab).is_some_and(|t| t.internal()) { b.go(tab, "about:blank") })?;
            self.ready(tab)?;
        }
        if allowed.is_some() { self.watch(tab)? } else { Self::release().watch(tab)? }.fence(allowed);
        self.cancel.check()
    }
    fn act(&self, tab: u32, action: &Action) -> Result<()> {
        let watch = self.watch(tab)?;
        let before = watch.state.lock().unwrap().started;
        let mut expect = false;
        match action {
            Action::Click { r } => self.click(tab, *r)?,
            Action::Type { r, text, submit } => self.write_into(tab, *r, text, *submit)?,
            Action::Select { r, option } => { self.hand(tab, &format!("__pl.choose({r}, {})", Value::from(option.as_str())))?; }
            Action::Scroll { down } => { self.hand(tab, &format!("__pl.scroll({down})"))?; }
            Action::Navigate { url } => {
                let url = url.clone();
                self.view(tab, move |v| v.navigate(&url))?;
                expect = true;
            }
            Action::Back => {
                let can = self.view(tab, |v| unsafe {
                    let mut can = BOOL(0);
                    _ = v.web.CanGoBack(&mut can);
                    if can.as_bool() { _ = v.web.GoBack() }
                    can.as_bool()
                })?;
                if !can { return Err(other("There is no previous page.")) }
                expect = true;
            }
        }
        self.settle(tab, &watch, before, expect)
    }
    fn open(&self, url: &str) -> Result<u32> {
        let url = url.to_owned();
        self.ui(move |b| {
            // Der Tab der KI bleibt sichtbar, wenn man ihr gerade zusieht, sonst stört er nicht.
            let from = b.ai.runs.values().find_map(|r| r.acting);
            let watching = from.is_none_or(|t| t == b.active);
            b.open(&url, from, !watching)
        })
    }
}
