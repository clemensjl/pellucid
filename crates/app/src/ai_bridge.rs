//! Brücke zwischen Oberfläche, Webseiten und `pellucid-ai`. In der Variante Lite ist hier Schluss.
use serde_json::Value;

use crate::{browser::Browser, ipc::Reply};

pub fn command(b: &mut Browser, cmd: &str, _args: &Value, reply: Reply) {
    if b.settings["variant"] != "ai" {
        return reply.send(Err("KI ist ausgeschaltet".into()));
    }
    reply.send(Err(format!("{cmd} fehlt noch")));
}
