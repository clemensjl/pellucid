//! Seiten, die sich nicht öffnen lassen. Den Hinweis zeichnet die Oberfläche (`ui/pages/failed.js`) auf dem Platz der Webseite,
//! deren View solange verborgen bleibt. Adresse, Zurück und Vor stimmen damit von selbst.
//! Die Warnung vor einem falschen Zertifikat zeigt weiter WebView2, sie hat eigene Knöpfe.
use serde_json::{Value, json};
use std::{cell::Cell, rc::Rc};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{BOOL, Interface, Result};

use super::repost;
use crate::{browser::Browser, ui_thread, view::text, window};

/// Warum es nicht ging, als Kennung für die Oberfläche. `None`: Das geht diese Seite nichts an.
fn reason(why: COREWEBVIEW2_WEB_ERROR_STATUS, code: i32, url: &str) -> Option<&'static str> {
    Some(match why {
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID => return None,
        _ if url.starts_with("file:") => "file",
        _ if code >= 400 => "http",
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => "dns",
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => "offline",
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => "timeout",
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT | COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE => "refused",
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED => "reset",
        COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED => "loop",
        _ => "other",
    })
}

pub fn watch(tab: u32, web: &ICoreWebView2) -> Result<()> {
    let mut token = 0;
    // Nur wenn WebView2 dafür ein eigenes Dokument zeigt, ist die Seite gescheitert. Wer abbricht oder herunterlädt, behält die alte.
    let broken = Rc::new(Cell::new(false));
    let (seen, left) = (broken.clone(), broken.clone());
    unsafe {
        web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, _| { left.set(false); Ok(()) })), &mut token)?;
        web.add_ContentLoading(&ContentLoadingEventHandler::create(Box::new(move |_, args| {
            let mut on = BOOL(0);
            if let Some(a) = args { a.IsErrorPage(&mut on)? }
            let failed = on.as_bool();
            let hidden = broken.replace(failed);
            ui_thread::later(move |b| if failed { hide(b, tab) } else {
                set(b, tab, Value::Null);
                // Auch wenn nie ein Grund feststand, war die View verborgen.
                if hidden { b.arrange() }
            });
            Ok(())
        })), &mut token)?;
        web.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |web, args| {
            let Some(a) = args else { return Ok(()) };
            let (mut ok, mut why, mut code) = (BOOL(1), COREWEBVIEW2_WEB_ERROR_STATUS::default(), 0);
            a.IsSuccess(&mut ok)?;
            a.WebErrorStatus(&mut why)?;
            a.cast::<ICoreWebView2NavigationCompletedEventArgs2>()?.HttpStatusCode(&mut code)?;
            // Abgebrochen, bevor etwas Neues da war: Es bleibt, was vorher da stand, auch eine Fehlerseite.
            if why == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED { return Ok(()) }
            let url = web.map(|w| text(|p| w.Source(p))).unwrap_or_default();
            if !ok.as_bool() && seen.get() {
                let kind = reason(why, code, &url);
                ui_thread::later(move |b| match kind {
                    None => { set(b, tab, Value::Null); b.arrange() }
                    Some("other") => look(b, tab, url),
                    Some(kind) => fail(b, tab, kind, code),
                });
            } else if ok.as_bool() { ui_thread::later(move |b| set(b, tab, Value::Null)) }
            Ok(())
        })), &mut token)
    }
}

/// Bis der Grund feststeht, soll niemand die Fehlerseite von Edge aufblitzen sehen. Abschalten lässt sie sich nicht:
/// Damit verschwände auch die Warnung vor falschen Zertifikaten.
fn hide(b: &Browser, tab: u32) {
    if let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()).filter(|v| v.parent() == b.hwnd) { v.show(false) }
}

/// Eine abgelehnte oder abgerissene Verbindung meldet WebView2 nur als „unbekannt“. Auf seiner verborgenen Fehlerseite steht der Name.
fn look(b: &mut Browser, tab: u32, url: String) {
    let Some(view) = b.tab(tab).and_then(|t| t.view.as_ref()) else { return };
    view.eval("location.protocol === 'chrome-error:' ? document.documentElement.textContent.match(/ERR_[A-Z_]+/)?.[0] ?? '' : null", move |b, answer| {
        // Inzwischen kann dort schon etwas anderes geladen sein.
        let Ok(Some(name)) = serde_json::from_str::<Option<String>>(&answer) else { return b.arrange() };
        if b.tab(tab).is_some_and(|t| same(&t.url, &url)) { fail(b, tab, named(&name), 0) } else { b.arrange() }
    });
}
/// WebView2 nennt bei einem Quelltext nur die Adresse der Seite dahinter.
fn same(tab: &str, view: &str) -> bool { tab.strip_prefix("view-source:").unwrap_or(tab) == view }
fn named(name: &str) -> &'static str {
    match name {
        "ERR_CONNECTION_REFUSED" | "ERR_ADDRESS_UNREACHABLE" | "ERR_CONNECTION_FAILED" => "refused",
        "ERR_CONNECTION_TIMED_OUT" | "ERR_TIMED_OUT" => "timeout",
        "ERR_CONNECTION_RESET" | "ERR_CONNECTION_CLOSED" | "ERR_CONNECTION_ABORTED" | "ERR_EMPTY_RESPONSE" | "ERR_NETWORK_CHANGED" => "reset",
        "ERR_INTERNET_DISCONNECTED" => "offline",
        "ERR_NAME_NOT_RESOLVED" => "dns",
        "ERR_TOO_MANY_REDIRECTS" => "loop",
        // Zurück auf das Ergebnis eines Formulars, von dem es keine Kopie mehr gibt. Gesendet wurde dabei nichts.
        "ERR_CACHE_MISS" => "form",
        _ => "other",
    }
}

fn fail(b: &mut Browser, tab: u32, kind: &str, code: i32) {
    let post = repost::was_form(b, tab);
    set(b, tab, json!({"kind": kind, "code": code, "post": post}));
}
fn set(b: &mut Browser, tab: u32, error: Value) {
    let Some(t) = b.tab_mut(tab).filter(|t| t.view.is_some()) else { return };
    t.open.error.clone_from(&error);
    // Ist schon die nächste Adresse unterwegs, betrifft es nur noch die Seite davor.
    if t.error == error || !error.is_null() && !t.open.at(&t.url) { return }
    let failed = !error.is_null();
    b.patch(tab, |t| t.error = error);
    if !b.visible(tab) { return }
    b.arrange();
    // Die verborgene Seite kann die Tastatur nicht behalten.
    if failed && b.active == tab && window::is_active(b.hwnd) && let Some(ui) = &b.ui { ui.focus() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_failed_page_source_belongs_to_its_tab() {
        assert!(same("view-source:http://a.example/", "http://a.example/"));
        assert!(same("http://a.example/", "http://a.example/"));
        assert!(!same("view-source:http://b.example/", "http://a.example/"));
    }
    #[test]
    fn certificates_keep_their_warning() {
        let web = "https://a.example/";
        assert_eq!(reason(COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED, 0, web), None);
        assert_eq!(reason(COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID, 0, web), None);
        assert_eq!(reason(COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED, 0, web), Some("dns"));
        assert_eq!(reason(COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN, 503, web), Some("http"));
        assert_eq!(reason(COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN, 0, "file:///C:/fehlt.html"), Some("file"));
    }
}
