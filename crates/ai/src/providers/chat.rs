//! Chat Completions: OpenRouter, LM Studio und jeder Server, der dieselbe Schnittstelle spricht.
use super::{arguments, error, finish, http::{Endpoint, Sse, is_local}, keys::{self, Key}, nonce, refused, turns};
use crate::{Cancel, Model, Part, Provider, Request, Result, Role};
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};

pub const OPENROUTER: &str = "https://openrouter.ai/api/v1";
const LMSTUDIO: &str = "http://127.0.0.1:1234/v1";

pub struct Chat { server: Endpoint, openrouter: bool }

impl Chat {
    pub fn openrouter(base: &str, key: Key) -> Self {
        let headers = vec![("x-openrouter-title", "Pellucid".to_owned())];
        Self { server: Endpoint { name: "OpenRouter", base: base.into(), headers, key: Some(key) }, openrouter: true }
    }
    pub fn lmstudio(key: Option<Key>) -> Self {
        Self { server: Endpoint { name: "LM Studio", base: LMSTUDIO.into(), headers: Vec::new(), key }, openrouter: false }
    }
    pub fn compatible(base_url: &str, key: Option<Key>) -> Result<Self> {
        let base = normalize(base_url)?;
        Ok(Self { server: Endpoint { name: "Dein Server", base, headers: Vec::new(), key }, openrouter: false })
    }
}

/// Macht aus dem, was Menschen eintippen, eine brauchbare Basisadresse.
pub fn normalize(url: &str) -> Result<String> {
    let url = url.trim().trim_end_matches('/');
    let url = url.strip_suffix("/chat/completions").unwrap_or(url);
    if url.is_empty() {
        return Err(error("other", "Trag in den Einstellungen die Adresse deines Servers ein, zum Beispiel http://localhost:8080/v1."));
    }
    let url = match url.split_once("://") {
        Some(("http" | "https", _)) => url.to_owned(),
        Some(_) => return Err(error("other", "Die Adresse deines Servers muss mit http:// oder https:// beginnen.")),
        None if is_local(url) => format!("http://{url}"),
        None => format!("https://{url}"),
    };
    let bare = url.split_once("://").is_some_and(|(_, rest)| !rest.contains('/'));
    Ok(if bare { url + "/v1" } else { url })
}

fn body(request: &Request) -> Value {
    let mut messages = Vec::new();
    if !request.system.is_empty() { messages.push(json!({"role": "system", "content": request.system})); }
    for (role, parts) in turns(request.messages) {
        let (mut text, mut images, mut calls) = (String::new(), Vec::new(), Vec::new());
        for part in parts {
            match part {
                Part::Text(piece) => {
                    if !text.is_empty() { text.push_str("\n\n"); }
                    text.push_str(piece);
                }
                Part::Image { mime, base64 } => images.push(json!({"type": "image_url", "image_url": {"url": format!("data:{mime};base64,{base64}")}})),
                Part::ToolCall { id, name, args } => calls.push(json!({"id": id, "type": "function", "function": {"name": name, "arguments": args.to_string()}})),
                Part::ToolResult { id, text, error } => messages.push(json!({"role": "tool", "tool_call_id": id, "content": if *error { format!("Fehler: {text}") } else { text.clone() }})),
            }
        }
        if role == Role::Assistant {
            if text.trim().is_empty() && calls.is_empty() { continue }
            let mut message = json!({"role": "assistant", "content": if text.is_empty() { Value::Null } else { json!(text) }});
            if !calls.is_empty() { message["tool_calls"] = json!(calls); }
            messages.push(message);
        } else if !images.is_empty() {
            // Nur mit Bildern als Liste: Viele kleine Server verstehen bei `content` sonst nur Text.
            if !text.trim().is_empty() { images.insert(0, json!({"type": "text", "text": text})); }
            messages.push(json!({"role": "user", "content": images}));
        } else if !text.trim().is_empty() {
            messages.push(json!({"role": "user", "content": text}));
        }
    }
    let mut body = json!({"model": request.model, "messages": messages, "max_tokens": request.max_tokens.max(4096), "stream": true});
    if !request.tools.is_empty() {
        body["tools"] = request.tools.iter()
            .map(|tool| json!({"type": "function", "function": {"name": tool.name, "description": tool.description, "parameters": tool.schema}})).collect();
    }
    body
}

impl Provider for Chat {
    fn stream(&self, request: &Request, cancel: &Cancel, text: &mut dyn FnMut(&str)) -> Result<Vec<Part>> {
        let mut sse = Sse::default();
        let mut answer = String::new();
        // Aufrufe kommen in Stücken, zugeordnet über `index`: Kennung, Name, Argumente.
        let mut calls: BTreeMap<u64, (String, String, String)> = BTreeMap::new();
        let mut stop = String::new();
        let mut take = |data: &str| -> Result<bool> {
            if data == "[DONE]" { return Ok(true) }
            let chunk: Value = serde_json::from_str(data).map_err(|_| self.server.unreadable())?;
            let choice = &chunk["choices"][0];
            let failure = [&chunk["error"], &choice["error"]].into_iter().find(|error| !error.is_null());
            if let Some(failure) = failure {
                let status = failure["code"].as_u64().and_then(|code| u16::try_from(code).ok()).filter(|code| *code >= 400).unwrap_or(500);
                return Err(self.server.status(status, &json!({"error": failure}).to_string()));
            }
            let delta = &choice["delta"];
            if let Some(piece) = delta["content"].as_str().filter(|piece| !piece.is_empty()) {
                answer.push_str(piece);
                text(piece);
            }
            for (place, call) in delta["tool_calls"].as_array().into_iter().flatten().enumerate() {
                let entry = calls.entry(call["index"].as_u64().unwrap_or(place as u64)).or_default();
                if let Some(id) = call["id"].as_str().filter(|id| !id.is_empty()) { entry.0 = id.into(); }
                if let Some(name) = call["function"]["name"].as_str().filter(|name| !name.is_empty()) { entry.1 = name.into(); }
                match &call["function"]["arguments"] {
                    Value::String(piece) => entry.2.push_str(piece),
                    whole @ Value::Object(_) => entry.2 = whole.to_string(),
                    _ => {}
                }
            }
            // OpenRouter schickt nach dem Ende noch einen Verbrauchs-Eintrag, der zählt nicht.
            if let Some(reason) = choice["finish_reason"].as_str().filter(|_| stop.is_empty()) { stop = reason.into(); }
            Ok(false)
        };
        self.server.post("/chat/completions", &body(request), cancel, &mut |line| match sse.line(line) {
            Some(data) => take(&data),
            None => Ok(false),
        })?;
        // Manche Server schließen ohne Leerzeile am Ende.
        if let Some(rest) = sse.line("") { take(&rest)?; }
        match stop.as_str() {
            "" => return Err(self.server.lost()),
            "content_filter" => return Err(refused()),
            "error" => return Err(self.server.status(500, "")),
            _ => {}
        }
        let cut = stop == "length";
        let mut parts = Vec::new();
        for (id, name, raw) in calls.into_values() {
            let args = if cut { json!({}) } else { arguments(&raw)? };
            parts.push(Part::ToolCall { id: if id.is_empty() { format!("call_{}", nonce()) } else { id }, name, args });
        }
        finish(answer, parts, cut)
    }

    fn models(&self) -> Result<Vec<Model>> {
        let list = self.server.get("/models", Duration::from_secs(20))?;
        let models = list["data"].as_array().ok_or_else(|| self.server.unreadable())?;
        Ok(models.iter().filter_map(|model| {
            let id = model["id"].as_str()?;
            // OpenRouter nennt Hunderte; ohne Werkzeuge kann der Assistent nichts mit ihnen anfangen.
            let tools = model["supported_parameters"].as_array().is_none_or(|list| list.iter().any(|name| name == "tools"));
            (tools && !id.contains("embed")).then(|| Model { id: id.into(), name: model["name"].as_str().unwrap_or(id).into() })
        }).collect())
    }

    fn check(&self) -> Result<()> {
        // Die Modellliste von OpenRouter ist öffentlich und sagt nichts über den Schlüssel.
        self.server.get(if self.openrouter { "/key" } else { "/models" }, Duration::from_secs(20)).map(drop)
    }
}

pub fn state_lmstudio(limit: Duration) -> (&'static str, String) {
    if Chat::lmstudio(None).server.get("/models", limit).is_ok() { return ("ready", String::new()); }
    let installed = std::env::var_os("LOCALAPPDATA").is_some_and(|local| std::path::Path::new(&local).join("Programs/LM Studio/LM Studio.exe").exists())
        || std::env::home_dir().is_some_and(|home| home.join(".lmstudio").exists());
    if installed {
        ("offline", "Öffne LM Studio und schalte unter „Developer“ den Server ein.".into())
    } else {
        ("missing", "LM Studio ist nicht installiert. Du bekommst es auf lmstudio.ai.".into())
    }
}

pub fn state_compatible(base_url: &str, limit: Duration) -> (&'static str, String) {
    if base_url.trim().is_empty() { return ("missing", "Trag die Adresse deines Servers ein.".into()); }
    match Chat::compatible(base_url, keys::read("compatible").ok().flatten()).and_then(|chat| chat.server.get("/models", limit)) {
        Ok(_) => ("ready", String::new()),
        Err(error) if error.kind == "auth" => ("no_key", error.message),
        Err(error) => ("offline", error.message),
    }
}
