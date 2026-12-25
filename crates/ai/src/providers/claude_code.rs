//! Das vom Nutzer selbst installierte und angemeldete Programm Claude Code, unverändert, im Druckmodus.
//!
//! In dieser Anfrage steht Text von Webseiten. Deshalb darf das Programm auf dem Rechner nichts tun:
//! keine eingebauten Werkzeuge, keine MCP-Server, keine Hooks, keine Skills, keine CLAUDE.md, keine
//! Einstellungen, leerer Ordner, keine gespeicherte Sitzung. Es meldet beim Start, was es geladen hat;
//! steht dort irgendein Werkzeug, bricht Pellucid ab, bevor das Modell geantwortet hat.
//! Pellucid meldet niemanden an und liest keine Anmeldedaten.
//! Schalter und Prüfung nach Zephium (`claude_cli.rs`, MPL-2.0).
use super::{anthropic::Events, clip, error, process::{self, Next, Program, Running, Scratch}, protocol::Protocol, refused, stopped};
use crate::{Cancel, Error, Model, Part, Provider, Request, Result};
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};

const SILENCE: Duration = Duration::from_secs(300);
const STATUS: Duration = Duration::from_secs(15);
/// Was von der Umgebung des Nutzers bleibt: wo seine Anmeldung liegt und welcher Dienst dahintersteht.
const KEEP: [&str; 6] = ["CLAUDE_CONFIG_DIR", "CLAUDE_CODE_OAUTH_TOKEN", "CLAUDE_CODE_USE_", "CLAUDE_CODE_SKIP_", "CLAUDE_CODE_CERT_STORE", "CLAUDE_CODE_GIT_BASH_PATH"];
const SWITCHES: [&str; 23] = [
    "-p",
    "--input-format", "stream-json",
    "--output-format", "stream-json",
    "--verbose",
    "--include-partial-messages",
    "--tools", "",
    "--setting-sources", "",
    "--strict-mcp-config",
    "--no-chrome",
    "--disable-slash-commands",
    "--no-session-persistence",
    "--permission-mode", "dontAsk",
    "--permission-prompts", "none",
    "--max-turns", "1",
    "--restricted",
    "--safe-mode",
];
/// Zweite Schicht: `@pfad` in einer Webseite wird nie zu Dateiinhalt, nichts wird gemerkt oder veröffentlicht.
const ENVIRONMENT: [(&str, &str); 9] = [
    ("CLAUDE_CODE_DISABLE_ATTACHMENTS", "1"),
    ("CLAUDE_CODE_DISABLE_FILE_MENTIONS", "1"),
    ("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1"),
    ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"),
    ("CLAUDE_CODE_DISABLE_ARTIFACT", "1"),
    ("CLAUDE_CODE_DISABLE_POLICY_SKILLS", "1"),
    ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1"),
    ("CLAUDE_CODE_SKIP_PROMPT_HISTORY", "1"),
    ("CLAUDE_CODE_MAX_RETRIES", "2"),
];

pub struct ClaudeCode(Program);

fn missing() -> Error {
    error("missing", "Claude Code ist nicht installiert. Installier es von claude.com/claude-code oder nimm einen API-Schlüssel.")
}
fn signed_out() -> Error {
    error("auth", "Claude Code ist nicht angemeldet. Öffne ein Terminal, starte „claude“ und melde dich dort an.")
}

/// Die Anmeldung nach eigener Auskunft des Programms. `None`: keine Antwort.
fn signed_in(program: &Program, limit: Duration, cancel: &Cancel) -> Option<bool> {
    let mut command = program.command("CLAUDE", &KEEP);
    command.args(["auth", "status"]).current_dir(std::env::temp_dir());
    let (_, out) = process::ask(command, limit, cancel)?;
    serde_json::from_str::<Value>(&out).ok()?["loggedIn"].as_bool()
}

/// Sicher installiert und angemeldet?
pub fn found(limit: Duration, cancel: &Cancel) -> bool { process::find("claude").is_some_and(|program| signed_in(&program, limit, cancel) == Some(true)) }

pub fn state(limit: Duration, cancel: &Cancel) -> (&'static str, String) {
    let Some(program) = process::find("claude") else { return ("missing", missing().message) };
    let cancel = cancel.clone();
    match process::signed_in_within("claude", limit, move || signed_in(&program, STATUS, &cancel)) {
        Some(true) => ("ready", String::new()),
        Some(false) => ("signed_out", signed_out().message),
        None => ("ready", "Die Anmeldung wird noch geprüft.".into()),
    }
}

impl ClaudeCode {
    pub fn find() -> Result<Self> { process::find("claude").map(Self).ok_or_else(missing) }

    pub(super) fn start(&self, request: &Request, protocol: &Protocol) -> Result<(Scratch, Running)> {
        let model = if request.model.is_empty() { "sonnet" } else { request.model };
        if model.starts_with('-') || !model.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.:/@[]".contains(&b)) {
            return Err(error("other", "Dieser Modellname ist ungültig. Wähl in den Einstellungen ein anderes Modell."));
        }
        let failed = |_| error("other", "Claude Code ließ sich nicht starten. Öffne ein Terminal und prüf mit „claude --version“, ob es läuft.");
        let scratch = Scratch::new().map_err(failed)?;
        let system = scratch.file("system.txt", &protocol.system(request)).map_err(failed)?;
        let mut command = self.0.command("CLAUDE", &KEEP);
        command.args(SWITCHES).arg("--system-prompt-file").arg(system).args(["--model", model]).envs(ENVIRONMENT)
            .current_dir(scratch.work()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut running = Running::start(&mut command).map_err(failed)?;
        running.send(json!({"type": "user", "message": {"role": "user", "content": protocol.transcript(request)}}).to_string());
        running.close_input();
        Ok((scratch, running))
    }
}

/// Hat das Programm wirklich nichts geladen, womit es handeln könnte?
pub fn harmless(init: &Value) -> bool {
    let empty = |name: &str| init[name].as_array().is_some_and(Vec::is_empty);
    empty("tools") && empty("mcp_servers")
}

fn unsafe_start() -> Error {
    error("other", "Claude Code hat trotz Sperre eigene Werkzeuge geladen. Pellucid hat deshalb abgebrochen. Nimm einen API-Schlüssel oder aktualisier Claude Code.")
}

/// `code` ist die Fehlerart des Programms, `text` sein Wortlaut.
fn failure(code: &str, text: &str) -> Error {
    let lower = text.to_ascii_lowercase();
    match code {
        "authentication_failed" | "oauth_org_not_allowed" => return signed_out(),
        "rate_limit" => return limit(),
        "billing_error" => return error("limit", "Dein Claude-Konto hat kein Guthaben mehr. Prüf es auf claude.ai."),
        "server_error" | "overloaded" => return error("offline", "Claude ist gerade gestört oder überlastet. Versuch es in ein paar Minuten noch einmal."),
        _ => {}
    }
    if lower.contains("/login") || lower.contains("not logged in") { return signed_out(); }
    if lower.contains("limit reached") || lower.contains("hit your") { return limit(); }
    if lower.contains("prompt is too long") { return error("other", "Das Gespräch ist zu lang für dieses Modell. Fang ein neues Gespräch an."); }
    if lower.contains("model") && (lower.contains("not exist") || lower.contains("not found") || lower.contains("access")) {
        return error("other", "Dein Claude-Konto kann dieses Modell nicht nutzen. Wähl in den Einstellungen ein anderes.");
    }
    if text.trim().is_empty() || lower.contains("sk-") { return error("other", "Claude Code hat die Anfrage abgebrochen. Versuch es noch einmal."); }
    error("other", format!("Claude Code hat die Anfrage abgebrochen. Meldung: „{}“", clip(text, 240)))
}
fn limit() -> Error {
    error("limit", "Dein Claude-Kontingent ist gerade aufgebraucht. Warte, bis es sich erneuert, oder nimm einen anderen Anbieter.")
}

impl Provider for ClaudeCode {
    fn stream(&self, request: &Request, cancel: &Cancel, text: &mut dyn FnMut(&str)) -> Result<Vec<Part>> {
        if cancel.stopped() { return Err(stopped()); }
        let protocol = Protocol::new();
        // Reihenfolge zählt: Erst endet das Programm, dann verschwindet sein Ordner.
        let (_scratch, running) = self.start(request, &protocol)?;
        let (mut events, mut reader) = (Events::default(), protocol.reader());
        let (mut checked, mut code) = (false, String::new());
        loop {
            let line = match running.next(cancel, SILENCE) {
                Next::Line(line) => line,
                Next::Stopped => return Err(stopped()),
                Next::Silent => return Err(error("offline", "Claude Code antwortet nicht mehr. Versuch es noch einmal.")),
                Next::End => {
                    if running.errors().contains("unknown option") {
                        return Err(error("other", "Dein Claude Code ist zu alt für Pellucid. Aktualisier es im Terminal mit „claude update“."));
                    }
                    return Err(failure(&code, ""));
                }
            };
            let Ok(event) = serde_json::from_str::<Value>(&line) else { continue };
            let kind = event["type"].as_str().unwrap_or_default();
            if kind == "system" && event["subtype"] == "init" {
                if !harmless(&event) { return Err(unsafe_start()); }
                checked = true;
            }
            if !checked && matches!(kind, "stream_event" | "assistant") { return Err(unsafe_start()); }
            match kind {
                "stream_event" => {
                    let event = &event["event"];
                    if event["content_block"]["type"].as_str().is_some_and(|kind| kind.contains("tool")) { return Err(unsafe_start()); }
                    events.event(event, &mut |piece| reader.push(piece, text))?;
                }
                "assistant" => if let Some(error) = event["error"].as_str() { code = error.into(); },
                "rate_limit_event" if event["rate_limit_info"]["status"] == "rejected" => code = "rate_limit".into(),
                "result" => {
                    let result = event["result"].as_str().unwrap_or_default();
                    if event["is_error"] == true || !code.is_empty() && events.text.is_empty() { return Err(failure(&code, result)); }
                    if events.stop == "refusal" { return Err(refused()); }
                    if events.text.is_empty() { reader.push(result, text); }
                    return reader.finish(events.stop == "max_tokens", text);
                }
                _ => {}
            }
        }
    }

    /// Das Programm hat keinen Befehl für seine Modellliste, deshalb steht sie hier.
    fn models(&self) -> Result<Vec<Model>> {
        Ok([
            ("claude-sonnet-5-6", "Claude Sonnet 5.6"),
            ("claude-opus-5-6", "Claude Opus 5.6"),
            ("claude-haiku-5-5", "Claude Haiku 5.5"),
            ("claude-fable-5-2", "Claude Fable 5.2"),
        ].map(|(id, name)| Model { id: id.into(), name: name.into() }).into())
    }

    fn check(&self) -> Result<()> {
        match signed_in(&self.0, STATUS, &Cancel::default()) {
            Some(true) => Ok(()),
            Some(false) => Err(signed_out()),
            None => Err(error("other", "Claude Code antwortet nicht. Öffne ein Terminal und prüf mit „claude --version“, ob es läuft.")),
        }
    }
}
