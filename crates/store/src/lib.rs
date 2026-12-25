//! Alles, was Pellucid sich merkt. Von mehreren Threads nutzbar.
use serde::Serialize;
use serde_json::{Value, json};
use std::{path::Path, sync::Mutex};

pub type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    /// "history" | "bookmark" | "site" (mitgelieferte bekannte Seiten) | "search"
    pub kind: &'static str,
    pub title: String,
    pub url: String,
    /// Vervollständigung für die Leiste: Text, der mit der Eingabe beginnt. Leer, wenn nicht geeignet.
    pub fill: String,
}

pub struct Store {
    settings: Mutex<Value>,
    session: Mutex<Value>,
}

impl Store {
    pub fn open(_dir: &Path) -> Result<Self> {
        Ok(Self {
            settings: Mutex::new(json!({
                "setup_done": false, "variant": "lite", "language": "auto", "theme": "auto",
                "search": "google", "search_suggest": true, "restore": true, "tint": true,
                "shield": true, "ai": {}
            })),
            session: Mutex::new(Value::Null),
        })
    }
    /// Immer vollständig, fehlende Werte sind mit Vorgaben gefüllt.
    pub fn settings(&self) -> Value { self.settings.lock().unwrap().clone() }
    /// Prüft Schlüssel und Wert. Gibt die neuen Einstellungen zurück.
    pub fn set(&self, key: &str, value: Value) -> Result<Value> {
        let mut s = self.settings.lock().unwrap();
        *s.get_mut(key).ok_or("Unbekannte Einstellung")? = value;
        Ok(s.clone())
    }
    pub fn visit(&self, _url: &str, _title: &str) {}
    pub fn set_title(&self, _url: &str, _title: &str) {}
    pub fn suggest(&self, _text: &str, _limit: usize) -> Vec<Suggestion> { vec![] }
    /// `{tabs:[{url,title,pinned,favicon}], active:usize, window:{x,y,w,h,maximized}}`
    pub fn session(&self) -> Value { self.session.lock().unwrap().clone() }
    pub fn save_session(&self, value: &Value) { *self.session.lock().unwrap() = value.clone(); }
    pub fn add_blocked(&self, _count: u64) {}
    pub fn blocked_total(&self) -> u64 { 0 }
    /// Befehle der Oberfläche, die nur Daten betreffen: `history.*`, `bookmark.*`, `import.*`, `data.*`.
    /// Läuft auf einem Hintergrund-Thread.
    pub fn command(&self, cmd: &str, _args: &Value) -> Result<Value> { Err(format!("{cmd} fehlt noch")) }
}
