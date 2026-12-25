//! Funktionen rund um die geladene Webseite: Suchen, Zoom, Downloads, Berechtigungen, Kontextmenü.
use serde_json::Value;

use crate::{browser::Browser, ipc::Reply, view::View};

/// Wird für jede neue Webseiten-View einmal aufgerufen.
pub fn attach(b: &mut Browser, tab: u32, view: &View) {
    if let Err(e) = b.guard(tab, &view.web) { eprintln!("Schild: {e}") }
}

pub fn command(_b: &mut Browser, cmd: &str, _args: &Value, reply: Reply) {
    reply.send(Err(format!("{cmd} fehlt noch")));
}
