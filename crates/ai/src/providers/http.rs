//! Blockierendes HTTP mit zeilenweisem Strom und schnellem Abbruch.
use super::{clip, error, keys::Key, stopped};
use crate::{Cancel, Error, Result};
use serde_json::Value;
use std::{io::{BufRead, BufReader, Read}, sync::mpsc::{RecvTimeoutError, sync_channel}, time::Duration};
use ureq::{Agent, tls::{RootCerts, TlsConfig, TlsProvider}};

/// So lange darf ein Dienst schweigen. Lokale Modelle laden und lesen lange, bevor etwas kommt.
const SILENCE: Duration = Duration::from_secs(300);
const POLL: Duration = Duration::from_millis(40);
const MAX_LINE: u64 = 16 * 1024 * 1024;
const MAX_ERROR: u64 = 64 * 1024;
const MAX_JSON: u64 = 32 * 1024 * 1024;

/// Wohin, unter welchem Namen und mit welchen Kopfzeilen.
pub struct Endpoint {
    /// Name für Fehlermeldungen.
    pub name: &'static str,
    /// Ohne Schrägstrich am Ende.
    pub base: String,
    pub headers: Vec<(&'static str, String)>,
    pub key: Option<Key>,
}

impl Endpoint {
    /// Lokale Server gehen nie über einen Proxy. Umleitungen folgt Pellucid nicht,
    /// sonst ginge der Schlüssel an eine fremde Adresse.
    fn agent(&self, total: Option<Duration>) -> Agent {
        let mut config = Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .user_agent("Pellucid")
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_per_read(Some(SILENCE))
            .timeout_global(total)
            .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build());
        if is_local(&self.base) { config = config.proxy(None); }
        config.build().new_agent()
    }

    fn header_list(&self) -> Vec<(&'static str, String)> {
        let mut headers = self.headers.clone();
        if let Some(key) = &self.key
            && !headers.iter().any(|(name, _)| *name == "x-api-key")
        {
            headers.push(("authorization", format!("Bearer {}", key.expose())));
        }
        headers
    }

    pub fn get(&self, path: &str, total: Duration) -> Result<Value> {
        let mut request = self.agent(Some(total)).get(format!("{}{path}", self.base));
        for (name, value) in self.header_list() { request = request.header(name, value); }
        let response = request.call().map_err(|error| self.transport(&error))?;
        let status = response.status().as_u16();
        let limit = if status == 200 { MAX_JSON } else { MAX_ERROR };
        let mut body = Vec::new();
        let read = response.into_body().into_reader().take(limit).read_to_end(&mut body);
        if status != 200 { return Err(self.status(status, &String::from_utf8_lossy(&body))); }
        read.map_err(|_| self.lost())?;
        serde_json::from_slice(&body).map_err(|_| self.unreadable())
    }

    /// Schickt `body` und ruft `line` für jede Antwortzeile auf, bis es `true` liefert oder der Strom endet.
    /// Liegt in einem eigenen Thread, damit `cancel` auch greift, wenn der Dienst gerade schweigt.
    pub fn post(&self, path: &str, body: &Value, cancel: &Cancel, line: &mut dyn FnMut(&str) -> Result<bool>) -> Result<()> {
        enum Event { Status(u16, String), Line(String), Lost, Failed(ureq::Error), End }
        /// Reißt die Verbindung ab, sobald `post` endet, egal warum.
        struct Hangup(Option<Agent>);
        impl Drop for Hangup {
            fn drop(&mut self) { if let Some(agent) = self.0.take() { agent.shutdown(); } }
        }

        if cancel.stopped() { return Err(stopped()); }
        let agent = self.agent(None);
        let hangup = Hangup(Some(agent.clone()));
        let mut request = agent.post(format!("{}{path}", self.base)).header("content-type", "application/json");
        for (name, value) in self.header_list() { request = request.header(name, value); }
        let body = body.to_string();
        let (send, receive) = sync_channel(256);
        std::thread::spawn(move || {
            let response = match request.send(body) {
                Ok(response) => response,
                Err(error) => { let _ = send.send(Event::Failed(error)); return }
            };
            let status = response.status().as_u16();
            let mut reader = BufReader::new(response.into_body().into_reader());
            if status != 200 {
                let mut text = Vec::new();
                let _ = reader.take(MAX_ERROR).read_to_end(&mut text);
                let _ = send.send(Event::Status(status, String::from_utf8_lossy(&text).into_owned()));
                return;
            }
            loop {
                let mut line = Vec::new();
                let event = match (&mut reader).take(MAX_LINE).read_until(b'\n', &mut line) {
                    Ok(0) => Event::End,
                    Ok(read) if read as u64 == MAX_LINE => Event::Lost,
                    Ok(_) => Event::Line(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']).to_owned()),
                    Err(_) => Event::Lost,
                };
                let last = !matches!(event, Event::Line(_));
                if send.send(event).is_err() || last { return }
            }
        });
        let result = loop {
            if cancel.stopped() { break Err(stopped()); }
            match receive.recv_timeout(POLL) {
                Ok(Event::Line(text)) => match line(&text) {
                    Ok(false) => {}
                    Ok(true) => break Ok(()),
                    Err(error) => break Err(error),
                },
                Ok(Event::End) => break Ok(()),
                Ok(Event::Status(status, body)) => break Err(self.status(status, &body)),
                Ok(Event::Failed(error)) => break Err(self.transport(&error)),
                Ok(Event::Lost) | Err(RecvTimeoutError::Disconnected) => break Err(self.lost()),
                Err(RecvTimeoutError::Timeout) => {}
            }
        };
        drop(hangup);
        result
    }

    // ---- Fehler, alle ohne Schlüssel

    fn transport(&self, failure: &ureq::Error) -> Error {
        let name = self.name;
        match failure {
            ureq::Error::BadUri(_) | ureq::Error::Http(_) => error("other", format!("Die Adresse von {name} ist ungültig. Prüf sie in den Einstellungen.")),
            ureq::Error::Tls(_) | ureq::Error::NativeTls(_) => error("offline", format!("Die sichere Verbindung zu {name} kam nicht zustande. Prüf Datum und Uhrzeit und ob ein Virenscanner Verbindungen mitliest.")),
            _ if is_local(&self.base) => error("offline", format!("{name} antwortet nicht. Starte das Programm auf diesem Rechner und versuch es noch einmal.")),
            _ => error("offline", format!("{name} ist nicht erreichbar. Prüf deine Internetverbindung.")),
        }
    }
    pub fn lost(&self) -> Error {
        error("offline", format!("Die Verbindung zu {} ist mitten in der Antwort abgerissen. Versuch es noch einmal.", self.name))
    }
    pub fn unreadable(&self) -> Error {
        error("other", format!("{} hat unverständlich geantwortet. Prüf die Adresse in den Einstellungen.", self.name))
    }

    /// Übersetzt eine Fehlerantwort. Der Wortlaut des Dienstes kommt nur mit, wo er hilft.
    pub fn status(&self, status: u16, body: &str) -> Error {
        let name = self.name;
        let value: Value = serde_json::from_str(body).unwrap_or_default();
        let detail = &value["error"];
        let text = detail["message"].as_str().or(detail.as_str()).or(value["message"].as_str()).unwrap_or_default();
        let code = detail["code"].as_str().or(detail["type"].as_str()).unwrap_or_default();
        let says = self.quote(text);
        if matches!(code, "insufficient_quota" | "billing_error") {
            return error("limit", format!("Das Guthaben bei {name} ist aufgebraucht. Lade es im Konto von {name} auf."));
        }
        if code == "context_length_exceeded" || text.contains("prompt is too long") || text.contains("maximum context length") {
            return error("other", "Das Gespräch ist zu lang für dieses Modell. Fang ein neues Gespräch an.");
        }
        match code {
            "subscription_sharing_usage_limit_exceeded" => return error("limit", "Dein ChatGPT-Kontingent für Pellucid ist aufgebraucht. Sieh unter chatgpt.com/settings/usage nach, wann es weitergeht."),
            "subscription_sharing_user_not_eligible" => return error("auth", "Mit diesem ChatGPT-Konto lässt sich das Abo nicht in Pellucid nutzen. Nimm ein anderes Konto oder einen API-Schlüssel."),
            _ => {}
        }
        match status {
            401 => error("auth", format!("{name} nimmt den Schlüssel nicht an. Trag in den Einstellungen einen gültigen Schlüssel ein.")),
            402 => error("limit", format!("Das Guthaben bei {name} ist aufgebraucht. Lade es im Konto von {name} auf.")),
            403 => error("auth", format!("{name} erlaubt diese Anfrage mit deinem Schlüssel nicht. Prüf im Konto von {name} die Rechte des Schlüssels oder nimm ein anderes Modell.{says}")),
            404 => error("other", format!("{name} kennt dieses Modell oder diese Adresse nicht. Wähl in den Einstellungen ein anderes Modell.{says}")),
            413 => error("other", "Die Anfrage ist zu groß. Fang ein neues Gespräch an oder nimm weniger Seiten dazu."),
            429 => error("limit", format!("{name} bremst gerade, weil zu viele Anfragen kamen oder dein Limit erreicht ist. Warte kurz und versuch es noch einmal.")),
            500.. => error("offline", format!("{name} hat gerade eine Störung oder ist überlastet. Versuch es in ein paar Minuten noch einmal.")),
            _ => error("other", format!("{name} hat die Anfrage abgelehnt (Fehler {status}). Versuch es mit einem anderen Modell.{says}")),
        }
    }

    /// Wortlaut des Dienstes, sofern er nichts enthält, was wie ein Schlüssel aussieht.
    fn quote(&self, text: &str) -> String {
        let secret = self.key.as_ref().is_some_and(|key| text.contains(key.expose()));
        if text.trim().is_empty() || secret || text.contains("sk-") || text.contains("Bearer") { return String::new(); }
        format!(" Meldung: „{}“", clip(text, 240))
    }
}

/// Schickt ein Formular (OAuth). Liefert Status und JSON, auch bei Fehlern des Dienstes.
pub fn form(name: &'static str, url: &str, fields: &[(&str, &str)], total: Duration) -> Result<(u16, Value)> {
    let place = Endpoint { name, base: url.into(), headers: Vec::new(), key: None };
    let response = place.agent(Some(total)).post(url).send_form(fields.iter().copied()).map_err(|error| place.transport(&error))?;
    let status = response.status().as_u16();
    let mut body = Vec::new();
    response.into_body().into_reader().take(MAX_ERROR).read_to_end(&mut body).map_err(|_| place.lost())?;
    Ok((status, serde_json::from_slice(&body).unwrap_or_default()))
}

/// Zeigt die Adresse auf diesen Rechner?
pub fn is_local(url: &str) -> bool {
    let host = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = host.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let host = if let Some(rest) = host.strip_prefix('[') { rest.split(']').next().unwrap_or_default() } else { host.split(':').next().unwrap_or_default() };
    host.eq_ignore_ascii_case("localhost") || host == "::1" || host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
}

/// Server-Sent Events: sammelt `data:`-Zeilen, eine Leerzeile schließt das Ereignis ab.
#[derive(Default)]
pub struct Sse(String);
impl Sse {
    pub fn line(&mut self, line: &str) -> Option<String> {
        if line.is_empty() {
            return if self.0.is_empty() { None } else { Some(std::mem::take(&mut self.0)) };
        }
        // Kommentare (`: OPENROUTER PROCESSING`), `event:`, `id:` und `retry:` braucht hier niemand.
        if let Some(data) = line.strip_prefix("data:") {
            if !self.0.is_empty() { self.0.push('\n'); }
            self.0.push_str(data.strip_prefix(' ').unwrap_or(data));
        }
        None
    }
}
