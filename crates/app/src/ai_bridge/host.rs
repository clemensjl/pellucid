//! Augen und Hände der KI: setzt `PageHost` über die WebView um.
//! Skripte laufen in einer eigenen Welt neben der Seite, Klicks und Tasten sind echte Eingaben über DevTools.
//! Gewartet wird nur auf Hintergrund-Threads, der Fenster-Thread nimmt bloß Aufträge an.
use pellucid_ai::{Action, Cancel, Element, Error, Judge, PageHost, Result, Snapshot, TabInfo, effect::Sent, guard::{self, Site}};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc::{Receiver, RecvTimeoutError, channel}},
    time::{Duration, Instant},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{BOOL, PCWSTR};

use super::hold::{self, Verdict};
use crate::{browser::Browser, pdf, ui_thread, view::{View, text}, wide};

pub const WORLD: &str = "pellucid";
pub const SELECTION: &str = include_str!("selection.js");
const PAGE: &str = include_str!("page.js");

const HANGS: &str = "The page does not respond. A dialog may be open that only the user can answer.";

fn other(message: &str) -> Error { Error::new("other", message) }

pub struct Host {
    pub cancel: Cancel,
    /// Nur zum Aufräumen beim Wechsel zu Lite: darf auch dann noch in die Seite.
    pub cleanup: bool,
    /// Der Nutzer liest gerade eine Frage zu einer angehaltenen Anfrage. So lange läuft keine Frist.
    asking: AtomicBool,
}

/// Beobachtet die Navigation eines Tabs, solange die KI ihn bedient.
#[derive(Default)]
pub struct Watch { state: Mutex<Moves> }
#[derive(Default)]
struct Moves {
    fence: Option<Vec<Site>>, blocked: Option<String>, loading: HashSet<(u32, u64)>, started: u32, failed: bool,
    /// Fenster, das die Seite öffnen wollte und nicht durfte.
    window: Option<String>,
    /// Geöffnete Fenster, die noch nirgends hinführen.
    fresh: HashSet<u32>,
    mode: Mode, since: Option<Instant>,
    /// Die KI verlässt gerade die Seite, für die `mode` noch gilt.
    leaving: bool,
    /// Was die Seite auch von sich aus schickt, etwa ein Lebenszeichen alle paar Sekunden.
    own: HashSet<String>,
    held: Vec<(u32, Sent)>, first: Option<Instant>,
}
/// Wie mit Anfragen umgehen, die etwas ändern können?
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Mode {
    /// Kein Klick der KI im Spiel. Was jetzt hinausgeht, schickt die Seite von selbst.
    #[default] Own,
    /// Der Nutzer hat dem Abschicken zugestimmt.
    Agreed,
    Ask,
}
/// So lange nach einer Aktion gilt noch als ihre Folge, was die Seite schickt. Viele speichern mit Verzögerung.
const LINGER: Duration = Duration::from_secs(5);
/// Was zusammengehört, kommt fast gleichzeitig und steht dann in einer Frage.
const GATHER: Duration = Duration::from_millis(200);

impl Watch {
    /// Hängt sich an die View. Der Zaun greift im Ereignis selbst, also bevor eine Anfrage hinausgeht.
    /// `opener`: Der Tab ist ein Fenster des bedienten Tabs und teilt sich dessen Zaun.
    pub fn install(watch: &Arc<Watch>, tab: u32, opener: Option<u32>, view: &View) -> windows::core::Result<[i64; 4]> {
        let (mut start, mut end, mut content) = (0, 0, 0);
        unsafe {
            let w = watch.clone();
            view.web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let (url, mut id) = (text(|p| args.Uri(p)), 0);
                args.NavigationId(&mut id)?;
                let mut m = w.state.lock().unwrap();
                m.fresh.remove(&tab);
                m.loading.insert((tab, id));
                if opener.is_none() {
                    m.started += 1;
                    m.failed = false;
                }
                if m.fence.as_ref().is_some_and(|f| !guard::inside(f, &url)) && !pdf::is_viewer(&url) {
                    args.SetCancel(true)?;
                    if opener.is_none() { m.blocked = Some(url) } else {
                        m.window = Some(url);
                        ui_thread::later(move |b| b.close_unused(tab));
                    }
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
                m.loading.remove(&(tab, id));
                if opener.is_none() { m.failed = !good.as_bool() }
                Ok(())
            })), &mut end)?;
            let w = watch.clone();
            view.web.add_ContentLoading(&ContentLoadingEventHandler::create(Box::new(move |_, _| {
                if opener.is_none() { w.arrived() }
                Ok(())
            })), &mut content)?;
        }
        Ok([start, end, content, hold::install(watch, tab, &view.web)?])
    }
}

impl Watch {
    pub fn fence(&self, allowed: Option<&[Site]>) {
        let mut m = self.state.lock().unwrap();
        m.fence = allowed.map(<[_]>::to_vec);
        (m.blocked, m.window) = (None, None);
    }
    /// Darf die Seite dieses Fenster öffnen? Wenn nicht, erfährt es die Aktion.
    pub fn window(&self, url: &str) -> bool {
        let mut m = self.state.lock().unwrap();
        let good = url.is_empty() || m.fence.as_ref().is_none_or(|f| guard::inside(f, url));
        if !good { m.window = Some(url.into()) }
        good
    }
    pub fn fresh(&self, tab: u32) { self.state.lock().unwrap().fresh.insert(tab); }
    pub fn gone(&self, tab: u32) {
        let mut m = self.state.lock().unwrap();
        m.fresh.remove(&tab);
        m.loading.retain(|(t, _)| *t != tab);
    }

    /// Die Seite will etwas abschicken, das etwas ändern kann.
    pub fn sees(&self, sent: &Sent) -> Verdict {
        let mut m = self.state.lock().unwrap();
        let mode = if m.since.is_some_and(|s| s.elapsed() > LINGER) { Mode::Own } else { m.mode };
        let shape = sent.shape();
        match mode {
            Mode::Own => { m.own.extend(shape); Verdict::Pass }
            Mode::Agreed => Verdict::Pass,
            Mode::Ask if shape.is_some_and(|s| m.own.contains(&s)) => Verdict::Pass,
            Mode::Ask => Verdict::Hold,
        }
    }
    pub fn held(&self, id: u32, sent: Sent) {
        let mut m = self.state.lock().unwrap();
        m.first.get_or_insert_with(Instant::now);
        m.held.push((id, sent));
    }
    fn begin(&self, mode: Mode, leaving: bool) {
        let mut m = self.state.lock().unwrap();
        m.leaving = leaving;
        // Scrollen und Weggehen schickt nichts ab. Was jetzt kommt, kann noch vom Klick davor stammen, darum gilt dessen Regel bis zum Ende.
        if mode == Mode::Own && m.since.is_some_and(|s| s.elapsed() < LINGER) { return }
        (m.mode, m.since) = (mode, None);
    }
    fn linger(&self) {
        let mut m = self.state.lock().unwrap();
        if m.mode != Mode::Own { m.since.get_or_insert_with(Instant::now); }
    }
    /// Eine neue Seite steht im Tab. Hat die KI sie selbst geöffnet, schickt sie nur noch von sich aus.
    fn arrived(&self) {
        let mut m = self.state.lock().unwrap();
        if std::mem::take(&mut m.leaving) { (m.mode, m.since) = (Mode::Own, None) }
    }
    /// Kann von der letzten Aktion noch etwas kommen, das eine Frage braucht?
    fn waiting(&self) -> bool {
        let m = self.state.lock().unwrap();
        !m.held.is_empty() || (m.mode == Mode::Ask && m.since.is_some_and(|s| s.elapsed() < LINGER))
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
    pub fn new(cancel: Cancel) -> Self { Self { cancel, cleanup: false, asking: AtomicBool::new(false) } }

    /// Zum Wegräumen nach einer Aktion, wirkt auch nach Stopp.
    pub fn release() -> Host { Host { cleanup: true, ..Host::new(Cancel::default()) } }

    fn wait<T>(&self, rx: Receiver<T>, limit: Duration) -> Result<T> {
        let mut start = Instant::now();
        loop {
            self.cancel.check()?;
            if self.asking.load(Ordering::Relaxed) { start = Instant::now() }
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
                crate::mini::release(b, tab);
                crate::reader::leave(b, tab);
                // Im Hintergrund geladene Tabs hatten noch nie eine Größe.
                if !b.visible(tab) && let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) { b.place(tab, v) }
                b.tab(tab).map(|t| t.view.is_some() && !t.loading && !crate::mini::holds(b, tab))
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
        let mut start = Instant::now();
        loop {
            self.pause(60)?;
            let (moving, started, failed) = {
                let mut m = watch.state.lock().unwrap();
                if self.asking.load(Ordering::Relaxed) || !m.held.is_empty() { start = Instant::now(); continue }
                if let Some(url) = m.blocked.take() { return Err(Error::new("fenced", url)) }
                if let Some(url) = m.window.take() { return Err(Error::new("window", url)) }
                (!m.loading.is_empty() || !m.fresh.is_empty() && start.elapsed().as_secs() < 3, m.started != before, m.failed)
            };
            let t = start.elapsed().as_millis();
            if moving && t < 20_000 { continue }
            if t < if expect && !started { 1500 } else { 250 } { continue }
            if started && failed { return Err(other("No page was opened. Either it could not be loaded, or the address is a file download. Then it is in the downloads list, where the user can start it.")) }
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
            if submit { self.hand(tab, &format!("__pl.enter({r})"))?; }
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
        let text = quote.to_owned();
        if self.ui(move |b| pdf::jump(b, tab, &text))? { return Ok(()) }
        self.hand(tab, &format!("__pl.jump({})", Value::from(quote))).map(|_| ())
    }
    /// Ersetzt den Text, den der Nutzer in einem Feld markiert hat.
    pub fn replace(&self, tab: u32, text: &str) -> Result<()> {
        self.hand(tab, &format!("__pl.replace({})", Value::from(text))).map(|_| ())
    }
    /// Nimmt das Skript aus der Seite, ohne dafür neues zu laden.
    pub fn quit_page(&self, tab: u32) { _ = self.run(tab, "globalThis.__pl?.off()"); }

    /// Text eines PDFs, wie ihn der PDF-Prozess liest. `None`: keines offen.
    fn pdf(&self, tab: u32) -> Result<Option<Snapshot>> {
        self.ready(tab)?;
        let (tx, rx) = channel();
        if !self.ui(move |b| pdf::read(b, tab, move |page| _ = tx.send(page)))? { return Ok(None) }
        let page = self.wait(rx, Duration::from_secs(20))?;
        if page.text.trim().is_empty() { return Err(other("In diesem PDF ist kein lesbarer Text. Es besteht wohl nur aus Bildern.")) }
        Ok(Some(page))
    }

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
        self.ui(move |b| b.tab(tab).map(|t| t.view.as_ref().filter(|_| !pdf::shows(b, tab)).map_or(t.url.clone(), |v| text(|p| unsafe { v.web.Source(p) }))))?
            .ok_or(Error::new("gone", "Der Tab wurde geschlossen."))
    }
    fn read(&self, tab: u32) -> Result<Snapshot> {
        if let Some(page) = self.pdf(tab)? { return Ok(page) }
        let page = self.snap(tab, "__pl.read()")?;
        if page.text.trim().is_empty() { return Err(other("Auf dieser Seite ist kein lesbarer Text.")) }
        Ok(page)
    }
    fn snapshot(&self, tab: u32) -> Result<Snapshot> {
        if let Some(page) = self.pdf(tab)? { return Ok(page) }
        self.snap(tab, "__pl.look()")
    }
    fn inspect(&self, tab: u32, r: u32) -> Result<Element> {
        serde_json::from_value(self.hand(tab, &format!("__pl.inspect({r})"))?).map_err(|_| other("The element could not be read."))
    }
    fn fence(&self, tab: u32, allowed: Option<&[Site]>) -> Result<()> {
        // Leere Tabs bekommen ihre WebView erst beim Navigieren, dort wird der Zaun noch einmal gesetzt.
        if allowed.is_some() {
            self.ui(move |b| if b.tab(tab).is_some_and(|t| t.internal()) { b.go(tab, "about:blank") })?;
            self.ready(tab)?;
        }
        if allowed.is_some() { self.watch(tab)?.fence(allowed) }
        else if let Some(watch) = Self::release().ui(move |b| super::watching(b, tab))? { watch.fence(None) }
        self.cancel.check()
    }
    fn act(&self, tab: u32, action: &Action, agreed: bool, judge: Judge) -> Result<()> {
        // Ein PDF liest die KI nur. Bearbeiten und Ausfüllen bleibt beim Nutzer.
        if matches!(action, Action::Click { .. } | Action::Type { .. } | Action::Select { .. }) && self.ui(move |b| pdf::shows(b, tab))? {
            return Err(other("This is a PDF. It can only be read, not changed or filled in."));
        }
        let watch = self.watch(tab)?;
        watch.begin(match action {
            Action::Click { .. } | Action::Type { .. } | Action::Select { .. } => if agreed { Mode::Agreed } else { Mode::Ask },
            _ => Mode::Own,
        }, matches!(action, Action::Navigate { .. } | Action::Back));
        // Eine Seite kann mitten im Klick auf ihre Anfrage warten. Darum läuft die Aktion daneben, und hier wird gefragt.
        let result = std::thread::scope(|s| {
            let work = s.spawn(|| self.carry_out(tab, action, &watch));
            while !work.is_finished() {
                // Scheitert das Vorlegen, muss die Schleife weiterlaufen: Die Aktion wartet darauf, dass hier jemand entscheidet.
                if let Err(e) = self.put(&watch, judge) && self.cancel.stopped() { return Err(e) }
                std::thread::sleep(Duration::from_millis(15));
            }
            work.join().unwrap_or_else(|_| Err(other("This did not work.")))
        });
        watch.linger();
        result
    }
    fn late(&self, tab: u32, last: bool, judge: Judge) -> Result<()> {
        let Some(watch) = self.ui(move |b| super::watching(b, tab))? else { return Ok(()) };
        while !watch.state.lock().unwrap().held.is_empty() || last && watch.waiting() {
            self.put(&watch, judge)?;
            self.pause(30)?;
        }
        Ok(())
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

impl Host {
    /// Legt dem Nutzer vor, was gerade angehalten ist.
    fn put(&self, watch: &Watch, judge: &mut (dyn FnMut(&[Sent]) -> bool + Send)) -> Result<()> {
        let held = {
            let mut m = watch.state.lock().unwrap();
            if m.first.is_none_or(|f| f.elapsed() < GATHER) { return Ok(()) }
            self.asking.store(true, Ordering::Relaxed);
            m.first = None;
            std::mem::take(&mut m.held)
        };
        let (ids, sent): (Vec<u32>, Vec<Sent>) = held.into_iter().unzip();
        let yes = judge(&sent);
        let done = self.ui(move |b| hold::release(b, &ids, yes));
        self.asking.store(false, Ordering::Relaxed);
        done
    }

    fn carry_out(&self, tab: u32, action: &Action, watch: &Watch) -> Result<()> {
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
        self.settle(tab, watch, before, expect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sent(path: &str) -> Sent { Sent { method: "POST".into(), url: format!("https://a.at/{path}"), whole: true, ..Default::default() } }
    fn passes(w: &Watch, path: &str) -> bool { matches!(w.sees(&sent(path)), Verdict::Pass) }

    #[test]
    fn a_click_is_watched_until_its_time_is_over() {
        let w = Watch::default();
        assert!(passes(&w, "alive"));
        w.begin(Mode::Ask, false);
        assert!(passes(&w, "alive") && !passes(&w, "like"));
        w.linger();
        // Scrollen gleich danach macht aus der Folge des Klicks nichts Eigenes der Seite.
        w.begin(Mode::Own, false);
        w.linger();
        w.arrived();
        assert!(!passes(&w, "like") && w.waiting());
        // Ein Ja für den nächsten Klick gilt nicht für den übernächsten.
        w.begin(Mode::Agreed, false);
        w.linger();
        w.begin(Mode::Own, false);
        assert!(passes(&w, "buy"));
        w.begin(Mode::Ask, false);
        assert!(!passes(&w, "buy"));
        // Auf einer Seite, die die KI selbst geöffnet hat, zählt der alte Klick nicht mehr.
        w.linger();
        w.begin(Mode::Own, true);
        assert!(!passes(&w, "like"));
        w.arrived();
        assert!(passes(&w, "like") && !w.waiting());
    }
}
