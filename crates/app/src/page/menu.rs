//! Rechtsklickmenü: ein eigenes im Overlay statt des eingebauten von WebView2. Dessen Befehle bleiben, wir lösen sie über
//! ihre Nummer aus. Bis das Menü zu ist, wartet das Ereignis (`Deferral`); jeder Weg hinaus führt über `closed`.
use base64::Engine;
use serde_json::{Value, json};
use std::time::Instant;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{Foundation::POINT, System::Com::{ISequentialStream, IStream}, UI::WindowsAndMessaging::{GetCursorPos, IsZoomed}},
    core::{BOOL, Interface, Result},
};

use super::{downloads, entries::{self, Act, Item, Media, Seen}, spelling};
use crate::{ai_bridge, browser::{Browser, language, search_url}, extensions, groups, ipc::{self, Reply}, mini, pdf, private, split, ui_thread, view::text, window};

/// So lange wartet das Menü auf Vorschläge der Rechtschreibprüfung. Danach kommt es ohne: Einträge, die nachträglich
/// auftauchen, schöben die übrigen unter der Maus weg.
const PATIENCE: u32 = 120;

/// Woher der Rechtsklick kommt.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum From { Tab(u32), Popup, Bar, Overlay, Caption }

#[derive(Default)]
pub struct Menu { nr: u32, open: Option<Open> }

struct Open {
    nr: String,
    from: From,
    event: Option<(ICoreWebView2ContextMenuRequestedEventArgs, ICoreWebView2Deferral)>,
    /// Hält die Seite im Glauben, sie habe noch die Tastatur.
    calm: Option<ICoreWebView2>,
    seen: Seen,
    at: POINT,
    asked: Instant,
    shown: bool,
    acts: Vec<Act>,
    picked: Option<Act>,
}

pub fn watch(from: From, web: &ICoreWebView2) -> Result<()> {
    let mut token = 0;
    unsafe {
        web.cast::<ICoreWebView2_11>()?.add_ContextMenuRequested(&ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let asked = Instant::now();
            args.SetHandled(true)?;
            let deferral = args.GetDeferral()?;
            ui_thread::later(move |b| if let Err(e) = requested(b, from, args, deferral, asked) { eprintln!("Menü: {e}") });
            Ok(())
        })), &mut token)
    }
}

fn requested(b: &mut Browser, from: From, args: ICoreWebView2ContextMenuRequestedEventArgs, deferral: ICoreWebView2Deferral, asked: Instant) -> Result<()> {
    unsafe {
        let read = || -> Result<_> {
            let (target, mut at) = (args.ContextMenuTarget()?, POINT::default());
            args.Location(&mut at)?;
            let mut seen = seen(b, from, &target)?;
            seen.items = list(&args.MenuItems()?, 0)?;
            Ok((seen, target, at))
        };
        let (seen, target, at) = match read() { Ok(all) => all, Err(e) => { _ = deferral.Complete(); return Err(e) } };
        let view = match from {
            From::Tab(id) => b.tab(id).and_then(|t| t.view.as_ref()),
            From::Popup => extensions::popup_view(b),
            From::Bar => b.ui.as_ref(),
            _ => b.overlay.view(),
        };
        let own = matches!(from, From::Bar | From::Overlay);
        let Some(view) = view.filter(|_| !own || seen.editable) else { return deferral.Complete() };
        let at = view.on_screen(at);
        let calm = Some(view.web.clone());
        let nr = begin(b, Open { nr: String::new(), from, event: Some((args, deferral)), calm, seen, at, asked, shown: false, acts: vec![], picked: None });
        let words = {
            let nr = nr.clone();
            move |words| ui_thread::later(move |b| { if let Some(o) = b.page.menu.open.as_mut().filter(|o| o.nr == nr) { o.seen.words = words } show(b, &nr) })
        };
        if b.page.menu.open.as_ref().is_some_and(|o| o.seen.editable) && !own && spelling::ask(&target, words) { ui_thread::after(PATIENCE, move |b| show(b, &nr)) }
        else { show(b, &nr) }
        Ok(())
    }
}

/// Rechtsklick auf eine freie Stelle der Titelleiste, `at` in Bildschirmpixeln.
pub fn caption(b: &mut Browser, at: POINT) {
    let nr = begin(b, Open { nr: String::new(), from: From::Caption, event: None, calm: None, seen: Seen::default(), at, asked: Instant::now(), shown: false, acts: vec![], picked: None });
    show(b, &nr);
}

fn begin(b: &mut Browser, open: Open) -> String {
    // Ein zweiter Rechtsklick kann kommen, bevor der erste seine Fläche hatte.
    if let Some(old) = b.page.menu.open.as_ref().map(|o| o.nr.clone()) { b.overlay.hide(); closed(b, &old) }
    b.page.menu.nr += 1;
    let nr = format!("menu-{}", b.page.menu.nr);
    b.page.menu.open = Some(Open { nr: nr.clone(), ..open });
    nr
}

fn seen(b: &Browser, from: From, target: &ICoreWebView2ContextMenuTarget) -> Result<Seen> {
    unsafe {
        let flag = |get: &dyn Fn(*mut BOOL) -> Result<()>| { let mut v = BOOL(0); get(&mut v).is_ok() && v.as_bool() };
        let mut kind = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE;
        target.Kind(&mut kind)?;
        let id = if let From::Tab(id) = from { Some(id) } else { None };
        let url = id.and_then(|id| b.tab(id)).map_or("", |t| t.url.as_str());
        Ok(Seen {
            media: match kind {
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE => Media::Image,
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO => Media::Video,
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO => Media::Audio,
                _ => Media::None,
            },
            link: if flag(&|v| target.HasLinkUri(v)) { text(|p| target.LinkUri(p)) } else { String::new() },
            // `HasSourceUri` sagt auch bei Bildern mit Adresse nein, darum gleich die Adresse selbst.
            source: text(|p| target.SourceUri(p)),
            selected: if flag(&|v| target.HasSelection(v)) { text(|p| target.SelectionText(p)) } else { String::new() },
            editable: flag(&|v| target.IsEditable(v)),
            german: b.german(), tab: id.is_some(),
            internet: url.starts_with("https://") || url.starts_with("http://"),
            way: id.and_then(|id| b.tab(id)).map(|t| (t.back, t.forward)),
            pdf: id.is_some_and(|id| pdf::shows(b, id)),
            // Seiten von Erweiterungen gehen die KI nichts an, und während sie einen Tab bedient, bekommt sie dort keinen zweiten Auftrag.
            ai: ai_bridge::enabled(b) && !url.starts_with("chrome-extension://") && id.is_some_and(|id| !ai_bridge::acting(b, id)),
            wide: split::fits(b) && id == Some(b.active),
            groups: b.groups.names(),
            private: private::on(),
            ..Default::default()
        })
    }
}

fn list(all: &ICoreWebView2ContextMenuItemCollection, depth: u8) -> Result<Vec<Item>> {
    let mut out = vec![];
    unsafe {
        let mut n = 0;
        all.Count(&mut n)?;
        for i in 0..n {
            let item = all.GetValueAtIndex(i)?;
            let (mut kind, mut command, mut on, mut checked) = (COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND, -1, BOOL(1), BOOL(0));
            item.Kind(&mut kind)?;
            if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR { out.push(Item { line: true, ..Default::default() }); continue }
            item.CommandId(&mut command)?;
            item.IsEnabled(&mut on)?;
            item.IsChecked(&mut checked)?;
            let name = text(|p| item.Name(p));
            // Nur Erweiterungen bringen eigene Texte, Bilder und Untermenüs mit.
            let foreign = depth > 0 || name == "extension";
            out.push(Item {
                label: if foreign { text(|p| item.Label(p)) } else { String::new() },
                image: if foreign { item.Icon().ok().and_then(|s| picture(&s)).unwrap_or_default() } else { String::new() },
                check: [COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_CHECK_BOX, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_RADIO].contains(&kind).then_some(checked.as_bool()),
                sub: if foreign && kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU && depth < 4 { list(&item.Children()?, depth + 1)? } else { vec![] },
                name, command, line: false, off: !on.as_bool(),
            });
        }
    }
    Ok(out)
}

/// Bild einer Erweiterung als `data:`-Adresse. Es liegt schon im Speicher.
fn picture(stream: &IStream) -> Option<String> {
    let mut data = vec![0u8; 64 * 1024];
    let (mut n, stream) = (0, stream.cast::<ISequentialStream>().ok()?);
    unsafe { stream.Read(data.as_mut_ptr().cast(), data.len() as u32, Some(&mut n)) }.ok().ok()?;
    data.truncate(n as usize);
    data.starts_with(b"\x89PNG").then(|| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(data)))
}

fn show(b: &mut Browser, nr: &str) {
    let dark = b.dark();
    let (german, zoomed, shut) = (b.german(), unsafe { IsZoomed(b.hwnd) }.as_bool(), !b.closed.is_empty());
    let Some(o) = b.page.menu.open.as_mut().filter(|o| o.nr == nr && !o.shown) else { return };
    o.shown = true;
    let parts = match o.from {
        From::Caption => entries::caption(german, zoomed, shut),
        From::Bar | From::Overlay => entries::field(&o.seen),
        _ => entries::page(&o.seen),
    };
    let items = entries::json(parts, &mut o.acts);
    let (at, from) = (o.at, o.from);
    if items.as_array().is_none_or(Vec::is_empty) { return closed(b, nr) }
    if from == From::Overlay {
        // Die Fläche liegt schon im Overlay. Ein zweites gibt es nicht, darum zeichnet sie das Menü in sich selbst.
        let at = b.overlay.inside(at);
        return b.overlay.send(&json!({"event": "overlay.field", "data": {"nr": nr, "items": items, "x": at.0, "y": at.1}}).to_string());
    }
    // Mit der Tastatur geöffnet steht es nicht bei der Maus. Dann ist der erste Eintrag schon gewählt.
    let mut mouse = POINT::default();
    let by_key = from != From::Caption && unsafe { GetCursorPos(&mut mouse) }.is_ok() && (mouse.x - at.x).abs().max((mouse.y - at.y).abs()) > 6;
    if let Some(web) = b.page.menu.open.as_ref().and_then(|o| o.calm.clone()) { ai_bridge::devtools(&web, "Emulation.setFocusEmulationEnabled", &json!({"enabled": true}), |_| {}) }
    let args = json!({
        "kind": "menu", "nr": nr, "x": 0, "y": 0, "w": 230, "h": b.overlay.room(b.hwnd, at), "screen": [at.x, at.y], "focus": true, "still": true,
        "back": if from == From::Bar { "bar" } else { "page" }, "data": {"items": items, "fit": true, "focusFirst": by_key, "timing": b.timing},
        "ui": {"language": b.settings["language"], "system": language(), "theme": if dark { "dark" } else { "light" }, "private": private::on()},
    });
    b.overlay.show(args);
}

/// Das Menü ist zu sehen.
pub fn seen_now(b: &Browser) {
    if let Some(o) = &b.page.menu.open { b.mark(&format!("Rechtsklickmenü zu sehen nach {:.1} ms", o.asked.elapsed().as_secs_f64() * 1000.0)) }
}

/// Wahl aus dem Menü. `false`: Die Nummer gehört einer anderen Fläche.
pub fn pick(b: &mut Browser, args: &Value) -> bool {
    let Some(o) = b.page.menu.open.as_mut().filter(|o| args["nr"] == o.nr.as_str()) else { return false };
    o.picked = args["id"].as_u64().and_then(|i| o.acts.get(i as usize)).cloned();
    let (nr, inside) = (o.nr.clone(), o.from == From::Overlay);
    if inside { closed(b, &nr) } else { b.overlay.hide() }
    true
}

/// Die Tastatur kehrt zurück. `false`: auf dem üblichen Weg.
pub fn back(b: &Browser, nr: &Value) -> bool {
    if nr.as_str().is_some_and(|nr| nr.starts_with("dialog-")) { return extensions::focus_popup(b) }
    b.page.menu.open.as_ref().is_some_and(|o| *nr == o.nr.as_str() && o.from == From::Popup) && extensions::focus_popup(b)
}
/// Solange das Menü einer Erweiterung offen ist, bleibt ihr Popup stehen.
pub fn from_popup(b: &Browser) -> bool { b.page.menu.open.as_ref().is_some_and(|o| o.from == From::Popup) }

/// Fläche zu, Tastatur schon zurück. Jetzt erfährt WebView2, was gewählt wurde.
pub fn closed(b: &mut Browser, nr: &str) {
    let Some(o) = b.page.menu.open.take_if(|o| o.nr == nr) else { return };
    let reload = matches!(o.picked, Some(Act::Command(id)) if reloads(&o, id));
    if let Some(web) = o.calm.filter(|_| o.from != From::Overlay) { ai_bridge::devtools(&web, "Emulation.setFocusEmulationEnabled", &json!({"enabled": false}), |_| {}) }
    if let Some((args, deferral)) = o.event {
        unsafe {
            if let Some(Act::Command(id)) = o.picked && !reload {
                match o.seen.items.iter().find(|i| i.command == id).map(|i| i.name.as_str()) {
                    Some("saveLinkAs") => downloads::placed(&o.seen.link),
                    Some("saveImageAs" | "saveMediaAs") => downloads::placed(&o.seen.source),
                    _ => {}
                }
                _ = args.SetSelectedCommandId(id);
            }
            _ = deferral.Complete();
        }
    }
    if reload && let From::Tab(id) = o.from { return ipc::run(b, "nav.reload", &json!({"id": id}), Reply::none()) }
    if let Some(act) = o.picked { run(b, o.from, o.at, act, o.seen.selected) }
}

/// Der Tab ist zu oder zeigt eine andere Seite: Das Menü gilt nichts mehr.
pub fn left(b: &mut Browser, tab: u32) {
    if b.page.menu.open.as_ref().is_some_and(|o| o.from == From::Tab(tab)) { leave(b) }
}
fn leave(b: &mut Browser) {
    let Some((nr, shown)) = b.page.menu.open.as_ref().map(|o| (o.nr.clone(), o.shown)) else { return };
    if shown { b.overlay.hide() } else { closed(b, &nr) }
}
/// Eine Fläche des Overlays ist zu und mit ihr das Menü darin.
pub fn leave_field(b: &mut Browser) {
    if let Some(nr) = b.page.menu.open.as_ref().filter(|o| o.from == From::Overlay).map(|o| o.nr.clone()) { closed(b, &nr) }
}

/// Neu laden im Tab geht den eigenen Weg: Nur dann ist klar, dass der Mensch es will, siehe `repost`.
fn reloads(o: &Open, id: i32) -> bool { matches!(o.from, From::Tab(_)) && o.seen.items.iter().any(|i| i.command == id && i.name == "reload") }

fn run(b: &mut Browser, from: From, at: POINT, act: Act, selected: String) {
    let tab = if let From::Tab(id) = from { id } else { b.active };
    match act {
        Act::Command(_) => {}
        Act::Open(url) => _ = b.open(&url, Some(tab), true),
        Act::Beside(url) => {
            let id = b.open(&url, Some(tab), true);
            ipc::run(b, "split.open", &json!({"tab": id, "beside": tab, "side": "right"}), Reply::none());
        }
        Act::Private(url) => private::open(b, Some(url)),
        Act::Group(url, group) => {
            let id = b.open(&url, Some(tab), true);
            let args = json!({"id": group, "tabs": [id]});
            ipc::run(b, if group.is_some() { "group.add" } else { "group.new" }, &args, Reply::none());
        }
        Act::Search(words) => _ = b.open(&search_url(&words, b.settings["search"].as_str().unwrap_or("")), Some(tab), false),
        Act::Ai(what) => {
            let (at, s) = (window::to_client(b.hwnd, at), window::scale(b.hwnd));
            b.emit("ai.menu", json!({"tab": tab, "do": what, "text": selected, "x": f64::from(at.x) / s, "y": f64::from(at.y) / s}));
        }
        Act::Mini => mini::open(b, tab),
        Act::Source => super::view_source(b, tab),
        Act::Bookmark => {
            // Die Oberfläche merkt sich die aktive Seite. In geteilter Ansicht kann der Klick der anderen gelten.
            if b.active != tab { b.activate(tab) }
            b.shortcut("bookmark");
        }
        Act::Pdf(what) => pdf::menu(b, tab, what),
        Act::Window(cmd) => ipc::run(b, cmd, &Value::Null, Reply::none()),
        Act::NewTab => b.shortcut("new"),
        Act::Reopen => groups::reopen(b, None),
    }
}

