//! Anbieter, Gespräch und Agent. Kennt weder Fenster noch WebView2.
//! Alles hier ist blockierend und läuft auf Hintergrund-Threads.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{net::{IpAddr, ToSocketAddrs}, sync::{Arc, atomic::{AtomicBool, Ordering}}};

pub mod agent;
pub mod chat;
pub mod effect;
pub mod guard;
pub mod providers;
#[cfg(any(test, debug_assertions))]
pub mod script;
#[cfg(test)]
mod tests;
pub mod touchy;

pub type Result<T> = std::result::Result<T, Error>;

/// Fehler, die ein Mensch lesen und beheben kann. Sätze für ihn stehen als `err.<kennung>` in `ui/error-words.js`,
/// Angaben folgen je in einer eigenen Zeile.
#[derive(Debug, Clone, Serialize)]
pub struct Error {
    /// "auth" | "limit" | "offline" | "missing" (Programm fehlt) | "stopped" | "other"
    /// Nur innerhalb des Agenten: "refused" (Regel), "denied" (Nutzer), "fenced" und "window" (`message` ist die gestoppte Adresse, im Tab oder in einem neuen Fenster),
    /// "gone" (Tab geschlossen, beendet den Auftrag)
    pub kind: &'static str,
    pub message: String,
}
impl Error {
    pub fn new(kind: &'static str, message: impl Into<String>) -> Self { Self { kind, message: message.into() } }
    pub fn stopped() -> Self { Self::new("stopped", "err.stopped") }
}

/// Stopp-Schalter, geteilt zwischen Oberfläche und laufender Anfrage.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);
impl Cancel {
    pub fn stop(&self) { self.0.store(true, Ordering::Release) }
    pub fn stopped(&self) -> bool { self.0.load(Ordering::Acquire) }
    pub fn check(&self) -> Result<()> { if self.stopped() { Err(Error::stopped()) } else { Ok(()) } }
}

/// Sprache der Schrittnamen und Meldungen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang { De, En }
impl Lang {
    pub fn pick<'a>(self, de: &'a str, en: &'a str) -> &'a str { if self == Lang::De { de } else { en } }
}

/// Was während einer Anfrage an die Oberfläche geht.
pub trait Events: Send + Sync {
    fn text(&self, piece: &str);
    /// `state`: "running" | "done" | "failed"
    fn step(&self, id: u32, label: &str, state: &str);
    /// Wartet auf die Antwort des Nutzers. Alles außer einem klaren Ja ist `Deny`.
    fn ask(&self, ask: &guard::Ask) -> guard::Decision;
    /// Die KI bedient ab jetzt diesen Tab, `None`: keinen mehr.
    fn acting(&self, tab: Option<u32>);
    /// Vor jeder Handlung: Hat der Nutzer ihr zugestimmt? Nur dann darf sie einen Download auslösen.
    fn agreed(&self, _yes: bool) {}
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
    /// Wohin das Formular schickt, zu dem das Element gehört.
    #[serde(default)]
    pub target: String,
    /// Sichtbare Namen der Möglichkeiten eines Auswahlfelds.
    #[serde(default)]
    pub options: Vec<String>,
    /// Adresse des Dokuments, in dem das Element gerade steht.
    #[serde(default)]
    pub page: String,
    /// Kennung des Formulars in genau diesem Dokument, sonst leer.
    #[serde(default)]
    pub form: String,
    /// Nur bei `inspect`: was im Formular steht, eine Zeile je Feld, ohne geheime Felder. Geht nie ans Modell.
    #[serde(default)]
    pub filled: Vec<String>,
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

/// Entscheidet über angehaltene Anfragen.
pub type Judge<'a> = &'a mut (dyn FnMut(&[effect::Sent]) -> bool + Send);

pub trait PageHost: Send + Sync {
    fn tabs(&self) -> Vec<TabInfo>;
    /// Lesbarer Haupttext der Seite.
    fn read(&self, tab: u32) -> Result<Snapshot>;
    /// Text im sichtbaren Bereich und bedienbare Elemente mit Nummern.
    fn snapshot(&self, tab: u32) -> Result<Snapshot>;
    /// Adresse, die der Tab wirklich zeigt, frisch von der WebView.
    fn url(&self, tab: u32) -> Result<String>;
    /// Beschreibt ein Element aus dem letzten Schnappschuss noch einmal, so wie es jetzt ist.
    /// Fehler, wenn es weg, unsichtbar oder verdeckt ist.
    fn inspect(&self, tab: u32, r: u32) -> Result<Element>;
    /// Solange gesetzt, bricht der Tab jede Navigation zu anderen Websites ab, auch Weiterleitungen.
    /// `act` meldet das als Fehler "fenced" mit der Adresse als Text.
    fn fence(&self, tab: u32, allowed: Option<&[guard::Site]>) -> Result<()>;
    /// Dasselbe für Fenster, die die Seite dabei öffnet. Deren Adresse meldet `act` als Fehler "window".
    /// Führt genau eine Aktion aus und wartet, bis die Seite ruhig ist. Ob sie erlaubt ist, entscheidet `guard`.
    /// Klick, Eingabe und Auswahl scheitern, wenn das Element nicht mehr dem letzten `inspect` entspricht.
    /// `agreed`: Der Nutzer hat dem Abschicken schon zugestimmt. Sonst hält der Browser nach Klick, Eingabe und
    /// Auswahl alles an, was etwas ändern kann (`effect`), und schickt es nur ab, wenn `judge` Ja sagt.
    fn act(&self, tab: u32, action: &Action, agreed: bool, judge: Judge) -> Result<()>;
    /// Legt vor, was die letzte Aktion erst nachträglich abschicken will. `last`: danach handelt die KI nicht mehr.
    fn late(&self, _tab: u32, _last: bool, _judge: Judge) -> Result<()> { Ok(()) }
    /// Wohin ein Rechnername zeigt. Leer: Es gibt ihn nicht. `None`: keine Antwort.
    fn resolve(&self, host: &str) -> Option<Vec<IpAddr>> {
        let (tx, rx) = std::sync::mpsc::channel();
        let host = host.to_owned();
        std::thread::spawn(move || _ = tx.send((host.as_str(), 0).to_socket_addrs().map(|a| a.map(|a| a.ip()).collect()).unwrap_or_default()));
        rx.recv_timeout(std::time::Duration::from_secs(4)).ok()
    }
    fn open(&self, url: &str) -> Result<u32>;
}
