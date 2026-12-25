//! Nachgestellter Anbieter: spielt ein Drehbuch ab. Nur für Tests und Debug-Builds.
use crate::{Cancel, Error, Message, Model, Part, Provider, Request, Result};
use serde_json::Value;
use std::{collections::VecDeque, sync::Mutex};

/// Je Anfrage ein Zug. Eine Zeichenkette ist Antworttext, `{"tool", "args"}` ein Werkzeugaufruf, `{"wait": ms}` Schweigen.
/// In `args` wird `"@Name"` durch die Nummer des Elements mit diesem Namen im letzten Schnappschuss ersetzt.
pub struct Script {
    turns: Mutex<VecDeque<Vec<Value>>>,
    /// Alles, was das Modell zu sehen bekam.
    pub seen: Mutex<Vec<Vec<Message>>>,
}

impl Script {
    pub fn new(turns: Value) -> Self {
        let turns = turns.as_array().into_iter().flatten().map(|t| t.as_array().cloned().unwrap_or_else(|| vec![t.clone()])).collect();
        Self { turns: Mutex::new(turns), seen: Mutex::default() }
    }
    pub fn load(file: &str) -> Result<Self> {
        let text = std::fs::read_to_string(file).map_err(|e| Error::new("other", e.to_string()))?;
        Ok(Self::new(serde_json::from_str(&text).map_err(|e| Error::new("other", e.to_string()))?))
    }
    /// Der ganze Verlauf der letzten Anfrage als Text.
    pub fn last(&self) -> String {
        self.seen.lock().unwrap().last().into_iter().flatten().flat_map(|m| &m.parts).map(|p| match p {
            Part::Text(t) | Part::ToolResult { text: t, .. } => format!("{t}\n"),
            _ => String::new(),
        }).collect()
    }
}

fn number(shown: &str, name: &str) -> Option<u32> {
    let line = shown.lines().rfind(|l| l.starts_with('[') && l.contains(&format!("\"{name}\"")))?;
    line[1..].split(']').next()?.parse().ok()
}

impl Provider for Script {
    fn stream(&self, request: &Request, cancel: &Cancel, text: &mut dyn FnMut(&str)) -> Result<Vec<Part>> {
        self.seen.lock().unwrap().push(request.messages.to_vec());
        let shown = self.last();
        let turn = self.turns.lock().unwrap().pop_front().unwrap_or_default();
        let mut parts = vec![];
        for (i, piece) in turn.into_iter().enumerate() {
            cancel.check()?;
            if let Some(ms) = piece["wait"].as_u64() {
                std::thread::sleep(std::time::Duration::from_millis(ms));
            } else if let Some(t) = piece.as_str() {
                // In kleinen Stücken, wie ein echter Anbieter.
                for c in t.chars().collect::<Vec<_>>().chunks(5) { text(&c.iter().collect::<String>()) }
                parts.push(Part::Text(t.into()));
            } else {
                let mut args = piece["args"].clone();
                for v in args.as_object_mut().into_iter().flat_map(|o| o.values_mut()) {
                    if let Some(name) = v.as_str().and_then(|s| s.strip_prefix('@')) { *v = number(&shown, name).unwrap_or(9999).into() }
                }
                parts.push(Part::ToolCall { id: format!("c{}-{i}", request.messages.len()), name: piece["tool"].as_str().unwrap_or_default().into(), args });
            }
        }
        Ok(parts)
    }
    fn models(&self) -> Result<Vec<Model>> { Ok(vec![Model { id: "drehbuch".into(), name: "Drehbuch".into() }]) }
    fn check(&self) -> Result<()> { Ok(()) }
}
