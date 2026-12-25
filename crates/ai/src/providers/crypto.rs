//! Zufall, SHA-256 und RS256-Prüfung mit den Bordmitteln von Windows.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use windows_sys::Win32::Security::Cryptography::*;

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    // SAFETY: Zeiger und Länge gehören zu `bytes`.
    let status = unsafe { BCryptGenRandom(std::ptr::null_mut(), bytes.as_mut_ptr(), N as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    // Ohne Zufall wären alle Kennungen erratbar, dann lieber gar nicht weiter.
    assert!(status >= 0, "Windows liefert keinen Zufall");
    bytes
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut hash = [0; 32];
    // SAFETY: fester Algorithmus-Handle, alle Zeiger und Längen gehören zu lebenden Puffern.
    let status = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, data.as_ptr(), data.len() as u32, hash.as_mut_ptr(), 32) };
    assert!(status >= 0, "SHA-256 fehlgeschlagen");
    hash
}

pub fn encode(bytes: &[u8]) -> String { URL_SAFE_NO_PAD.encode(bytes) }
pub fn decode(text: &str) -> Option<Vec<u8>> { URL_SAFE_NO_PAD.decode(text).ok() }

/// Gilt die Signatur über `data` für den RSA-Schlüssel aus Modul und Exponent (PKCS#1 v1.5, SHA-256)?
pub fn rs256(modulus: &[u8], exponent: &[u8], data: &[u8], signature: &[u8]) -> bool {
    if modulus.len() < 256 || exponent.is_empty() || exponent.len() > 8 { return false; }
    let mut blob = Vec::new();
    for word in [BCRYPT_RSAPUBLIC_MAGIC, modulus.len() as u32 * 8, exponent.len() as u32, modulus.len() as u32, 0, 0] { blob.extend(word.to_le_bytes()); }
    blob.extend(exponent);
    blob.extend(modulus);
    let hash = sha256(data);
    let padding = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
    let mut key = std::ptr::null_mut();
    // SAFETY: `blob` ist ein vollständiger BCRYPT_RSAPUBLIC_BLOB; alle Zeiger leben während der Aufrufe,
    // und der Schlüssel wird genau einmal freigegeben.
    unsafe {
        if BCryptImportKeyPair(BCRYPT_RSA_ALG_HANDLE, std::ptr::null_mut(), BCRYPT_RSAPUBLIC_BLOB, &mut key, blob.as_ptr(), blob.len() as u32, 0) < 0 { return false; }
        let status = BCryptVerifySignature(key, (&raw const padding).cast(), hash.as_ptr(), 32, signature.as_ptr(), signature.len() as u32, BCRYPT_PAD_PKCS1);
        BCryptDestroyKey(key);
        status == 0
    }
}
