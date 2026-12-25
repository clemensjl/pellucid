//! Anthropic Messages API, https://platform.claude.com/docs/en/api/messages
use super::{arguments, error, finish, http::{Endpoint, Sse}, keys::Key, refused, turns};
use crate::{Cancel, Model, Part, Provider, Request, Result, Role};
use serde_json::{Value, json};
use std::time::Duration;

pub const BASE: &str = "https://api.anthropic.com";
const VERSION: &str = "2026-10-21";
/// Nachdenken zählt bei `max_tokens` mit. Darunter bliebe oft kein Platz für die Antwort.
const MIN_TOKENS: u32 = 8192;

pub struct Anthropic(Endpoint);

impl Anthropic {
    pub fn new(base: &str, key: Key) -> Self {
        Self(Endpoint {
            name: "Anthropic",
            base: base.into(),
            headers: vec![("x-api-key", key.expose().to_owned()), ("anthropic-version", VERSION.into())],
            key: Some(key),
        })
    }
}

fn body(request: &Request) -> Value {
    let messages: Vec<Value> = turns(request.messages).into_iter().map(|(role, parts)| {
        // Werkzeugergebnisse müssen vor allem anderen stehen.
        let (results, rest): (Vec<&Part>, Vec<&Part>) = parts.into_iter().partition(|part| matches!(part, Part::ToolResult { .. }));
        let content: Vec<Value> = results.into_iter().chain(rest).filter_map(block).collect();
        json!({"role": if role == Role::User { "user" } else { "assistant" }, "content": content})
    }).filter(|message| message["content"].as_array().is_some_and(|content| !content.is_empty())).collect();
    let mut body = json!({
        "model": request.model,
        "max_tokens": request.max_tokens.max(MIN_TOKENS),
        "stream": true,
        // Lange Seiten werden in der nächsten Runde aus dem Zwischenspeicher gelesen.
        "cache_control": {"type": "ephemeral"},
        "messages": messages,
    });
    if !request.system.is_empty() { body["system"] = json!(request.system); }
    if !request.tools.is_empty() {
        body["tools"] = request.tools.iter()
            .map(|tool| json!({"name": tool.name, "description": tool.description, "input_schema": tool.schema})).collect();
    }
    body
}

/// Ids anderer Anbieter dürfen Zeichen enthalten, die Anthropic ablehnt.
fn safe_id(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect()
}

fn block(part: &Part) -> Option<Value> {
    Some(match part {
        Part::Text(text) if text.trim().is_empty() => return None,
        Part::Text(text) => json!({"type": "text", "text": text}),
        Part::Image { mime, base64 } => json!({"type": "image", "source": {"type": "base64", "media_type": mime, "data": base64}}),
        Part::ToolCall { id, name, args } => json!({"type": "tool_use", "id": safe_id(id), "name": name, "input": if args.is_object() { args.clone() } else { json!({}) }}),
        Part::ToolResult { id, text, error } => json!({"type": "tool_result", "tool_use_id": safe_id(id), "content": text, "is_error": error}),
    })
}

/// Liest die Ereignisse der Messages API. Auch `claude -p` reicht sie so durch.
#[derive(Default)]
pub struct Events {
    pub text: String,
    call: Option<(String, String, String)>,
    pub calls: Vec<Part>,
    pub stop: String,
    pub done: bool,
}
impl Events {
    pub fn event(&mut self, event: &Value, text: &mut dyn FnMut(&str)) -> Result<()> {
        match event["type"].as_str().unwrap_or_default() {
            "content_block_start" => {
                let block = &event["content_block"];
                if block["type"] == "tool_use" {
                    let field = |name: &str| block[name].as_str().unwrap_or_default().to_owned();
                    self.call = Some((field("id"), field("name"), String::new()));
                } else if block["type"] == "text" && !self.text.is_empty() && !self.text.ends_with('\n') {
                    self.text.push_str("\n\n");
                    text("\n\n");
                }
            }
            "content_block_delta" => {
                let delta = &event["delta"];
                if let Some(piece) = delta["text"].as_str().filter(|_| delta["type"] == "text_delta") {
                    self.text.push_str(piece);
                    text(piece);
                } else if let (Some(piece), Some(call)) = (delta["partial_json"].as_str(), &mut self.call) {
                    call.2.push_str(piece);
                }
            }
            "content_block_stop" => if let Some((id, name, raw)) = self.call.take() {
                // Bei `max_tokens` bricht das JSON mittendrin ab, das meldet dann `finish`.
                let args = arguments(&raw).or_else(|broken| if self.stop == "max_tokens" { Ok(json!({})) } else { Err(broken) })?;
                self.calls.push(Part::ToolCall { id, name, args });
            },
            "message_delta" => if let Some(stop) = event["delta"]["stop_reason"].as_str() { self.stop = stop.into(); },
            "message_stop" => self.done = true,
            _ => {}
        }
        Ok(())
    }
}

impl Provider for Anthropic {
    fn stream(&self, request: &Request, cancel: &Cancel, text: &mut dyn FnMut(&str)) -> Result<Vec<Part>> {
        let (mut sse, mut events) = (Sse::default(), Events::default());
        self.0.post("/v1/messages", &body(request), cancel, &mut |line| {
            let Some(data) = sse.line(line) else { return Ok(false) };
            let event: Value = serde_json::from_str(&data).map_err(|_| self.0.unreadable())?;
            if event["type"] == "error" {
                // Im Strom gibt es keinen Statuscode mehr, nur die Fehlerart.
                let status = match event["error"]["type"].as_str().unwrap_or_default() {
                    "authentication_error" => 401,
                    "billing_error" => 402,
                    "permission_error" => 403,
                    "not_found_error" => 404,
                    "rate_limit_error" => 429,
                    "invalid_request_error" => 400,
                    _ => 529,
                };
                return Err(self.0.status(status, &data));
            }
            events.event(&event, text)?;
            Ok(events.done)
        })?;
        if !events.done { return Err(self.0.lost()); }
        match events.stop.as_str() {
            "refusal" => Err(refused()),
            "schema_enforcement_failed" => Err(super::broken_call()),
            "model_context_window_exceeded" => Err(error("other", "Das Gespräch ist zu lang für dieses Modell. Fang ein neues Gespräch an.")),
            stop => finish(events.text, events.calls, stop == "max_tokens"),
        }
    }

    fn models(&self) -> Result<Vec<Model>> {
        let list = self.0.get("/v1/models?limit=1000", Duration::from_secs(20))?;
        let models = list["data"].as_array().ok_or_else(|| self.0.unreadable())?;
        Ok(models.iter().filter_map(|model| {
            let id = model["id"].as_str()?;
            Some(Model { id: id.into(), name: model["display_name"].as_str().unwrap_or(id).into() })
        }).collect())
    }

    fn check(&self) -> Result<()> { self.0.get("/v1/models?limit=1", Duration::from_secs(20)).map(drop) }
}
