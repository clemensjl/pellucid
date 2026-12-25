//! Weg zum Video in einer Seite: eigene Skriptwelt je Rahmen, über DevTools. Findet auch Videos in eingebetteten
//! Seiten, die WebView2 in einem anderen Prozess hält. Wartet auf Antworten, läuft darum nie auf dem Fenster-Thread.
use serde_json::{Value, json};
use std::{sync::mpsc::{Receiver, channel}, time::Duration};
use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler, Microsoft::Web::WebView2::Win32::*};
use windows::core::{Interface, PCWSTR};

use crate::{ui_thread, view::text, wide};

const PAGE: &str = include_str!("page.js");
const WORLD: &str = "pellucidMini";
/// So tief dürfen Rahmen ineinander stecken.
const DEEP: usize = 4;

/// Ruft eine DevTools-Methode auf, `session` leer heißt die Seite selbst. Nur auf dem Fenster-Thread.
pub fn devtools(web: &ICoreWebView2, session: &str, method: &str, params: &Value, done: impl FnOnce(Option<Value>) + 'static) {
    let (method, params) = (wide(method), wide(&params.to_string()));
    let mut done = Some(done);
    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, json| {
        if let Some(done) = done.take() { done(hr.ok().map(|_| serde_json::from_str(&json).unwrap_or_default())) }
        Ok(())
    }));
    let (method, params) = (PCWSTR(method.as_ptr()), PCWSTR(params.as_ptr()));
    unsafe {
        if session.is_empty() {
            _ = web.CallDevToolsProtocolMethod(method, params, &handler);
        } else if let Ok(web) = web.cast::<ICoreWebView2_11>() {
            let session = wide(session);
            _ = web.CallDevToolsProtocolMethodForSession(PCWSTR(session.as_ptr()), method, params, &handler);
        }
    }
}

fn call(tab: u32, session: &str, method: &'static str, params: Value) -> Option<Value> {
    let (tx, rx) = channel();
    let session = session.to_owned();
    ui_thread::remote(move |b| if let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) {
        devtools(&v.web, &session, method, &params, move |r| _ = tx.send(r));
    });
    // Schweigt die Seite, etwa wegen einer offenen Rückfrage, geht es ohne Mini-Player weiter.
    rx.recv_timeout(Duration::from_secs(3)).ok().flatten()
}

/// Ein Rahmen auf dem Weg zum Video. `child` ist das Rahmen-Element, das zum nächsten führt.
#[derive(Clone)]
struct Hop { session: String, context: i64, child: Option<String> }

pub struct Video { tab: u32, hops: Vec<Hop>, attached: bool, taken: bool }

/// Lage des Videos in der ganzen Seite, in CSS-Pixeln der Seite.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot { pub x: f64, pub y: f64, pub w: f64, pub h: f64, pub shown: f64, pub dpr: f64, pub inner: (f64, f64), pub scroll: (f64, f64) }

fn spot(v: &Value) -> Option<Spot> {
    let n = |k: &str| v[k].as_f64().filter(|n| n.is_finite());
    Some(Spot { x: n("x")?, y: n("y")?, w: n("w")?, h: n("h")?, shown: n("shown")?, dpr: n("dpr")?, inner: (n("iw")?, n("ih")?), scroll: (n("sx")?, n("sy")?) })
}

struct Frame { session: String, id: String, parent: Option<usize> }

impl Video {
    /// `any`: von Hand gewünscht, dann zählt auch ein angehaltenes Video.
    pub fn find(tab: u32, any: bool) -> Option<Video> {
        let mut frames = vec![];
        walk(tab, "", None, &mut frames);
        let mut best = best_of(tab, &frames, 0, any);
        // Meldet sich beim Wegfallen selbst wieder ab, auch wenn die Suche unterwegs scheitert.
        let mut video = Video { tab, hops: vec![], attached: false, taken: false };
        if best.is_none() {
            // Eingebettete Seiten anderer Herkunft melden sich erst nach dem Anmelden.
            let known = frames.len();
            video.attached = true;
            embedded(tab, &mut frames);
            best = best_of(tab, &frames, known, any);
        }
        let (mut at, context) = best?;
        video.hops = vec![Hop { session: frames.get(at)?.session.clone(), context, child: None }];
        while let Some(parent) = frames.get(at)?.parent {
            let (frame, up) = (frames.get(at)?, frames.get(parent)?);
            let context = world(tab, &up.session, &up.id)?;
            let owner = call(tab, &up.session, "DOM.getFrameOwner", json!({"frameId": frame.id}))?;
            let node = call(tab, &up.session, "DOM.resolveNode", json!({"backendNodeId": owner["backendNodeId"], "executionContextId": context}))?;
            video.hops.insert(0, Hop { session: up.session.clone(), context, child: Some(node["object"]["objectId"].as_str()?.to_owned()) });
            at = parent;
        }
        Some(video)
    }

    fn on(&self, hop: &Hop, body: &str) -> Option<Value> {
        let r = match &hop.child {
            Some(object) => call(self.tab, &hop.session, "Runtime.callFunctionOn", json!({"objectId": object, "functionDeclaration": format!("function() {{ return {body} }}"), "returnByValue": true}))?,
            None => call(self.tab, &hop.session, "Runtime.evaluate", json!({"expression": body, "contextId": hop.context, "returnByValue": true, "userGesture": true}))?,
        };
        (r["exceptionDetails"].is_null()).then(|| r["result"]["value"].clone()).filter(|v| !v.is_null())
    }

    /// Lage in der Seite. Bei eingebetteten Videos wird von innen nach außen umgerechnet.
    pub fn spot(&self) -> Option<Spot> {
        let (last, above) = self.hops.split_last()?;
        let mut at = spot(&self.on(last, "__pm.state()")?)?;
        for hop in above.iter().rev() { at = self.outward(hop, at)? }
        Some(at)
    }
    fn outward(&self, hop: &Hop, at: Spot) -> Option<Spot> {
        let f = spot(&self.on(hop, "__pm.where(this)")?)?;
        let (kx, ky) = (f.w / at.inner.0.max(1.0), f.h / at.inner.1.max(1.0));
        Some(Spot { x: f.x + at.x * kx, y: f.y + at.y * ky, w: at.w * kx, h: at.h * ky, shown: at.shown.min(f.shown), ..f })
    }

    /// Blendet alles andere aus. Danach `spot` neu fragen.
    pub fn take(&mut self) -> Option<()> {
        let at = self.spot()?;
        self.taken = true;
        let lift = at.shown < 0.98;
        for hop in &self.hops {
            self.on(hop, &if hop.child.is_some() { format!("__pm.take(this, {lift})") } else { format!("__pm.takeVideo({lift})") })?;
        }
        // Wächst dabei ein Rahmen, erfährt die Seite darin ihre neue Größe erst mit dem nächsten Bild.
        if lift { std::thread::sleep(Duration::from_millis(90)) }
        Some(())
    }
    /// Stellt die Seite wieder her.
    pub fn drop_it(&mut self) {
        if std::mem::take(&mut self.taken) { for hop in self.hops.iter().rev() { self.on(hop, "(__pm.drop(), true)"); } }
    }

    /// Zustand der Wiedergabe samt Lage in der ganzen Seite.
    pub fn state(&self) -> Option<(Value, Spot)> { self.placed(self.on(self.hops.last()?, "__pm.state()")?) }
    pub fn act(&self, what: &str, value: &Value) -> Option<(Value, Spot)> {
        self.placed(self.on(self.hops.last()?, &format!("__pm.act({}, {value})", json!(what)))?)
    }
    fn placed(&self, v: Value) -> Option<(Value, Spot)> {
        let mut at = spot(&v)?;
        for hop in self.hops.iter().rev().skip(1) { at = self.outward(hop, at)? }
        Some((v, at))
    }

    pub fn still(&self) -> Option<String> {
        call(self.tab, "", "Page.captureScreenshot", json!({"format": "jpeg", "quality": 55, "optimizeForSpeed": true}))?["data"].as_str().map(str::to_owned)
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        self.drop_it();
        if self.attached { release(self.tab) }
    }
}

fn release(tab: u32) { call(tab, "", "Target.setAutoAttach", json!({"autoAttach": false, "waitForDebuggerOnStart": false, "flatten": true})); }

/// Alle Rahmen einer Sitzung, die im selben Prozess liegen. `parent` ist der Rahmen, in dem ihr oberster steckt.
fn walk(tab: u32, session: &str, parent: Option<usize>, out: &mut Vec<Frame>) {
    fn add(tree: &Value, session: &str, parent: Option<usize>, depth: usize, out: &mut Vec<Frame>) {
        let Some(id) = tree["frame"]["id"].as_str() else { return };
        out.push(Frame { session: session.into(), id: id.into(), parent });
        let me = out.len() - 1;
        if depth < DEEP { for c in tree["childFrames"].as_array().into_iter().flatten().take(24) { add(c, session, Some(me), depth + 1, out) } }
    }
    if let Some(tree) = call(tab, session, "Page.getFrameTree", json!({})) { add(&tree["frameTree"], session, parent, 0, out) }
}

/// Hängt die Rahmen aus anderen Prozessen an, Ebene für Ebene.
fn embedded(tab: u32, frames: &mut Vec<Frame>) {
    let Some((events, off)) = listen(tab) else { return };
    let mut sessions = vec![String::new()];
    for _ in 0..DEEP {
        for s in &sessions { call(tab, s, "Target.setAutoAttach", json!({"autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true})); }
        sessions.clear();
        for (from, e) in events.try_iter().take(40) {
            let (Some(session), Some(id)) = (e["sessionId"].as_str(), e["targetInfo"]["targetId"].as_str()) else { continue };
            if e["targetInfo"]["type"] != "iframe" { continue }
            // Wer den Rahmen enthält, weiß nur die Sitzung, aus der die Meldung kam.
            let parent = frames.iter().position(|f| f.session == from && call(tab, &from, "DOM.getFrameOwner", json!({"frameId": id})).is_some());
            if let Some(parent) = parent {
                let parent = owner_of(tab, frames, &from, id).unwrap_or(parent);
                walk(tab, session, Some(parent), frames);
                sessions.push(session.to_owned());
            }
        }
        if sessions.is_empty() { break }
    }
    ui_thread::remote(off);
}

/// Der Rahmen, in dessen Dokument das Element des Rahmens `id` steht. `DOM.getFrameOwner` nennt ihn nicht,
/// darum zählt der Rahmen, der ihn in seiner eigenen Liste hat. Fast immer gibt es nur einen.
fn owner_of(tab: u32, frames: &[Frame], session: &str, id: &str) -> Option<usize> {
    let mine: Vec<usize> = frames.iter().enumerate().filter(|(_, f)| f.session == session).map(|(i, _)| i).collect();
    if mine.len() < 2 { return mine.first().copied() }
    let owner = call(tab, session, "DOM.getFrameOwner", json!({"frameId": id}))?;
    for i in mine {
        let f = frames.get(i)?;
        let Some(context) = world(tab, session, &f.id) else { continue };
        let Some(node) = call(tab, session, "DOM.resolveNode", json!({"backendNodeId": owner["backendNodeId"], "executionContextId": context})) else { continue };
        let Some(object) = node["object"]["objectId"].as_str() else { continue };
        let same = call(tab, session, "Runtime.callFunctionOn", json!({"objectId": object, "functionDeclaration": "function() { return this.ownerDocument === document }", "returnByValue": true}));
        if same.is_some_and(|r| r["result"]["value"] == true) { return Some(i) }
    }
    None
}

type Off = Box<dyn FnOnce(&mut crate::browser::Browser) + Send>;
/// Meldungen über Rahmen aus anderen Prozessen: aus welcher Sitzung und was.
fn listen(tab: u32) -> Option<(Receiver<(String, Value)>, Off)> {
    let (tx, events) = channel();
    let (ready, wait) = channel();
    ui_thread::remote(move |b| {
        let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) else { return };
        let name = wide("Target.attachedToTarget");
        let Ok(receiver) = (unsafe { v.web.GetDevToolsProtocolEventReceiver(PCWSTR(name.as_ptr())) }) else { return };
        let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let from = args.cast::<ICoreWebView2DevToolsProtocolEventReceivedEventArgs2>().map(|a| text(|p| unsafe { a.SessionId(p) })).unwrap_or_default();
            _ = tx.send((from, serde_json::from_str(&text(|p| unsafe { args.ParameterObjectAsJson(p) })).unwrap_or_default()));
            Ok(())
        }));
        let mut token = 0;
        if unsafe { receiver.add_DevToolsProtocolEventReceived(&handler, &mut token) }.is_ok() { _ = ready.send(token) }
    });
    let token = wait.recv_timeout(Duration::from_secs(3)).ok()?;
    Some((events, Box::new(move |b| if let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) {
        let name = wide("Target.attachedToTarget");
        unsafe { if let Ok(r) = v.web.GetDevToolsProtocolEventReceiver(PCWSTR(name.as_ptr())) { _ = r.remove_DevToolsProtocolEventReceived(token) } }
    })))
}

fn world(tab: u32, session: &str, frame: &str) -> Option<i64> {
    let made = call(tab, session, "Page.createIsolatedWorld", json!({"frameId": frame, "worldName": WORLD}))?;
    let context = made["executionContextId"].as_i64()?;
    call(tab, session, "Runtime.evaluate", json!({"expression": PAGE, "contextId": context}))?;
    Some(context)
}

/// Das größte passende Video in den Rahmen ab `from`.
fn best_of(tab: u32, frames: &[Frame], from: usize, any: bool) -> Option<(usize, i64)> {
    let mut best = (0.0, None);
    for (i, f) in frames.iter().enumerate().skip(from) {
        let Some(context) = world(tab, &f.session, &f.id) else { continue };
        let Some(r) = call(tab, &f.session, "Runtime.evaluate", json!({"expression": format!("__pm.find({any})"), "contextId": context, "returnByValue": true})) else { continue };
        let score = r["result"]["value"]["score"].as_f64().unwrap_or(0.0);
        if score > best.0 { best = (score, Some((i, context))) }
    }
    best.1
}
