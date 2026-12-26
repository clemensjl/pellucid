//! Vorausladen: Wer auf einen Link zeigt, will meistens hin.
//!
//! Dieselbe Website: Das Dokument lädt vorab, mit den Regeln für Spekulation des Browsers (`speculationrules`).
//! Andere Websites: nur Namensauflösung, TCP und TLS, ohne eine einzige HTTP-Anfrage und damit ohne Cookies.
//! Chromium trennt Verbindungen nach der Website in der Adressleiste. Ein `preconnect` aus der offenen Seite nützt
//! darum nichts. Stattdessen steuert eine unsichtbare View die Zielwebsite an, und die App beantwortet das selbst mit
//! „204 kein Inhalt“. Chromium baut bei jedem Seitenaufruf sofort die Verbindung auf, und genau die bleibt übrig:
//! keine Anfrage beim Server, keine Seite, kein Prozess, kein Eintrag im Verlauf.
//!
//! Der Link kommt aus der Statuszeile, die Seite bekommt dafür kein Skript. Ist die Einstellung aus, hört hier niemand zu.
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, time::{Duration, Instant}};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Networking::Connectivity::{NetworkCostType, NetworkInformation},
    Win32::{
        System::{Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS}, SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX}},
        UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON},
    },
    core::{Interface, Result, w},
};

use crate::{ai_bridge::{self, devtools}, background, browser::Browser, ipc::Reply, pdf, ui_thread, view::{View, text}};

/// So oft wird nachgesehen, ob die Maus noch auf dem Link ist oder schon drückt. Nach `STEPS` Mal gilt es als Absicht.
const STEP: u32 = 15;
const STEPS: u32 = 4;
/// So viele Seiten lädt ein Dokument höchstens vor. Wer eine Liste absucht, soll nicht die ganze Website laden.
const MOST: u32 = 24;
/// Eine unbenutzte Verbindung hält Chromium zehn Sekunden.
const FRESH: Duration = Duration::from_secs(9);
const IDLE: Duration = Duration::from_secs(45);

#[derive(Default)]
pub struct State {
    hooks: HashMap<u32, (ICoreWebView2_12, i64)>,
    pages: HashMap<u32, Page>,
    /// Zählt jede Bewegung mit. Eine ältere Absicht ist damit hinfällig.
    turn: u32,
    /// Getaktet oder mit Datenlimit? Unbekannt zählt wie ja.
    costly: Option<(bool, Instant)>,
    helper: Option<View>,
    /// Die View wird gerade angelegt oder wartet auf ihre Antwort.
    busy: bool,
    connected: Vec<(String, Instant)>,
}

/// Was über das offene Dokument eines Tabs bekannt ist.
#[derive(Default)]
struct Page { open: Option<bool>, loaded: u32 }

fn wanted(b: &Browser) -> bool { b.settings["preload"] != false && b.settings["setup_done"] == true }

pub fn attach(b: &mut Browser, tab: u32, view: &View) {
    if !wanted(b) { return }
    if b.preload.costly.is_none() { ask_network() }
    let hook = || -> Result<_> {
        let web: ICoreWebView2_12 = view.web.cast()?;
        let mut token = 0;
        unsafe {
            web.add_StatusBarTextChanged(&StatusBarTextChangedEventHandler::create(Box::new(move |web, _| {
                let Some(web) = web.and_then(|w| w.cast::<ICoreWebView2_12>().ok()) else { return Ok(()) };
                let link = text(|p| web.StatusBarText(p));
                ui_thread::later(move |b| pointed(b, tab, &link));
                Ok(())
            })), &mut token)?;
        }
        Ok((web, token))
    };
    match hook() {
        Ok(hook) => _ = b.preload.hooks.insert(tab, hook),
        Err(e) => eprintln!("Vorausladen: {e}"),
    }
}

pub fn settings_changed(b: &mut Browser) {
    if wanted(b) != b.preload.hooks.is_empty() { return }
    if !wanted(b) {
        for (web, token) in std::mem::take(&mut b.preload).hooks.into_values() { unsafe { _ = web.remove_StatusBarTextChanged(token) } }
        for v in b.tabs.iter().filter_map(|t| t.view.as_ref()) { v.eval(CLEAR, |_, _| {}) }
        return;
    }
    let tabs = std::mem::take(&mut b.tabs);
    for t in &tabs { if let Some(v) = &t.view { attach(b, t.id, v) } }
    b.tabs = tabs;
}

/// Neues Dokument in diesem Tab.
pub fn left(b: &mut Browser, tab: u32) { b.preload.pages.remove(&tab); }
pub fn closed(b: &mut Browser, tab: u32) {
    b.preload.pages.remove(&tab);
    b.preload.hooks.remove(&tab);
}
pub fn engine_gone(b: &mut Browser) { b.preload = Default::default() }

// ---- Darf gerade vorgeladen werden?

fn ask_network() {
    background(|| {
        let costly = (|| {
            let cost = NetworkInformation::GetInternetConnectionProfile()?.GetConnectionCost()?;
            let kind = cost.NetworkCostType()?;
            Ok::<_, windows::core::Error>(kind == NetworkCostType::Fixed || kind == NetworkCostType::Variable || cost.Roaming()? || cost.OverDataLimit()? || cost.ApproachingDataLimit()?)
        })().unwrap_or(true);
        ui_thread::remote(move |b| b.preload.costly = Some((costly, Instant::now())));
    });
}

/// Akkusparmodus oder wenig freier Speicher.
fn sparing() -> bool {
    let (mut power, mut memory) = (SYSTEM_POWER_STATUS::default(), MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() });
    unsafe {
        _ = GetSystemPowerStatus(&mut power);
        _ = GlobalMemoryStatusEx(&mut memory);
    }
    power.SystemStatusFlag == 1 || memory.dwMemoryLoad >= 93 || memory.ullAvailPhys < 1 << 30
}

/// Ein alter Stand zählt nicht: Das Notebook kann inzwischen am Handy hängen. Gefragt wird beim Zeigen, die Antwort kommt vor der Absicht.
fn known(b: &Browser) -> bool { b.preload.costly.is_some_and(|(_, at)| at.elapsed() < Duration::from_secs(20)) }
fn allowed(b: &Browser, tab: u32) -> bool {
    !pdf::shows(b, tab) && known(b) && b.preload.costly.is_some_and(|(costly, _)| !costly) && !sparing() && !b.turbo.on() && !ai_bridge::no_fullscreen(b, tab)
}

// ---- Vom Zeigen zur Absicht

/// Ist dieser Tab gerade zu sehen? Die einzige Stelle, die das fürs Vorausladen entscheidet.
fn seen(b: &Browser, tab: u32) -> bool { b.visible(tab) }

fn pointed(b: &mut Browser, tab: u32, link: &str) {
    b.preload.turn = b.preload.turn.wrapping_add(1);
    if !seen(b, tab) || !link.starts_with("http") { return }
    if !known(b) { ask_network() }
    wait(b.preload.turn, tab, 0)
}
fn wait(turn: u32, tab: u32, step: u32) {
    ui_thread::after(STEP, move |b| {
        if b.preload.turn != turn { return }
        let pressed = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
        if step + 1 < STEPS && !pressed { return wait(turn, tab, step + 1) }
        if !allowed(b, tab) { return }
        let Some(view) = b.tab(tab).and_then(|t| t.view.as_ref()) else { return };
        view.eval(LINK, move |b, json| {
            let Ok(link) = serde_json::from_str::<Link>(&json) else { return };
            let Some(page) = b.tab(tab).filter(|_| b.preload.turn == turn && seen(b, tab)).map(|t| t.url.clone()) else { return };
            match judge(&page, &link) {
                Plan::Page => load(b, tab, link.href),
                Plan::Connect(host) => connect(b, &page, &host),
                Plan::Nothing => {}
            }
        });
    });
}

/// Der Link unter der Maus, auch in offenen Schattenbäumen. In Rahmen wird nicht gesucht.
const LINK: &str = r#"(() => {
  let root = document, a;
  for (let i = 0; i < 8 && root; i++) {
    const links = root.querySelectorAll('a[href]:hover');
    if ((a = links[links.length - 1])) break;
    const all = root.querySelectorAll(':hover');
    root = all[all.length - 1]?.shadowRoot;
  }
  if (!a || typeof a.href !== 'string') return null;
  const has = (...names) => names.some((n) => a.hasAttribute(n));
  return { href: a.href, words: [a.innerText, a.getAttribute('aria-label'), a.title].filter(Boolean).map((s) => String(s).slice(0, 200)),
    rel: a.rel || '', acts: has('download', 'onclick', 'data-method', 'data-turbo-method', 'data-confirm', 'data-remote', 'hx-get', 'hx-post', 'hx-delete') || a.getAttribute('role') === 'button' };
})()"#;

#[derive(Deserialize)]
struct Link { href: String, words: Vec<String>, rel: String, acts: bool }

#[derive(PartialEq, Debug)]
enum Plan { Page, Connect(String), Nothing }

/// Adresse in Teilen. Sie kommt vom Browser und ist schon in Normalform.
struct Parts<'a> { origin: &'a str, host: &'a str, path: &'a str, query: &'a str }
fn parts(url: &str) -> Option<Parts<'_>> {
    let start = url.find("://")? + 3;
    let url = url.split('#').next()?;
    let end = url.get(start..)?.find(['/', '?']).map_or(url.len(), |i| start + i);
    let (path, query) = url.get(end..)?.split_once('?').unwrap_or((url.get(end..)?, ""));
    Some(Parts { origin: url.get(..end)?, host: url.get(start..end)?, path, query })
}

fn judge(page: &str, link: &Link) -> Plan {
    let (Some(from), Some(to)) = (parts(page), parts(&link.href)) else { return Plan::Nothing };
    if to.host.contains('@') { return Plan::Nothing }
    if from.origin != to.origin {
        return if public(&link.href, to.host) { Plan::Connect(to.host.into()) } else { Plan::Nothing };
    }
    // Von hier an steht die Verbindung schon. Im Zweifel bleibt es dabei.
    let same = (from.path, from.query) == (to.path, to.query);
    let marked = link.acts || link.rel.split_ascii_whitespace().any(|r| r.eq_ignore_ascii_case("nofollow"));
    let button = link.words.iter().any(|w| acts(w));
    if same || marked || button || !harmless_path(to.path) || !harmless_query(to.query) { Plan::Nothing } else { Plan::Page }
}

/// Nur öffentliche Namen über HTTPS. Geräte im Heimnetz und Adressen aus Zahlen geht das nichts an.
fn public(url: &str, host: &str) -> bool {
    let name = host.split(':').next().unwrap_or_default();
    url.starts_with("https://") && psl::suffix(name.as_bytes()).is_some_and(|s| s.is_known()) && psl::domain(name.as_bytes()).is_some()
}

/// Wörter, die nach einer Handlung klingen, Deutsch und Englisch. Lieber einmal zu oft nicht vorgeladen.
const ACTIONS: &[&str] = &[
    "logout", "logoff", "signout", "signoff", "abmelden", "abmeldung", "ausloggen", "login", "signin", "anmelden", "einloggen", "oauth", "sso", "auth", "authorize", "callback", "session",
    "delete", "remove", "destroy", "erase", "clear", "reset", "purge", "loschen", "loeschen", "löschen", "entfernen", "leeren", "zurücksetzen",
    "buy", "kaufen", "purchase", "order", "bestellen", "bestellung", "checkout", "kasse", "cart", "basket", "warenkorb", "wishlist", "merkliste", "merken", "pay", "payment", "bezahlen", "zahlen", "donate", "spenden", "buchen", "reserve", "reservieren",
    "confirm", "bestätigen", "bestaetigen", "verify", "verifizieren", "activate", "aktivieren", "deactivate", "deaktivieren", "approve", "accept", "akzeptieren", "zustimmen", "reject", "ablehnen", "decline", "agree", "consent", "optin", "optout",
    "subscribe", "unsubscribe", "abonnieren", "abbestellen", "kündigen", "kuendigen", "cancel", "stornieren", "abbrechen", "enroll", "join", "leave", "beitreten", "verlassen",
    "add", "hinzufügen", "hinzufuegen", "create", "erstellen", "edit", "bearbeiten", "update", "aktualisieren", "save", "speichern", "submit", "absenden", "send", "senden", "posten", "publish", "upload", "hochladen", "import",
    "vote", "upvote", "downvote", "like", "unlike", "dislike", "follow", "unfollow", "folgen", "rate", "bewerten", "report", "melden", "flag", "hide", "fave", "favorite", "block", "mute", "mark", "toggle", "enable", "disable", "switch", "set", "action", "do", "run", "stop", "restart", "trigger", "execute", "admin", "reboot", "shutdown", "neustart",
    "download", "downloads", "herunterladen", "export", "print", "drucken", "attachment", "anhang", "dl", "redirect", "weiterleitung", "goto", "out", "click", "track", "token", "invite", "einladen", "invitation", "claim", "redeem", "einlösen", "teilen", "random", "zufall", "zufällig",
];

fn tokens(s: &str) -> Vec<String> { s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).map(str::to_owned).collect() }
/// Kurze Texte sind Knöpfe, lange sind Überschriften, und in denen darf „kaufen“ vorkommen.
fn acts(text: &str) -> bool {
    let words = tokens(text);
    if words.len() > 5 { return false }
    let is = |w: &str| ACTIONS.contains(&w);
    // „log out“, „sign-out“, „opt out“ und zusammengesetzt wie `deletePost` oder `wp_logout`.
    words.iter().any(|w| is(w)) || words.windows(2).any(|w| w.concat().chars().count() < 16 && is(&w.concat()))
        || ["logout", "signout", "delete", "unsubscribe", "abmeld", "lösch", "checkout", "confirm"].iter().any(|a| words.iter().any(|w| w.contains(a)))
}

/// Sieht aus wie ein Einmal-Schlüssel: lang, Buchstaben und Ziffern gemischt.
fn secretive(s: &str) -> bool {
    let uuid = s.len() == 36 && s.split('-').map(str::len).eq([8, 4, 4, 4, 12]);
    uuid || s.contains('%') && s.len() > 60 || s.split(['-', '_', '.', '~', '=']).any(|p| {
        let (digits, letters) = (p.bytes().filter(u8::is_ascii_digit).count(), p.bytes().filter(u8::is_ascii_alphabetic).count());
        p.len() >= 40 || p.len() >= 18 && digits > 1 && letters > 1
    })
}

fn harmless_path(path: &str) -> bool {
    let decoded = percent(path);
    // Eine Adresse in der Adresse ist eine Weiterleitung.
    if decoded.contains("//") || decoded.contains("http:") || decoded.contains("www.") { return false }
    let last = decoded.rsplit('/').next().unwrap_or_default();
    let kind = last.rsplit_once('.').map(|(_, k)| k.to_ascii_lowercase()).filter(|k| (1..=5).contains(&k.len()) && k.bytes().all(|c| c.is_ascii_alphanumeric()));
    let page = kind.is_none_or(|k| ["html", "htm", "xhtml", "shtml", "php", "asp", "aspx", "jsp"].contains(&k.as_str()));
    page && !path.split('/').any(|s| secretive(s) || acts(&percent(s)))
}

/// Nur bekannte Schlüssel mit kurzen Werten, die eine Seite auswählen und nichts auslösen.
fn harmless_query(query: &str) -> bool {
    const KEYS: &[&str] = &["p", "page", "seite", "id", "v", "t", "tab", "lang", "hl", "sort", "start", "offset", "q", "query", "search", "s", "f", "category", "tag", "year", "month", "view", "ref", "from", "wt_mc"];
    query.split('&').filter(|p| !p.is_empty()).all(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = key.to_ascii_lowercase();
        let text = percent(value);
        (KEYS.contains(&key.as_str()) || key.starts_with("utm_")) && value.len() <= 60 && !secretive(value) && !text.contains('/') && !acts(&text)
    })
}

fn percent(s: &str) -> String {
    let (raw, mut out, mut i) = (s.as_bytes(), Vec::with_capacity(s.len()), 0);
    while let Some(&c) = raw.get(i) {
        let hex = (c == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(c));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---- Dieselbe Website: Dokument vorab laden

/// Höchstens zwei zugleich: Das ältere Element verschwindet und mit ihm sein Auftrag.
const LOAD: &str = r#"((url) => {
  const key = Symbol.for('pellucid.preload');
  if (!window[key]) Object.defineProperty(window, key, { value: [] });
  const list = window[key];
  if (list.some((s) => s.url === url)) return false;
  while (list.length > 1) list.shift().el.remove();
  const el = document.createElement('script');
  el.type = 'speculationrules';
  el.textContent = JSON.stringify({ prefetch: [{ source: 'list', urls: [url], eagerness: 'immediate' }] });
  (document.head || document.documentElement).append(el);
  list.push({ url, el });
  return true;
})"#;
const CLEAR: &str = "(() => { const l = window[Symbol.for('pellucid.preload')]; while (l?.length) l.pop().el.remove() })()";

fn load(b: &mut Browser, tab: u32, url: String) {
    let page = b.preload.pages.entry(tab).or_default();
    if page.loaded >= MOST { return }
    let Some(view) = b.tab(tab).and_then(|t| t.view.as_ref()) else { return };
    match b.preload.pages.get(&tab).and_then(|p| p.open) {
        Some(true) => {
            view.eval(&format!("{LOAD}({})", json!(url)), move |b, done| if done == "true" && let Some(p) = b.preload.pages.get_mut(&tab) { p.loaded += 1 });
        }
        Some(false) => {}
        // Verbietet die Seite eingebettete Regeln, bekäme ihr Betreiber für jeden Versuch einen Fehlerbericht. Also vorher fragen.
        None => devtools(&view.web, "Network.getSecurityIsolationStatus", &json!({}), move |answer| {
            let open = answer.ok().and_then(|a| serde_json::from_str::<Value>(&a).ok()).is_some_and(|a| rules_allowed(&a["status"]["csp"]));
            ui_thread::later(move |b| {
                let Some(p) = b.preload.pages.get_mut(&tab) else { return };
                p.open = Some(open);
                if open && allowed(b, tab) { load(b, tab, url) }
            });
        }),
    }
}

/// Lässt jede Richtlinie der Seite `<script type="speculationrules">` zu, auch die, die nur meldet?
fn rules_allowed(csp: &Value) -> bool {
    csp.as_array().into_iter().flatten().all(|policy| {
        let all: HashMap<String, Vec<String>> = policy["effectiveDirectives"].as_str().unwrap_or_default().split(';').filter_map(|d| {
            let mut words = d.split_ascii_whitespace().map(str::to_ascii_lowercase);
            Some((words.next()?, words.collect()))
        }).collect();
        if all.contains_key("require-trusted-types-for") || all.contains_key("sandbox") { return false }
        let Some(sources) = ["script-src-elem", "script-src", "default-src"].iter().find_map(|d| all.get(*d)) else { return true };
        let has = |s: &str| sources.iter().any(|w| w == s);
        has("'inline-speculation-rules'") || has("'unsafe-inline'") && !has("'strict-dynamic'") && !sources.iter().any(|w| w.starts_with("'nonce-") || w.starts_with("'sha"))
    })
}

// ---- Andere Website: nur die Verbindung

fn connect(b: &mut Browser, page: &str, host: &str) {
    let url = format!("https://{host}/");
    let s = &mut b.preload;
    s.connected.retain(|(_, at)| at.elapsed() < FRESH);
    if s.busy || s.connected.iter().any(|(h, _)| h == host) { return }
    // Als Dokument lässt der Schild alles durch. Eine Werbeadresse bekommt aber auch keine Verbindung.
    if b.shield.active_for(page) && !matches!(b.shield.check(&url, page, pellucid_shield::Kind::Frame), pellucid_shield::Verdict::Allow) { return }
    // Offene Tabs derselben Website haben ihre Verbindung schon.
    if b.tabs.iter().any(|t| t.view.is_some() && !t.napping && t.last_used.elapsed() < FRESH && parts(&t.url).is_some_and(|p| p.host == host)) { return }
    b.preload.busy = true;
    b.preload.connected.push((host.into(), Instant::now()));
    if let Some(v) = &b.preload.helper { return v.navigate(&url) }
    let Some(env) = b.env.clone() else { return };
    View::create(&env.clone(), b.hwnd, false, move |b, view| {
        let Some(view) = view.ok().filter(|_| wanted(b)) else { b.preload.busy = false; return };
        view.show(false);
        if let Err(e) = answer_all(&env, &view.web) { b.preload.busy = false; return eprintln!("Vorausladen: {e}") }
        // Ein Service Worker der Zielwebsite würde sonst dafür anlaufen.
        let web = view.web.clone();
        b.preload.helper = Some(view);
        devtools(&web, "Network.enable", &json!({}), |_| {});
        devtools(&web, "Network.setBypassServiceWorker", &json!({"bypass": true}), move |r| ui_thread::later(move |b| match &b.preload.helper {
            Some(v) if r.is_ok() => v.navigate(&url),
            _ => b.preload.busy = false,
        }));
        idle(b);
    });
}

/// Beantwortet jede Anfrage dieser View selbst, damit nichts davon ins Netz geht.
fn answer_all(env: &ICoreWebView2Environment, web: &ICoreWebView2) -> Result<()> {
    let (env, mut token) = (env.clone(), 0);
    unsafe {
        web.Settings()?.SetIsScriptEnabled(false)?;
        web.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            args.SetResponse(&env.CreateWebResourceResponse(None, 204, w!("No Content"), w!("Cache-Control: no-store"))?)
        })), &mut token)?;
        web.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(|_, _| {
            ui_thread::later(|b| b.preload.busy = false);
            Ok(())
        })), &mut token)
    }
}

fn idle(b: &mut Browser) {
    if b.preload.helper.is_none() { return }
    if b.preload.connected.iter().any(|(_, at)| at.elapsed() < IDLE) { return ui_thread::after(10_000, idle) }
    b.preload.helper = None;
    b.preload.busy = false;
}

/// `preload.address {url}`: der oberste Vorschlag der Adressleiste, sobald er sehr wahrscheinlich ist. Hier geht es immer nur um die Verbindung.
pub fn command(b: &mut Browser, _: &str, args: &Value, reply: Reply) {
    let url = args["url"].as_str().unwrap_or_default().to_owned();
    reply.ok();
    if !wanted(b) { return }
    if known(b) { return address(b, &url) }
    ask_network();
    ui_thread::after(60, move |b| address(b, &url));
}
fn address(b: &mut Browser, url: &str) {
    let here = b.tab(b.active).map(|t| t.url.clone()).unwrap_or_default();
    if wanted(b) && allowed(b, b.active) && let Some(to) = parts(url) && !to.host.contains('@') && public(url, to.host) && parts(&here).is_none_or(|p| p.host != to.host) {
        connect(b, &here, to.host);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(href: &str, words: &str) -> Plan { judge("https://www.example.com/start?p=1", &Link { href: href.into(), words: vec![words.into()], rel: String::new(), acts: false }) }
    fn loads(path: &str) -> bool { plan(&format!("https://www.example.com{path}"), "Weiterlesen") == Plan::Page }

    #[test]
    fn ordinary_pages_load() {
        for path in ["/", "/wiki/Glas", "/news/Bundestag-beschliesst-neues-Gesetz-zum-Kaufen-und-Loeschen-9312345.html", "/politik/ausland/ein-artikel-a-f1f6b3c2-1111-4222-8333-123456789abc",
            "/item?id=4242", "/thema?page=2&utm_source=start", "/wiki/%C3%96sterreich", "/story/2000000294123/titel-der-geschichte"] { assert!(loads(path), "{path}") }
        assert_eq!(plan("https://www.example.com/a/b", "So kannst du dein altes Handy sicher löschen und verkaufen"), Plan::Page);
    }

    #[test]
    fn nothing_that_acts() {
        for path in ["/logout", "/user/log-out", "/wp-login.php", "/account/signOut", "/cart/add/42", "/warenkorb", "/artikel/42/l%C3%B6schen", "/posts/7/delete", "/deletePost/7", "/vote?id=1&how=up", "/item?id=1&auth=abc",
            "/index.php?title=X&action=edit", "/confirm/abc", "/reset/3f9a8b7c6d5e4f3a2b1c", "/m/f1f6b3c2-1111-4222-8333-123456789abc", "/datei.pdf", "/setup.exe", "/out?url=https%3A%2F%2Fx.com", "/go/https://x.com", "/a?q=https%3A%2F%2Fx.com",
            "/newsletter/unsubscribe", "/?token=1", "/checkout/step1", "/start?p=1#mitte", "/start?p=1"] { assert!(!loads(path), "{path}") }
        for word in ["Abmelden", "Log out", "In den Warenkorb", "Jetzt kaufen", "Delete", "Konto löschen", "Bestätigen"] { assert_eq!(plan("https://www.example.com/x/y", word), Plan::Nothing, "{word}") }
        let link = |rel: &str, acts| Link { href: "https://www.example.com/x".into(), words: vec![], rel: rel.into(), acts };
        assert_eq!(judge("https://www.example.com/", &link("noopener nofollow", false)), Plan::Nothing);
        assert_eq!(judge("https://www.example.com/", &link("", true)), Plan::Nothing);
    }

    #[test]
    fn other_sites_get_a_connection_at_most() {
        assert_eq!(plan("https://orf.at/stories/1", "ORF"), Plan::Connect("orf.at".into()));
        assert_eq!(plan("https://news.example.com/", "News"), Plan::Connect("news.example.com".into()));
        for url in ["http://orf.at/", "https://192.168.0.1/", "https://router/", "https://drucker.local/", "https://a:b@orf.at/", "https://[::1]/", "https://co.uk/", "ftp://orf.at/", "mailto:a@b.at"] { assert_eq!(plan(url, "X"), Plan::Nothing, "{url}") }
    }

    #[test]
    fn strict_pages_are_left_alone() {
        let csp = |d: &str| json!([{"effectiveDirectives": d, "isEnforced": false, "source": "HTTP"}]);
        for open in ["", "img-src 'self'", "script-src 'self' 'unsafe-inline'", "default-src 'none'; script-src 'nonce-x' 'inline-speculation-rules'", "default-src 'self'; script-src-elem 'unsafe-inline'"] { assert!(rules_allowed(&csp(open)), "{open}") }
        for shut in ["script-src 'self'", "default-src 'self'", "script-src 'unsafe-inline' 'nonce-abc'", "script-src 'unsafe-inline' 'strict-dynamic'", "script-src 'unsafe-inline' 'sha256-abc'", "require-trusted-types-for 'script'"] { assert!(!rules_allowed(&csp(shut)), "{shut}") }
        assert!(rules_allowed(&json!([])) && rules_allowed(&Value::Null));
    }
}
