//! Wie sicher die Verbindung wirklich ist. `https://` in der Adresse sagt das nicht: Auch die Warnung vor einem
//! falschen Zertifikat und die Seite nach „Trotzdem weiter“ heißen so. Chromium meldet den echten Zustand über DevTools,
//! bei jedem neuen Dokument kurz vor der neuen Adresse und danach bei jeder Änderung.
use serde_json::{Value, json};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{Interface, PCWSTR, Result, w};

use crate::{ai_bridge::devtools, browser::Browser, pdf, ui_thread, view::text, wide};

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

pub const BLANK: &str = "about:blank";

/// Die Seite, die im Tab wirklich zu sehen ist. Ihre Adresse und ihr Zustand stehen nur hier und wechseln nur zusammen.
#[derive(Default)]
pub struct Open {
    url: String,
    link: Link,
    load: Load,
    /// Gemeldet, während eine neue Seite unterwegs ist: gehört ihr, sobald sie da ist, sonst der alten.
    next: Option<Link>,
    /// `Tab::error` dieser Seite. Wer die nächste abbricht, sieht sie wieder.
    pub error: Value,
    /// Als Pellucid zuletzt eine Adresse abschickte, war schon eine andere unterwegs.
    over: bool,
    /// Wohin ein Fenster soll, das eine Website geöffnet hat, solange dort noch kein Dokument ist. Nur zum Merken, nie zum Anzeigen:
    /// Bis dahin gehört das leere Fenster der Website, die es geöffnet hat, und sie kann hineinschreiben.
    aim: String,
}
#[derive(Clone, Copy, Default, PartialEq)]
enum Load {
    #[default]
    Idle,
    /// Pellucid hat eine Adresse abgeschickt, WebView2 hat noch nicht damit begonnen. Was jetzt ankommt, gehört zur Seite davor.
    Sent,
    Started(u64),
    /// Ihr Dokument ist da und lädt noch.
    Here(u64),
}
impl Open {
    /// Für die Oberfläche. Steht oben schon die nächste Adresse, ist über sie noch nichts bekannt.
    pub fn safety(&self, url: &str) -> &'static str { if self.at(url) { name(url, self.link) } else { "" } }
    pub fn at(&self, url: &str) -> bool { self.url == url }
    /// Ein Fenster, das eine Website öffnet. Zu sehen ist eine leere Seite, auch wenn sie `aim` nie erreicht.
    pub fn window(aim: &str) -> Open {
        // Nur eine Website lässt sich später noch einmal öffnen.
        let aim = if aim.starts_with("http://") || aim.starts_with("https://") { aim.into() } else { String::new() };
        Open { url: BLANK.into(), aim, ..Default::default() }
    }
    /// Was ein Tab nach dem Neustart oder Wiederöffnen laden soll.
    pub fn goal<'a>(&'a self, url: &'a str) -> &'a str { if url == BLANK && !self.aim.is_empty() { &self.aim } else { url } }
    pub fn leaving(&mut self) {
        (self.over, self.load) = (self.under_way(), Load::Sent);
        self.aim.clear();
    }
    /// Eine Seite ist unterwegs, ihr Dokument noch nicht da. Skripte hält WebView2 dann zurück und führt sie erst in ihr aus.
    pub fn under_way(&self) -> bool { match self.load { Load::Sent => self.over, Load::Started(_) => true, Load::Idle | Load::Here(_) => false } }
    pub fn started(&mut self, load: u64) { (self.load, self.next) = (Load::Started(load), None) }
    /// Dieselbe Seite heißt jetzt so, etwa ein gespeichertes PDF.
    pub fn is(&mut self, url: &str) { *self = Open { url: url.into(), load: self.load, ..Default::default() } }

    fn told(&mut self, link: Link) {
        if matches!(self.load, Load::Started(_)) { self.next = Some(link) } else { self.link = link }
    }
    /// Das neue Dokument ist da. `true`: Dazu kam keine Meldung, also nachfragen.
    fn came(&mut self) -> bool {
        if let Load::Started(load) = self.load { self.load = Load::Here(load) }
        self.error = Value::Null;
        self.aim.clear();
        let told = self.next.take();
        self.link = told.unwrap_or_default();
        told.is_none()
    }
    /// Die Ansicht meldet eine Adresse. Setzt auch die im Tab, außer dort steht schon eine, die noch kommt.
    fn arrived(&mut self, shown: &mut String, url: String, fresh: bool) -> bool {
        let ahead = *shown != self.url && !self.url.is_empty() && if fresh { self.load == Load::Sent } else { matches!(self.load, Load::Sent | Load::Started(_)) };
        let ask = fresh && self.came();
        // WebView2 meldet die Adresse einer Quelltextansicht ohne den Vorsatz.
        self.url = if !ahead && shown.strip_prefix("view-source:") == Some(&url) { shown.clone() } else { url };
        if !ahead { shown.clone_from(&self.url) }
        ask
    }
    /// Das Laden ist zu Ende. `false`: ohne neue Seite, etwa nach Abbruch, Download oder einer leeren Antwort.
    fn ended(&mut self, load: u64) -> bool {
        match self.load {
            Load::Here(l) if l == load => { self.load = Load::Idle; true }
            Load::Started(l) if l == load => {
                self.load = Load::Idle;
                self.aim.clear();
                if let Some(link) = self.next.take() { self.link = link }
                false
            }
            // Ein älteres Laden, das die nächste Adresse abgelöst hat. Oder nur ein Sprung in der Seite.
            _ => self.load == Load::Idle,
        }
    }
}

/// Unverschlüsseltes HTTP zu diesem PC verlässt ihn nicht.
pub fn local(rest: &str) -> bool {
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match host.strip_prefix('[') { Some(v6) => v6.split(']').next(), None => host.split(':').next() }.unwrap_or_default();
    host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Kennung für die Oberfläche (docs/ipc.md). Nur `https://` kann sicher sein, und nur, wenn Chromium es sagt.
fn name(url: &str, link: Link) -> &'static str {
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
                let before = t.open.link;
                t.open.told(link);
                if t.open.link != before { b.emit_tab(tab) }
            });
            Ok(())
        })), &mut token)?;
    }
    devtools(web, "Security.enable", &json!({}), |_| {});
    Ok(())
}

/// `SourceChanged`: Adresse und Zustand der offenen Seite wechseln zusammen.
pub fn arrived(b: &mut Browser, tab: u32, url: String, fresh: bool) {
    let Some(t) = b.tab_mut(tab).filter(|t| t.view.is_some()) else { return };
    let quiet = t.open.arrived(&mut t.url, url, fresh);
    b.emit_tab(tab);
    if quiet { ask(b, tab) }
}
/// Ein neues Dokument lädt, ohne dass `SourceChanged` es gemeldet hat.
pub fn unannounced(b: &Browser, tab: u32, load: u64) -> bool { b.tab(tab).is_some_and(|t| t.open.load == Load::Started(load) && !t.open.url.is_empty()) }
/// `NavigationCompleted`. Kam keine neue Seite, steht oben wieder die alte. `false`: Inzwischen ist schon die nächste Adresse abgeschickt.
pub fn ended(b: &mut Browser, tab: u32, load: u64) -> bool {
    let Some(t) = b.tab_mut(tab) else { return false };
    let before = t.open.load;
    let came = t.open.ended(load);
    if !came && t.open.load != before && !pdf::coming(b, tab) { stays(b, tab) }
    // Im Zweifel noch einmal fragen, statt die Warnung wegzulassen.
    else if b.tab(tab).is_some_and(|t| t.open.link == Link::Unknown && t.open.url.starts_with("https:")) { ask(b, tab) }
    before != Load::Sent
}
/// Die alte Seite bleibt offen, also gehört auch ihre Adresse wieder nach oben.
pub fn stays(b: &mut Browser, tab: u32) {
    let Some(t) = b.tab_mut(tab).filter(|t| t.view.is_some() && !t.open.url.is_empty()) else { return };
    t.open.load = Load::Idle;
    if t.url != t.open.url {
        t.url.clone_from(&t.open.url);
        t.moves += 1;
    }
    if t.error != t.open.error {
        t.error.clone_from(&t.open.error);
        b.arrange();
    }
    b.save_soon();
    b.emit_tab(tab);
    // Nach einem Abbruch beschreibt die letzte Meldung manchmal noch die Seite, die nicht kam.
    ask(b, tab);
}

/// Fragt nach dem Zustand der offenen Seite. Nötig, wenn zu einem neuen Dokument keine Meldung kam:
/// Ein Fenster, das eine Website öffnet, bekommt seine Seite erst nach `watch`,
/// und die alte Sitzung bleibt danach stumm. Eine neue meldet sofort.
fn ask(b: &Browser, tab: u32) {
    let Some(web) = b.tab(tab).and_then(|t| t.view.as_ref()).map(|v| v.web.clone()) else { return };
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

    const OLD: &str = "https://old.example/";
    const NEW: &str = "https://new.example/";
    /// Ein Tab, in dem OLD sicher offen ist.
    fn old() -> (String, Open) {
        let (mut url, mut o) = (OLD.to_owned(), Open::default());
        o.leaving();
        o.started(1);
        o.told(Link::Secure);
        assert!(!o.arrived(&mut url, OLD.into(), true));
        assert!(o.ended(1));
        assert_eq!(o.safety(&url), "secure");
        (url, o)
    }
    fn send(url: &mut String, o: &mut Open, to: &str) { *url = to.into(); o.leaving() }

    /// example.com öffnet ein Fenster zu einer Adresse, die nicht antwortet, und schreibt selbst hinein.
    #[test]
    fn a_window_never_claims_an_address_it_has_not_reached() {
        let open = || { let mut o = Open::window(NEW); o.started(1); (BLANK.to_owned(), o) };
        // Hineinschreiben bricht das Laden ab. Oben bleibt die leere Seite, auch wenn die Website danach ihre Adresse ändert.
        let (mut url, mut o) = open();
        assert_eq!((o.goal(&url), o.safety(&url)), (NEW, ""));
        assert!(!o.ended(1) && o.at(&url));
        assert_eq!((url.as_str(), o.goal(&url)), (BLANK, BLANK));
        o.arrived(&mut url, OLD.into(), false);
        assert_eq!(url, OLD);
        // Kommt die Seite, steht sie da.
        let (mut url, mut o) = open();
        o.told(Link::Secure);
        o.arrived(&mut url, NEW.into(), true);
        assert_eq!((url.as_str(), o.safety(&url), o.goal(&url)), (NEW, "secure", NEW));
        // Jemand tippt etwas anderes, das auch nicht kommt.
        let (mut url, mut o) = open();
        send(&mut url, &mut o, OLD);
        o.started(2);
        assert!(!o.ended(2) && !o.at(&url));
        assert_eq!((o.url.as_str(), o.goal(BLANK)), (BLANK, BLANK));
    }
    /// PDF, tote Adresse, dasselbe PDF: Ein Skript liefe erst in der übernächsten Seite.
    #[test]
    fn an_address_over_a_pending_one_is_known() {
        let (mut url, mut o) = old();
        send(&mut url, &mut o, NEW);
        assert!(!o.under_way());
        o.started(2);
        assert!(o.under_way());
        send(&mut url, &mut o, OLD);
        assert!(o.under_way());
        // Auch wenn das Ende der abgelösten dazwischen kommt.
        assert!(!o.ended(2) && o.under_way());
        o.started(3);
        o.arrived(&mut url, OLD.into(), true);
        assert!(o.ended(3) && !o.under_way());
        send(&mut url, &mut o, NEW);
        assert!(!o.under_way());
    }
    #[test]
    fn a_page_that_is_not_there_yet_has_no_lock() {
        let (mut url, mut o) = old();
        send(&mut url, &mut o, NEW);
        assert_eq!(o.safety(&url), "");
        o.started(2);
        // Die alte Seite meldet noch etwas, danach die neue, kurz vor ihrer Adresse.
        o.told(Link::Secure);
        assert_eq!(o.safety(&url), "");
        o.told(Link::Warning);
        assert_eq!((o.safety(&url), o.safety(OLD)), ("", "secure"));
        assert!(!o.arrived(&mut url, NEW.into(), true));
        assert_eq!((url.as_str(), o.safety(&url)), (NEW, "warning"));
        // Ab jetzt gilt jede Meldung sofort, auch vor dem Ende des Ladens.
        o.told(Link::Mixed);
        assert_eq!(o.safety(&url), "mixed");
        // http bekommt sein „Nicht sicher“ auch erst, wenn es da ist.
        send(&mut url, &mut o, "http://new.example/");
        assert_eq!(o.safety(&url), "");
    }

    #[test]
    fn without_a_new_page_the_old_one_stays() {
        let (mut url, mut o) = old();
        send(&mut url, &mut o, NEW);
        o.started(2);
        o.told(Link::Mixed);
        assert!(!o.ended(2));
        assert_eq!((o.url.as_str(), o.safety(OLD)), (OLD, "mixed"));
        // Ein Link: Oben steht bis zuletzt die offene Seite mit ihrem eigenen Zustand.
        let (mut url, mut o) = old();
        o.started(2);
        o.told(Link::Accepted);
        assert_eq!((url.as_str(), o.safety(&url)), (OLD, "secure"));
        assert!(!o.arrived(&mut url, NEW.into(), true));
        assert_eq!((url.as_str(), o.safety(&url)), (NEW, "accepted"));
    }

    #[test]
    fn late_news_belongs_to_the_page_before() {
        let (mut url, mut o) = old();
        o.started(2);
        send(&mut url, &mut o, "https://third.example/");
        // NEW kommt noch an und endet, als oben schon die dritte Adresse steht.
        assert!(o.arrived(&mut url, NEW.into(), true));
        o.told(Link::Secure);
        assert!(!o.ended(2));
        assert_eq!((url.as_str(), o.safety(&url), o.safety(NEW)), ("https://third.example/", "", "secure"));
        o.started(3);
        // Eine Seite, die ihre Adresse selbst ändert, während die nächste lädt.
        assert!(!o.arrived(&mut url, "https://new.example/#a".into(), false));
        assert_eq!((url.as_str(), o.safety(&url)), ("https://third.example/", ""));
        o.told(Link::Secure);
        assert!(!o.arrived(&mut url, "https://third.example/home".into(), true));
        assert_eq!((url.as_str(), o.safety(&url)), ("https://third.example/home", "secure"));
    }

    #[test]
    fn a_new_page_without_news_is_unknown() {
        let (mut url, mut o) = old();
        o.started(2);
        assert!(o.arrived(&mut url, NEW.into(), true));
        assert_eq!(o.safety(&url), "");
        // Quelltext behält seinen Vorsatz und hat nie ein Schloss.
        send(&mut url, &mut o, "view-source:https://new.example/");
        o.started(3);
        o.told(Link::Secure);
        o.arrived(&mut url, NEW.into(), true);
        assert_eq!((url.as_str(), o.safety(&url)), ("view-source:https://new.example/", ""));
    }
}
