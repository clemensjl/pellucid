//! Anmeldung bei einem Anbieter in einem eigenen Tab. Sie endet immer und räumt ihren Tab weg:
//! nach Erfolg, Fehler, Zeitablauf, „Abbrechen“ und wenn jemand den Tab schließt.
use pellucid_ai::{Cancel, providers};
use serde_json::json;

use crate::{background, browser::{Browser, START}, ipc::Reply, ui_thread};

#[derive(Default)]
pub struct SignIn { cancel: Cancel, id: u32, tab: Option<u32>, closed: bool, reply: Option<Reply> }

pub fn start(b: &mut Browser, provider: String, reply: Reply) {
    // Der neue Versuch löst den alten ab.
    stop(b);
    b.ai.next += 1;
    let id = b.ai.next;
    b.ai.sign_in = SignIn { id, reply: Some(reply), ..Default::default() };
    let cancel = b.ai.sign_in.cancel.clone();
    background(move || {
        let show = |url: &str| {
            let url = url.to_owned();
            ui_thread::remote(move |b| show(b, id, &url));
        };
        let result = providers::sign_in(&provider, &show, &cancel);
        ui_thread::remote(move |b| {
            if b.ai.sign_in.id != id { return }
            leave(b);
            // Nach einem Abbruch ist die Antwort schon draußen.
            if let Some(reply) = b.ai.sign_in.reply.take() { reply.send(result.map(|_| json!({"signed_in": true})).map_err(|e| e.message)) }
        });
    });
}

fn show(b: &mut Browser, id: u32, url: &str) {
    let safe = url.starts_with("https://") || cfg!(debug_assertions) && url.starts_with("http://127.0.0.1:");
    if b.ai.sign_in.id != id || b.ai.sign_in.cancel.stopped() || !safe { return }
    // Mit Ausgangs-Tab: Nach dem Schließen geht es genau dort weiter.
    let tab = b.open(url, Some(b.active), false);
    b.ai.sign_in.tab = Some(tab);
    tell(b);
}

/// Für die Oberfläche: in welchem Tab die Anmeldung läuft, `null` heißt vorbei.
fn tell(b: &Browser) { b.emit("ai.sign_in", json!({"tab": b.ai.sign_in.tab})) }

pub fn stop(b: &mut Browser) {
    b.ai.sign_in.cancel.stop();
    leave(b);
    // Sofort antworten: Der Thread kann noch eine Weile auf das Netz warten.
    let closed = b.ai.sign_in.closed;
    if let Some(reply) = b.ai.sign_in.reply.take() { reply.send(Ok(json!({"signed_in": false, "closed": closed}))) }
}

/// Ein Tab ist zu. War es der mit der Anmeldung, ist sie abgebrochen.
pub fn closed(b: &mut Browser, tab: u32) {
    if b.ai.sign_in.tab != Some(tab) { return }
    b.ai.sign_in.closed = true;
    stop(b);
}

fn leave(b: &mut Browser) {
    let Some(tab) = b.ai.sign_in.tab.take() else { return };
    // Im Setup gehören auch Fenster dazu, die die Anmeldeseite geöffnet hat, etwa das eines anderen Kontos.
    // Später könnte dort jemand gerade etwas lesen.
    if b.settings["setup_done"] != true {
        while let Some(child) = b.tabs.iter().rev().find(|t| t.opener == Some(tab)).map(|t| t.id) { b.close_unused(child) }
    }
    if b.tab(tab).is_some() {
        // Ohne letzten Tab ginge der Browser zu.
        if b.tabs.len() > 1 { b.close_unused(tab) } else { b.go(tab, START) }
    }
    tell(b);
}
