//! Das vom Nutzer selbst installierte und angemeldete Programm Codex, über `codex app-server`.
//!
//! Ein kurzer Prozess je Anfrage mit genau einer Runde. `codex exec` scheidet aus: Es bietet dem
//! Modell immer eigene Werkzeuge an und liest `AGENTS.md`.
//! - Der Faden ist flüchtig und abgeschottet (`isolatedDynamicTools`), hat keine Umgebung für Befehle
//!   und bekommt nur unsere Werkzeuge. Gesprächsinhalt geht erst raus, wenn Codex beides bestätigt hat.
//! - Meldet Codex irgendetwas anderes als Text, Nachdenken und unsere Werkzeuge, bricht Pellucid ab.
//! - Werkzeugaufrufe werden gelesen, nie beantwortet. Mit der ersten Antwort endet der Prozess.
//!
//! Ablauf und Sperrliste nach Zephium (`codex_cli.rs`, MPL-2.0).
use super::{arguments, broken_call, error, process::{self, Next, Program, Running, Scratch}, protocol::{Calls, Protocol, Reader}, refused, stopped};
use crate::{Cancel, Error, Model, Part, Provider, Request, Result};
use serde_json::{Value, json};
use std::{process::Stdio, time::{Duration, Instant}};

const START: Duration = Duration::from_secs(60);
const SILENCE: Duration = Duration::from_secs(300);
const STATUS: Duration = Duration::from_secs(15);
const MAX_RECONNECTS: u32 = 4;
const INITIALIZE: u64 = 1;
const THREAD: u64 = 2;
const TURN: u64 = 3;
const MODELS: u64 = 4;
/// Zweite Schicht unter dem abgeschotteten Faden, überschreibt auch die Einstellungen des Nutzers.
const FEATURES_OFF: [&str; 37] = [
    "apps", "auth_elicitation", "browser_use", "browser_use_external", "browser_use_full_cdp_access", "code_mode", "code_mode_host",
    "code_mode_only", "computer_use", "context_management", "current_time_reminder", "daemon_auto_start", "daemon_updates",
    "deferred_executor", "enable_fanout", "goals", "hooks", "image_generation", "in_app_browser", "memories", "multi_agent",
    "multi_agent_v2", "plugins", "remote_plugin", "request_permissions_tool", "shell_snapshot", "shell_tool",
    "skill_mcp_dependency_install", "sleep_tool", "standalone_web_search", "token_budget", "tool_call_mcp_elicitation",
    "tool_suggest", "unified_exec", "view_image", "workspace_dependencies", "worktrees",
];
const SETTINGS: [&str; 19] = [
    "model_provider=\"openai\"", "notify=[]", "sandbox_mode=\"read-only\"", "approval_policy=\"never\"", "web_search=\"disabled\"",
    "cloud.skills.enabled=false", "skills.include_instructions=false", "skills.bundled.enabled=false",
    "tools.experimental_request_user_input.enabled=false", "tools.update_plan.enabled=false", "agents.enabled=false",
    "include_permissions_instructions=false", "include_apps_instructions=false", "include_collaboration_mode_instructions=false",
    "include_environment_context=false", "project_doc_max_bytes=0", "history.persistence=\"none\"", "analytics.enabled=false",
    "check_for_update_on_startup=false",
];

pub struct Codex(Program);

fn missing() -> Error {
    error("missing", "Codex ist nicht installiert. Installier es von developers.openai.com/codex oder nimm einen API-Schlüssel.")
}
fn signed_out() -> Error {
    error("auth", "Codex ist nicht angemeldet. Öffne ein Terminal, gib „codex login“ ein und melde dich dort an.")
}
fn too_old() -> Error {
    error("other", "Dein Codex kann sich nicht so abschotten, wie Pellucid es verlangt. Aktualisier es im Terminal mit „codex update“ oder nimm einen API-Schlüssel.")
}
fn unexpected() -> Error {
    error("other", "Codex wollte etwas anderes tun als antworten. Pellucid hat deshalb abgebrochen. Versuch es noch einmal oder nimm einen API-Schlüssel.")
}

/// `codex login status` endet mit einem Fehler, wenn niemand angemeldet ist.
fn signed_in(program: &Program, limit: Duration) -> Option<bool> {
    let mut command = program.command("CODEX_", &["CODEX_HOME"]);
    command.args(["login", "status"]).current_dir(std::env::temp_dir());
    process::ask(command, limit).map(|(signed_in, _)| signed_in)
}

pub fn state(limit: Duration) -> (&'static str, String) {
    let Some(program) = process::find("codex") else { return ("missing", missing().message) };
    match process::signed_in_within("codex", limit, move || signed_in(&program, STATUS)) {
        Some(true) => ("ready", String::new()),
        Some(false) => ("signed_out", signed_out().message),
        None => ("ready", "Die Anmeldung wird noch geprüft.".into()),
    }
}

impl Codex {
    pub fn find() -> Result<Self> { process::find("codex").map(Self).ok_or_else(missing) }

    pub(super) fn start(&self) -> Result<(Scratch, Running)> {
        let failed = |_| error("other", "Codex ließ sich nicht starten. Öffne ein Terminal und prüf mit „codex --version“, ob es läuft.");
        let scratch = Scratch::new().map_err(failed)?;
        let mut command = self.0.command("CODEX_", &["CODEX_HOME"]);
        command.arg("app-server");
        for feature in FEATURES_OFF { command.args(["-c", &format!("features.{feature}=false")]); }
        for setting in SETTINGS { command.args(["-c", setting]); }
        command.current_dir(scratch.work()).stdin(Stdio::piped()).stdout(Stdio::piped());
        let running = Running::start(&mut command).map_err(failed)?;
        running.send(json!({"id": INITIALIZE, "method": "initialize", "params": {
            "clientInfo": {"name": "pellucid", "title": "Pellucid", "version": env!("CARGO_PKG_VERSION")},
            "capabilities": {"experimentalApi": true},
        }}).to_string());
        Ok((scratch, running))
    }
}

/// Der Auftrag für einen abgeschotteten Faden. Enthält noch kein Gespräch.
pub fn thread(request: &Request, protocol: &Protocol, folder: &std::path::Path) -> Value {
    let tools: Vec<Value> = request.tools.iter()
        .map(|tool| json!({"type": "function", "name": tool.name, "description": tool.description, "inputSchema": tool.schema})).collect();
    let mut params = json!({
        "cwd": folder,
        "ephemeral": true,
        "approvalPolicy": "never",
        "sandbox": "read-only",
        "baseInstructions": protocol.system(request, Calls::Native),
        "developerInstructions": "",
        "dynamicTools": tools,
        "isolatedDynamicTools": true,
        "environments": [],
        "experimentalRawEvents": true,
    });
    if !request.model.is_empty() { params["model"] = json!(request.model); }
    json!({"id": THREAD, "method": "thread/start", "params": params})
}

/// Hat Codex die Abschottung bestätigt? Ältere Fassungen lassen die Felder einfach weg.
pub fn isolated(result: &Value) -> bool {
    let empty = |value: &Value| value.as_array().is_some_and(Vec::is_empty);
    result["isolatedDynamicTools"] == true && empty(&result["thread"]["environments"])
        && (result["instructionSources"].is_null() || empty(&result["instructionSources"]))
}

/// Eine Runde, gelesen aus den Meldungen von Codex.
pub struct Turn<'a> {
    pub request: &'a Request<'a>,
    pub reader: Reader,
    pub calls: Vec<Part>,
    /// Text seit der letzten vollständigen Nachricht schon gezeigt?
    streamed: bool,
    started: bool,
    reconnects: u32,
}

impl<'a> Turn<'a> {
    pub fn new(request: &'a Request<'a>, reader: Reader) -> Self {
        Self { request, reader, calls: Vec::new(), streamed: false, started: false, reconnects: 0 }
    }

    /// Verarbeitet eine Meldung. `true`: Die Antwort ist vollständig.
    pub fn notice(&mut self, message: &Value, text: &mut dyn FnMut(&str)) -> Result<bool> {
        let method = message["method"].as_str().unwrap_or_default();
        if message.get("id").is_some() {
            // Codex bittet uns um etwas. Den Werkzeugaufruf kennen wir schon als Rohdaten, alles andere ist verboten.
            return if method == "item/tool/call" { Ok(false) } else { Err(unexpected()) };
        }
        let params = &message["params"];
        match method {
            "item/agentMessage/delta" => if let Some(piece) = params["delta"].as_str() {
                (self.started, self.streamed) = (true, true);
                self.reader.push(piece, text);
            },
            "item/started" | "item/completed" => {
                let kind = params["item"]["type"].as_str().unwrap_or_default();
                if !matches!(kind, "userMessage" | "agentMessage" | "reasoning" | "dynamicToolCall") { return Err(unexpected()); }
            }
            "rawResponseItem/completed" => self.item(&params["item"], text)?,
            "rawResponse/completed" => return Ok(true),
            "error" if params["willRetry"] == true => {
                self.reconnects += 1;
                // Nach begonnener Antwort käme beim neuen Versuch alles doppelt.
                if self.started || self.reconnects > MAX_RECONNECTS { return Err(failure(&Value::Null)); }
            }
            "error" => return Err(failure(&params["error"]["codexErrorInfo"])),
            "turn/completed" => return Err(failure(&params["turn"]["error"]["codexErrorInfo"])),
            "hook/started" | "mcpServer/startupStatus/updated" => return Err(unexpected()),
            _ => {}
        }
        Ok(false)
    }

    fn known(&self, name: &str) -> bool { self.request.tools.iter().any(|tool| tool.name == name) }

    fn only_ours(&self, tools: &Value) -> bool {
        tools.as_array().is_some_and(|tools| tools.iter().all(|tool| match tool["type"].as_str() {
            Some("namespace") => self.only_ours(&tool["tools"]),
            Some("function") => tool["name"].as_str().is_some_and(|name| self.known(name)),
            _ => false,
        }))
    }

    fn item(&mut self, item: &Value, text: &mut dyn FnMut(&str)) -> Result<()> {
        match item["type"].as_str().unwrap_or_default() {
            "message" if item["role"] == "assistant" => {
                self.started = true;
                if !std::mem::take(&mut self.streamed) {
                    for piece in item["content"].as_array().into_iter().flatten().filter_map(|part| part["text"].as_str()) { self.reader.push(piece, text); }
                }
            }
            "function_call" => {
                self.started = true;
                let name = item["name"].as_str().filter(|name| self.known(name)).ok_or_else(unexpected)?;
                let id = item["call_id"].as_str().ok_or_else(broken_call)?;
                let args = arguments(item["arguments"].as_str().unwrap_or_default())?;
                self.calls.push(Part::ToolCall { id: id.into(), name: name.into(), args });
            }
            "additional_tools" if !self.only_ours(&item["tools"]) => return Err(unexpected()),
            "message" | "reasoning" | "configuration_update" | "additional_tools" => {}
            // Befehl, Dateiänderung, Suche, Bild: nichts davon haben wir angeboten.
            _ => return Err(unexpected()),
        }
        Ok(())
    }

    pub fn finish(self, text: &mut dyn FnMut(&str)) -> Result<Vec<Part>> {
        if self.calls.is_empty() { return self.reader.finish(false, text); }
        super::finish(self.reader.text, self.calls, false)
    }
}

/// Fehlerarten von Codex: ein Wort oder ein Objekt mit Statuscode.
fn failure(info: &Value) -> Error {
    let status = info.as_object().and_then(|info| info.values().next()).and_then(|detail| detail["httpStatusCode"].as_u64());
    let limit = || error("limit", "Dein ChatGPT-Kontingent für Codex ist gerade aufgebraucht. Warte, bis es sich erneuert, oder nimm einen anderen Anbieter.");
    match (info.as_str().unwrap_or_default(), status) {
        ("cyberPolicy" | "bioPolicy" | "misalignmentPolicyViolation", _) => refused(),
        ("contextWindowExceeded", _) => error("other", "Das Gespräch ist zu lang für dieses Modell. Fang ein neues Gespräch an."),
        ("usageLimitExceeded" | "rateLimitExceeded", _) | (_, Some(429)) => limit(),
        (kind, _) if kind.ends_with("SpendLimitExceeded") => limit(),
        ("unauthorized", _) | (_, Some(401 | 403)) => signed_out(),
        ("badRequest" | "modelNotFound", _) | (_, Some(400 | 404)) => error("other", "Dein ChatGPT-Konto kann dieses Modell in Codex nicht nutzen. Wähl in den Einstellungen ein anderes."),
        ("serverOverloaded" | "internalServerError", _) | (_, Some(500..)) => error("offline", "OpenAI ist gerade gestört oder überlastet. Versuch es in ein paar Minuten noch einmal."),
        _ => error("offline", "Codex konnte die Antwort nicht holen. Prüf deine Internetverbindung und versuch es noch einmal."),
    }
}

impl Provider for Codex {
    fn stream(&self, request: &Request, cancel: &Cancel, text: &mut dyn FnMut(&str)) -> Result<Vec<Part>> {
        if cancel.stopped() { return Err(stopped()); }
        let protocol = Protocol::new();
        let (scratch, running) = self.start()?;
        let mut turn = Turn::new(request, protocol.reader());
        let (began, mut sent) = (Instant::now(), false);
        loop {
            let line = match running.next(cancel, if sent { SILENCE } else { START.saturating_sub(began.elapsed()) }) {
                Next::Line(line) => line,
                Next::Stopped => return Err(stopped()),
                Next::Silent => return Err(error("offline", "Codex antwortet nicht. Versuch es noch einmal.")),
                Next::End => return Err(error("other", "Codex hat sich unerwartet beendet. Öffne ein Terminal und prüf mit „codex login status“, ob alles in Ordnung ist.")),
            };
            let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
            // Codex nummeriert eigene Bitten auch ab null: Nur eine Meldung ohne `method` antwortet uns.
            if message.get("method").is_some() {
                if turn.notice(&message, text)? { return turn.finish(text); }
                continue;
            }
            if message.get("error").is_some() { return Err(if sent { failure(&Value::Null) } else { too_old() }); }
            match message["id"].as_u64() {
                Some(INITIALIZE) => {
                    running.send(json!({"method": "initialized"}).to_string());
                    running.send(thread(request, &protocol, &scratch.work()).to_string());
                }
                Some(THREAD) if !sent => {
                    let result = &message["result"];
                    let Some(id) = result["thread"]["id"].as_str().filter(|_| isolated(result)) else { return Err(too_old()) };
                    let input: Vec<Value> = protocol.transcript(request).into_iter().map(|block| {
                        let source = &block["source"];
                        match (source["media_type"].as_str(), source["data"].as_str()) {
                            (Some(mime), Some(data)) => json!({"type": "image", "url": format!("data:{mime};base64,{data}")}),
                            _ => block,
                        }
                    }).collect();
                    running.send(json!({"id": TURN, "method": "turn/start", "params": {"threadId": id, "input": input}}).to_string());
                    sent = true;
                }
                _ => {}
            }
        }
    }

    /// Fragt Codex nach den Modellen des Kontos. Verbraucht kein Kontingent.
    fn models(&self) -> Result<Vec<Model>> {
        let (_scratch, running) = self.start()?;
        let (cancel, began) = (Cancel::default(), Instant::now());
        while let Next::Line(line) = running.next(&cancel, Duration::from_secs(20).saturating_sub(began.elapsed())) {
            let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
            if message.get("method").is_some() { continue }
            match message["id"].as_u64() {
                Some(INITIALIZE) => {
                    running.send(json!({"method": "initialized"}).to_string());
                    running.send(json!({"id": MODELS, "method": "model/list", "params": {}}).to_string());
                }
                Some(MODELS) => {
                    let Some(models) = message["result"]["data"].as_array() else { break };
                    return Ok(models.iter().filter(|model| model["hidden"] != true).filter_map(|model| {
                        let id = model["model"].as_str()?;
                        Some(Model { id: id.into(), name: model["displayName"].as_str().unwrap_or(id).into() })
                    }).collect());
                }
                _ => {}
            }
        }
        Err(error("other", "Codex hat keine Modellliste geliefert. Öffne ein Terminal und prüf mit „codex login status“, ob du angemeldet bist."))
    }

    fn check(&self) -> Result<()> {
        match signed_in(&self.0, STATUS) {
            Some(true) => Ok(()),
            Some(false) => Err(signed_out()),
            None => Err(error("other", "Codex antwortet nicht. Öffne ein Terminal und prüf mit „codex --version“, ob es läuft.")),
        }
    }
}
