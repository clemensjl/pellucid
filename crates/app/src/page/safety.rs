//! Wie sicher die Verbindung wirklich ist. `https://` in der Adresse sagt das nicht: Auch die Warnung vor einem
//! falschen Zertifikat und die Seite nach „Trotzdem weiter“ heißen so. Chromium meldet den echten Zustand über DevTools,
//! bei jedem neuen Dokument kurz vor der neuen Adresse und danach bei jeder Änderung.
use serde_json::{Value, json};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{Interface, PCWSTR, Result, w};

use crate::{ai_bridge::devtools, browser::Browser, ipc::Reply, ui_thread, view::text, wide};

/// Was Chromium über die Seite im Tab sagt.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Link {
    /// Noch nichts gemeldet, oder keine Verbindung ins Netz. Gilt nie als sicher.
    #[default]
    Unknown,
    Secure,
    /// Verschlüsselt, aber mit Teilen, die es nicht sind.
    Mixed,
    /// Das Zertifikat ist falsch, zu sehen ist die Warnung davor.
    Warning,
    /// Das Zertifikat ist falsch, und die Seite wurde trotzdem geöffnet.
    Accepted,
}

fn judge(v: &Value) -> Link {
    let v = &v["visibleSecurityState"];
    let issues: Vec<&str> = v["securityStateIssueIds"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let state = v["securityState"].as_str().unwrap_or_default();
    if state == "insecure-broken" || v["certificateSecurityState"]["certificateNetworkError"].as_str().is_some_and(|e| !e.is_empty()) {
        return if issues.contains(&"is-error-page") { Link::Warning } else { Link::Accepted };
    }
    // Zum Beispiel `displayed-mixed-content`, `contained-mixed-form` oder `ran-content-with-cert-error`.
    if issues.iter().any(|i| i.contains("mixed") || i.contains("cert-error")) { return Link::Mixed }
    if state == "secure" { Link::Secure } else { Link::Unknown }
}

/// Unverschlüsseltes HTTP zu diesem PC verlässt ihn nicht.
fn local(rest: &str) -> bool {
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match host.strip_prefix('[') { Some(v6) => v6.split(']').next(), None => host.split(':').next() }.unwrap_or_default();
    host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Für die Oberfläche (docs/ipc.md). Nur `https://` kann sicher sein, und nur, wenn Chromium es sagt.
pub fn name(url: &str, link: Link) -> &'static str {
    if let Some(rest) = url.strip_prefix("http://") { return if local(rest) { "" } else { "open" } }
    if !url.starts_with("https://") { return "" }
    match link { Link::Unknown => "", Link::Secure => "secure", Link::Mixed => "mixed", Link::Warning => "warning", Link::Accepted => "accepted" }
}

pub fn watch(tab: u32, web: &ICoreWebView2) -> Result<()> {
    let mut token = 0;
    unsafe {
        web.GetDevToolsProtocolEventReceiver(w!("Security.visibleSecurityStateChanged"))?.add_DevToolsProtocolEventReceived(&DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let link = judge(&serde_json::from_str(&text(|p| args.ParameterObjectAsJson(p))).unwrap_or_default());
            ui_thread::later(move |b| {
                let Some(t) = b.tab_mut(tab).filter(|t| t.view.is_some()) else { return };
                t.link_told = true;
                if t.link != link { t.link = link; b.emit_tab(tab) }
            });
            Ok(())
        })), &mut token)?;
    }
    devtools(web, "Security.enable", &json!({}), |_| {});
    Ok(())
}

/// Ein neues Dokument ist da. Kam dazu keine Meldung, gilt das Alte nicht weiter: Ein Fenster, das eine Website öffnet,
/// bekommt seine Seite erst nach `watch`, und die alte Sitzung bleibt danach stumm. Eine neue meldet sofort.
pub fn arrived(b: &mut Browser, tab: u32) {
    let Some(t) = b.tab_mut(tab) else { return };
    if t.link_told { return }
    t.link = Link::Unknown;
    let Some(web) = t.view.as_ref().map(|v| v.web.clone()) else { return };
    let read = |r: std::result::Result<String, String>| serde_json::from_str::<Value>(&r.unwrap_or_default()).unwrap_or_default();
    let again = web.clone();
    devtools(&web, "Target.getTargetInfo", &json!({}), move |r| {
        let web = again.cast::<ICoreWebView2_11>();
        devtools(&again, "Target.attachToTarget", &json!({"targetId": read(r)["targetInfo"]["targetId"], "flatten": true}), move |r| {
            let (Ok(web), Some(session)) = (web, read(r)["sessionId"].as_str().map(wide)) else { return };
            let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
            unsafe { _ = web.CallDevToolsProtocolMethodForSession(PCWSTR(session.as_ptr()), w!("Security.enable"), w!("{}"), &done) }
        });
    });
}

/// Nimmt „Trotzdem weiter“ zurück. WebView2 kennt das nur für alle Websites zusammen, darum laden alle betroffenen Tabs neu.
pub fn distrust(b: &mut Browser, tab: u32, reply: Reply) {
    let Some(web) = b.tab(tab).and_then(|t| t.view.as_ref()).and_then(|v| v.web.cast::<ICoreWebView2_14>().ok()) else { return reply.send(Err("err.tab_gone".into())) };
    let handler = ClearServerCertificateErrorActionsCompletedHandler::create(Box::new(move |result| {
        ui_thread::later(move |b| {
            if let Err(e) = result { return reply.send(Err(e.message())) }
            for t in b.tabs.iter().filter(|t| t.link == Link::Accepted) {
                if let Some(v) = &t.view { unsafe { _ = v.web.Reload() } }
            }
            reply.ok();
        });
        Ok(())
    }));
    unsafe { _ = web.ClearServerCertificateErrorActions(&handler) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// So gemeldet von WebView2 für badssl.com und example.com, gekürzt.
    #[test]
    fn only_a_clean_connection_is_secure() {
        let say = |state: &str, error: &str, issues: &[&str]| {
            let mut v = json!({"visibleSecurityState": {"securityState": state, "securityStateIssueIds": issues, "certificateSecurityState": {}}});
            if !error.is_empty() { v["visibleSecurityState"]["certificateSecurityState"]["certificateNetworkError"] = json!(error) }
            name("https://a.example/", judge(&v))
        };
        assert_eq!(say("secure", "", &[]), "secure");
        assert_eq!(say("insecure-broken", "net::ERR_CERT_DATE_INVALID", &["is-error-page"]), "warning");
        assert_eq!(say("insecure-broken", "net::ERR_CERT_DATE_INVALID", &["ran-content-with-cert-error"]), "accepted");
        // Auch wenn der Zustand selbst einmal gut klingt.
        assert_eq!(say("secure", "net::ERR_CERT_AUTHORITY_INVALID", &[]), "accepted");
        assert_eq!(say("secure", "", &["contained-mixed-form"]), "mixed");
        assert_eq!(say("neutral", "", &["displayed-mixed-content"]), "mixed");
        assert_eq!(say("neutral", "", &["scheme-is-not-cryptographic", "is-error-page"]), "");
        assert_eq!(name("https://a.example/", judge(&Value::Null)), "");
    }

    #[test]
    fn the_address_can_only_lower_it() {
        for url in ["http://a.example/", "http://localhost.a.example/", "http://127.0.0.1.a.example/", "http://localhost@a.example/"] { assert_eq!(name(url, Link::Secure), "open", "{url}") }
        for url in ["http://localhost:3000/a", "http://127.0.0.1/", "http://[::1]:80/", "file:///C:/a.html", "view-source:https://a.example/", "pellucid:settings", ""] { assert_eq!(name(url, Link::Secure), "", "{url}") }
    }
}
