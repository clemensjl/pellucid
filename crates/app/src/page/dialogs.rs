//! Fragen der Seiten selbst: `alert`, `confirm`, `prompt`, `beforeunload` und die Anmeldung per HTTP. Gezeichnet werden sie in
//! `ui/overlay/dialog.js`. Bis zur Antwort steht die Seite still. Beantworten kann nur der Mensch: Die KI erreicht das Overlay
//! nicht, und ohne Antwort gilt Nein.
use serde_json::{Value, json};
use std::{collections::HashMap, time::{Duration, Instant}};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{Win32::{Foundation::{POINT, RECT}, UI::WindowsAndMessaging::GetCursorPos}, core::{Interface, PCWSTR, Result}};

use crate::{browser::{Browser, language}, extensions, pdf, ui_thread, view::text, wide, window};

const WIDTH: f64 = 400.0;
/// Mehr liest niemand, und die Fläche soll nicht an einem Megabyte Text hängen.
const LONGEST: usize = 4000;
/// Fragt eine Website nach ihrer letzten Antwort so bald wieder, lässt sie sich zum Schweigen bringen.
const AGAIN: Duration = Duration::from_secs(20);

/// Steht für das Popup einer Erweiterung. Echte Tabs zählen von 1 an aufwärts.
pub const POPUP: u32 = u32::MAX - 2;

enum Args { Resend, Script(ICoreWebView2ScriptDialogOpeningEventArgs), Login(ICoreWebView2BasicAuthenticationRequestedEventArgs) }
struct Ask { id: u64, tab: u32, who: String, args: Args, deferral: Option<ICoreWebView2Deferral>, data: Value }

#[derive(Default)]
pub struct Dialogs {
    open: Vec<Ask>,
    next: u64,
    /// Tab → wer zuletzt gefragt hat und wann die Antwort kam.
    last: HashMap<u32, (String, Instant)>,
    /// Tab → Website, die dort nichts mehr fragen darf.
    quiet: HashMap<u32, String>,
}
impl Dialogs {
    pub fn asked_by(&self, tab: u32) -> bool { self.open.iter().any(|a| a.tab == tab) }
}

pub fn watch(tab: u32, web: &ICoreWebView2) -> Result<()> {
    let mut token = 0;
    unsafe {
        web.Settings()?.SetAreDefaultScriptDialogsEnabled(false)?;
        web.add_ScriptDialogOpening(&ScriptDialogOpeningEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let deferral = args.GetDeferral()?;
            ui_thread::later(move |b| script(b, tab, args, deferral));
            Ok(())
        })), &mut token)?;
        web.cast::<ICoreWebView2_10>()?.add_BasicAuthenticationRequested(&BasicAuthenticationRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let deferral = args.GetDeferral()?;
            ui_thread::later(move |b| login(b, tab, args, deferral));
            Ok(())
        })), &mut token)
    }
}

/// Wer fragt. Nur der Rahmen, aus dem die Frage kommt, zählt, nicht die Seite darum herum.
fn who(b: &Browser, tab: u32, url: &str) -> String {
    if let Some(e) = url.strip_prefix("chrome-extension://").and_then(|r| b.extensions.name(r.split('/').next()?)) { return e }
    if pdf::is_viewer(url) { return pdf::name(b, tab).unwrap_or_else(|| "PDF".into()) }
    super::host(url).to_owned()
}
fn short(all: String) -> String { all.chars().take(LONGEST).collect() }

fn script(b: &mut Browser, tab: u32, args: ICoreWebView2ScriptDialogOpeningEventArgs, deferral: ICoreWebView2Deferral) {
    let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT;
    let (url, message, preset) = unsafe {
        _ = args.Kind(&mut kind);
        (text(|p| args.Uri(p)), short(text(|p| args.Message(p))), text(|p| args.DefaultText(p)))
    };
    let what = match kind {
        COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM => "confirm",
        COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT => "prompt",
        COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD => "leave",
        _ => "alert",
    };
    if what == "leave" && super::repost::agreed(b, tab) { return unsafe { _ = args.Accept(); _ = deferral.Complete() } }
    let who = who(b, tab, &url);
    if !who.is_empty() { return ask(b, tab, args, deferral, (what, who, false), message, preset) }
    frames(b, tab, move |b, all| {
        let from = nameless(&all, &url);
        ask(b, tab, args, deferral, (what, from.clone().unwrap_or_default(), from.is_none()), message, preset)
    });
}
fn ask(b: &mut Browser, tab: u32, args: ICoreWebView2ScriptDialogOpeningEventArgs, deferral: ICoreWebView2Deferral, (what, name, unclear): (&'static str, String, bool), message: String, preset: String) {
    // Wer sich nicht ausweist, wird nur auf dieser Website zum Schweigen gebracht.
    let who = if unclear { format!("? {}", b.tab(tab).map_or("", |t| super::host(&t.url))) } else { name.clone() };
    let d = &b.page.dialogs;
    // Wer die Seite verlassen will, wird immer gefragt: Dort geht es um das, was man selbst geschrieben hat.
    if what != "leave" && d.quiet.get(&tab) == Some(&who) { return unsafe { _ = deferral.Complete() } }
    let again = what != "leave" && d.last.get(&tab).is_some_and(|(last, at)| *last == who && at.elapsed() < AGAIN);
    let data = json!({"what": what, "who": name, "unclear": unclear, "message": message, "preset": preset, "again": again});
    add(b, tab, who, Args::Script(args), Some(deferral), data);
}

struct Frame { id: u32, parent: Option<u32>, url: String }
/// Wer in einem Rahmen ohne eigene Adresse spricht. Den Inhalt von `srcdoc` schreibt immer der Rahmen darüber, also zählt dessen
/// Name. Auf `data:` oder eine leere Seite kann ein fremder Rahmen aber selbst wechseln und stünde dann unter dem Namen der Seite
/// um ihn herum. Leer: das Fenster selbst. `None`: nicht sicher zu sagen, dann nennen wir niemanden.
fn nameless(all: &[Frame], url: &str) -> Option<String> {
    let host = |f: &Frame| super::host(&f.url).to_owned();
    let mut from = all.iter().filter(|f| f.parent.is_some() && host(f).is_empty() && (url.is_empty() || f.url == url)).map(|f| {
        let mut at = f;
        // Mehr Ebenen hat niemand, und ein Kreis hielte uns sonst fest.
        for _ in 0..64 {
            if at.url != "about:srcdoc" { break }
            let Some(up) = at.parent.and_then(|p| all.iter().find(|f| f.id == p)) else { break };
            at = up;
            if !host(at).is_empty() { return Some(host(at)) }
        }
        None
    });
    let Some(first) = from.next() else { return all.iter().any(|f| f.parent.is_none() && host(f).is_empty()).then(String::new) };
    from.all(|other| other == first).then_some(first).flatten()
}
/// Alle Rahmen der Seite im Tab. Die Laufzeit antwortet auch, während die Seite auf ihre Frage wartet.
fn frames(b: &Browser, tab: u32, then: impl FnOnce(&mut Browser, Vec<Frame>) + 'static) {
    let mut main = 0;
    let web = b.tab(tab).and_then(|t| t.view.as_ref()).and_then(|v| v.web.cast::<ICoreWebView2_20>().ok());
    if let Some(web) = web { unsafe { _ = web.FrameId(&mut main) } }
    let Some(env) = b.env.as_ref().and_then(|e| e.cast::<ICoreWebView2Environment13>().ok()) else { return ui_thread::later(|b| then(b, vec![])) };
    let mut then = Some(then);
    let done = GetProcessExtendedInfosCompletedHandler::create(Box::new(move |_, all| {
        let found = all.and_then(|all| collect(&all, main).ok()).unwrap_or_default();
        if let Some(then) = then.take() { ui_thread::later(move |b| then(b, found)) }
        Ok(())
    }));
    unsafe { _ = env.GetProcessExtendedInfos(&done) };
}
fn collect(all: &ICoreWebView2ProcessExtendedInfoCollection, main: u32) -> Result<Vec<Frame>> {
    let mut out: Vec<Frame> = vec![];
    unsafe {
        let mut n = 0;
        all.Count(&mut n)?;
        for i in 0..n {
            let list = all.GetValueAtIndex(i)?.AssociatedFrameInfos()?.GetIterator()?;
            let mut more = windows::core::BOOL(0);
            list.HasCurrent(&mut more)?;
            while more.as_bool() {
                let (mut at, mut line) = (Some(list.GetCurrent()?), vec![]);
                while let Some(f) = at {
                    let mut id = 0;
                    f.cast::<ICoreWebView2FrameInfo2>()?.FrameId(&mut id)?;
                    at = f.cast::<ICoreWebView2FrameInfo2>()?.ParentFrameInfo().ok();
                    line.push((id, text(|p| f.Source(p))));
                }
                // Nur, was zu diesem Tab gehört.
                if line.last().is_some_and(|top| top.0 == main) {
                    for k in 0..line.len() {
                        if out.iter().all(|f| f.id != line[k].0) { out.push(Frame { id: line[k].0, parent: line.get(k + 1).map(|p| p.0), url: line[k].1.clone() }) }
                    }
                }
                list.MoveNext(&mut more)?;
            }
        }
    }
    Ok(out)
}

/// Neu laden würde ein Formular ein zweites Mal senden.
pub fn resend(b: &mut Browser, tab: u32) {
    if b.page.dialogs.open.iter().any(|a| a.tab == tab && matches!(a.args, Args::Resend)) { return show(b, tab) }
    let who = b.tab(tab).map_or("", |t| super::host(&t.url)).to_owned();
    let data = json!({"what": "resend", "who": who});
    add(b, tab, who, Args::Resend, None, data);
}

fn login(b: &mut Browser, tab: u32, args: ICoreWebView2BasicAuthenticationRequestedEventArgs, deferral: ICoreWebView2Deferral) {
    let url = text(|p| unsafe { args.Uri(p) });
    let who = super::host(&url).to_owned();
    let page = b.tab(tab).map_or("", |t| super::host(&t.url)).to_owned();
    let wrong = b.page.dialogs.last.get(&tab).is_some_and(|(last, at)| *last == format!("login {who}") && at.elapsed() < AGAIN);
    let data = json!({"what": "login", "who": who, "wrong": wrong, "open": url.starts_with("http://") && !["localhost", "127.0.0.1", "[::1]"].iter().any(|h| who.starts_with(h)), "page": if page == who { "" } else { &page }});
    add(b, tab, who, Args::Login(args), Some(deferral), data);
}

fn add(b: &mut Browser, tab: u32, who: String, args: Args, deferral: Option<ICoreWebView2Deferral>, data: Value) {
    let d = &mut b.page.dialogs;
    d.next += 1;
    let ask = Ask { id: d.next, tab, who, args, deferral, data };
    let there = if tab == POPUP { extensions::popup_view(b).is_some() } else { b.tab(tab).is_some_and(|t| t.view.is_some()) };
    if !there { return finish(ask, None) }
    b.page.dialogs.open.push(ask);
    tell(b, tab);
    show(b, tab);
}
/// Die Oberfläche zeigt im Adressfeld, dass eine Frage wartet.
fn tell(b: &Browser, tab: u32) {
    if tab == POPUP { return }
    let who = b.page.dialogs.open.iter().find(|a| a.tab == tab).map(|a| &a.who);
    b.emit("dialog", json!({"tab": tab, "who": who}));
}

/// Wo die Seite steht, in Pixeln des Hauptfensters, und ob sie gerade dran ist.
fn place(b: &Browser, tab: u32) -> Option<(RECT, bool)> {
    if tab == POPUP { return extensions::popup_area(b) }
    Some((b.area_of(tab), b.active == tab && window::is_active(b.hwnd)))
}

/// Zeigt die älteste offene Frage dieses Tabs, sofern er vorn ist. Auch wenn man in die Seite klickt oder zu ihr zurückkommt.
pub fn show(b: &mut Browser, tab: u32) {
    let Some(a) = b.page.dialogs.open.iter().find(|a| a.tab == tab) else { return };
    let nr = format!("dialog-{}", a.id);
    // Liegt gerade ein Menü oder ein anderes Programm vorn, kommt sie, sobald das Fenster wieder dran ist.
    let Some((r, true)) = place(b, tab) else { return };
    if b.overlay.is_nr(&json!(nr)) { return }
    let s = window::scale(b.hwnd);
    let width = WIDTH.min(f64::from(r.right - r.left) / s - 16.0).max(280.0);
    let args = json!({
        "kind": "dialog", "nr": nr, "x": (f64::from(r.left + r.right) / s - width) / 2.0, "y": f64::from(r.top) / s + 8.0, "w": width,
        "h": (f64::from(r.bottom - r.top) / s - 16.0).max(if tab == POPUP { 320.0 } else { 200.0 }), "focus": true, "back": "page", "data": {"id": a.id, "ask": a.data},
        "ui": {"language": b.settings["language"], "system": language(), "theme": if b.dark() { "dark" } else { "light" }},
    });
    b.overlay.show(args);
}

/// Ein Klick in die Seite räumt ihre Frage nicht weg: Die Seite steht still, bis jemand antwortet. Ein Klick in die Leiste schon.
pub fn insists(b: &Browser) -> bool {
    let mut at = POINT::default();
    if !b.overlay.showing("dialog-") || unsafe { GetCursorPos(&mut at) }.is_err() { return false }
    let Some((r, _)) = place(b, if from_popup(b) { POPUP } else { b.active }) else { return false };
    let at = window::to_client(b.hwnd, at);
    let inside = (r.left..r.right).contains(&at.x) && (r.top..r.bottom).contains(&at.y);
    if inside { b.overlay.take_focus() }
    inside
}

/// Wartet das Popup einer Erweiterung auf eine Antwort? So lange bleibt es stehen.
pub fn from_popup(b: &Browser) -> bool { b.page.dialogs.asked_by(POPUP) }

/// Antwort aus dem Overlay: `{request, ok, text?, user?, password?, quiet?}`.
pub fn answer(b: &mut Browser, args: &Value) {
    let d = &mut b.page.dialogs;
    let Some(i) = d.open.iter().position(|a| Some(a.id) == args["request"].as_u64()) else { return };
    let ask = d.open.remove(i);
    let tab = ask.tab;
    if matches!(ask.args, Args::Resend) {
        let yes = args["ok"] == true;
        b.overlay.hide();
        return ui_thread::later(move |b| { tell(b, tab); show(b, tab); super::repost::answered(b, tab, yes) });
    }
    let login = matches!(ask.args, Args::Login(_));
    if args["quiet"] == true { d.quiet.insert(tab, ask.who.clone()); }
    if login && args["ok"] != true { d.last.remove(&tab); }
    else { d.last.insert(tab, (if login { format!("login {}", ask.who) } else { ask.who.clone() }, Instant::now())); }
    let args = args.clone();
    b.overlay.hide();
    // Erst wenn die Tastatur zurück ist: Die nächste Frage kommt oft im selben Augenblick.
    ui_thread::later(move |b| {
        // Wer bleibt, soll oben auch wieder die Adresse sehen, auf der er ist.
        if ask.data["what"] == "leave" && args["ok"] != true { super::safety::stays(b, tab); super::repost::dropped(b, tab) }
        finish(ask, Some(&args));
        tell(b, tab);
        show(b, tab)
    });
}

fn finish(ask: Ask, answer: Option<&Value>) {
    let given = |k: &str| wide(answer.and_then(|a| a[k].as_str()).unwrap_or_default());
    let ok = answer.is_some_and(|a| a["ok"] == true);
    unsafe {
        match &ask.args {
            Args::Script(a) if ok => {
                if ask.data["what"] == "prompt" { _ = a.SetResultText(PCWSTR(given("text").as_ptr())) }
                _ = a.Accept();
            }
            Args::Script(_) | Args::Resend => {}
            Args::Login(a) if ok => if let Ok(r) = a.Response() {
                _ = r.SetUserName(PCWSTR(given("user").as_ptr()));
                _ = r.SetPassword(PCWSTR(given("password").as_ptr()));
            },
            Args::Login(a) => _ = a.SetCancel(true),
        }
        if let Some(d) = ask.deferral { _ = d.Complete() }
    }
}

/// Neue Seite oder Tab zu: Die Fragen haben sich erledigt. Zum Schweigen gebracht bleibt eine Website, solange der Tab bei ihr ist.
pub fn left(b: &mut Browser, tab: u32) {
    let (gone, stay): (Vec<_>, _) = std::mem::take(&mut b.page.dialogs.open).into_iter().partition(|a| a.tab == tab);
    b.page.dialogs.open = stay;
    if gone.is_empty() { return }
    if gone.iter().any(|a| b.overlay.is_nr(&json!(format!("dialog-{}", a.id)))) { b.overlay.hide() }
    for a in gone { finish(a, None) }
    tell(b, tab);
}
/// Wer selbst neu lädt, gibt der Website eine neue Gelegenheit.
pub fn forgive(b: &mut Browser, tab: u32) { b.page.dialogs.quiet.remove(&tab); b.page.dialogs.last.remove(&tab); }

#[cfg(test)]
mod tests {
    use super::*;
    fn page(all: &[(u32, u32, &str)]) -> Option<String> { asked(all, "") }
    fn asked(all: &[(u32, u32, &str)], url: &str) -> Option<String> {
        nameless(&all.iter().map(|&(id, parent, url)| Frame { id, parent: (parent > 0).then_some(parent), url: url.into() }).collect::<Vec<_>>(), url)
    }
    #[test]
    fn a_nameless_frame_speaks_for_whoever_built_it() {
        assert_eq!(page(&[(1, 0, "https://bank.example/"), (2, 1, "https://fremd.example/x"), (3, 2, "about:srcdoc")]).as_deref(), Some("fremd.example"));
        assert_eq!(page(&[(1, 0, "https://bank.example/"), (2, 1, "https://fremd.example/x"), (3, 2, "about:srcdoc"), (4, 3, "about:srcdoc")]).as_deref(), Some("fremd.example"));
        let all = [(1, 0, "https://bank.example/"), (2, 1, "about:srcdoc"), (3, 1, "about:blank")];
        assert_eq!(asked(&all, "about:srcdoc").as_deref(), Some("bank.example"));
        assert_eq!(asked(&all, "about:blank"), None);
    }
    #[test]
    fn a_foreign_frame_cannot_borrow_the_name_of_the_page() {
        for url in ["data:text/html,x", "about:blank", ""] { assert_eq!(page(&[(1, 0, "https://bank.example/"), (2, 1, url)]), None) }
        assert_eq!(page(&[(1, 0, "https://bank.example/"), (2, 1, "data:text/html,x"), (3, 2, "about:srcdoc")]), None);
    }
    #[test]
    fn in_doubt_nobody_is_named() {
        assert_eq!(page(&[(1, 0, "https://bank.example/"), (5, 1, "about:srcdoc"), (2, 1, "https://fremd.example/x"), (3, 2, "about:srcdoc")]), None);
        assert_eq!(page(&[(1, 0, "about:blank"), (2, 1, "data:text/html,x")]), None);
        assert_eq!(page(&[]), None);
        assert_eq!(page(&[(1, 0, "https://bank.example/")]), None, "die Laufzeit kennt den Rahmen noch nicht");
    }
    #[test]
    fn a_window_without_address_is_this_page() { assert_eq!(page(&[(1, 0, "about:blank")]).as_deref(), Some("")) }
}
