//! OpenAI Responses API, https://developers.openai.com/api/reference/resources/responses
use super::{arguments, error, finish, http::{Endpoint, Sse}, keys::Key, refused, turns};
use crate::{Cancel, Model, Part, Provider, Request, Result, Role};
use serde_json::{Value, json};
use std::time::Duration;

pub const BASE: &str = "https://api.openai.com/v1";
/// Nachdenken zählt mit; OpenAI rät zu reichlich Luft.
const MIN_TOKENS: u32 = 16384;

/// Über das ChatGPT-Abo nimmt OpenAI Werkzeuge nur gebündelt an.
const BUNDLE: &str = "pellucid";

/// `plan`: über das ChatGPT-Abo statt über einen API-Schlüssel, siehe `chatgpt.rs`.
pub struct OpenAi { server: Endpoint, plan: bool }

impl OpenAi {
    pub fn new(base: &str, key: Key) -> Self {
        Self { server: Endpoint { name: "OpenAI", base: base.into(), headers: Vec::new(), key: Some(key) }, plan: false }
    }
    pub fn plan(base: &str, token: Key) -> Self {
        Self { server: Endpoint { name: "ChatGPT", base: base.into(), headers: Vec::new(), key: Some(token) }, plan: true }
    }
}

fn body(request: &Request, plan: bool) -> Value {
    let mut input = Vec::new();
    for (role, parts) in turns(request.messages) {
        let mut content = Vec::new();
        for part in parts {
            match part {
                Part::Text(text) if text.trim().is_empty() => {}
                Part::Text(text) if role == Role::User => content.push(json!({"type": "input_text", "text": text})),
                Part::Text(text) => input.push(json!({"role": "assistant", "content": [{"type": "output_text", "text": text}]})),
                Part::Image { mime, base64 } => content.push(json!({"type": "input_image", "detail": "auto", "image_url": format!("data:{mime};base64,{base64}")})),
                Part::ToolCall { id, name, args } => {
                    let mut call = json!({"type": "function_call", "call_id": id, "name": name, "arguments": args.to_string()});
                    if plan { call["namespace"] = json!(BUNDLE); }
                    input.push(call);
                }
                Part::ToolResult { id, text, error } => input.push(json!({"type": "function_call_output", "call_id": id, "output": if *error { format!("Fehler: {text}") } else { text.clone() }})),
            }
        }
        if !content.is_empty() { input.push(json!({"role": "user", "content": content})); }
    }
    let mut body = json!({
        "model": request.model,
        "input": input,
        "stream": true,
        // Seiteninhalte bleiben nicht im OpenAI-Konto gespeichert.
        "store": false,
    });
    // Das Abo kennt keine Längengrenze und lehnt das Feld ab.
    if !plan { body["max_output_tokens"] = json!(request.max_tokens.max(MIN_TOKENS)); }
    if !request.system.is_empty() { body["instructions"] = json!(request.system); }
    if !request.tools.is_empty() {
        body["tools"] = request.tools.iter()
            .map(|tool| json!({"type": "function", "name": tool.name, "description": tool.description, "parameters": tool.schema, "strict": false})).collect();
        if plan { body["tools"] = json!([{"type": "namespace", "name": BUNDLE, "description": "Werkzeuge des Browsers Pellucid.", "tools": body["tools"]}]); }
    }
    body
}

/// Modelle, mit denen man über diese Schnittstelle schreiben kann. Die Liste von OpenAI nennt auch Bild- und Tonmodelle.
fn can_chat(id: &str) -> bool {
    let reasoning = id.strip_prefix('o').is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    (id.starts_with("gpt-") || id.starts_with("chat") || reasoning)
        && !["audio", "realtime", "image", "tts", "transcribe", "instruct", "search", "live", "translate", "gpt-3.5"].iter().any(|word| id.contains(word))
}

impl Provider for OpenAi {
    fn stream(&self, request: &Request, cancel: &Cancel, text: &mut dyn FnMut(&str)) -> Result<Vec<Part>> {
        let mut sse = Sse::default();
        let (mut answer, mut calls) = (String::new(), Vec::new());
        let (mut done, mut cut, mut no) = (false, false, false);
        self.server.post("/responses", &body(request, self.plan), cancel, &mut |line| {
            let Some(data) = sse.line(line) else { return Ok(false) };
            if data == "[DONE]" { return Ok(true) }
            let event: Value = serde_json::from_str(&data).map_err(|_| self.server.unreadable())?;
            match event["type"].as_str().unwrap_or_default() {
                "response.output_text.delta" => if let Some(piece) = event["delta"].as_str() {
                    answer.push_str(piece);
                    text(piece);
                },
                "response.refusal.delta" => no = true,
                "response.output_item.done" if event["item"]["type"] == "function_call" => {
                    let item = &event["item"];
                    let field = |name: &str| item[name].as_str().unwrap_or_default();
                    if item["status"] == "incomplete" { cut = true; return Ok(false) }
                    calls.push(Part::ToolCall { id: field("call_id").into(), name: field("name").into(), args: arguments(field("arguments"))? });
                }
                "response.completed" => { done = true; return Ok(true) }
                "response.incomplete" => {
                    match event["response"]["incomplete_details"]["reason"].as_str() {
                        Some("content_filter") => no = true,
                        _ => cut = true,
                    }
                    done = true;
                    return Ok(true);
                }
                "response.failed" => return Err(self.failure(&event["response"]["error"])),
                // Je nach Stelle steht der Fehler direkt im Ereignis oder unter `error`.
                "error" => return Err(self.failure(if event["error"].is_object() { &event["error"] } else { &event })),
                _ => {}
            }
            Ok(false)
        })?;
        if !done { return Err(self.server.lost()); }
        if no { return Err(refused()); }
        finish(answer, calls, cut)
    }

    fn models(&self) -> Result<Vec<Model>> {
        let list = self.server.get("/models", Duration::from_secs(20))?;
        if self.plan {
            let models = list["models"].as_array().ok_or_else(|| self.server.unreadable())?;
            return Ok(models.iter().filter(|model| model["visibility"] == "list").filter_map(|model| {
                let id = model["slug"].as_str()?;
                Some(Model { id: id.into(), name: model["display_name"].as_str().unwrap_or(id).into() })
            }).collect());
        }
        let models = list["data"].as_array().ok_or_else(|| self.server.unreadable())?;
        Ok(models.iter().filter_map(|model| model["id"].as_str()).filter(|id| can_chat(id))
            .map(|id| Model { id: id.into(), name: id.into() }).collect())
    }

    fn check(&self) -> Result<()> { self.server.get("/models?limit=1", Duration::from_secs(20)).map(drop) }
}

impl OpenAi {
    fn failure(&self, detail: &Value) -> crate::Error {
        let code = detail["code"].as_str().unwrap_or_default();
        let status = match code {
            "rate_limit_exceeded" => 429,
            "invalid_prompt" | "context_length_exceeded" => 400,
            "insufficient_quota" => 402,
            "subscription_sharing_usage_limit_exceeded" => 429,
            "" => return error("offline", "OpenAI hat die Antwort abgebrochen. Versuch es noch einmal."),
            _ => 500,
        };
        self.server.status(status, &json!({"error": detail}).to_string())
    }
}
