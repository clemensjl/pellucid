//! „Sign in with ChatGPT“ für lokale quelloffene Programme: eigene Anmeldung im Browser, danach
//! Anfragen an die Responses API über das ChatGPT-Abo, ohne weiteres Programm auf dem Rechner.
//! https://developers.openai.com/siwc/token-sharing-open-source
//!
//! Alles liegt in den Windows-Anmeldeinformationen, nichts in Dateien.
use super::{crypto, error, http::{Endpoint, form}, keys::{self, Key}, openai::{self, OpenAi}, stopped};
use crate::{Cancel, Error, Model, Part, Provider, Request, Result};
use serde_json::{Value, json};
use std::{io::{BufRead, BufReader, Read, Write}, net::{TcpListener, TcpStream}, sync::{Mutex, MutexGuard}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

const AUTH: &str = "https://auth.openai.com";
/// Fester Einstieg für die erste Anmeldung. Danach gilt die Kennung, die OpenAI vergibt.
const REGISTER: &str = "dynamic_agent_client";
const SCOPES: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
const PLAN: &str = "chatgpt.tokens.use.direct";
const RESOURCE: &str = "https://api.openai.com/v1";
const TIMEOUT: Duration = Duration::from_secs(30);
/// So lange darf die Anmeldung im Browser dauern.
const PATIENCE: Duration = Duration::from_secs(600);

pub struct ChatGpt { auth: String, api: String, store: &'static str }

/// Zufallswerte eines Anmeldeversuchs.
pub struct Attempt { pub state: String, pub nonce: String, pub verifier: String }
impl Attempt {
    fn new() -> Self {
        let value = || crypto::encode(&crypto::random::<32>());
        Self { state: value(), nonce: value(), verifier: value() }
    }
}

fn signed_out() -> Error { error("auth", "Du bist nicht mit ChatGPT angemeldet. Melde dich in den Einstellungen unter KI an.") }
fn sign_in_failed(why: &str) -> Error { error("auth", format!("Die Anmeldung bei ChatGPT hat nicht geklappt: {why} Versuch es noch einmal.")) }
fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs()) }

/// Wer den Datensatz ändert, hält diese Sperre vom Lesen bis zum Schreiben. Sonst schriebe eine laufende
/// Erneuerung die Anmeldung nach dem Abmelden wieder zurück.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl ChatGpt {
    pub fn new() -> Self {
        // Zum Ausprobieren ohne echtes Konto: anderer Anmeldeserver, eigener Platz im Tresor.
        #[cfg(debug_assertions)]
        if let Ok(server) = std::env::var("PELLUCID_TEST_AUTH") { return Self { api: format!("{server}/v1"), auth: server, store: "chatgpt-probe" } }
        Self { auth: AUTH.into(), api: openai::BASE.into(), store: "chatgpt" }
    }
    #[cfg(test)]
    pub fn test(auth: &str, api: &str, store: &'static str) -> Self { Self { auth: auth.into(), api: api.into(), store } }

    fn load(&self) -> Result<Value> {
        Ok(keys::read_long(self.store)?.and_then(|text| serde_json::from_str(text.expose()).ok()).unwrap_or_else(|| json!({})))
    }
    fn save(&self, record: &Value) -> Result<()> { keys::write_long(self.store, &record.to_string()) }

    pub fn signed_in(&self) -> bool { self.load().is_ok_and(|record| record["refresh_token"].is_string()) }

    /// Meldet an. `open` öffnet eine Adresse im Browser. Wartet, bis der Nutzer fertig ist, oder bis `cancel`.
    pub fn sign_in(&self, attempt: Option<Attempt>, open: &dyn Fn(&str), cancel: &Cancel) -> Result<()> {
        let attempt = attempt.unwrap_or_else(Attempt::new);
        let record = {
            let _alone = alone();
            let mut record = self.load()?;
            if !record["host"].is_string() {
                record["host"] = json!(host_id());
                self.save(&record)?;
            }
            record
        };
        let listener = TcpListener::bind("127.0.0.1:0").and_then(|listener| { listener.set_nonblocking(true)?; Ok(listener) })
            .map_err(|_| sign_in_failed("Pellucid konnte keine lokale Adresse für die Rückkehr öffnen."))?;
        let port = listener.local_addr().map_err(|_| sign_in_failed("Es gibt keine lokale Adresse für die Rückkehr."))?.port();
        let redirect = format!("http://127.0.0.1:{port}/auth/callback");
        let known = record["client_id"].as_str().map(str::to_owned);
        let challenge = crypto::encode(&crypto::sha256(attempt.verifier.as_bytes()));
        let mut query = vec![
            ("client_id", known.as_deref().unwrap_or(REGISTER)),
            ("ext_agent_host_id", record["host"].as_str().unwrap_or_default()),
            ("response_type", "code"), ("redirect_uri", &redirect), ("scope", SCOPES), ("resource", RESOURCE),
            ("state", &attempt.state), ("nonce", &attempt.nonce), ("code_challenge_method", "S256"), ("code_challenge", &challenge),
        ];
        if known.is_none() { query.push(("agent_name_hint", "Pellucid")); }
        if let Some(hint) = record["id_token"].as_str().filter(|_| known.is_some()) { query.push(("id_token_hint", hint)); }
        // Wer die Nutzung des Abos beim letzten Mal abgelehnt hat, wird sonst nie wieder danach gefragt.
        if known.is_some() && record["declined"] == true { query.push(("prompt", "consent")); }
        let query: Vec<String> = query.into_iter().map(|(name, value)| format!("{name}={}", escape(value))).collect();
        open(&format!("{}/api/accounts/authorize?{}", self.auth, query.join("&")));

        let back = wait(&listener, &attempt.state, cancel)?;
        let field = |name: &str| back.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str());
        match field("error") {
            Some("access_denied") => return Err(error("auth", "Du hast die Anmeldung bei ChatGPT abgebrochen.")),
            Some(_) => return Err(sign_in_failed("OpenAI hat sie abgelehnt.")),
            None => {}
        }
        if field("iss").is_some_and(|issuer| issuer != AUTH) { return Err(sign_in_failed("Die Antwort kam nicht von OpenAI.")); }
        let client = match (&known, field("client_id")) {
            (Some(known), Some(new)) if known != new => return Err(sign_in_failed("OpenAI hat eine fremde Kennung geschickt.")),
            (Some(known), _) => known.clone(),
            (None, Some(new)) if new != REGISTER => new.to_owned(),
            _ => return Err(sign_in_failed("OpenAI hat Pellucid keine Kennung gegeben.")),
        };
        let code = field("code").ok_or_else(|| sign_in_failed("Die Antwort war unvollständig."))?;
        let (status, tokens) = form("OpenAI", &format!("{}/api/accounts/oauth/token", self.auth), &[
            ("grant_type", "authorization_code"), ("client_id", &client), ("code", code), ("code_verifier", &attempt.verifier),
            ("redirect_uri", &redirect), ("resource", RESOURCE),
        ], TIMEOUT)?;
        if status != 200 { return Err(sign_in_failed("OpenAI hat den Code nicht angenommen.")); }
        let keyring = Endpoint { name: "OpenAI", base: self.auth.clone(), headers: Vec::new(), key: None }.get("/.well-known/jwks.json", TIMEOUT)?;
        let claims = tokens["id_token"].as_str().and_then(|token| claims(token, &keyring, &client, &attempt.nonce, now()))
            .ok_or_else(|| sign_in_failed("Der Ausweis von OpenAI war ungültig."))?;
        // Die Anmeldung im Browser dauert Minuten. Inzwischen kann abgebrochen, abgemeldet oder erneuert worden sein.
        let _alone = alone();
        if cancel.stopped() { return Err(stopped()); }
        let mut record = self.load()?;
        if record["client_id"].as_str() != known.as_deref() { return Err(sign_in_failed("Die gespeicherte Anmeldung hat sich inzwischen geändert.")); }
        if record["subject"].as_str().is_some_and(|known| claims["sub"] != known) {
            return Err(error("auth", "Das ist ein anderes ChatGPT-Konto als bisher. Melde dich in Pellucid zuerst ab, dann mit dem neuen Konto an."));
        }
        // Die Kennung bleibt auch ohne Erlaubnis, sonst legt jeder Versuch eine neue an.
        record["client_id"] = json!(client);
        record["subject"] = claims["sub"].clone();
        let declined = !tokens["scope"].as_str().is_some_and(|scopes| scopes.split(' ').any(|scope| scope == PLAN));
        record["declined"] = json!(declined);
        self.save(&record)?;
        if declined {
            return Err(error("auth", "Pellucid darf dein ChatGPT-Abo nicht nutzen. Erlaub es bei der Anmeldung oder nimm einen API-Schlüssel."));
        }
        self.keep(record, &tokens)
    }

    /// Übernimmt ein vollständiges Token-Paket in den Datensatz.
    fn keep(&self, mut record: Value, tokens: &Value) -> Result<()> {
        if !tokens["access_token"].is_string() || !tokens["refresh_token"].is_string() { return Err(sign_in_failed("OpenAI hat keinen Zugang geschickt.")); }
        for name in ["access_token", "refresh_token", "id_token"] {
            if tokens[name].is_string() { record[name] = tokens[name].clone(); }
        }
        record["expires"] = json!(now() + tokens["expires_in"].as_u64().unwrap_or(3600));
        self.save(&record)
    }

    /// Meldet ab und widerruft den Zugang bei OpenAI. Danach ist auch ein anderes Konto möglich.
    pub fn sign_out(&self) -> Result<()> {
        let _alone = alone();
        let record = self.load()?;
        let revoked = match (record["refresh_token"].as_str(), record["client_id"].as_str()) {
            (Some(token), Some(client)) => form("OpenAI", &format!("{}/api/accounts/oauth/revoke", self.auth),
                &[("token", token), ("token_type_hint", "refresh_token"), ("client_id", client)], TIMEOUT).is_ok_and(|(status, _)| status == 200),
            _ => true,
        };
        // Nur die Kennung dieses Rechners bleibt.
        self.save(&json!({"host": record["host"]}))?;
        if revoked { Ok(()) } else {
            Err(error("offline", "Du bist in Pellucid abgemeldet, OpenAI war aber nicht erreichbar. Trenn Pellucid zusätzlich in den Einstellungen von ChatGPT."))
        }
    }

    /// Ein gültiger Zugang, bei Bedarf erneuert. Jede Erneuerung ersetzt auch das alte `refresh_token`,
    /// darum läuft immer nur eine.
    fn token(&self) -> Result<Key> {
        let _alone = alone();
        let mut record = self.load()?;
        let (Some(refresh), Some(client)) = (record["refresh_token"].as_str(), record["client_id"].as_str()) else { return Err(signed_out()) };
        if record["expires"].as_u64().is_some_and(|expires| expires > now() + 120)
            && let Some(token) = record["access_token"].as_str()
        {
            return Ok(Key::new(token));
        }
        let (status, tokens) = form("OpenAI", &format!("{}/api/accounts/oauth/token", self.auth),
            &[("grant_type", "refresh_token"), ("client_id", client), ("refresh_token", refresh), ("resource", RESOURCE)], TIMEOUT)?;
        if status == 200 {
            let token = tokens["access_token"].as_str().map(Key::new).ok_or_else(signed_out)?;
            self.keep(record, &tokens)?;
            return Ok(token);
        }
        let code = tokens["error"]["code"].as_str().or(tokens["error"].as_str()).unwrap_or_default();
        if matches!(code, "invalid_grant" | "invalid_refresh_token" | "token_expired" | "refresh_token_expired" | "refresh_token_invalidated" | "refresh_token_reused") {
            for name in ["access_token", "refresh_token"] { record[name] = Value::Null; }
            self.save(&record)?;
            return Err(error("auth", "Deine Anmeldung bei ChatGPT ist abgelaufen. Melde dich in den Einstellungen unter KI neu an."));
        }
        Err(error("offline", "Die Anmeldung bei ChatGPT ließ sich nicht erneuern. Prüf deine Internetverbindung und versuch es noch einmal."))
    }

    fn api(&self) -> Result<OpenAi> { Ok(OpenAi::plan(&self.api, self.token()?)) }
}

/// Aus „Schlüssel falsch“ wird hier „Anmeldung ungültig“.
fn translate(failure: Error) -> Error {
    if failure.kind == "auth" && failure.message.contains("Trag in den Einstellungen") {
        return error("auth", "ChatGPT nimmt deine Anmeldung nicht mehr an. Melde dich in den Einstellungen unter KI neu an.");
    }
    failure
}

impl Provider for ChatGpt {
    fn stream(&self, request: &Request, cancel: &Cancel, text: &mut dyn FnMut(&str)) -> Result<Vec<Part>> {
        if cancel.stopped() { return Err(stopped()); }
        self.api()?.stream(request, cancel, text).map_err(translate)
    }
    fn models(&self) -> Result<Vec<Model>> { self.api()?.models().map_err(translate) }
    fn check(&self) -> Result<()> { self.models().map(drop) }
}

/// Bleibende, undurchsichtige Kennung dieses Rechners (UUID v4). Kein Geheimnis.
fn host_id() -> String {
    let mut b: [u8; 16] = crypto::random();
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let hex: String = b.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("urn:uuid:{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

fn escape(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
fn unescape(text: &str) -> String {
    let (bytes, mut out, mut at) = (text.as_bytes(), Vec::new(), 0);
    while at < bytes.len() {
        let hex = bytes.get(at + 1..at + 3).and_then(|hex| std::str::from_utf8(hex).ok()).and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => { out.push(byte); at += 2; }
            (b'+', _) => out.push(b' '),
            (byte, _) => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Wartet auf die Rückkehr aus dem Browser. Aufrufe mit falschem `state` stammen nicht
/// von unserer Anmeldung und beenden sie auch nicht.
fn wait(listener: &TcpListener, state: &str, cancel: &Cancel) -> Result<Vec<(String, String)>> {
    let start = Instant::now();
    while start.elapsed() < PATIENCE {
        if cancel.stopped() { return Err(stopped()); }
        let Ok((mut stream, _)) = listener.accept() else { std::thread::sleep(Duration::from_millis(50)); continue };
        let back = callback(&stream).filter(|back| back.iter().any(|(name, value)| name == "state" && value == state));
        let (status, words) = match &back {
            Some(back) if back.iter().any(|(name, _)| name == "error") => ("200 OK", "Die Anmeldung wurde abgebrochen. Du kannst diese Seite schließen."),
            Some(_) => ("200 OK", "Fertig. Pellucid macht gleich von selbst weiter."),
            None => ("404 Not Found", "Hier gibt es nichts."),
        };
        let page = format!("<!doctype html><html lang=de><meta charset=utf-8><title>Pellucid</title><p>{words}</p></html>");
        let _ = write!(stream, "HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\ncache-control: no-store\r\nreferrer-policy: no-referrer\r\nconnection: close\r\n\r\n{page}", page.len());
        if let Some(back) = back { return Ok(back); }
    }
    Err(sign_in_failed("Es hat zu lange gedauert."))
}

/// Die Angaben aus `GET /auth/callback?…`.
fn callback(stream: &TcpStream) -> Option<Vec<(String, String)>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut reader = BufReader::new(stream.take(32 * 1024));
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    // Den Rest der Kopfzeilen abholen, sonst bricht Windows die Verbindung vor der Antwort ab.
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|read| read > 2) { line.clear(); }
    let query = first.strip_prefix("GET /auth/callback?")?.split(' ').next()?;
    Some(query.split('&').filter_map(|pair| pair.split_once('=')).map(|(name, value)| (unescape(name), unescape(value))).collect())
}

/// Prüft den Ausweis (ID-Token): Unterschrift, Aussteller, Empfänger, Ablauf und unser `nonce`.
pub fn claims(token: &str, keyring: &Value, client: &str, nonce: &str, now: u64) -> Option<Value> {
    let (signed, signature) = token.rsplit_once('.')?;
    let (head, body) = signed.split_once('.')?;
    let head: Value = serde_json::from_slice(&crypto::decode(head)?).ok()?;
    if head["alg"] != "RS256" { return None; }
    let key = keyring["keys"].as_array()?.iter().find(|key| key["kty"] == "RSA" && key["kid"] == head["kid"])?;
    let part = |name: &str| crypto::decode(key[name].as_str()?);
    if !crypto::rs256(&part("n")?, &part("e")?, signed.as_bytes(), &crypto::decode(signature)?) { return None; }
    let claims: Value = serde_json::from_slice(&crypto::decode(body)?).ok()?;
    let ours = claims["aud"] == client || claims["aud"].as_array().is_some_and(|all| all.iter().any(|one| one == client));
    (ours && claims["iss"] == AUTH && claims["nonce"] == nonce && claims["exp"].as_u64()? > now && claims["sub"].is_string()).then_some(claims)
}
