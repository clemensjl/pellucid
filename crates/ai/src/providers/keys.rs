//! Schlüssel in den Windows-Anmeldeinformationen, Ziel `Pellucid/<anbieter>`.
//! Ablauf nach `zephium-credentials/src/windows.rs` (Zephium, MPL-2.0), stark gekürzt.
use super::error;
use crate::Result;
use std::ptr;
use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
use windows_sys::Win32::Security::Credentials::*;

/// Ein API-Schlüssel. Hat bewusst kein `Debug` und kein `Display`.
#[derive(Clone)]
pub struct Key(String);
impl Key {
    pub fn new(key: &str) -> Self { Self(key.into()) }
    /// Nur für Kopfzeilen.
    pub fn expose(&self) -> &str { &self.0 }
}

fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain([0]).collect() }
fn target(id: &str) -> Vec<u16> { wide(&format!("Pellucid/{id}")) }

fn failed(what: &str) -> crate::Error {
    // SAFETY: liest nur den letzten Fehler dieses Threads.
    let code = unsafe { GetLastError() };
    error("other", format!("Windows konnte den Schlüssel nicht {what} (Fehler {code}). Öffne die Anmeldeinformationsverwaltung von Windows und versuch es dann noch einmal."))
}

pub fn read(id: &str) -> Result<Option<Key>> {
    let name = target(id);
    let mut found: *mut CREDENTIALW = ptr::null_mut();
    // SAFETY: `name` ist nullterminiert und lebt, `found` zeigt auf gültigen Platz.
    if unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) } == 0 {
        // SAFETY: wie oben.
        return if unsafe { GetLastError() } == ERROR_NOT_FOUND { Ok(None) } else { Err(failed("lesen")) };
    }
    // SAFETY: CredReadW hat einen gültigen Eintrag geliefert, der bis CredFree lebt.
    // Der Puffer wird vor der Freigabe überschrieben.
    let bytes = unsafe {
        let entry = &*found;
        let mut bytes = Vec::new();
        if !entry.CredentialBlob.is_null() {
            let blob = std::slice::from_raw_parts_mut(entry.CredentialBlob, entry.CredentialBlobSize as usize);
            bytes.extend_from_slice(blob);
            blob.fill(0);
        }
        CredFree(found.cast());
        bytes
    };
    Ok(String::from_utf8(bytes).ok().filter(|key| !key.is_empty()).map(Key))
}

/// Ein Eintrag fasst nur 2560 Bytes, ein Token-Paket braucht mehr: Es liegt in Stücken `<id>.<satz>.<n>`,
/// `<id>` nennt den gültigen Satz und die Zahl der Stücke. So bleibt der alte Satz, bis der neue ganz da ist.
pub fn read_long(id: &str) -> Result<Option<Key>> {
    let Some((set, count)) = place(id)? else { return Ok(None) };
    let mut text = String::new();
    for n in 0..count {
        let Some(piece) = read(&format!("{id}.{set}.{n}"))? else { return Ok(None) };
        text.push_str(&piece.0);
    }
    Ok(Some(Key(text)))
}

fn place(id: &str) -> Result<Option<(char, usize)>> {
    Ok(read(id)?.and_then(|place| { let mut chars = place.0.chars(); Some((chars.next()?, chars.as_str().parse().ok()?)) }))
}

/// `text` muss ASCII sein (JSON mit Tokens). Leer löscht alles.
pub fn write_long(id: &str, text: &str) -> Result<()> {
    let old = place(id)?;
    let set = if old.is_some_and(|(set, _)| set == 'a') { 'b' } else { 'a' };
    let pieces: Vec<&str> = text.as_bytes().chunks(2400).filter_map(|piece| std::str::from_utf8(piece).ok()).collect();
    for (n, piece) in pieces.iter().enumerate() { write(&format!("{id}.{set}.{n}"), piece)?; }
    write(id, &if pieces.is_empty() { String::new() } else { format!("{set}{}", pieces.len()) })?;
    if let Some((set, count)) = old {
        for n in 0..count { write(&format!("{id}.{set}.{n}"), "")?; }
    }
    Ok(())
}

pub fn write(id: &str, key: &str) -> Result<()> {
    let mut name = target(id);
    if key.is_empty() {
        // SAFETY: `name` ist nullterminiert und lebt.
        if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0
            // SAFETY: liest nur den letzten Fehler dieses Threads.
            && unsafe { GetLastError() } != ERROR_NOT_FOUND
        {
            return Err(failed("löschen"));
        }
        return Ok(());
    }
    if key.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return Err(error("auth", "Der Schlüssel ist zu lang. Kopier nur den Schlüssel selbst."));
    }
    let mut blob = key.as_bytes().to_vec();
    let entry = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: name.as_mut_ptr(),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: alle Zeiger in `entry` zeigen auf Puffer, die den Aufruf überleben.
    let done = unsafe { CredWriteW(&entry, 0) } != 0;
    let result = if done { Ok(()) } else { Err(failed("speichern")) };
    blob.fill(0);
    result
}
