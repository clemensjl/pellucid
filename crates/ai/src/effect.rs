//! Was ein Klick bewirkt, sieht man nicht am Knopf, sondern an dem, was die Seite danach abschickt.
//! Solange die KI handelt, hält der Browser Anfragen an, die auf dem Server etwas ändern können. Hier steht,
//! welche das sind, wie man sie wiedererkennt und wie sie in der Frage an den Nutzer aussehen.
//!
//! Die Ausnahmen gehen nach Adresse und Inhalt, beides bestimmt die Website. Das ist Absicht: Eine bösartige
//! Website kann auch ohne KI senden, was sie will. Geschützt wird vor Folgen auf ehrlichen Websites, auf denen
//! fremder Text die KI zu einem Klick verleitet hat.
use crate::{Lang, guard::{Site, tidy, weighty_url}};
use serde_json::Value;
use url::Url;

/// Eine angehaltene Anfrage.
#[derive(Debug, Clone, Default)]
pub struct Sent {
    pub method: String,
    pub url: String,
    /// `Content-Type`, kann leer sein.
    pub mime: String,
    /// Anfang des Inhalts.
    pub body: Vec<u8>,
    /// Ist `body` alles?
    pub whole: bool,
}

/// Damit fragt eine Website nur etwas ab. Der letzte Teil der Adresse muss ganz aus READS und FILL bestehen, mit mindestens einem Wort aus READS.
const READS: &str = "search msearch suggest suggestion suggestions autocomplete autosuggest typeahead lookup query queries filter facet facets \
validate validation availability count counts preview find suche suchen vorschlag vorschlaege";
/// Allein sagen sie nichts: `POST /cart/items` legt etwas an, `/tasks/5/complete` erledigt es.
const FILL: &str = "multi all by products product items results complete";
/// Messwerte über Besucher. Ein ganzer Abschnitt der Adresse muss daraus bestehen, "click-and-collect" ist keiner.
const TELEMETRY: &str = "collect analytics telemetry beacon beacons metrics rum pixel pageview pageviews impression impressions envelope jserrors csp heartbeat";
/// Felder, die sagen, was eine Anfrage tut, wenn viele an dieselbe Adresse gehen.
const VERBS: [&str; 13] = ["operationName", "action", "_action", "method", "_method", "op", "operation", "intent", "cmd", "command", "event", "type", "mutation"];
/// Das Gleiche verschlüsselt oder ausgeschrieben. Nur zum Wiedererkennen.
const MARKS: [&str; 4] = ["query", "doc_id", "fb_api_req_friendly_name", "sha256Hash"];

fn words(s: &str) -> Vec<String> { s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect() }
fn listed(list: &str, word: &str) -> bool { list.split_whitespace().any(|w| w == word) }

impl Sent {
    /// Kann diese Anfrage auf dem Server etwas ändern?
    pub fn changes(&self) -> bool {
        let method = self.method.to_ascii_uppercase();
        if matches!(method.as_str(), "GET" | "HEAD" | "OPTIONS") { return false }
        if method != "POST" { return true }
        let mime = self.mime.to_ascii_lowercase();
        if mime.starts_with("text/ping") || mime.contains("csp-report") || mime.contains("reports+json") { return false }
        let Ok(url) = Url::parse(&self.url) else { return true };
        let path: Vec<Vec<String>> = url.path_segments().into_iter().flatten().filter(|s| !s.is_empty()).map(words).collect();
        if path.iter().any(|part| !part.is_empty() && part.iter().all(|w| listed(TELEMETRY, w))) && !weighty_url(&url) { return false }
        let asks = |last: &Vec<String>| last.iter().any(|w| listed(READS, w)) && last.iter().all(|w| listed(READS, w) || listed(FILL, w));
        // Was hinter einem abgeschnittenen Inhalt steht, weiß niemand.
        if self.whole && path.last().is_some_and(asks) && !self.names_a_change(&url) { return false }
        !self.only_asks()
    }

    /// Eine GraphQL-Abfrage ohne `mutation`.
    fn only_asks(&self) -> bool {
        let Some(json) = self.json() else { return false };
        let all: Vec<&Value> = match &json { Value::Array(a) => a.iter().collect(), one => vec![one] };
        !all.is_empty() && all.iter().all(|v| v["query"].as_str().is_some_and(|q| {
            let q = q.trim_start();
            (q.starts_with('{') || q.starts_with("query") || q.starts_with("fragment")) && !words(q).iter().any(|w| w == "mutation" || w == "subscription")
        }))
    }
    /// `POST /search` mit `{"action": "delete"}` ist keine Suche.
    fn names_a_change(&self, url: &Url) -> bool {
        let query = url.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned()));
        self.fields().into_iter().chain(query).any(|(k, v)| VERBS.contains(&k.as_str()) && !words(&v).iter().all(|w| listed(READS, w) || listed(FILL, w)))
    }

    fn json(&self) -> Option<Value> {
        if !self.whole { return None }
        serde_json::from_slice::<Value>(&self.body).ok().filter(|v| v.is_object() || v.is_array())
    }
    fn is_form(&self) -> bool { self.mime.to_ascii_lowercase().starts_with("application/x-www-form-urlencoded") }

    /// Lesbarer Inhalt als Name und Wert. Leer, wenn er sich nicht lesen lässt.
    fn fields(&self) -> Vec<(String, String)> {
        let mut out = vec![];
        if let Some(json) = self.json() { flatten("", &json, &mut out) }
        else if self.is_form() { out.extend(url::form_urlencoded::parse(&self.body).map(|(k, v)| (k.into_owned(), v.into_owned()))) }
        else if self.mime.to_ascii_lowercase().starts_with("multipart/form-data") {
            // Grenze aus der ersten Zeile: Der Kopf kann sie anders schreiben.
            let text = String::from_utf8_lossy(&self.body);
            let mark = text.lines().next().unwrap_or_default().to_owned();
            if mark.len() > 2 {
                for part in text.split(mark.as_str()) {
                    let Some((head, value)) = part.split_once("\r\n\r\n") else { continue };
                    let find = |key: &str| head.split(key).nth(1).and_then(|r| r.split('"').next()).map(str::to_owned);
                    let Some(name) = find(" name=\"") else { continue };
                    let value = find("filename=\"").map(|f| format!("[{f}]")).unwrap_or(value.trim_end_matches("\r\n").into());
                    out.push((name, value));
                }
            }
        }
        out
    }

    /// Woran man gleichartige Anfragen erkennt: Art, Adresse, Felder und das Wort für die Handlung.
    /// `None`, wenn der Inhalt nicht lesbar ist. Dann gleicht keine der anderen.
    pub fn shape(&self) -> Option<String> {
        if !self.whole { return None }
        let url = Url::parse(&self.url).ok()?;
        let mut fields = self.fields();
        if fields.is_empty() && !self.body.is_empty() { return None }
        fields.sort();
        let telling = |k: &str| { let last = k.rsplit('.').next().unwrap_or(k); VERBS.contains(&last) || MARKS.contains(&last) };
        fields.dedup_by(|a, b| a.0 == b.0 && !telling(&a.0));
        let mut s = format!("{} {}{}", self.method, url.origin().ascii_serialization(), url.path());
        // Zahlen sind meist Zähler und Uhrzeiten. Alles andere kann die Handlung nennen: `?rpcids=…`, `?action=…`.
        for (k, v) in url.query_pairs() { s += &if telling(&k) || v.chars().any(char::is_alphabetic) { format!("&{k}={v}") } else { format!("&{k}") } }
        for (k, v) in &fields {
            s += &format!("\n{k}");
            if telling(k) { s += &format!("={v}") }
        }
        Some(s)
    }

    pub fn site(&self) -> Option<Site> { Site::parse(&self.url) }

    /// Für die Frage: was, wohin und mit welchem Inhalt.
    pub fn describe(&self, lang: Lang) -> String {
        let method = self.method.to_ascii_uppercase();
        let what = match method.as_str() {
            "DELETE" => lang.pick("Löschen", "Delete"),
            "PUT" | "PATCH" => lang.pick("Ändern", "Change"),
            _ => lang.pick("Senden", "Send"),
        };
        let mut s = format!("{what} ({method}): {}", tidy(&self.url, 300));
        let fields: Vec<_> = self.fields().into_iter().filter(|(_, v)| !v.trim().is_empty()).collect();
        const MOST: usize = 25;
        for (k, v) in fields.iter().take(MOST) {
            s += &format!("\n{}: {}", tidy(k, 60), if hidden(k) { lang.pick("(verborgen)", "(hidden)").into() } else { tidy(v, 300) });
        }
        if fields.len() > MOST { s += &format!("\n{}", lang.pick("… und weitere Felder", "…and more fields")) }
        if fields.is_empty() && !self.body.is_empty() {
            let text = String::from_utf8_lossy(&self.body);
            let readable = !text.contains('\u{fffd}') && !text.chars().any(|c| c.is_control() && !c.is_whitespace());
            s += "\n";
            s += &if readable { tidy(&text, 600) } else { lang.pick("Der Inhalt ist nicht lesbar.", "The content can’t be displayed.").into() };
        }
        s
    }
}

fn hidden(name: &str) -> bool {
    let name: String = name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    ["passw", "kennwort", "token", "csrf", "xsrf", "secret", "session", "cardnumber", "cvc", "cvv", "nonce", "captcha", "apikey", "signature"].iter().any(|w| name.contains(w))
}

fn flatten(path: &str, value: &Value, out: &mut Vec<(String, String)>) {
    if out.len() > 200 || path.len() > 300 { return }
    let at = |k: &str| if path.is_empty() { k.to_owned() } else { format!("{path}.{k}") };
    match value {
        Value::Object(o) => for (k, v) in o { flatten(&at(k), v, out) },
        Value::Array(a) => for v in a { flatten(path, v, out) },
        Value::String(s) => out.push((path.into(), s.clone())),
        Value::Null => {}
        other => out.push((path.into(), other.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sent(method: &str, url: &str, mime: &str, body: &str) -> Sent { Sent { method: method.into(), url: url.into(), mime: mime.into(), body: body.into(), whole: true } }
    const J: &str = "application/json";
    const F: &str = "application/x-www-form-urlencoded";

    #[test]
    fn reading_and_measuring_pass() {
        for s in [
            sent("GET", "https://a.at/delete", "", ""), sent("POST", "https://a.at/api/search", J, r#"{"q":"rad"}"#), sent("POST", "https://a.at/products/_search", J, "{}"),
            sent("POST", "https://x.algolia.net/1/indexes/*/queries?x=1", F, "{}"), sent("POST", "https://a.at/graphql", J, r#"{"query":"query Hosen { items { id } }"}"#),
            sent("POST", "https://a.at/graphql", J, r#"[{"query":"{ me { name } }"}]"#), sent("POST", "https://www.google-analytics.com/g/collect?v=2", "", ""),
            sent("POST", "https://a.at/x", "text/ping", "PING"), sent("POST", "https://a.at/products/count", J, "{}"), sent("POST", "https://o1.ingest.sentry.io/api/5/envelope/?v=7", "", "{}"),
        ] { assert!(!s.changes(), "{} {}", s.method, s.url) }
    }
    #[test]
    fn changing_is_held() {
        for s in [
            sent("DELETE", "https://a.at/search", "", ""), sent("PUT", "https://a.at/collect", J, "{}"), sent("POST", "https://a.at/api/like/5", "", ""),
            sent("POST", "https://a.at/saved-search", J, "{}"), sent("POST", "https://a.at/search", J, r#"{"action":"delete"}"#), sent("POST", "https://a.at/search/delete", J, "{}"),
            sent("POST", "https://a.at/graphql", J, r#"{"query":"mutation { deleteAll }"}"#), sent("POST", "https://a.at/graphql", J, r#"{"query":"query A { a } mutation B { b }"}"#),
            sent("POST", "https://a.at/graphql", J, r#"{"operationName":"DeleteAccount","extensions":{}}"#), sent("POST", "https://a.at/", F, "name=Max"),
            sent("POST", "https://a.at/cart/items", J, "{}"), sent("POST", "https://a.at/tasks/5/complete", "", ""), sent("POST", "https://a.at/mail/filters", J, "{}"),
            sent("POST", "https://a.at/click-and-collect/order", J, "{}"), sent("POST", "https://a.at/metrics/5/delete", "", ""),
            sent("POST", "https://a.at/search?action=delete", J, "{}"), sent("POST", "https://a.at/find", F, "_method=delete"),
        ] { assert!(s.changes(), "{} {}", s.method, s.url) }
        // Ein abgeschnittener Inhalt gilt nie als reine Abfrage.
        assert!(Sent { whole: false, ..sent("POST", "https://a.at/graphql", J, r#"{"query":"{ a }"}"#) }.changes());
    }
    #[test]
    fn only_the_same_action_looks_the_same() {
        let gql = |op: &str| sent("POST", "https://a.at/graphql", J, &format!(r#"{{"operationName":"{op}","variables":{{"id":1}}}}"#)).shape();
        assert_eq!(gql("Ping"), gql("Ping"));
        assert_ne!(gql("Ping"), gql("DeleteAccount"));
        let beat = |t: u32| sent("POST", "https://a.at/alive", J, &format!(r#"{{"t":{t}}}"#)).shape();
        assert_eq!(beat(1), beat(2));
        let rpc = |id: &str, n: u32| sent("POST", &format!("https://a.at/batchexecute?rpcids={id}&_reqid={n}"), F, "f.req=x").shape();
        assert_eq!(rpc("Ping", 1), rpc("Ping", 2));
        assert_ne!(rpc("Ping", 1), rpc("Delete", 1));
        let rails = |m: &str| sent("POST", "https://a.at/posts/5", F, &format!("_method={m}")).shape();
        assert_ne!(rails("patch"), rails("delete"));
        assert_eq!(Sent { whole: false, ..sent("POST", "https://a.at/x", F, "a=1") }.shape(), None);
        assert_eq!(sent("POST", "https://a.at/rpc", "application/x-protobuf", "\u{1}x").shape(), None);
    }
    #[test]
    fn the_question_says_what_happens() {
        let s = sent("POST", "https://a.at/msg", J, r#"{"to":"paul@x.at","body":{"text":"Hallo"},"csrfToken":"abc"}"#);
        assert_eq!(s.describe(Lang::De), "Senden (POST): https://a.at/msg\nbody.text: Hallo\ncsrfToken: (verborgen)\nto: paul@x.at");
        let form = "--b\r\nContent-Disposition: form-data; name=\"titel\"\r\n\r\nUrlaub\r\n--b\r\nContent-Disposition: form-data; name=\"bild\"; filename=\"a.png\"\r\n\r\n\u{0}\r\n--b--";
        assert!(sent("POST", "https://a.at/", "multipart/form-data; boundary=b", form).describe(Lang::En).ends_with("titel: Urlaub\nbild: [a.png]"));
        assert!(sent("DELETE", "https://a.at/konto/5", "", "").describe(Lang::De).starts_with("Löschen (DELETE)"));
    }
}
