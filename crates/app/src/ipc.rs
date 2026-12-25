//! Befehle der Oberfläche. Vertrag: `docs/ipc.md`.
//! Webseiten erreichen diesen Kanal nicht, er hängt nur an Oberfläche und Overlay.
use serde_json::{Value, json};

use crate::{ai_bridge, ai_setup, browser::Browser, data, page, shield_bridge, ui_thread};

/// Antwort auf einen Befehl. Darf später und von jedem Thread aus gegeben werden.
pub struct Reply { id: Value, overlay: bool }

impl Reply {
    pub fn send(self, result: Result<Value, String>) {
        ui_thread::remote(move |b| {
            let msg = match result {
                Ok(v) => json!({"id": self.id, "ok": v}),
                Err(e) => json!({"id": self.id, "err": e}),
            }.to_string();
            if self.overlay { b.overlay.send(&msg) } else { b.send_ui(&msg) }
        });
    }
    pub fn ok(self) { self.send(Ok(Value::Null)) }
}

pub fn receive(b: &mut Browser, message: &str, overlay: bool) {
    let Ok(msg) = serde_json::from_str::<Value>(message) else { return };
    let reply = Reply { id: msg["id"].clone(), overlay };
    let cmd = msg["cmd"].as_str().unwrap_or_default();
    let args = &msg["args"];
    match cmd.split('.').next().unwrap_or_default() {
        "app" | "tab" | "nav" | "win" | "layout" | "overlay" => b.command(cmd, args, reply),
        "page" | "download" | "permission" => page::command(b, cmd, args, reply),
        "shield" => shield_bridge::command(b, cmd, args, reply),
        "ai" if ai_bridge::enabled(b) && ai_setup::handles(cmd, args) => ai_setup::command(b, cmd, args, reply),
        "ai" => ai_bridge::command(b, cmd, args, reply),
        _ => data::command(b, cmd, args, reply),
    }
}
