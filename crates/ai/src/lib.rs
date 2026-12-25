//! Anbieter, Gespräch und Agent. Kennt weder Fenster noch WebView2.
//! Alles hier ist blockierend und läuft auf Hintergrund-Threads.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

pub mod providers;

pub type Result<T> = std::result::Result<T, Error>;

/// Fehler, die ein Mensch lesen und beheben kann.
#[derive(Debug, Clone, Serialize)]
pub struct Error {
    /// "auth" | "limit" | "offline" | "missing" (Programm fehlt) | "stopped" | "other"
    pub kind: &'static str,
    pub message: String,
}

/// Stopp-Schalter, geteilt zwischen Oberfläche und laufender Anfrage.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);
impl Cancel {
    pub fn stop(&self) { self.0.store(true, Ordering::Release) }
    pub fn stopped(&self) -> bool { self.0.load(Ordering::Acquire) }
}

// ---- Gespräch

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role { User, Assistant }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Part {
    Text(String),
    Image { mime: String, base64: String },
    ToolCall { id: String, name: String, args: Value },
    ToolResult { id: String, text: String, error: bool },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message { pub role: Role, pub parts: Vec<Part> }

#[derive(Debug, Clone, Serialize)]
pub struct ToolSpec { pub name: &'static str, pub description: &'static str, pub schema: Value }

pub struct Request<'a> {
    pub model: &'a str,
    pub system: &'a str,
    pub messages: &'a [Message],
    pub tools: &'a [ToolSpec],
    pub max_tokens: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Model { pub id: String, pub name: String }

/// Ein Anbieter. Werkzeuge führt nie der Anbieter aus, er meldet nur `Part::ToolCall`.
pub trait Provider: Send + Sync {
    /// Ruft `text` für jedes Stück Antworttext auf und gibt am Ende die ganze Antwort zurück.
    fn stream(&self, request: &Request, cancel: &Cancel, text: &mut dyn FnMut(&str)) -> Result<Vec<Part>>;
    fn models(&self) -> Result<Vec<Model>>;
    /// Erreichbar und angemeldet? Verbraucht kein Kontingent.
    fn check(&self) -> Result<()>;
}

// ---- Webseiten, umgesetzt in `crates/app/src/ai_bridge.rs`

#[derive(Debug, Clone, Serialize)]
pub struct TabInfo { pub id: u32, pub title: String, pub url: String, pub active: bool }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Element {
    /// Nummer im letzten Schnappschuss.
    pub r: u32,
    /// "link" | "button" | "input" | "select" | "checkbox" | "tab" | "other"
    pub role: String,
    pub name: String,
    /// `type`-Attribut bei Eingaben.
    pub kind: String,
    pub value: String,
    pub href: String,
    /// Würde ein Formular abschicken.
    pub submits: bool,
    /// Passwort, Karte, Einmalcode. Nie ausfüllen, Wert nie lesen.
    pub sensitive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot { pub url: String, pub title: String, pub text: String, pub elements: Vec<Element>, pub more_below: bool }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Action {
    Click { r: u32 },
    Type { r: u32, text: String, submit: bool },
    Select { r: u32, option: String },
    Scroll { down: bool },
    Navigate { url: String },
    Back,
}

pub trait PageHost: Send + Sync {
    fn tabs(&self) -> Vec<TabInfo>;
    /// Lesbarer Haupttext der Seite.
    fn read(&self, tab: u32) -> Result<Snapshot>;
    /// Text im sichtbaren Bereich und bedienbare Elemente mit Nummern.
    fn snapshot(&self, tab: u32) -> Result<Snapshot>;
    /// Führt genau eine Aktion aus und wartet, bis die Seite ruhig ist. Prüft nichts, das macht `guard`.
    fn act(&self, tab: u32, action: &Action) -> Result<()>;
    fn open(&self, url: &str) -> Result<u32>;
}
