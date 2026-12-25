//! Werbe- und Tracker-Blocker auf Braves `adblock`.
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Document, Stylesheet, Image, Media, Font, Script, Xhr, Websocket, Ping, Other }

#[derive(Debug, Default, Clone)]
pub struct Cosmetics {
    /// CSS, das Werbeflächen ausblendet.
    pub css: String,
    /// Scriptlets, die vor den Skripten der Seite laufen müssen.
    pub script: String,
}

pub struct Shield;

impl Shield {
    /// Schnell und ohne Listen. Bis `load` fertig ist, lässt `block` alles durch.
    pub fn open(_dir: &Path) -> Self { Self }
    /// Lädt oder übersetzt die Listen. Nur auf einem Hintergrund-Thread aufrufen.
    pub fn load(&self) {}
    pub fn ready(&self) -> bool { false }
    /// Läuft auf dem Fenster-Thread bei jeder Anfrage: Mikrosekunden, kein Datenträger, kein Warten.
    pub fn block(&self, _url: &str, _page: &str, _kind: Kind) -> bool { false }
    pub fn cosmetics(&self, _page: &str) -> Cosmetics { Cosmetics::default() }
    pub fn set_enabled(&self, _on: bool) {}
    /// Schild für eine Website aus- oder einschalten. Bleibt gespeichert.
    pub fn set_site(&self, _host: &str, _on: bool) {}
    pub fn active_for(&self, _page: &str) -> bool { true }
    /// Holt neue Listen. `true`, wenn sich etwas geändert hat. Hintergrund-Thread.
    pub fn update(&self) -> Result<bool, String> { Ok(false) }
}
