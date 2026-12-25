//! Verbindet Oberfläche, Speicher und Schild: Vorschläge, Einstellungen, Verlauf, Lesezeichen.
use serde_json::{Value, json};

use crate::{background, browser::Browser, ipc::Reply};

pub fn command(b: &mut Browser, cmd: &str, args: &Value, reply: Reply) {
    match cmd {
        "settings.set" => {
            let result = b.store.set(args["key"].as_str().unwrap_or_default(), args["value"].clone());
            if let Ok(all) = &result {
                b.settings_changed(all.clone());
            }
            reply.send(result);
        }
        "suggest.query" => {
            let (store, text) = (b.store.clone(), args["text"].as_str().unwrap_or_default().to_owned());
            background(move || reply.send(Ok(json!(store.suggest(&text, 8)))));
        }
        _ => {
            let (store, cmd, args) = (b.store.clone(), cmd.to_owned(), args.clone());
            background(move || reply.send(store.command(&cmd, &args)));
        }
    }
}
