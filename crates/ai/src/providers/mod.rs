//! KI-Anbieter: HTTP-Dienste, die Anmeldung mit ChatGPT, lokale Server und das vom Nutzer selbst
//! installierte Programm Claude Code. Rechtslage und Schutzmaßnahmen: `docs/anbieter.md`.
mod anthropic;
mod chat;
mod chatgpt;
mod claude_code;
mod crypto;
mod http;
mod keys;
mod ollama;
mod openai;
mod process;
mod protocol;
#[cfg(test)]
mod tests;

use crate::{Cancel, Error, Message, Part, Provider, Result, Role};
use keys::Key;
use serde::Serialize;
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};

#[derive(Debug, Clone, Serialize)]
pub struct Info {
    pub id: &'static str,
    pub name: &'static str,
    /// "key" | "login" | "none"
    pub needs: &'static str,
    /// "ready" | "no_key" | "missing" | "signed_out" | "offline"
    pub state: &'static str,
    /// Ein Satz für den Menschen, leer wenn alles bereit ist.
    pub detail: String,
}

const ALL: [(&str, &str, &str); 8] = [
    ("claude_code", "Claude Code", "login"),
    ("codex", "ChatGPT", "login"),
    ("anthropic", "Anthropic", "key"),
    ("openai", "OpenAI", "key"),
    ("openrouter", "OpenRouter", "key"),
    ("ollama", "Ollama", "none"),
    ("lmstudio", "LM Studio", "none"),
    ("compatible", "Eigener Server", "key"),
];

/// Länger darf kein einzelner Anbieter `list` aufhalten.
const PROBE: Duration = Duration::from_millis(700);

/// Löscht alle in Windows hinterlegten Schlüssel und Anmeldungen, beim Entfernen von Pellucid.
pub fn forget_all() -> Result<()> { keys::forget_all() }

/// Zustand aller Anbieter. Fragt parallel, stellt keine Anfrage an ein Modell.
/// Bei Schlüssel-Anbietern heißt "ready": ein Schlüssel ist hinterlegt. Ob er gilt, prüft `check`.
/// `cancel` beendet auch gestartete Programme.
pub fn list(base_url: &str, cancel: &Cancel) -> Vec<Info> {
    std::thread::scope(|scope| {
        let probes: Vec<_> = ALL.iter().map(|&(id, name, needs)| {
            scope.spawn(move || {
                let (state, detail) = probe(id, base_url, cancel);
                Info { id, name, needs, state, detail }
            })
        }).collect();
        probes.into_iter().filter_map(|probe| probe.join().ok()).collect()
    })
}

/// Abos, die auf diesem PC schon eingerichtet sind, zum Anbieten: Claude Code und Codex, installiert und
/// angemeldet. Anders als `list` nur, was sicher ist, dafür dauert es bis zu `limit`.
/// Codex zeigt bloß, dass es ein ChatGPT-Abo gibt. Benutzt wird es nie, dafür ist `sign_in` da.
pub fn found(limit: Duration, cancel: &Cancel) -> Vec<&'static str> {
    let codex = || process::find("codex").is_some_and(|program| {
        let mut command = program.command("CODEX_", &["CODEX_HOME"]);
        command.args(["login", "status"]).current_dir(std::env::temp_dir());
        // Mit einem API-Schlüssel angemeldet hilft hier nicht weiter.
        process::ask(command, limit, cancel).is_some_and(|(signed_in, out)| signed_in && !out.contains("API key"))
    });
    std::thread::scope(|scope| {
        let claude = scope.spawn(|| claude_code::found(limit, cancel));
        let chatgpt = chatgpt::ChatGpt::new().signed_in() || codex();
        [(claude.join().unwrap_or(false), "claude_code"), (chatgpt, "codex")].into_iter().filter(|(yes, _)| *yes).map(|(_, id)| id).collect()
    })
}

fn probe(id: &str, base_url: &str, cancel: &Cancel) -> (&'static str, String) {
    match id {
        "claude_code" => match claude_code::state(PROBE, cancel) {
            // Sonst zahlt der Nutzer ahnungslos doppelt.
            ("ready", _) if std::env::var_os("ANTHROPIC_API_KEY").is_some() => ("ready", "Achtung: In Windows ist ANTHROPIC_API_KEY gesetzt. Claude Code rechnet darüber ab statt über dein Abo.".into()),
            state => state,
        },
        "codex" if chatgpt::ChatGpt::new().signed_in() => ("ready", String::new()),
        "codex" => ("signed_out", "Melde dich mit deinem ChatGPT-Konto an.".into()),
        "ollama" => ollama::state(PROBE),
        "lmstudio" => chat::state_lmstudio(PROBE),
        "compatible" => match stored(id, base_url) {
            Err(error) if error.kind == "auth" => ("no_key", error.message),
            key => chat::state_compatible(base_url, key.ok().flatten(), PROBE),
        },
        _ => match keys::read(id) {
            Ok(Some(_)) => ("ready", String::new()),
            Ok(None) => ("no_key", "Trag einen API-Schlüssel ein.".into()),
            Err(error) => ("no_key", error.message),
        },
    }
}

/// Trennt den Schlüssel von `compatible` von der Adresse, für die er gilt. Kommt in keinem von beiden vor.
const BOUND: char = '\n';

/// Der gespeicherte Schlüssel. Der von `compatible` gilt nur für die Adresse, mit der er gespeichert wurde.
fn stored(id: &str, base_url: &str) -> Result<Option<Key>> {
    let key = keys::read(id)?;
    if id == "compatible" { for_address(key, base_url) } else { Ok(key) }
}
/// `plain`: Der Nutzer weiß, dass der Schlüssel dorthin unverschlüsselt geht. Steht deshalb beim Schlüssel, nicht in den Einstellungen.
fn bind(key: &str, base_url: &str, plain: bool) -> Result<String> {
    let base = chat::normalize(base_url)?;
    if exposed(&base) && !plain { return Err(readable()) }
    Ok(format!("{key}{BOUND}{base}{}", if exposed(&base) { PLAIN } else { "" }))
}
const PLAIN: &str = "\nplain";
/// Könnte unterwegs jemand mitlesen?
fn exposed(base: &str) -> bool { base.starts_with("http://") && !http::is_local(base) }
fn readable() -> Error {
    error("auth", "Der Schlüssel ginge unverschlüsselt durchs Netz, jeder unterwegs könnte ihn mitlesen. Nimm eine https-Adresse, oder gib den Schlüssel in den Einstellungen unter KI neu ein und bestätige es dort.")
}
fn for_address(key: Option<Key>, base_url: &str) -> Result<Option<Key>> {
    let base = chat::normalize(base_url)?;
    let Some(key) = key else { return Ok(None) };
    let Some((secret, bound)) = key.expose().split_once(BOUND) else { return Ok(None) };
    if bound.strip_suffix(PLAIN).unwrap_or(bound) != base { return Ok(None) }
    if exposed(&base) && !bound.ends_with(PLAIN) { return Err(readable()) }
    Ok(Some(Key::new(secret)))
}

/// `base_url` gilt nur für `compatible`. Ollama folgt der Umgebungsvariable `OLLAMA_HOST`.
/// `candidate`: neuer Schlüssel zum Ausprobieren, noch nicht gespeichert. Leer heißt: der gespeicherte.
/// `plain`: Der neue Schlüssel darf unverschlüsselt an `compatible` gehen. Beim gespeicherten steht das dabei.
pub fn open(id: &str, base_url: &str, candidate: &str, plain: bool) -> Result<Arc<dyn Provider>> {
    let candidate = clean(candidate)?;
    if id == "compatible" && !candidate.is_empty() && !plain && exposed(&chat::normalize(base_url)?) { return Err(readable()) }
    let find = || if candidate.is_empty() { stored(id, base_url) } else { Ok(Some(Key::new(candidate))) };
    let key = |name: &str| find()?
        .ok_or_else(|| error("auth", format!("Für {name} ist kein Schlüssel hinterlegt. Trag ihn in den Einstellungen unter KI ein.")));
    Ok(match id {
        "anthropic" => Arc::new(anthropic::Anthropic::new(anthropic::BASE, key("Anthropic")?)),
        "openai" => Arc::new(openai::OpenAi::new(openai::BASE, key("OpenAI")?)),
        "openrouter" => Arc::new(chat::Chat::openrouter(chat::OPENROUTER, key("OpenRouter")?)),
        "compatible" => Arc::new(chat::Chat::compatible(base_url, find()?)?),
        "lmstudio" => Arc::new(chat::Chat::lmstudio(find()?)),
        "ollama" => Arc::new(ollama::Ollama::new(&ollama::address())),
        "claude_code" => Arc::new(claude_code::ClaudeCode::find()?),
        // Ohne Anmeldung sagt die erste Anfrage, wo man sich anmeldet.
        "codex" => Arc::new(chatgpt::ChatGpt::new()),
        _ => return Err(error("other", "Diesen KI-Anbieter kennt Pellucid nicht. Wähl in den Einstellungen einen anderen.")),
    })
}

/// Landet in einer Kopfzeile: nur sichtbares ASCII.
fn clean(key: &str) -> Result<&str> {
    let key = key.trim();
    if !key.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(error("auth", "Der Schlüssel enthält Leerzeichen oder Sonderzeichen. Kopier ihn noch einmal vollständig."));
    }
    Ok(key)
}

/// Speichert den Schlüssel in den Windows-Anmeldeinformationen, ein leerer löscht ihn.
/// Der von `compatible` gilt danach nur für `base_url`.
pub fn set_key(id: &str, key: &str, base_url: &str, plain: bool) -> Result<()> {
    if !matches!(id, "anthropic" | "openai" | "openrouter" | "compatible" | "lmstudio") {
        return Err(error("other", "Dieser Anbieter braucht keinen Schlüssel."));
    }
    let key = clean(key)?;
    if id != "compatible" || key.is_empty() { return keys::write(id, key) }
    keys::write(id, &bind(key, base_url, plain)?)
}

/// „Sign in with ChatGPT“ für `codex`. `open` öffnet die übergebene Adresse in einem Tab; die Funktion
/// blockiert, bis der Nutzer dort fertig ist oder `cancel` greift.
pub fn sign_in(id: &str, open: &dyn Fn(&str), cancel: &Cancel) -> Result<()> {
    if id != "codex" { return Err(error("other", "Bei diesem Anbieter meldest du dich nicht in Pellucid an.")); }
    chatgpt::ChatGpt::new().sign_in(None, open, cancel)
}

/// Widerruft die Anmeldung aus `sign_in`.
pub fn sign_out(id: &str) -> Result<()> {
    if id != "codex" { return Err(error("other", "Bei diesem Anbieter meldest du dich nicht in Pellucid an.")); }
    chatgpt::ChatGpt::new().sign_out()
}

// ---- Gemeinsames

fn error(kind: &'static str, message: impl Into<String>) -> Error {
    Error { kind, message: message.into() }
}
fn stopped() -> Error { error("stopped", "Abgebrochen.") }

/// Zufällige Kennung, für Angreifer nicht vorhersagbar.
fn nonce() -> String {
    format!("{:016x}", u64::from_ne_bytes(crypto::random()))
}

/// Aufeinanderfolgende Nachrichten derselben Rolle zusammengefasst: Die Dienste verlangen
/// alle Werkzeugergebnisse einer Runde in einer Nachricht.
fn turns(messages: &[Message]) -> Vec<(Role, Vec<&Part>)> {
    let mut turns: Vec<(Role, Vec<&Part>)> = Vec::new();
    for message in messages {
        match turns.last_mut() {
            Some((role, parts)) if *role == message.role => parts.extend(&message.parts),
            _ => turns.push((message.role, message.parts.iter().collect())),
        }
    }
    turns.retain(|(_, parts)| !parts.is_empty());
    turns
}

/// Argumente, wie das Modell sie als Text geschrieben hat.
fn arguments(raw: &str) -> Result<Value> {
    if raw.trim().is_empty() { return Ok(json!({})); }
    match serde_json::from_str(raw) {
        Ok(value @ Value::Object(_)) => Ok(value),
        _ => Err(broken_call()),
    }
}
fn broken_call() -> Error {
    error("other", "Das Modell hat einen unlesbaren Werkzeugaufruf geschickt. Versuch es noch einmal oder nimm ein größeres Modell.")
}
fn refused() -> Error {
    error("other", "Das Modell hat diese Anfrage abgelehnt. Formulier sie anders oder nimm ein anderes Modell.")
}

/// Abschluss einer Antwort. Abgeschnittener Text ist brauchbar, ein abgeschnittener Werkzeugaufruf nicht.
fn finish(text: String, calls: Vec<Part>, cut: bool) -> Result<Vec<Part>> {
    if cut && (!calls.is_empty() || text.trim().is_empty()) {
        return Err(error("other", "Die Antwort wurde zu lang und ist abgeschnitten. Stell eine kleinere Frage oder nimm ein anderes Modell."));
    }
    let mut parts = Vec::new();
    if !text.trim().is_empty() { parts.push(Part::Text(text)); }
    parts.extend(calls);
    if parts.is_empty() {
        return Err(error("other", "Das Modell hat nichts geantwortet. Versuch es noch einmal."));
    }
    Ok(parts)
}

fn clip(text: &str, max: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= max { return text; }
    text.chars().take(max).chain(['…']).collect()
}
