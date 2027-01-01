//! Verbindet Oberfläche, Speicher und Schild: Vorschläge, Einstellungen, Verlauf, Lesezeichen.
use serde_json::{Value, json};
use std::{sync::LazyLock, time::Duration};

use crate::{background, browser::{Browser, encode}, groups, ipc::Reply, page, private};

pub fn command(b: &mut Browser, cmd: &str, args: &Value, reply: Reply) {
    match cmd {
        "appinfo.diagnostics" => {
            let version = b.env.as_ref().map(|e| crate::view::text(|p| unsafe { e.BrowserVersionString(p) }));
            reply.send(Ok(json!({"version": crate::brand::VERSION, "webview": version, "arch": std::env::consts::ARCH, "safe": crate::safe_mode(), "interrupted": b.interrupted})));
        }
        "settings.reset" if !private::on() => {
            let result = b.store.reset_preferences();
            if let Ok(all) = &result { b.settings_changed(all.clone()); }
            reply.send(result);
        }
        "settings.set" => {
            let result = b.store.set(args["key"].as_str().unwrap_or_default(), args["value"].clone());
            if let Ok(all) = &result {
                b.settings_changed(all.clone());
            }
            reply.send(result);
        }
        "suggest.query" => {
            let (store, text) = (b.store.clone(), args["text"].as_str().unwrap_or_default().to_owned());
            background(move || reply.send(Ok(json!(store.suggest(&text, 8)))));
        }
        "suggest.search" => {
            let text = args["text"].as_str().unwrap_or_default().trim().to_owned();
            // Adressen und Lokales gehen die Suchmaschine nichts an.
            if b.settings["search_suggest"] != true || text.is_empty() || text.contains("://") || text.starts_with("pellucid:") || text.contains(['/', '@', '\\', ':']) || text.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
                return reply.send(Ok(json!([])));
            }
            let search = b.settings["search"].as_str().unwrap_or_default().to_owned();
            background(move || reply.send(Ok(json!(search_suggestions(&search, &text)))));
        }
        "data.clear" => {
            let what: Vec<&str> = args["what"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let (store, history, since) = (b.store.clone(), what.contains(&"history"), args["since"].as_u64().unwrap_or(0));
            if since > 0 && what.contains(&"permissions") { return reply.send(Err("err.no_date".into())) }
            page::clear_data(b, &what, since, move |result| match result {
                // Den Verlauf selbst führt der Speicher.
                Ok(()) if history => background(move || reply.send(store.command("data.clear", &json!({"what": ["history"], "since": since})))),
                result => reply.send(result.map(|_| Value::Null)),
            });
        }
        _ => {
            if cmd == "history.clear" && let Some(since) = args["since"].as_u64() { groups::forget_closed(b, since) }
            let (store, cmd, args) = (b.store.clone(), cmd.to_owned(), args.clone());
            background(move || {
                // Zuerst dorthin, wo es bleibt. Klappt das nicht, soll auch hier nichts Gespeichertes stehen.
                let kept = if cmd == "bookmark.set" { private::share_bookmark(&args) } else { Ok(()) };
                reply.send(kept.and_then(|_| store.command(&cmd, &args)));
            });
        }
    }
}

/// Alle Anbieter antworten im OpenSearch-Format `[eingabe, [vorschlag, …], …]`. Ohne Netz bleibt die Liste leer.
fn search_suggestions(search: &str, text: &str) -> Vec<Value> {
    static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
        ureq::Agent::config_builder()
            // Ecosia antwortet nur Browsern.
            .user_agent("Mozilla/5.0")
            .timeout_global(Some(Duration::from_millis(1500)))
            .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
            .build()
            .into()
    });
    let base = match search {
        "duckduckgo" => "https://duckduckgo.com/ac/?type=list&q=",
        "bing" => "https://api.bing.com/osjson.aspx?query=",
        "brave" => "https://search.brave.com/api/suggest?q=",
        "ecosia" => "https://ac.ecosia.org/autocomplete?type=list&q=",
        "startpage" => "https://www.startpage.com/suggestions?format=opensearch&q=",
        _ => "https://www.google.com/complete/search?client=firefox&ie=utf-8&oe=utf-8&q=",
    };
    let answer = AGENT.get(format!("{base}{}", encode(text))).call().ok().and_then(|mut r| r.body_mut().read_to_string().ok());
    let list: Value = answer.and_then(|a| serde_json::from_str(&a).ok()).unwrap_or_default();
    list[1].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|s| !s.eq_ignore_ascii_case(text)).take(5)
        .map(|s| json!({"kind": "search", "title": s, "url": "", "fill": ""})).collect()
}

#[cfg(test)]
mod tests {
    /// Fragt die echten Dienste: `cargo test -p pellucid -- --ignored --nocapture suggestions`
    #[test]
    #[ignore = "braucht Netz"]
    fn suggestions() {
        for s in ["google", "duckduckgo", "bing", "brave", "ecosia", "startpage"] {
            println!("{s}: {:?}", super::search_suggestions(s, "wetter kla").iter().map(|v| v["title"].to_string()).collect::<Vec<_>>());
        }
    }
}
