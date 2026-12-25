//! Probiert die Anbieter mit echten Zugängen aus. Verbraucht bei `frage` und `werkzeug` Kontingent.
//!   anbieter list
//!   anbieter check|modelle <anbieter>
//!   anbieter frage <anbieter> <modell> <text>
//!   anbieter werkzeug <anbieter> <modell> [text]
//!   anbieter bild <anbieter> <modell> <text> <datei>    Datei: ein PNG als Base64
//!   anbieter stopp <anbieter> <modell> [zeichen]    bricht nach so vielen Zeichen ab, 0 = nach zwei Sekunden
//! Adresse für `compatible`: Umgebungsvariable PELLUCID_BASE_URL.
use pellucid_ai::{Cancel, Message, Part, Request, Role, ToolSpec, providers};
use serde_json::json;
use std::{io::Write, time::{Duration, Instant}};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |n: usize| args.get(n).map(String::as_str).unwrap_or_default();
    let base = std::env::var("PELLUCID_BASE_URL").unwrap_or_default();
    let start = Instant::now();
    if arg(0) == "list" {
        let first = providers::list(&base, &Cancel::default());
        println!("erster Aufruf {:?}", start.elapsed());
        std::thread::sleep(Duration::from_secs(3));
        let start = Instant::now();
        for (info, first) in providers::list(&base, &Cancel::default()).iter().zip(first) { println!("{:12} {:10} (zuerst {:10}) {}", info.id, info.state, first.state, info.detail); }
        println!("zweiter Aufruf {:?}", start.elapsed());
        return;
    }
    let provider = match providers::open(arg(1), &base, "", false) {
        Ok(provider) => provider,
        Err(error) => return println!("[{}] {}", error.kind, error.message),
    };
    match arg(0) {
        "check" => println!("{:?} nach {:?}", provider.check(), start.elapsed()),
        "modelle" => match provider.models() {
            Ok(models) => for model in models { println!("{:40} {}", model.id, model.name); },
            Err(error) => println!("{error:?}"),
        },
        "frage" => ask(&*provider, arg(2), vec![Part::Text(arg(3).into())], &[], None),
        "bild" => {
            let base64 = std::fs::read_to_string(arg(4)).expect("Datei fehlt").trim().to_owned();
            ask(&*provider, arg(2), vec![Part::Text(arg(3).into()), Part::Image { mime: "image/png".into(), base64 }], &[], None);
        }
        "werkzeug" => {
            let text = if arg(3).is_empty() { "Wie ist das Wetter in Klagenfurt?" } else { arg(3) };
            ask(&*provider, arg(2), vec![Part::Text(text.into())], &[ToolSpec {
                name: "get_weather",
                description: "Liefert das aktuelle Wetter an einem Ort.",
                schema: json!({"type": "object", "properties": {"location": {"type": "string"}}, "required": ["location"]}),
            }], None);
        }
        "stopp" => ask(&*provider, arg(2), vec![Part::Text("Zähl von 1 bis 500, jede Zahl in einer eigenen Zeile.".into())], &[], Some(arg(3).parse().unwrap_or(20))),
        _ => println!("Aufruf: siehe Kopf der Datei."),
    }
}

/// Führt das Gespräch, bis das Modell kein Werkzeug mehr will. Das Wetter ist erfunden.
fn ask(provider: &dyn pellucid_ai::Provider, model: &str, question: Vec<Part>, tools: &[ToolSpec], stop: Option<usize>) {
    let system = "Du bist der Assistent in einem Browser. Antworte sehr kurz auf Deutsch.";
    let mut messages = vec![Message { role: Role::User, parts: question }];
    for _ in 0..3 {
        let (cancel, start) = (Cancel::default(), Instant::now());
        let (mut seen, mut first, mut stopped) = (0, None, start);
        if stop == Some(0) {
            let cancel = cancel.clone();
            std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(2)); cancel.stop(); });
        }
        let result = provider.stream(&Request { model, system, messages: &messages, tools, max_tokens: 1000 }, &cancel, &mut |piece| {
            first.get_or_insert(start.elapsed());
            print!("{piece}");
            let _ = std::io::stdout().flush();
            seen += piece.chars().count();
            if stop.is_some_and(|stop| stop > 0 && seen >= stop) && !cancel.stopped() { cancel.stop(); stopped = Instant::now(); }
        });
        println!("\n-- erstes Zeichen {first:?}, gesamt {:?}", start.elapsed());
        if stop.is_some() { println!("-- zurück {:?} nach dem Abbruch", stopped.elapsed()); }
        let parts = match result {
            Ok(parts) => parts,
            Err(error) => return println!("-- [{}] {}", error.kind, error.message),
        };
        println!("-- {parts:?}");
        let results: Vec<Part> = parts.iter().filter_map(|part| match part {
            Part::ToolCall { id, .. } => Some(Part::ToolResult { id: id.clone(), text: "7 Grad, Nebel".into(), error: false }),
            _ => None,
        }).collect();
        if results.is_empty() { return }
        messages.push(Message { role: Role::Assistant, parts });
        messages.push(Message { role: Role::User, parts: results });
    }
}
