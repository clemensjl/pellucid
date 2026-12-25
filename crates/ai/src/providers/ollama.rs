//! Ollama über die eigene Schnittstelle `/api/chat`, https://docs.ollama.com/api/chat
//! Nicht über `/v1`: Dort lässt sich `num_ctx` nicht setzen, und mit der Voreinstellung
//! (4096 Token auf kleinen Grafikkarten) schneidet Ollama lange Seiten stillschweigend ab.
use super::{error, finish, http::Endpoint, nonce, process, turns};
use crate::{Cancel, Model, Part, Provider, Request, Result, Role};
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};

pub struct Ollama(Endpoint);

/// Adresse wie beim Programm `ollama` selbst: `OLLAMA_HOST`, sonst dieser Rechner.
pub fn address() -> String { parse_host(&std::env::var("OLLAMA_HOST").unwrap_or_default()) }

pub fn parse_host(host: &str) -> String {
    let host = host.trim().trim_matches('"').trim_end_matches('/');
    let (scheme, rest) = host.split_once("://").unwrap_or(("http", host));
    let (name, port) = match rest.rsplit_once(':') {
        Some((name, port)) if port.parse::<u16>().is_ok() => (name, port),
        _ => (rest, if scheme == "https" { "443" } else { "11434" }),
    };
    // 0.0.0.0 heißt beim Server „auf allen Netzen lauschen“, verbinden kann man sich damit nicht.
    let name = if matches!(name, "" | "0.0.0.0" | "[::]") { "127.0.0.1" } else { name };
    format!("{scheme}://{name}:{port}")
}

impl Ollama {
    pub fn new(base: &str) -> Self {
        Self(Endpoint { name: "Ollama", base: base.into(), headers: Vec::new(), key: None })
    }
}

fn body(request: &Request) -> Value {
    let mut messages = Vec::new();
    if !request.system.is_empty() { messages.push(json!({"role": "system", "content": request.system})); }
    // Ollama ordnet Ergebnisse über den Namen des Werkzeugs zu, der Vertrag über die Kennung.
    let mut names: HashMap<&str, &str> = HashMap::new();
    for (role, parts) in turns(request.messages) {
        let (mut text, mut images, mut calls) = (String::new(), Vec::new(), Vec::new());
        for part in parts {
            match part {
                Part::Text(piece) => {
                    if !text.is_empty() { text.push_str("\n\n"); }
                    text.push_str(piece);
                }
                Part::Image { base64, .. } => images.push(json!(base64)),
                Part::ToolCall { id, name, args } => {
                    names.insert(id, name);
                    calls.push(json!({"function": {"name": name, "arguments": args}}));
                }
                Part::ToolResult { id, text, error } => messages.push(json!({
                    "role": "tool",
                    "tool_name": names.get(id.as_str()).copied().unwrap_or_default(),
                    "content": if *error { format!("Fehler: {text}") } else { text.clone() },
                })),
            }
        }
        if text.trim().is_empty() && images.is_empty() && calls.is_empty() { continue }
        let mut message = json!({"role": if role == Role::User { "user" } else { "assistant" }, "content": text});
        if !images.is_empty() { message["images"] = json!(images); }
        if !calls.is_empty() { message["tool_calls"] = json!(calls); }
        messages.push(message);
    }
    let answer = request.max_tokens.max(4096);
    // Kein `think: false`: Reine Denkmodelle (qwen3:4b) schreiben ihre Gedanken dann in die Antwort.
    let mut body = json!({"model": request.model, "messages": messages, "stream": true});
    if !request.tools.is_empty() {
        body["tools"] = request.tools.iter()
            .map(|tool| json!({"type": "function", "function": {"name": tool.name, "description": tool.description, "parameters": tool.schema}})).collect();
    }
    body["options"] = json!({"num_predict": answer, "num_ctx": context(request, &body, answer)});
    body
}

/// Kontextgröße in Stufen, denn bei jeder Änderung lädt Ollama das Modell neu.
/// Grob drei Zeichen je Token, Bilder pauschal.
fn context(request: &Request, body: &Value, answer: u32) -> u32 {
    let parts = || request.messages.iter().flat_map(|message| &message.parts);
    let pictures: usize = parts().map(|part| if let Part::Image { base64, .. } = part { base64.len() } else { 0 }).sum();
    let count = parts().filter(|part| matches!(part, Part::Image { .. })).count();
    let need = body.to_string().len().saturating_sub(pictures) / 3 + count * 1500 + answer as usize;
    [8192, 16384, 32768, 65536].into_iter().find(|size| *size as usize >= need).unwrap_or(131_072)
}

impl Provider for Ollama {
    fn stream(&self, request: &Request, cancel: &Cancel, text: &mut dyn FnMut(&str)) -> Result<Vec<Part>> {
        let (mut answer, mut calls, mut stop) = (String::new(), Vec::new(), None);
        self.0.post("/api/chat", &body(request), cancel, &mut |line| {
            if line.trim().is_empty() { return Ok(false) }
            let chunk: Value = serde_json::from_str(line).map_err(|_| self.0.unreadable())?;
            if !chunk["error"].is_null() { return Err(self.0.status(400, line)); }
            let message = &chunk["message"];
            if let Some(piece) = message["content"].as_str().filter(|piece| !piece.is_empty()) {
                answer.push_str(piece);
                text(piece);
            }
            for call in message["tool_calls"].as_array().into_iter().flatten() {
                let function = &call["function"];
                calls.push(Part::ToolCall {
                    id: format!("call_{}", nonce()),
                    name: function["name"].as_str().unwrap_or_default().into(),
                    args: if function["arguments"].is_object() { function["arguments"].clone() } else { json!({}) },
                });
            }
            if chunk["done"] == true { stop = Some(chunk["done_reason"].as_str().unwrap_or_default().to_owned()); }
            Ok(stop.is_some())
        }).map_err(|failure| {
            if failure.message.contains("does not support tools") {
                error("other", "Dieses Modell kann keine Werkzeuge bedienen. Nimm ein anderes, zum Beispiel qwen3.")
            } else { failure }
        })?;
        let Some(stop) = stop else { return Err(self.0.lost()) };
        finish(answer, calls, stop == "length")
    }

    fn models(&self) -> Result<Vec<Model>> {
        let list = self.0.get("/api/tags", Duration::from_secs(10))?;
        let models = list["models"].as_array().ok_or_else(|| self.0.unreadable())?;
        Ok(models.iter().filter_map(|model| model["name"].as_str()).filter(|name| !name.contains("embed"))
            .map(|name| Model { id: name.into(), name: name.trim_end_matches(":latest").into() }).collect())
    }

    fn check(&self) -> Result<()> { self.0.get("/api/version", Duration::from_secs(10)).map(drop) }
}

pub fn state(limit: Duration) -> (&'static str, String) {
    let ollama = Ollama::new(&address());
    match ollama.0.get("/api/tags", limit) {
        Ok(list) if list["models"].as_array().is_some_and(Vec::is_empty) => ("ready", "Noch kein Modell geladen. Hol dir eines mit „ollama pull qwen3“.".into()),
        Ok(_) => ("ready", String::new()),
        Err(_) if process::find("ollama").is_some() => ("offline", "Ollama ist installiert, läuft aber nicht. Starte es über das Startmenü.".into()),
        Err(_) => ("missing", "Ollama ist nicht installiert. Du bekommst es auf ollama.com.".into()),
    }
}
