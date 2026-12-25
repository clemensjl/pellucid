//! KI einrichten: Schlüssel und Adresse ausprobieren, bevor etwas gespeichert wird.
//! Alles andere rund um die KI liegt in `ai_bridge`.
use pellucid_ai::{Cancel, Message, Part, Provider, Request, Result, Role, providers};
use serde_json::{Value, json};
use std::sync::Arc;

use crate::{background, browser::Browser, ipc::Reply};

/// Aufrufe mit `base_url` sind Proben. `ai.key` braucht die Adresse, an die der Schlüssel gebunden wird.
pub fn handles(cmd: &str, args: &Value) -> bool {
    cmd == "ai.key" || (matches!(cmd, "ai.models" | "ai.test") && args["base_url"].is_string())
}

pub fn command(b: &mut Browser, cmd: &str, args: &Value, reply: Reply) {
    let word = |k: &str| args[k].as_str().unwrap_or_default().to_owned();
    let (cmd, provider, key, model) = (cmd.to_owned(), word("provider"), word("key"), word("model"));
    let base = args["base_url"].as_str().or(b.settings["ai"]["base_url"].as_str()).unwrap_or_default().to_owned();
    background(move || {
        let result = match cmd.as_str() {
            "ai.key" => providers::set_key_for(&provider, &key, &base).map(|_| Value::Null),
            "ai.models" => open(&provider, &base, &key).and_then(|p| p.models()).map(|m| json!(m)),
            _ => open(&provider, &base, &key).and_then(|p| test(&*p, &model)),
        };
        reply.send(result.map_err(|e| e.message));
    });
}

/// In Debug-Builds geht auch das Drehbuch aus `ai_bridge`.
fn open(id: &str, base: &str, key: &str) -> Result<Arc<dyn Provider>> {
    #[cfg(debug_assertions)]
    if id == "compatible" && let Some(file) = base.strip_prefix("http://script.invalid/") { return Ok(Arc::new(pellucid_ai::script::Script::load(file)?)) }
    providers::open_with(id, base, key)
}

/// Eine echte Mini-Anfrage.
fn test(provider: &dyn Provider, model: &str) -> Result<Value> {
    let messages = [Message { role: Role::User, parts: vec![Part::Text("Reply with the single word: ok".into())] }];
    let request = Request { model, system: "You are a connection test.", messages: &messages, tools: &[], max_tokens: 256 };
    provider.stream(&request, &Cancel::default(), &mut |_| {}).map(|_| json!({"ok": true}))
}
