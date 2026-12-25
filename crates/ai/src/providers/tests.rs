//! Nachgestellte Server mit Antworten im Format der offiziellen Dokumentation, dazu die Logik,
//! die still falsch sein kann. Echte Zugänge prüft `cargo run --example anbieter`.
use super::*;
use crate::{Request, ToolSpec};
use std::{io::{BufRead, BufReader, Read, Write}, net::{TcpListener, TcpStream}, sync::mpsc::{Receiver, channel}, time::Instant};

/// Beantwortet eine Anfrage mit `answer` und meldet, was ankam. `hold`: Verbindung danach offen lassen.
fn server(status: u16, answer: &str, hold: bool) -> (String, Receiver<String>) { serve(vec![(status, answer.to_owned())], hold) }
/// Ein Server für mehrere Anfragen nacheinander.
fn serve(answers: Vec<(u16, String)>, hold: bool) -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (send, receive) = channel();
    std::thread::spawn(move || for (status, answer) in answers {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let (mut seen, mut length) = (String::new(), 0);
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") { length = value.trim().parse().unwrap(); }
            if line.trim().is_empty() { break }
            seen.push_str(&line);
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        seen.push('\n');
        seen.push_str(&String::from_utf8(body).unwrap());
        write!(stream, "HTTP/1.1 {status} X\r\nconnection: close\r\n\r\n{answer}").unwrap();
        stream.flush().unwrap();
        let _ = send.send(seen);
        if hold { std::thread::sleep(Duration::from_secs(20)); }
    });
    (address, receive)
}

fn tools() -> Vec<ToolSpec> {
    vec![ToolSpec { name: "get_weather", description: "Wetter an einem Ort", schema: json!({"type": "object", "properties": {"location": {"type": "string"}}, "required": ["location"]}) }]
}
/// Frage mit Bild, ein früherer Werkzeugaufruf und sein Ergebnis.
fn talk() -> Vec<Message> {
    vec![
        Message { role: Role::User, parts: vec![Part::Text("Wetter?".into()), Part::Image { mime: "image/png".into(), base64: "QUJD".into() }] },
        Message { role: Role::Assistant, parts: vec![Part::ToolCall { id: "call_1".into(), name: "get_weather".into(), args: json!({"location": "Graz"}) }] },
        Message { role: Role::User, parts: vec![Part::ToolResult { id: "call_1".into(), text: "kaputt".into(), error: true }] },
    ]
}
fn run(provider: &dyn Provider) -> (Result<Vec<Part>>, String) {
    let (messages, tools, mut shown) = (talk(), tools(), String::new());
    let request = Request { model: "m", system: "Sei kurz.", messages: &messages, tools: &tools, max_tokens: 100 };
    (provider.stream(&request, &Cancel::default(), &mut |piece| shown.push_str(piece)), shown)
}
fn sent(receive: &Receiver<String>) -> (String, Value) {
    let seen = receive.recv().unwrap();
    let (head, body) = seen.split_once("\n\n").or(seen.split_once("\r\n\n")).unwrap();
    (head.to_ascii_lowercase(), serde_json::from_str(body).unwrap())
}
#[track_caller]
fn expect_call(parts: &[Part], want_text: &str, want_id: &str, location: &str) {
    let [Part::Text(text), Part::ToolCall { id, name, args }] = parts else { panic!("{parts:?}") };
    assert_eq!((text.as_str(), name.as_str()), (want_text, "get_weather"));
    assert!(id.starts_with(want_id), "{id}");
    assert_eq!(args, &json!({"location": location}));
}

const ANTHROPIC: &str = r#"event: message_start
data: {"type":"message_start","message":{"id":"msg_1","type":"message","role":"assistant","model":"claude-opus-5-6","content":[],"stop_reason":null}}

event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}}

event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"EqQB"}}

event: content_block_stop
data: {"type":"content_block_stop","index":0}

event: content_block_start
data: {"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}

event: ping
data: {"type": "ping"}

event: content_block_delta
data: {"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Ich schaue"}}

event: content_block_delta
data: {"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":" nach."}}

event: content_block_stop
data: {"type":"content_block_stop","index":1}

event: content_block_start
data: {"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"toolu_01T1","name":"get_weather","input":{}}}

event: content_block_delta
data: {"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":""}}

event: content_block_delta
data: {"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"location\":"}}

event: content_block_delta
data: {"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":" \"Wien\"}"}}

event: content_block_stop
data: {"type":"content_block_stop","index":2}

event: message_delta
data: {"type":"message_delta","delta":{"stop_reason":"tool_use","stop_sequence":null},"usage":{"output_tokens":89}}

event: message_stop
data: {"type":"message_stop"}

"#;

#[test]
fn anthropic_streams_text_and_calls() {
    let (address, seen) = server(200, ANTHROPIC, false);
    let (parts, shown) = run(&anthropic::Anthropic::new(&address, keys::Key::new("geheim-1")));
    expect_call(&parts.unwrap(), "Ich schaue nach.", "toolu_01T1", "Wien");
    assert_eq!(shown, "Ich schaue nach.");
    let (head, body) = sent(&seen);
    assert!(head.starts_with("post /v1/messages ") && head.contains("x-api-key: geheim-1") && head.contains("anthropic-version: 2026-10-21"), "{head}");
    assert!(!head.contains("authorization"));
    assert_eq!(body["messages"][0]["content"][1]["source"], json!({"type": "base64", "media_type": "image/png", "data": "QUJD"}));
    assert_eq!(body["messages"][2]["content"][0], json!({"type": "tool_result", "tool_use_id": "call_1", "content": "kaputt", "is_error": true}));
    assert_eq!(body["tools"][0]["input_schema"]["type"], "object");

    // Ohne message_stop ist die Antwort nicht vollständig, ein Fehler mitten im Strom bleibt einer.
    let (address, _seen) = server(200, ANTHROPIC.split("event: message_delta").next().unwrap(), false);
    assert_eq!(run(&anthropic::Anthropic::new(&address, keys::Key::new("k"))).0.unwrap_err().kind, "offline");
    let (address, _seen) = server(200, "event: error\ndata: {\"type\": \"error\", \"error\": {\"type\": \"overloaded_error\", \"message\": \"Overloaded\"}}\n\n", false);
    assert_eq!(run(&anthropic::Anthropic::new(&address, keys::Key::new("k"))).0.unwrap_err().kind, "offline");
}

#[test]
fn openai_streams_text_and_calls() {
    let answer = r#"event: response.created
data: {"type":"response.created","response":{"id":"resp_1","status":"in_progress"}}

event: response.output_text.delta
data: {"type":"response.output_text.delta","item_id":"msg_1","output_index":0,"content_index":0,"delta":"Moment."}

event: response.output_item.added
data: {"type":"response.output_item.added","output_index":1,"item":{"type":"function_call","id":"fc_1","call_id":"call_1234xyz","name":"get_weather","arguments":""}}

event: response.function_call_arguments.delta
data: {"type":"response.function_call_arguments.delta","item_id":"fc_1","output_index":1,"delta":"{\""}

event: response.output_item.done
data: {"type":"response.output_item.done","output_index":1,"item":{"type":"function_call","id":"fc_1","call_id":"call_1234xyz","name":"get_weather","arguments":"{\"location\":\"Paris\"}"}}

event: response.completed
data: {"type":"response.completed","response":{"id":"resp_1","status":"completed"}}

"#;
    let (address, seen) = server(200, answer, false);
    let (parts, shown) = run(&openai::OpenAi::new(&address, keys::Key::new("geheim-2")));
    expect_call(&parts.unwrap(), "Moment.", "call_1234xyz", "Paris");
    assert_eq!(shown, "Moment.");
    let (head, body) = sent(&seen);
    assert!(head.starts_with("post /responses ") && head.contains("authorization: bearer geheim-2"), "{head}");
    assert_eq!((&body["store"], &body["instructions"]), (&json!(false), &json!("Sei kurz.")));
    assert_eq!(body["input"][0]["content"][1]["image_url"], "data:image/png;base64,QUJD");
    assert_eq!(body["input"][1]["arguments"], "{\"location\":\"Graz\"}");
    assert_eq!(body["input"][2], json!({"type": "function_call_output", "call_id": "call_1", "output": "Fehler: kaputt"}));
}

#[test]
fn openrouter_streams_text_and_calls() {
    let answer = r#": OPENROUTER PROCESSING

data: {"id":"gen-1","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"role":"assistant","content":"Gleich."},"finish_reason":null}]}

data: {"id":"gen-1","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_9","type":"function","function":{"name":"get_weather","arguments":""}}]},"finish_reason":null}]}

data: {"id":"gen-1","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"location\": "}}]},"finish_reason":null}]}

data: {"id":"gen-1","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"Rom\"}"}}]},"finish_reason":"tool_calls"}]}

data: {"id":"gen-1","choices":[{"index":0,"delta":{"content":""},"finish_reason":"stop"}],"usage":{"total_tokens":15}}

data: [DONE]

"#;
    let (address, seen) = server(200, answer, false);
    let (parts, shown) = run(&chat::Chat::openrouter(&address, keys::Key::new("geheim-3")));
    expect_call(&parts.unwrap(), "Gleich.", "call_9", "Rom");
    assert_eq!(shown, "Gleich.");
    let (head, body) = sent(&seen);
    assert!(head.starts_with("post /chat/completions ") && head.contains("authorization: bearer geheim-3"), "{head}");
    assert_eq!(body["messages"][1]["content"][1]["image_url"]["url"], "data:image/png;base64,QUJD");
    assert_eq!(body["messages"][3], json!({"role": "tool", "tool_call_id": "call_1", "content": "Fehler: kaputt"}));

    let broken = "data: {\"id\":\"cmpl-1\",\"error\":{\"code\":429,\"message\":\"Provider disconnected\"},\"choices\":[{\"index\":0,\"delta\":{\"content\":\"\"},\"finish_reason\":\"error\"}]}\n\n";
    let (address, _seen) = server(200, broken, false);
    assert_eq!(run(&chat::Chat::openrouter(&address, keys::Key::new("k"))).0.unwrap_err().kind, "limit");
}

#[test]
fn errors_name_the_way_out_and_never_the_key() {
    let secret = "sk-geheim-4711";
    for (status, kind) in [(401, "auth"), (402, "limit"), (403, "auth"), (404, "other"), (429, "limit"), (400, "other"), (503, "offline"), (302, "other")] {
        let body = json!({"error": {"type": "x", "message": format!("Incorrect API key provided: {secret}")}}).to_string();
        let (address, _seen) = server(status, &body, false);
        let error = run(&openai::OpenAi::new(&address, keys::Key::new(secret))).0.unwrap_err();
        assert_eq!(error.kind, kind, "{status}");
        assert!(!error.message.contains("geheim"), "{}", error.message);
    }
    let (address, _seen) = server(400, r#"{"error":{"message":"temperature is not supported"}}"#, false);
    assert!(run(&openai::OpenAi::new(&address, keys::Key::new("k"))).0.unwrap_err().message.contains("temperature"));
}

#[test]
fn stop_cuts_a_silent_stream() {
    let (address, _seen) = server(200, &ANTHROPIC[..ANTHROPIC.find("event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":1}").unwrap()], true);
    let (messages, cancel) = (talk(), Cancel::default());
    let request = Request { model: "m", system: "", messages: &messages, tools: &[], max_tokens: 100 };
    let mut at = Instant::now();
    let result = anthropic::Anthropic::new(&address, keys::Key::new("k")).stream(&request, &cancel, &mut |_| { cancel.stop(); at = Instant::now(); });
    assert_eq!(result.unwrap_err().kind, "stopped");
    assert!(at.elapsed() < Duration::from_millis(300), "{:?}", at.elapsed());
}

/// Liest `answer` in Stücken von `size` Zeichen, wie sie aus dem Strom kommen könnten.
fn read(answer: &str, size: usize) -> (Result<Vec<Part>>, String) {
    let (mut reader, mut shown) = (protocol::Protocol::with_key("k1").reader(), String::new());
    let chars: Vec<char> = answer.chars().collect();
    for piece in chars.chunks(size) { reader.push(&piece.iter().collect::<String>(), &mut |text| shown.push_str(text)); }
    let parts = reader.finish(false, &mut |text| shown.push_str(text));
    (parts, shown)
}

#[test]
fn text_protocol_separates_text_and_calls() {
    let call = "⟦k1 call⟧\n{\"name\": \"get_weather\", \"args\": {\"location\": \"Linz ⟦x⟧\"}}\n⟦k1 end⟧";
    for size in [1, 3, 7, 500] {
        // Nach dem Aufruf erfundene Ergebnisse zählen nicht.
        let (parts, shown) = read(&format!("Ich ⟦schaue⟧ nach.\n{call}\n⟦k1 result 1⟧\nSonne\n{call}"), size);
        expect_call(&parts.unwrap(), "Ich ⟦schaue⟧ nach.", "call_", "Linz ⟦x⟧");
        assert_eq!(shown, "Ich ⟦schaue⟧ nach.\n");
        assert_eq!(read(&format!("{call}\n{call}"), size).0.unwrap().len(), 2);
        // Ein fremder Schlüssel ist gewöhnlicher Text.
        let (parts, shown) = read("Hallo ⟦k2 call⟧{}⟦", size);
        assert!(matches!(&parts.unwrap()[..], [Part::Text(text)] if text == "Hallo ⟦k2 call⟧{}⟦"));
        assert_eq!(shown, "Hallo ⟦k2 call⟧{}⟦");
    }
    assert!(read("⟦k1 call⟧\nkein json\n⟦k1 end⟧", 5).0.is_err());
}

#[test]
fn codex_stays_isolated() {
    let good = json!({"isolatedDynamicTools": true, "instructionSources": [], "thread": {"id": "t", "environments": []}});
    assert!(codex::isolated(&good));
    for (path, value) in [("/isolatedDynamicTools", json!(false)), ("/thread/environments", json!([{"id": "local"}])), ("/thread/environments", Value::Null), ("/instructionSources", json!(["AGENTS.md"]))] {
        let mut bad = good.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert!(!codex::isolated(&bad), "{path}");
    }
    let (messages, tools) = (talk(), tools());
    let request = Request { model: "", system: "", messages: &messages, tools: &tools, max_tokens: 100 };
    for message in [
        json!({"id": 0, "method": "item/commandExecution/requestApproval", "params": {}}),
        json!({"method": "item/started", "params": {"item": {"type": "commandExecution"}}}),
        json!({"method": "rawResponseItem/completed", "params": {"item": {"type": "local_shell_call"}}}),
        json!({"method": "rawResponseItem/completed", "params": {"item": {"type": "function_call", "name": "shell", "call_id": "1", "arguments": "{}"}}}),
        json!({"method": "rawResponseItem/completed", "params": {"item": {"type": "additional_tools", "tools": [{"type": "function", "name": "shell"}]}}}),
    ] {
        assert!(codex::Turn::new(&request, protocol::Protocol::with_key("k").reader()).notice(&message, &mut |_| ()).is_err(), "{message}");
    }
    assert!(!claude_code::harmless(&json!({"tools": ["Bash"], "mcp_servers": []})));
    assert!(!claude_code::harmless(&json!({})));
}

#[test]
fn addresses() {
    assert_eq!(chat::normalize(" localhost:8080/ ").unwrap(), "http://localhost:8080/v1");
    assert_eq!(chat::normalize("https://x.at/api/v1/chat/completions").unwrap(), "https://x.at/api/v1");
    assert_eq!(chat::normalize("x.at").unwrap(), "https://x.at/v1");
    assert!(chat::normalize("file:///c:/x").is_err() && chat::normalize("").is_err());
    assert_eq!(ollama::parse_host(""), "http://127.0.0.1:11434");
    assert_eq!(ollama::parse_host("0.0.0.0"), "http://127.0.0.1:11434");
    assert_eq!(ollama::parse_host("127.0.0.1:11500"), "http://127.0.0.1:11500");
    assert!(http::is_local("http://127.0.0.1:1/v1") && http::is_local("http://[::1]:1") && !http::is_local("http://localhost.evil.com"));
    assert!(!http::is_local("http://localhost@evil.com/"));
}

/// Rundlauf in den echten Windows-Anmeldeinformationen, unter eigenem Namen.
#[test]
fn keys_live_in_the_windows_vault() {
    let id = format!("test-{}", nonce());
    assert!(keys::read(&id).unwrap().is_none());
    keys::write(&id, "abc").unwrap();
    let read = keys::read(&id).unwrap().map(|key| key.expose().to_owned());
    keys::write(&id, "").unwrap();
    assert_eq!(read.as_deref(), Some("abc"));
    assert!(keys::read(&id).unwrap().is_none());
    keys::write(&id, "").unwrap();
    assert!(set_key("claude_code", "x").is_err() && set_key("openai", "a\r\nb: c").is_err());
}

// Öffentlicher Schlüssel und Ausweis aus einem weggeworfenen Testschlüssel, nonce "n-1", für "oaiapp_1".
const MODULUS: &str = "3JOnZ2YKIYB8aXHfG1nMtnUwpwTnXShr__TFnfBeGvUWdJ1QjzGglZn0FSi3YmTedEL8RscfGdr3KyoMb9lUhLRkVc4V5Tqi9MyS8F4_A8UQRLZZZ1-z0uDVIqyAk_V3NO3n5N-ZEefZkq2sGrCTam_Ue7gJPy_8xKatDxZVSbNCU1vZReuexmPQep5dBSUDl5BVvInS41jG_P_Up7IOwJfwu9FAcyk3tc9fy18qSdAIyP262NL7NQUqHkehptpPK3BDy7X-GunmrJc9AzZW0EiPyu-1rcXirYXBZQ7W7-VZkRsrdpC25Tentv-IYN1BklMmmdNbcZ5dEVmmpP0jQQ";
const ID_TOKEN: &str = "eyJhbGciOiJSUzI1NiIsImtpZCI6ImsxIn0.eyJpc3MiOiJodHRwczovL2F1dGgub3BlbmFpLmNvbSIsImF1ZCI6WyJvYWlhcHBfMSJdLCJzdWIiOiJ1c2VyLTEiLCJub25jZSI6Im4tMSIsImV4cCI6NDEwMjQ0NDgwMH0.umcA-aIGGRtLGvJf07FtnPk1-drZXupKn0myvkXtixbvNwXCkrSHOBLJ14A8yuRcGzTlZwiSv9s1TV3PgYeXaRU7yh96lZtq_6N55VFubqNZBg4gzXgjTZ3VTP8O0MitIWn5OMKKF9q1aASCesvmycjJotHhCXmG5diNABsWFvl4p9rkRMIwVE2ccNCFhtQGQhA8XlRVFAGWyzByjXuwrehcJ_TPeucOggeJBPDDinFlh0vkAAXt9CQmRjXOqhVU8m3xJLddtwVJdwS8nHP8QwReuoLHKDkk2XiW34eiUPSNRXJwuEMEPPadj6EgtP7sVPQZN7Tf2d6K4w6tFXMdfw";

/// Anmelden, erneuern, fragen, abmelden: gegen nachgestellte Server, der „Browser“ ist ein Faden.
#[test]
fn chatgpt_sign_in_refresh_and_sign_out() {
    let keyring = json!({"keys": [{"kty": "RSA", "kid": "k1", "alg": "RS256", "n": MODULUS, "e": "AQAB"}]});
    assert!(chatgpt::claims(ID_TOKEN, &keyring, "oaiapp_1", "n-1", 1).is_some());
    for (client, nonce, now) in [("oaiapp_2", "n-1", 1), ("oaiapp_1", "n-2", 1), ("oaiapp_1", "n-1", 5_000_000_000)] {
        assert!(chatgpt::claims(ID_TOKEN, &keyring, client, nonce, now).is_none());
    }
    let (signed, signature) = ID_TOKEN.rsplit_once('.').unwrap();
    let forged = format!("{}A.{signature}", &signed[..signed.len() - 1]);
    assert!(chatgpt::claims(&forged, &keyring, "oaiapp_1", "n-1", 1).is_none());

    let long = "x".repeat(4000);
    let tokens = |access: &str, refresh: &str, expires: u64| (200, json!({"access_token": format!("{access}{long}"), "refresh_token": refresh, "id_token": ID_TOKEN,
        "expires_in": expires, "scope": "openid resource.invoke chatgpt.tokens.use.direct"}).to_string());
    let (auth, asked) = serve(vec![tokens("alt-", "r-1", 0), (200, keyring.to_string()), tokens("neu-", "r-2", 3600), (200, String::new())], false);
    let call = r#"{"type":"response.output_item.done","item":{"type":"function_call","call_id":"c1","namespace":"pellucid","name":"get_weather","arguments":"{\"location\":\"Bozen\"}"}}"#;
    let (api, seen) = server(200, &format!("data: {{\"type\":\"response.output_text.delta\",\"delta\":\"Moment.\"}}\n\ndata: {call}\n\ndata: {{\"type\":\"response.completed\"}}\n\n"), false);
    let store: &'static str = format!("test-{}", nonce()).leak();
    let chatgpt = chatgpt::ChatGpt::test(&auth, &api, store);
    assert!(!chatgpt.signed_in());
    let (send, opened) = channel();
    let attempt = chatgpt::Attempt { state: "s-1".into(), nonce: "n-1".into(), verifier: "v-1".into() };
    let done = chatgpt.sign_in(Some(attempt), &|url| {
        let port = url.split("127.0.0.1%3A").nth(1).unwrap().split('%').next().unwrap().to_owned();
        send.send(url.to_owned()).unwrap();
        std::thread::spawn(move || for state in ["falsch", "s-1"] {
            let mut stream = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
            write!(stream, "GET /auth/callback?code=c%2D1&state={state}&client_id=oaiapp_1 HTTP/1.1\r\nhost: x\r\n\r\n").unwrap();
            let _ = stream.read_to_string(&mut String::new());
        });
    }, &Cancel::default());
    done.unwrap();
    let url = opened.recv().unwrap();
    assert!(url.contains("client_id=dynamic_agent_client&ext_agent_host_id=urn%3Auuid%3A") && url.contains("agent_name_hint=Pellucid"), "{url}");
    let exchange = asked.recv().unwrap();
    assert!(exchange.contains("client_id=oaiapp_1&code=c-1&code_verifier=v-1"), "{exchange}");
    asked.recv().unwrap();
    assert!(chatgpt.signed_in());

    // Der erste Zugang ist sofort abgelaufen, also erneuert Pellucid ihn vor der Anfrage.
    expect_call(&run(&chatgpt).0.unwrap(), "Moment.", "c1", "Bozen");
    assert!(asked.recv().unwrap().contains("grant_type=refresh_token&client_id=oaiapp_1&refresh_token=r-1"));
    let (head, body) = sent(&seen);
    assert!(head.contains("authorization: bearer neu-xxx"));
    assert_eq!((&body["max_output_tokens"], &body["tools"][0]["type"], &body["input"][1]["namespace"]), (&Value::Null, &json!("namespace"), &json!("pellucid")));

    chatgpt.sign_out().unwrap();
    assert!(asked.recv().unwrap().contains("token=r-2&token_type_hint=refresh_token"));
    assert!(!chatgpt.signed_in());
    keys::write_long(store, "").unwrap();
    assert!(keys::read_long(store).unwrap().is_none());
}

/// Der Schlüssel eines eigenen Servers geht nie an eine andere Adresse, und eine Probe speichert nichts.
#[test]
fn compatible_key_stays_with_its_address() {
    let id = format!("test-{}", nonce());
    let key = |base: &str| for_address(keys::read(&id).unwrap(), base).unwrap().map(|key| key.expose().to_owned());
    assert_eq!(bind("geheim-a", "a.example").unwrap(), bind("geheim-a", "https://a.example/v1/").unwrap());
    keys::write(&id, &bind("geheim-a", "https://a.example").unwrap()).unwrap();
    let (same, other, broken) = (key("https://a.example/v1"), key("https://b.example/v1"), for_address(keys::read(&id).unwrap(), ""));
    // Aus der Zeit vor der Bindung: Niemand weiß, wohin er gehört.
    keys::write(&id, "geheim-alt").unwrap();
    let old = key("https://a.example/v1");
    keys::write(&id, "").unwrap();
    assert_eq!((same.as_deref(), other, old), (Some("geheim-a"), None, None));
    assert!(broken.is_err() && bind("geheim-a", "").is_err());

    let (address, seen) = server(200, r#"{"data":[{"id":"m"}]}"#, false);
    assert_eq!(open_with("compatible", &address, " geheim-b ").unwrap().models().unwrap()[0].id, "m");
    assert!(seen.recv().unwrap().to_ascii_lowercase().contains("authorization: bearer geheim-b"));
    assert!(open_with("openai", "", "a\r\nb: c").is_err());
}

/// Abmelden, während eine Erneuerung läuft: Danach darf nichts zurückkommen.
#[test]
fn chatgpt_sign_out_beats_a_running_refresh() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let auth = format!("http://{}", listener.local_addr().unwrap());
    let (send, asked) = channel();
    std::thread::spawn(move || for answer in [r#"{"access_token":"neu","refresh_token":"r-2"}"#, "{}"] {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let (mut line, mut length) = (String::new(), 0);
        while reader.read_line(&mut line).unwrap() > 2 {
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") { length = value.trim().parse().unwrap(); }
            line.clear();
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        send.send(String::from_utf8(body).unwrap()).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        write!(stream, "HTTP/1.1 200 X\r\nconnection: close\r\n\r\n{answer}").unwrap();
    });
    let store: &'static str = format!("test-{}", nonce()).leak();
    keys::write_long(store, r#"{"host":"h","client_id":"c","refresh_token":"r-1","access_token":"alt","expires":0}"#).unwrap();
    let chatgpt = chatgpt::ChatGpt::test(&auth, "http://127.0.0.1:1", store);
    let revoked = std::thread::scope(|scope| {
        scope.spawn(|| chatgpt.models());
        assert!(asked.recv().unwrap().contains("refresh_token=r-1"));
        chatgpt.sign_out().unwrap();
        asked.recv().unwrap()
    });
    let left = chatgpt.signed_in();
    keys::write_long(store, "").unwrap();
    // Widerrufen wird der neue Zugang, nicht der gerade ersetzte.
    assert!(revoked.contains("token=r-2") && !left, "{revoked}");
}
