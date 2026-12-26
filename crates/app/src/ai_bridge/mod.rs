//! Brücke zwischen Oberfläche, Webseiten und `pellucid-ai`. In der Variante Lite ist hier Schluss:
//! kein Skript in Seiten, kein Thread, jeder Befehl scheitert.
mod hold;
mod host;
mod sign_in;

use pellucid_ai::{Cancel, Error, Events, Lang, Message, Part, Provider, Request, Role, agent, chat::{self, Budget, Chat, Turn}, guard::{Ask, Decision}, providers};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, atomic::{AtomicU32, Ordering}, mpsc::{RecvTimeoutError, Sender, channel}},
    time::{Duration, Instant},
};
use webview2_com::{DOMContentLoadedEventHandler, DevToolsProtocolEventReceivedEventHandler, Microsoft::Web::WebView2::Win32::*};
use windows::core::{Interface, PCWSTR};

use crate::{background, browser::Browser, ipc::Reply, ui_thread, view::{View, text}, wide, window};
pub use host::devtools;
use host::{Host, SELECTION, WORLD, Watch};

/// Solange darf eine Freigabe-Frage offen stehen, danach gilt sie als Nein.
const ASK_LIMIT: Duration = Duration::from_secs(600);
const BINDING: &str = "pellucidSelection";

/// Alles, was die KI im Browser an Zustand hat. In Lite bleibt es leer.
#[derive(Default)]
pub struct Ai {
    on: bool,
    chats: HashMap<String, Arc<Mutex<Chat>>>,
    runs: HashMap<String, Run>,
    views: HashMap<u32, Attached>,
    sign_in: sign_in::SignIn,
    /// Verbindungstests
    probe: Cancel,
    next: u32,
}

/// Offene Freigabe-Frage: Kennung und wohin die Antwort geht.
type Question = Arc<Mutex<Option<(String, Sender<Decision>)>>>;

/// Eine laufende Anfrage. Sobald sie hier fehlt, kommt von ihrem Thread nichts mehr an.
struct Run {
    id: u32, cancel: Cancel, question: Question, acting: Option<u32>,
    /// Der laufenden Handlung hat der Nutzer zugestimmt, siehe `guard_downloads`.
    agreed: bool,
    /// Tabs, die der bediente Tab seither geöffnet hat.
    children: Vec<u32>,
}

/// Was an einer Webseiten-View hängt und beim Wechsel zu Lite wieder weg muss.
struct Attached { web: ICoreWebView2, receiver: Option<(ICoreWebView2DevToolsProtocolEventReceiver, i64)>, loaded: Option<i64>, script: Option<String>, watch: Option<(Arc<Watch>, [i64; 4])> }

pub fn enabled(b: &Browser) -> bool { b.settings["variant"] == "ai" }
/// Anfragen, auf die noch jemand wartet.
pub fn running(b: &Browser) -> usize { b.ai.runs.len() }
/// Bedient die KI gerade diesen Tab?
pub fn acting(b: &Browser, tab: u32) -> bool { b.ai.runs.values().any(|r| r.acting == Some(tab)) }

thread_local! {
    /// Tabs, in denen gerade nichts heruntergeladen werden darf. Liegt außerhalb des Browsers,
    /// weil WebView2 die Antwort noch im Ereignis braucht.
    static UNINVITED: RefCell<HashSet<u32>> = RefCell::default();
}
/// Bedient die KI diesen Tab, ohne dass der Nutzer der Handlung zugestimmt hat?
pub fn uninvited(tab: u32) -> bool { UNINVITED.with_borrow(|t| t.contains(&tab)) }
fn guard_downloads(b: &Browser) {
    let tabs = b.ai.runs.values().filter(|r| !r.agreed && r.acting.is_some()).flat_map(|r| r.acting.into_iter().chain(r.children.iter().copied())).collect();
    UNINVITED.set(tabs);
}
/// Der bediente Tab, zu dem `tab` gehört: er selbst oder ein Fenster, das er geöffnet hat.
fn operated(b: &Browser, tab: u32) -> Option<u32> {
    b.ai.runs.values().find(|r| r.acting == Some(tab) || r.children.contains(&tab)).and_then(|r| r.acting)
}
/// Darf die Seite dieses Fenster öffnen? Fenster aus Klicks der KI haben denselben Zaun wie ihr Tab.
pub fn may_open(b: &Browser, from: u32, url: &str) -> bool {
    operated(b, from).and_then(|t| watching(b, t)).is_none_or(|w| w.window(url))
}
/// Eine Seite hat einen Tab geöffnet.
pub fn opened(b: &mut Browser, from: u32, tab: u32) {
    for run in b.ai.runs.values_mut() { if run.acting == Some(from) || (run.acting.is_some() && run.children.contains(&from)) { run.children.push(tab) } }
    if let Some(w) = operated(b, from).and_then(|t| watching(b, t)) { w.fresh(tab) }
    guard_downloads(b);
}
/// Ein Tab ist zu.
pub fn closed(b: &mut Browser, tab: u32) {
    if let Some(w) = operated(b, tab).and_then(|t| watching(b, t)) { w.gone(tab) }
    hold::drop_tab(b, tab);
    b.ai.views.remove(&tab);
    sign_in::closed(b, tab);
}
/// Ein Vollbild der Seite würde Freigabefrage und Stopp verdecken.
pub fn no_fullscreen(b: &Browser, tab: u32) -> bool { operated(b, tab).is_some() }

fn lang(b: &Browser) -> Lang {
    match b.settings["language"].as_str() {
        Some("de") => Lang::De,
        Some("en") => Lang::En,
        _ => if crate::browser::language().starts_with("de") { Lang::De } else { Lang::En },
    }
}

// ---- Views

/// Für jede neue Webseiten-View. Meldet Markierungen, damit die Schreibhilfe daneben auftauchen kann.
pub fn attach(b: &mut Browser, tab: u32, view: &View) {
    if !enabled(b) { return }
    b.ai.on = true;
    let open: Vec<u32> = b.tabs.iter().map(|t| t.id).collect();
    b.ai.views.retain(|id, _| open.contains(id));
    let mut attached = Attached { web: view.web.clone(), receiver: None, loaded: None, script: None, watch: None };
    let name = wide("Runtime.bindingCalled");
    if let Ok(receiver) = unsafe { view.web.GetDevToolsProtocolEventReceiver(PCWSTR(name.as_ptr())) } {
        let mut token = 0;
        let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let json = text(|p| unsafe { args.ParameterObjectAsJson(p) });
                ui_thread::later(move |b| selected(b, tab, &json));
            }
            Ok(())
        }));
        if unsafe { receiver.add_DevToolsProtocolEventReceived(&handler, &mut token) }.is_ok() { attached.receiver = Some((receiver, token)) }
    }
    // Neue Dokumente bekommen die Meldefunktion nur mit `Runtime.enable`, und das können Seiten bemerken. Darum je Dokument einmal frisch.
    if let Ok(web) = view.web.cast::<ICoreWebView2_2>() {
        let mut token = 0;
        let handler = DOMContentLoadedEventHandler::create(Box::new(|web, _| {
            if let Some(web) = web { bind(&web) }
            Ok(())
        }));
        if unsafe { web.add_DOMContentLoaded(&handler, &mut token) }.is_ok() { attached.loaded = Some(token) }
    }
    // Ohne `Page.enable` läuft das Skript nur im schon offenen Dokument.
    devtools(&view.web, "Page.enable", &json!({}), |_| {});
    let web = view.web.clone();
    devtools(&view.web, "Page.addScriptToEvaluateOnNewDocument", &json!({"source": SELECTION, "worldName": WORLD, "runImmediately": true}), move |r| {
        bind(&web);
        let id = r.ok().and_then(|j| serde_json::from_str::<Value>(&j).ok()).and_then(|v| v["identifier"].as_str().map(str::to_owned));
        ui_thread::later(move |b| match b.ai.views.get_mut(&tab) {
            Some(a) => a.script = id,
            // Inzwischen auf Lite umgestellt.
            None => if let (Some(id), Some(v)) = (id, b.tab(tab).and_then(|t| t.view.as_ref())) { remove_script(&v.web, &id) },
        });
    });
    // Bevor das Fenster seine Adresse lädt, steht der Zaun.
    if let Some(from) = operated(b, tab).filter(|t| *t != tab) && let Some(w) = watching(b, from) {
        attached.watch = Watch::install(&w, tab, Some(from), view).ok().map(|tokens| (w, tokens));
    }
    b.ai.views.insert(tab, attached);
}

/// Die Meldefunktion gibt es nur in unserer Welt, das Skript der Seite kann sie nicht aufrufen.
fn bind(web: &ICoreWebView2) {
    devtools(web, "Runtime.removeBinding", &json!({"name": BINDING}), |_| {});
    devtools(web, "Runtime.addBinding", &json!({"name": BINDING, "executionContextName": WORLD}), |_| {});
}

fn remove_script(web: &ICoreWebView2, id: &str) {
    devtools(web, "Page.removeScriptToEvaluateOnNewDocument", &json!({"identifier": id}), |_| {});
}

fn detach(tab: u32, a: Attached) {
    unsafe {
        if let Some((receiver, token)) = a.receiver { _ = receiver.remove_DevToolsProtocolEventReceived(token) }
        if let (Some(token), Ok(web)) = (a.loaded, a.web.cast::<ICoreWebView2_2>()) { _ = web.remove_DOMContentLoaded(token) }
    }
    if let Some((_, tokens)) = a.watch { unwatch(&a.web, tokens) }
    if let Some(id) = &a.script { remove_script(&a.web, id) }
    devtools(&a.web, "Runtime.removeBinding", &json!({"name": BINDING}), |_| {});
    devtools(&a.web, "Page.disable", &json!({}), |_| {});
    background(move || Host::release().quit_page(tab));
}

/// Nach jeder geänderten Einstellung. Beim Wechsel zu Lite endet hier alles, was läuft.
pub fn settings_changed(b: &mut Browser) {
    let on = enabled(b);
    if on {
        if b.ai.on { return }
        b.ai.on = true;
        for i in 0..b.tabs.len() {
            let id = b.tabs[i].id;
            if let Some(view) = b.tabs[i].view.take() {
                attach(b, id, &view);
                b.tabs[i].view = Some(view);
            }
        }
    } else {
        for chat in b.ai.runs.keys().cloned().collect::<Vec<_>>() { stop(b, &chat) }
        sign_in::stop(b);
        b.ai.probe.stop();
        for (tab, a) in std::mem::take(&mut b.ai).views { if b.tab(tab).is_some_and(|t| t.view.is_some()) { detach(tab, a) } }
    }
}

fn watch(b: &mut Browser, tab: u32) -> Option<Arc<Watch>> {
    let view = b.tabs.iter().find(|t| t.id == tab)?.view.as_ref()?;
    let a = b.ai.views.get_mut(&tab)?;
    if a.watch.is_none() {
        let w = Arc::<Watch>::default();
        a.watch = Watch::install(&w, tab, None, view).ok().map(|tokens| (w, tokens));
    }
    a.watch.as_ref().map(|(w, _)| w.clone())
}
fn watching(b: &Browser, tab: u32) -> Option<Arc<Watch>> { b.ai.views.get(&tab)?.watch.as_ref().map(|(w, _)| w.clone()) }
fn unwatch(web: &ICoreWebView2, [start, end, content, sent]: [i64; 4]) {
    unsafe {
        _ = web.remove_ContentLoading(content);
        _ = web.remove_NavigationStarting(start);
        _ = web.remove_NavigationCompleted(end);
    }
    hold::remove(web, sent);
}
/// Der Tab gehört wieder ganz dem Nutzer: kein Zaun, kein Filter, nichts Angehaltenes geht mehr hinaus.
fn let_go(b: &mut Browser, tab: u32) {
    hold::drop_tab(b, tab);
    if let Some(a) = b.ai.views.get_mut(&tab) && let Some((w, tokens)) = a.watch.take() {
        w.fence(None);
        unwatch(&a.web, tokens);
    }
}

/// Eine Markierung in der Seite. Der Text ist Seiteninhalt und wird nur weitergereicht.
fn selected(b: &mut Browser, tab: u32, json: &str) {
    if !enabled(b) || b.settings["ai"]["selection_bar"] == false || b.active != tab || acting(b, tab) { return }
    let Ok(event) = serde_json::from_str::<Value>(json) else { return };
    if event["name"] != BINDING { return }
    // Seiten von Erweiterungen gehen die KI nichts an, etwa der Tresor eines Passwortmanagers.
    if b.tab(tab).is_some_and(|t| t.url.starts_with("chrome-extension://")) { return }
    let Ok(s) = serde_json::from_str::<Value>(event["payload"].as_str().unwrap_or_default()) else { return };
    let mut zoom = 1.0;
    if let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) { unsafe { _ = v.controller.ZoomFactor(&mut zoom) } }
    let at = |k: &str| s[k].as_f64().unwrap_or(0.0) * zoom;
    let (area, scale) = (b.area_of(tab), window::scale(b.hwnd));
    b.emit("ai.selection", json!({
        "tab": tab, "text": s["text"].as_str().unwrap_or_default(), "editable": s["editable"] == true, "x": at("x") + f64::from(area.left) / scale, "y": at("y") + f64::from(area.top) / scale,
    }));
}

// ---- Laufende Anfragen

/// In Debug-Builds spielt `compatible` mit `http://script.invalid/<datei.json>` ein Drehbuch ab.
fn open(id: &str, base: &str, key: &str, plain: bool) -> pellucid_ai::Result<Arc<dyn Provider>> {
    #[cfg(debug_assertions)]
    if id == "compatible" && let Some(file) = base.strip_prefix("http://script.invalid/") { return Ok(Arc::new(pellucid_ai::script::Script::load(file)?)) }
    providers::open(id, base, key, plain)
}

/// Verbindet den Thread einer Anfrage mit der Oberfläche.
struct Sink { chat: String, run: u32, cancel: Cancel, question: Question, asked: AtomicU32 }

impl Sink {
    fn on_ui(&self, job: impl FnOnce(&mut Browser, &str) + Send + 'static) {
        let (chat, run) = (self.chat.clone(), self.run);
        ui_thread::remote(move |b| if b.ai.runs.get(&chat).is_some_and(|r| r.id == run) { job(b, &chat) });
    }
    fn emit(&self, event: &'static str, mut data: Value) {
        data["chat"] = json!(self.chat);
        self.on_ui(move |b, _| b.emit(event, data));
    }
}

impl Events for Sink {
    fn text(&self, piece: &str) { self.emit("ai.text", json!({"text": piece})) }
    fn step(&self, id: u32, label: &str, state: &str) { self.emit("ai.step", json!({"id": format!("{}-{id}", self.run), "label": label, "state": state})) }
    fn ask(&self, ask: &Ask) -> Decision {
        let request = format!("{}-{}", self.run, self.asked.fetch_add(1, Ordering::Relaxed));
        let (tx, rx) = channel();
        *self.question.lock().unwrap() = Some((request.clone(), tx));
        let mut data = json!(ask);
        data["request"] = json!(request);
        // Auch das Vollbild eines anderen Tabs würde die Frage verdecken.
        self.on_ui(|b, _| b.leave_page_fullscreen(b.active));
        self.emit("ai.ask", data);
        let start = Instant::now();
        let decision = loop {
            if self.cancel.stopped() || start.elapsed() > ASK_LIMIT { break Decision::Deny }
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(d) => break d,
                Err(RecvTimeoutError::Disconnected) => break Decision::Deny,
                Err(RecvTimeoutError::Timeout) => {}
            }
        };
        *self.question.lock().unwrap() = None;
        decision
    }
    fn acting(&self, tab: Option<u32>) { self.on_ui(move |b, chat| set_acting(b, chat, tab)) }
    fn agreed(&self, yes: bool) {
        self.on_ui(move |b, chat| {
            if let Some(run) = b.ai.runs.get_mut(chat) { run.agreed = yes }
            guard_downloads(b);
        });
    }
}

fn set_acting(b: &mut Browser, chat: &str, tab: Option<u32>) {
    let Some(run) = b.ai.runs.get_mut(chat) else { return };
    let before = std::mem::replace(&mut run.acting, tab);
    if before == tab { return }
    // Beim Wechsel in einen anderen Arbeits-Tab bleiben die Fenster des alten beim Nutzer.
    let children = std::mem::take(&mut run.children);
    // In einem davon kann inzwischen ein anderes Gespräch arbeiten.
    for child in children { if operated(b, child).is_none() { let_go(b, child) } }
    guard_downloads(b);
    for (id, on) in [(before, false), (tab, true)] {
        let Some(id) = id else { continue };
        b.emit("ai.acting", json!({"tab": id, "on": on}));
        // Nach Stopp gehört der Tab sofort wieder ganz dem Nutzer.
        if !on { let_go(b, id) }
        operable(b, id, on);
        if on {
            // Schon jetzt zusehen: Was die Seite von selbst schickt, braucht später keine Frage.
            watch(b, id);
            b.leave_page_fullscreen(id);
        }
    }
}

/// Damit die KI weiterarbeiten kann, wenn man in einen anderen Tab wechselt: Die Seite hält sich für sichtbar und fokussiert.
fn operable(b: &Browser, tab: u32, on: bool) {
    let Some(view) = b.tab(tab).and_then(|t| t.view.as_ref()) else { return };
    if !b.visible(tab) {
        if on { b.place(tab, view) }
        unsafe { _ = view.controller.SetIsVisible(on) };
    }
    devtools(&view.web, "Emulation.setFocusEmulationEnabled", &json!({"enabled": on}), |_| {});
}

/// Nach jedem Tab-Wechsel: Der verlassene Tab bleibt für die KI bedienbar.
pub fn switched(b: &Browser, from: u32) {
    if acting(b, from) { operable(b, from, true) }
}

/// Die Oberfläche startet neu, etwa nach einem Sprachwechsel. Ihre Gespräche sind dort weg, niemand könnte sie noch stoppen.
pub fn end_all(b: &mut Browser) {
    for chat in b.ai.runs.keys().cloned().collect::<Vec<_>>() { stop(b, &chat) }
    b.ai.chats.clear();
    sign_in::stop(b);
}

/// Beendet sofort. Was der Thread noch vorhat, prallt am Stopp-Schalter und am fehlenden Eintrag ab.
fn stop(b: &mut Browser, chat: &str) {
    let Some(run) = b.ai.runs.get(chat) else { return };
    run.cancel.stop();
    finish(b, chat, Err(Error::stopped()));
}

fn finish(b: &mut Browser, chat: &str, result: pellucid_ai::Result<()>) {
    set_acting(b, chat, None);
    b.ai.runs.remove(chat);
    let mut data = json!({"chat": chat});
    if let Err(e) = result { data["error"] = json!({"kind": if e.kind == "gone" { "other" } else { e.kind }, "message": e.message}) }
    b.emit("ai.done", data);
}

fn send(b: &mut Browser, args: &Value) -> Result<(), String> {
    let chat = args["chat"].as_str().unwrap_or("main").to_owned();
    let act = args["act"] == true;
    let tabs: Vec<u32> = args["tabs"].as_array().into_iter().flatten().filter_map(|v| v.as_u64()).map(|v| v as u32).collect();
    let ai = b.settings["ai"].clone();
    let part = |k: &str| ai[k].as_str().unwrap_or_default().to_owned();
    let (provider, model, base) = (part("provider"), part("model"), part("base_url"));
    let text = chat::expand(args["text"].as_str().unwrap_or_default(), &ai["commands"]);
    let selection = args["selection"].as_str().or(args["selection"]["text"].as_str()).map(str::to_owned);
    if text.trim().is_empty() { return Err("Leere Frage".into()) }
    stop(b, &chat);
    if act && b.ai.runs.values().any(|r| r.acting.is_some_and(|t| tabs.contains(&t))) {
        return Err(lang(b).pick("In diesem Tab arbeitet die KI schon.", "The AI is already working in this tab.").into());
    }

    b.ai.next += 1;
    let (run, cancel, question) = (b.ai.next, Cancel::default(), Question::default());
    b.ai.runs.insert(chat.clone(), Run { id: run, cancel: cancel.clone(), question: Arc::clone(&question), acting: None, agreed: false, children: vec![] });
    let memory = b.ai.chats.entry(chat.clone()).or_default().clone();
    let lang = lang(b);
    background(move || {
        let sink = Sink { chat, run, cancel: cancel.clone(), question, asked: AtomicU32::new(0) };
        let result = open(&provider, &base, "", false).and_then(|p| {
            let host = Host::new(cancel.clone());
            let turn = Turn {
                provider: &*p, model: &model, host: &host, events: &sink, cancel: &cancel, lang, budget: Budget::of(&provider),
                text: &text, tabs: &tabs, selection: selection.as_deref(),
            };
            let mut memory = memory.lock().unwrap_or_else(|e| e.into_inner());
            if act { agent::run(&mut memory, &turn) } else { memory.ask(&turn) }
        });
        sink.on_ui(move |b, chat| finish(b, chat, result));
    });
    Ok(())
}

// ---- Befehle

pub fn command(b: &mut Browser, cmd: &str, args: &Value, reply: Reply) {
    if !enabled(b) {
        return reply.send(Err("KI ist ausgeschaltet".into()));
    }
    let word = |k: &str| args[k].as_str().unwrap_or_default().to_owned();
    // Beim Einrichten kommen Adresse und Schlüssel mit: erst prüfen, dann speichern.
    let key = word("key");
    let base = args["base_url"].as_str().or(b.settings["ai"]["base_url"].as_str()).unwrap_or_default().to_owned();
    let provider = word("provider");
    let tab = args["tab"].as_u64().map_or(b.active, |v| v as u32);
    let plain = args["plain"] == true;
    let answer = |r: pellucid_ai::Result<Value>| r.map_err(|e| e.message);
    // Beim Wechsel zu Lite bricht ab, was hier noch prüft.
    let probe = b.ai.probe.clone();
    match cmd {
        "ai.providers" => background(move || reply.send(or_stop(&probe, move |c| Ok(json!(providers::list(&base, c)))))),
        "ai.found" => background(move || reply.send(or_stop(&probe, |c| Ok(json!(providers::found(Duration::from_secs(8), c)))))),
        "ai.models" => background(move || reply.send(or_stop(&probe, move |_| open(&provider, &base, &key, plain).and_then(|p| p.models()).map(|m| json!(m))))),
        "ai.key" => background(move || reply.send(answer(providers::set_key(&provider, &key, &base, plain).map(|_| Value::Null)))),
        "ai.sign_in" => sign_in::start(b, provider, reply),
        "ai.sign_in_cancel" => { sign_in::stop(b); reply.ok() }
        "ai.sign_out" => {
            sign_in::stop(b);
            background(move || reply.send(answer(providers::sign_out(&provider).map(|_| Value::Null))));
        }
        "ai.test" => {
            let model = word("model");
            background(move || reply.send(answer(open(&provider, &base, &key, plain).and_then(|p| test(&*p, &model, &probe)))));
        }
        "ai.send" => reply.send(send(b, args).map(|_| Value::Null)),
        "ai.stop" => { stop(b, &word("chat")); reply.ok() }
        "ai.reset" => {
            let chat = word("chat");
            stop(b, &chat);
            b.ai.chats.remove(&chat);
            reply.ok()
        }
        "ai.answer" => {
            let (request, decision) = (word("request"), Decision::parse(&word("decision")));
            for run in b.ai.runs.values() {
                let mut open = run.question.lock().unwrap();
                // Jede Frage lässt sich genau einmal beantworten, alte Kennungen laufen ins Leere.
                if open.as_ref().is_some_and(|(id, _)| *id == request) && let Some((_, tx)) = open.take() { _ = tx.send(decision) }
            }
            reply.ok()
        }
        "ai.jump" => {
            let quote = word("quote");
            if b.active != tab { b.select(tab) }
            background(move || reply.send(answer(Host::new(Cancel::default()).jump(tab, &quote).map(|_| Value::Null))));
        }
        "ai.write" => {
            let text = word("text");
            background(move || reply.send(answer(Host::new(Cancel::default()).replace(tab, &text).map(|_| Value::Null))));
        }
        _ => reply.send(Err(format!("{cmd} gibt es nicht"))),
    }
}

/// Antwortet nach Stopp sofort. Eine Netzanfrage, die schon unterwegs ist, läuft bis zu ihrer Zeitgrenze aus, ihr Ergebnis verfällt.
fn or_stop(cancel: &Cancel, job: impl FnOnce(&Cancel) -> pellucid_ai::Result<Value> + Send + 'static) -> Result<Value, String> {
    let (tx, rx) = channel();
    let c = cancel.clone();
    background(move || _ = tx.send(job(&c)));
    loop {
        cancel.check().map_err(|e| e.message)?;
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(result) => return result.map_err(|e| e.message),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err("Die Prüfung kam zu keinem Ergebnis.".into()),
        }
    }
}

/// Eine echte Mini-Anfrage.
fn test(p: &dyn Provider, model: &str, cancel: &Cancel) -> pellucid_ai::Result<Value> {
    let messages = [Message { role: Role::User, parts: vec![Part::Text("Reply with the single word: ok".into())] }];
    let request = Request { model, system: "You are a connection test.", messages: &messages, tools: &[], max_tokens: 256 };
    p.stream(&request, cancel, &mut |_| {}).map(|_| json!({"ok": true}))
}
