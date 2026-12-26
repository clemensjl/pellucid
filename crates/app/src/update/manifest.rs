//! Das Update-Manifest: unterschrieben, streng gelesen, und der Weg dorthin.
//! Vertraut wird nur der Unterschrift. Woher die Datei kam und wohin umgeleitet wurde, zählt nicht.
use serde_json::{Value, json};
use std::{io::Read, path::Path, time::Duration};
use windows::Win32::Security::Cryptography::{BCRYPT_ALG_HANDLE, BCryptHash};

/// Steht vor dem unterschriebenen Text, damit eine Unterschrift für anderes hier nie gilt.
/// `tools/veroeffentlichen.ps1` benutzt denselben Satz.
const PURPOSE: &str = "pellucid-update-1\n";
/// Größer ist kein Pellucid. Die fertige exe hat rund 10 MB, der Entwicklerbau ein Mehrfaches.
const LARGEST: u64 = 120 << 20;

pub type Version = [u32; 3];

/// Nur `1.2.3`. Alles andere ist kein Update.
pub fn version(text: &str) -> Option<Version> {
    let mut parts = text.split('.').map(|p| (!p.is_empty() && p.bytes().all(|c| c.is_ascii_digit())).then(|| p.parse().ok()).flatten());
    let found = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(found)
}

pub fn own_version() -> Version { version(crate::brand::VERSION).unwrap_or_default() }

pub fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let text = text.trim();
    if text.len() != N * 2 || !text.is_ascii() { return None }
    let mut out = [0; N];
    for (byte, pair) in out.iter_mut().zip(text.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub version: Version,
    /// Ältere Versionen als diese können nicht direkt wechseln und brauchen den Download von Hand.
    pub oldest: Version,
    pub size: u64,
    pub sha256: [u8; 32],
    notes: [String; 2],
}

impl Manifest {
    pub fn name(&self) -> String { self.version.map(|n| n.to_string()).join(".") }
    pub fn notes(&self) -> Value { json!({"de": self.notes[0], "en": self.notes[1]}) }

    /// Passt diese Datei Byte für Byte zum Manifest?
    pub fn fits(&self, file: &Path) -> bool {
        std::fs::metadata(file).is_ok_and(|m| m.len() == self.size) && std::fs::read(file).is_ok_and(|bytes| sha256(&bytes) == self.sha256)
    }
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut hash = [0; 32];
    // BCRYPT_SHA256_ALG_HANDLE, ein fester Griff von Windows. Scheitert der Aufruf, bleiben Nullen, und die passen nie.
    _ = unsafe { BCryptHash(BCRYPT_ALG_HANDLE(0x41 as _), None, bytes, &mut hash) };
    hash
}

/// Erst die Unterschrift, dann der Inhalt.
pub fn open(envelope: &str, key: &[u8; 32]) -> Option<Manifest> {
    use ed25519_compact::{PublicKey, Signature};
    let envelope: Value = serde_json::from_str(envelope).ok()?;
    let signed = envelope["signed"].as_str()?;
    let signature = Signature::from_slice(&unhex::<64>(envelope["signature"].as_str()?)?).ok()?;
    PublicKey::from_slice(key).ok()?.verify(format!("{PURPOSE}{signed}"), &signature).ok()?;
    let m: Value = serde_json::from_str(signed).ok()?;
    let note = |lang: &str| m["notes"][lang].as_str().unwrap_or_default().chars().take(1200).collect::<String>();
    Some(Manifest {
        version: version(m["version"].as_str()?)?,
        oldest: version(m["oldest"].as_str()?)?,
        size: m["size"].as_u64().filter(|n| (1..=LARGEST).contains(n))?,
        sha256: unhex(m["sha256"].as_str()?)?,
        notes: [note("de"), note("en")],
    })
}

/// Nur https, auch nach jeder Umleitung. Der Entwicklerbau darf an einen Server auf dem eigenen PC.
fn agent(url: &str) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let local = cfg!(debug_assertions) && url.starts_with("http://127.0.0.1:");
    ureq::Agent::config_builder()
        .https_only(!local)
        .max_redirects(5)
        .user_agent(crate::brand::NAME)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(900)))
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into()
}

/// "missing": GitHub antwortet, hat dort aber nichts. Alles andere ist "offline".
pub fn fetch_text(url: &str) -> Result<String, &'static str> {
    let mut response = agent(url).get(url).call().map_err(|e| if matches!(e, ureq::Error::StatusCode(404)) { "missing" } else { "offline" })?;
    response.body_mut().with_config().limit(64 << 10).read_to_string().map_err(|_| "offline")
}

/// Lädt höchstens so viel, wie im Manifest steht. `progress` bekommt den Anteil von 0 bis 1.
pub fn fetch_file(url: &str, size: u64, to: &Path, mut progress: impl FnMut(f64)) -> Result<(), &'static str> {
    let mut response = agent(url).get(url).call().map_err(|_| "offline")?;
    let mut body = response.body_mut().with_config().limit(size).reader();
    let mut file = std::fs::File::create(to).map_err(|_| "folder")?;
    let (mut buffer, mut got, mut told) = (vec![0; 64 << 10], 0u64, 0.0);
    loop {
        let n = body.read(&mut buffer).map_err(|_| if got < size { "offline" } else { "damaged" })?;
        if n == 0 { break }
        std::io::Write::write_all(&mut file, &buffer[..n]).map_err(|_| "folder")?;
        got += n as u64;
        let share = got as f64 / size as f64;
        if share - told >= 0.04 { told = share; progress(share) }
    }
    file.sync_all().map_err(|_| "folder")
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use ed25519_compact::{KeyPair, Seed};

    pub fn pair() -> KeyPair { KeyPair::from_seed(Seed::new([7; 32])) }
    pub fn manifest(version: Version, content: &[u8]) -> Manifest {
        Manifest { version, oldest: [0, 0, 0], size: content.len() as u64, sha256: sha256(content), notes: Default::default() }
    }
    fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }
    fn envelope(signed: &str, purpose: &str) -> String {
        json!({"signed": signed, "signature": hex(&*pair().sk.sign(format!("{purpose}{signed}"), None))}).to_string()
    }

    #[test]
    fn only_signed_manifests() {
        let text = json!({"version": "0.2.0", "oldest": "0.1.0", "size": 3, "sha256": hex(&sha256(b"abc")), "notes": {"de": "Neu", "en": "New"}}).to_string();
        let good = envelope(&text, PURPOSE);
        let m = open(&good, &pair().pk).unwrap();
        assert_eq!((m.version, m.name().as_str(), m.notes()["en"].as_str()), ([0, 2, 0], "0.2.0", Some("New")));
        // SHA-256 von "abc" aus FIPS 180-2.
        assert_eq!(hex(&m.sha256), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(open(&good.replace("0.2.0", "0.3.0"), &pair().pk), None);
        assert_eq!(open(&envelope(&text, "etwas anderes\n"), &pair().pk), None);
        assert_eq!(open(&good, &unhex(include_str!("../../../../assets/update-key.pub")).unwrap()), None);
        // Gültig unterschrieben, aber unbrauchbar.
        for (from, to) in [("0.2.0", "0.2"), ("\"size\":3", "\"size\":999999999999"), ("ba7816bf", "")] {
            assert!(text.contains(from));
            assert_eq!(open(&envelope(&text.replace(from, to), PURPOSE), &pair().pk), None);
        }
    }

    #[test]
    fn versions() {
        assert!(version("0.10.0") > version("0.9.9"));
        for bad in ["", "1.2", "1.2.3.4", "1.2.x", "1.+2.3", "1.2.3-beta", "99999999999.0.0"] { assert_eq!(version(bad), None, "{bad}") }
    }

    /// Ohne https geht nichts hinaus, auch nicht zum eigenen PC, wenn die Quelle GitHub ist.
    #[test]
    fn only_https() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let error = agent(crate::brand::HOME).get(format!("http://{}/", server.local_addr().unwrap())).call().unwrap_err();
        assert!(matches!(error, ureq::Error::RequireHttpsOnly(_)), "{error}");
    }

    /// Gegenprobe für `tools/veroeffentlichen.ps1`: Prüft einen Ordner mit `update.json` und `pellucid.exe`
    /// mit demselben Code und Schlüssel wie der Browser.
    #[test]
    #[ignore = "braucht PELLUCID_RELEASE_DIR"]
    fn published() {
        let dir = std::path::PathBuf::from(std::env::var_os("PELLUCID_RELEASE_DIR").unwrap());
        let key = unhex(include_str!("../../../../assets/update-key.pub")).unwrap();
        let m = open(&std::fs::read_to_string(dir.join("update.json")).unwrap(), &key).expect("Unterschrift oder Inhalt ungültig");
        assert_eq!(m.version, own_version());
        assert!(m.fits(&dir.join("pellucid.exe")), "Größe oder Prüfsumme falsch");
    }
}
