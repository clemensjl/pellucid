//! Befehle der Oberfläche. Vertrag: `docs/ipc.md`.
//! Webseiten erreichen diesen Kanal nicht, er hängt nur an Oberfläche und Overlay.
use serde_json::{Value, json};

use crate::{ai_bridge, browser::Browser, data, extensions, groups, import_bridge, mini, page, palette, pdf, preload, private, reader, shield_bridge, split, turbo, ui_thread, update};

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
    /// Für Befehle, die Rust selbst auslöst: Auf die Antwort wartet niemand.
    pub fn none() -> Self { Self { id: Value::Null, overlay: false } }
    pub fn ok(self) { self.send(Ok(Value::Null)) }
}

pub fn receive(b: &mut Browser, message: &str, overlay: bool) {
    let Ok(msg) = serde_json::from_str::<Value>(message) else { return };
    let reply = Reply { id: msg["id"].clone(), overlay };
    let cmd = msg["cmd"].as_str().unwrap_or_default();
    run(b, cmd, &msg["args"], reply);
}

pub fn run(b: &mut Browser, cmd: &str, args: &Value, reply: Reply) {
    if private::refuses(cmd, args) { return reply.send(Err("err.private".into())) }
    match cmd.split('.').next().unwrap_or_default() {
        "app" | "tab" | "nav" | "win" | "layout" | "overlay" => b.command(cmd, args, reply),
        "page" | "download" | "permission" | "performance" => page::command(b, cmd, args, reply),
        "split" => split::command(b, cmd, args, reply),
        "group" => groups::command(b, cmd, args, reply),
        "palette" => palette::command(b, cmd, args, reply),
        "preload" => preload::command(b, cmd, args, reply),
        "pdf" => pdf::command(b, args, reply),
        "reader" => reader::command(b, cmd, reply),
        "turbo" => turbo::command(b, cmd, args, reply),
        "mini" => mini::command(b, cmd, args, reply),
        "shield" => shield_bridge::command(b, cmd, args, reply),
        "import" => import_bridge::command(b, cmd, args, reply),
        "update" => update::command(b, cmd, reply),
        "ai" => ai_bridge::command(b, cmd, args, reply),
        "ext" if crate::safe_mode() => reply.send(Err("err.safe_mode".into())),
        "ext" => extensions::command(b, cmd, args, reply),
        _ => data::command(b, cmd, args, reply),
    }
}
