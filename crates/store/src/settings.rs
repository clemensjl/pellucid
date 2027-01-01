//! Vorgaben und Prüfung der Einstellungen (docs/ipc.md).
use serde_json::{Map, Value, json};

use crate::Result;

const PROVIDERS: [&str; 9] = [
    "",
    "anthropic",
    "openai",
    "openrouter",
    "compatible",
    "ollama",
    "lmstudio",
    "claude_code",
    "codex",
];

fn defaults() -> Value {
    json!({
        "setup_done": false, "variant": "lite", "language": "auto", "theme": "auto",
        "search": "google", "search_suggest": true, "restore": true, "tint": true,
        "shield": true, "mini_player": true, "sleep_minutes": 30, "bookmark_bar": false, "auto_update": true,
        "preload": true, "save_passwords": true, "turbo": false, "reader": false, "reader_look": {},
        "ui_zoom": 100, "reduce_motion": false, "opaque": false, "tab_sidebar": false,
        "awake_limit": 0, "sleep_exceptions": [],
        "download_dir": "", "download_ask": false,
        "ai": {"provider": "", "model": "", "base_url": "", "commands": [], "selection_bar": true}
    })
}

/// Gespeichertes über die Vorgaben legen. Unbekanntes und Ungültiges fällt weg.
pub fn complete(stored: Option<Value>) -> Value {
    let mut all = defaults();
    if let Some(Value::Object(stored)) = stored {
        for (key, value) in stored {
            if let Ok(value) = check(&key, value) {
                all[key.as_str()] = value;
            }
        }
    }
    all
}

/// Einstellungen für ein privates Fenster. KI und Updates gehören zum normalen, die Tabs von dort haben hier nichts verloren,
/// und was man tippt, geht erst beim Absenden an die Suchmaschine.
pub fn private(stored: Option<Value>) -> Value {
    let mut all = complete(stored);
    for (key, value) in [("setup_done", true), ("restore", false), ("auto_update", false), ("search_suggest", false), ("save_passwords", false)] { all[key] = json!(value) }
    all["variant"] = json!("lite");
    all["ai"] = defaults()["ai"].clone();
    all
}

pub fn check(key: &str, value: Value) -> Result<Value> {
    let one_of = |allowed: &[&str]| value.as_str().is_some_and(|s| allowed.contains(&s));
    let ok = match key {
        "setup_done" | "search_suggest" | "restore" | "tint" | "shield" | "bookmark_bar" | "auto_update" | "mini_player" | "preload" | "save_passwords" | "turbo" | "reader" | "download_ask" => value.is_boolean(),
        "reduce_motion" | "opaque" | "tab_sidebar" => value.is_boolean(),
        "ui_zoom" => value.as_u64().is_some_and(|n| [100, 110, 125, 150, 175, 200].contains(&n)),
        "awake_limit" => value.as_u64().is_some_and(|n| n <= 100),
        "sleep_exceptions" => value.as_array().is_some_and(|hosts| hosts.len() <= 256 && hosts.iter().all(|host|
            text(host, 253).is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"-.:[]".contains(&c))))),
        "variant" => one_of(&["lite", "ai"]),
        "language" => one_of(&["auto", "de", "en"]),
        "theme" => one_of(&["auto", "light", "dark"]),
        "search" => one_of(&[
            "google",
            "duckduckgo",
            "bing",
            "brave",
            "ecosia",
            "startpage",
        ]),
        "sleep_minutes" => value.as_u64().is_some_and(|m| [0, 15, 30, 60].contains(&m)),
        "download_dir" => text(&value, 1000).is_some_and(|d| d.is_empty() || std::path::Path::new(d).is_absolute()),
        "ai" => return ai(value),
        "reader_look" => reader_look(&value),
        _ => return Err(format!("Unbekannte Einstellung: {key}")),
    };
    if ok {
        Ok(value)
    } else {
        Err(format!("err.value\n{key}"))
    }
}

/// Schriftgröße, Breite, Farbe und Stimme im Lesemodus. Was fehlt, bestimmt die Ansicht.
fn reader_look(value: &Value) -> bool {
    value.as_object().is_some_and(|look| look.iter().all(|(key, v)| match key.as_str() {
        "size" => v.as_u64().is_some_and(|n| (14..=32).contains(&n)),
        "width" => v.as_u64().is_some_and(|n| (45..=90).contains(&n)),
        "theme" => v.as_str().is_some_and(|t| ["light", "sepia", "dark"].contains(&t)),
        "voice" => text(v, 200).is_some(),
        "rate" => v.as_f64().is_some_and(|r| (0.5..=2.0).contains(&r)),
        _ => false,
    }))
}

fn text(value: &Value, max: usize) -> Option<&str> {
    value.as_str().filter(|s| s.len() <= max)
}

fn ai(value: Value) -> Result<Value> {
    let bad = |what: &str| format!("err.value\nai.{what}");
    let Value::Object(given) = value else {
        return Err("err.value\nai".into());
    };
    let mut out = defaults()["ai"].clone();
    for (key, value) in given {
        let ok = match key.as_str() {
            "provider" => value.as_str().is_some_and(|p| p.is_empty() || PROVIDERS.contains(&p)),
            "selection_bar" => value.is_boolean(),
            "model" => text(&value, 200).is_some(),
            "base_url" => text(&value, 500).is_some_and(|u| {
                u.is_empty() || u.starts_with("http://") || u.starts_with("https://")
            }),
            "commands" => value
                .as_array()
                .is_some_and(|list| list.len() <= 50 && list.iter().all(command)),
            _ => false,
        };
        if !ok {
            return Err(bad(&key));
        }
        out[key.as_str()] = value;
    }
    Ok(out)
}

/// `{name, prompt}`; der Name wird als `/name` getippt und hat darum keine Leerzeichen.
fn command(value: &Value) -> bool {
    let only = |m: &Map<String, Value>| m.len() == 2;
    value.as_object().is_some_and(only)
        && text(&value["name"], 40)
            .is_some_and(|n| !n.is_empty() && !n.contains(char::is_whitespace))
        && text(&value["prompt"], 4000).is_some_and(|p| !p.trim().is_empty())
}

#[test]
fn accessibility_and_tab_limits() {
    let v = complete(Some(json!({"ui_zoom": 200, "opaque": true, "reduce_motion": true, "awake_limit": 5, "sleep_exceptions": ["example.org", "[::1]"]})));
    assert_eq!(v["ui_zoom"], 200);
    assert_eq!(v["awake_limit"], 5);
    assert_eq!(v["sleep_exceptions"][1], "[::1]");
    assert_eq!(v["opaque"], true);
    assert_eq!(v["tab_sidebar"], false);
    assert_eq!(complete(Some(json!({"tab_sidebar": true})))["tab_sidebar"], true);
    assert_eq!(complete(Some(json!({"tab_sidebar": "yes"})))["tab_sidebar"], false);
    assert_eq!(v["reduce_motion"], true);
    let v = complete(Some(json!({"ui_zoom": 0, "opaque": 1, "reduce_motion": "no", "awake_limit": 101, "sleep_exceptions": ["bad/path"]})));
    assert_eq!(v["ui_zoom"], 100);
    assert_eq!(v["awake_limit"], 0);
    assert_eq!(v["sleep_exceptions"], json!([]));
    assert_eq!(v["opaque"], false);
    assert_eq!(v["reduce_motion"], false);
}
