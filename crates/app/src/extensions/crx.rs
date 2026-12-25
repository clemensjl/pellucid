//! Pakete aus dem Store: Echtheit prüfen und sicher auspacken. Alles hier ist fremdes Material,
//! darum kein Zugriff ohne Längenprüfung.
use flate2::{Crc, read::DeflateDecoder};
use std::{collections::HashSet, ffi::c_void, fs, io::Read, path::{Path, PathBuf}};
use windows::Win32::{Foundation::{HLOCAL, LocalFree}, Security::Cryptography::*};

/// Kennung eines Fehlers, den Text dazu hat die Oberfläche (`ext.err.*`).
pub type Res<T> = Result<T, &'static str>;

/// Ordner ineinander.
const MAX_DEPTH: usize = 24;
const MAX_FILES: usize = 20_000;
const MAX_FILE: u64 = 128 << 20;
const MAX_TOTAL: u64 = 512 << 20;

pub fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let mut out = [0; 32];
    let mut hash = BCRYPT_HASH_HANDLE::default();
    unsafe {
        _ = BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut hash, None, None, 0);
        for part in parts { for piece in part.chunks(1 << 30) { _ = BCryptHashData(hash, piece, 0); } }
        _ = BCryptFinishHash(hash, &mut out, 0);
        _ = BCryptDestroyHash(hash);
    }
    out
}

/// Kennung einer Erweiterung: die ersten 16 Bytes der Prüfsumme ihres Schlüssels, geschrieben mit a bis p.
pub fn id_of(key: &[u8]) -> String { letters(&sha256(&[key])[..16]) }
fn letters(bytes: &[u8]) -> String {
    bytes.iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect()
}
pub fn valid_id(id: &str) -> bool { id.len() == 32 && id.bytes().all(|c| (b'a'..=b'p').contains(&c)) }

// ---- Unterschrift

/// Felder einer Protobuf-Nachricht mit ihren Bytes. Andere Feldarten kommen in CRX3 nicht vor.
fn fields(mut data: &[u8]) -> Option<Vec<(u64, &[u8])>> {
    fn number(data: &mut &[u8]) -> Option<u64> {
        let mut n = 0u64;
        for shift in (0..64).step_by(7) {
            let (first, rest) = data.split_first()?;
            *data = rest;
            n |= ((first & 127) as u64) << shift;
            if first & 128 == 0 { return Some(n) }
        }
        None
    }
    let mut all = vec![];
    while !data.is_empty() {
        let tag = number(&mut data)?;
        if tag & 7 != 2 { return None }
        let len = number(&mut data)?.try_into().ok()?;
        let (body, rest) = data.split_at_checked(len)?;
        data = rest;
        all.push((tag >> 3, body));
    }
    Some(all)
}

fn u32_at(data: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
}
fn u16_at(data: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?) as usize)
}

/// Prüft ein CRX3-Paket gegen die erwartete Kennung. Gibt den Schlüssel und das ZIP darin zurück.
/// Es zählt die Unterschrift genau des Schlüssels, aus dem die Kennung entsteht, über Kennung und Inhalt.
pub fn verify<'a>(file: &'a [u8], id: &str) -> Res<(&'a [u8], &'a [u8])> {
    let head = (|| {
        let head = u32_at(file, 8)?;
        (file.get(..4)? == b"Cr24" && u32_at(file, 4)? == 3).then_some(())?;
        file.get(12..)?.split_at_checked(head)
    })();
    let (head, zip) = head.ok_or("format")?;
    let head = fields(head).ok_or("format")?;
    let signed = head.iter().find(|f| f.0 == 10_000).map(|f| f.1).ok_or("format")?;
    let named = fields(signed).ok_or("format")?.into_iter().find(|f| f.0 == 1).map(|f| letters(f.1)).ok_or("format")?;
    if named != id { return Err("identity") }
    let hash = sha256(&[b"CRX3 SignedData\0", &(signed.len() as u32).to_le_bytes(), signed, zip]);
    for (kind, proof) in head {
        if kind != 2 && kind != 3 { continue }
        let proof = fields(proof).ok_or("format")?;
        let part = |n| proof.iter().find(|f| f.0 == n).map(|f| f.1);
        let (Some(key), Some(signature)) = (part(1), part(2)) else { continue };
        if id_of(key) == id {
            return if check(key, &hash, signature, kind == 2) { Ok((key, zip)) } else { Err("signature") };
        }
    }
    Err("identity")
}

/// Unterschrift mit RSA (PKCS#1) oder ECDSA (P-256) über Windows prüfen.
fn check(key: &[u8], hash: &[u8], signature: &[u8], rsa: bool) -> bool {
    let mut info: *mut CERT_PUBLIC_KEY_INFO = std::ptr::null_mut();
    let mut size = 0;
    unsafe {
        let out = Some(&mut info as *mut _ as *mut c_void);
        if CryptDecodeObjectEx(X509_ASN_ENCODING, X509_PUBLIC_KEY_INFO, key, CRYPT_DECODE_ALLOC_FLAG, None, out, &mut size).is_err() || info.is_null() { return false }
        let mut handle = BCRYPT_KEY_HANDLE::default();
        let loaded = CryptImportPublicKeyInfoEx2(X509_ASN_ENCODING, info, Default::default(), None, &mut handle).is_ok();
        LocalFree(Some(HLOCAL(info as _)));
        if !loaded { return false }
        let good = if rsa {
            let padding = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
            BCryptVerifySignature(handle, Some(&padding as *const _ as *const c_void), hash, signature, BCRYPT_PAD_PKCS1).is_ok()
        } else {
            plain(signature).is_some_and(|s| BCryptVerifySignature(handle, None, hash, &s, BCRYPT_FLAGS(0)).is_ok())
        };
        _ = BCryptDestroyKey(handle);
        good
    }
}

/// ECDSA-Unterschrift aus der DER-Verpackung holen: zwei Zahlen zu je 32 Bytes.
fn plain(der: &[u8]) -> Option<[u8; 64]> {
    let mut rest = der.strip_prefix(&[0x30])?;
    rest = rest.get(1..)?;
    let mut out = [0; 64];
    for half in out.chunks_mut(32) {
        let len = *rest.strip_prefix(&[2])?.first()? as usize;
        let (number, next) = rest.get(2..)?.split_at_checked(len)?;
        rest = next;
        let number = &number[number.iter().take_while(|b| **b == 0).count()..];
        half.get_mut(32usize.checked_sub(number.len())?..)?.copy_from_slice(number);
    }
    Some(out)
}

// ---- Auspacken

/// Wohin eine Datei des Pakets gehört. `None` bei allem, was aus dem Ordner hinauszeigt oder unter Windows etwas anderes meint.
fn target(name: &str) -> Option<PathBuf> {
    // Länger kann Chromium unter Windows nicht öffnen.
    if name.len() > 220 || name.matches('/').count() >= MAX_DEPTH { return None }
    let mut path = PathBuf::new();
    for part in name.split('/') {
        let bad = part.is_empty() || part.len() > 200 || part.ends_with(['.', ' '])
            || part.contains(|c: char| c.is_control() || matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'));
        let stem = part.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
        let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
            || (stem.strip_prefix("COM").or(stem.strip_prefix("LPT"))).is_some_and(|n| n.chars().count() == 1);
        if bad || device { return None }
        path.push(part);
    }
    Some(path)
}

/// Namen mit `_` am Anfang behält sich Chromium vor. WebView2 lehnt die ganze Erweiterung ab, wenn dort etwas Fremdes liegt.
pub fn reserved(name: &str) -> bool { name.starts_with('_') && name != "_locales" }

/// Packt ein ZIP in einen neuen Ordner aus.
pub fn unpack(zip: &[u8], to: &Path) -> Res<()> {
    // Das Verzeichnis steht am Ende, dahinter nur noch ein Kommentar von höchstens 64 KB.
    let end = (zip.len().saturating_sub(66_000)..zip.len().saturating_sub(21)).rev()
        .find(|i| zip.get(*i..*i + 4) == Some(b"PK\x05\x06")).ok_or("format")?;
    let count = u16_at(zip, end + 10).ok_or("format")?;
    let mut at = u32_at(zip, end + 16).ok_or("format")?;
    if count > MAX_FILES { return Err("size") }
    let (mut total, mut seen) = (0u64, HashSet::new());
    for _ in 0..count {
        let entry = zip.get(at..).filter(|e| e.starts_with(b"PK\x01\x02")).ok_or("format")?;
        let word = |i| u16_at(entry, i).ok_or("format");
        let long = |i| u32_at(entry, i).ok_or("format");
        let (flags, method, crc, packed, size) = (word(8)?, word(10)?, long(16)?, long(20)?, long(24)? as u64);
        let (name, extra, comment, start) = (word(28)?, word(30)?, word(32)?, long(42)?);
        let name = std::str::from_utf8(entry.get(46..46 + name).ok_or("format")?).map_err(|_| "path")?;
        at += 46 + name.len() + extra + comment;
        if name.split('/').next().is_some_and(reserved) || name.ends_with('/') { continue }
        let path = target(name).ok_or("path")?;
        // Windows unterscheidet Groß und Klein nicht: Zwei solche Dateien überschrieben sich.
        if !seen.insert(name.to_lowercase()) { return Err("path") }
        total += size;
        if size > MAX_FILE || total > MAX_TOTAL { return Err("size") }
        if flags & 1 != 0 || !matches!(method, 0 | 8) { return Err("format") }
        let local = zip.get(start..).filter(|l| l.starts_with(b"PK\x03\x04")).ok_or("format")?;
        let skip = 30 + u16_at(local, 26).ok_or("format")? + u16_at(local, 28).ok_or("format")?;
        let body = local.get(skip..).and_then(|b| b.get(..packed)).ok_or("format")?;
        let mut data = Vec::with_capacity(size.min(1 << 20) as usize);
        // Ein Byte mehr als angekündigt genügt, um eine falsche Angabe zu bemerken.
        let read = if method == 8 { DeflateDecoder::new(body).take(size + 1).read_to_end(&mut data) } else { body.take(size + 1).read_to_end(&mut data) };
        let mut sum = Crc::new();
        sum.update(&data);
        if read.is_err() || data.len() as u64 != size || sum.sum() as usize != crc { return Err("format") }
        let path = to.join(path);
        path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| fs::write(path, data)).map_err(|_| "disk")?;
    }
    Ok(())
}

/// Kopiert einen Entwicklerordner, ohne Versteckte, `node_modules` und Verknüpfungen.
pub fn copy(from: &Path, to: &Path) -> Res<()> {
    fn walk(from: &Path, to: &Path, depth: usize, left: &mut (usize, u64)) -> Res<()> {
        fs::create_dir_all(to).map_err(|_| "disk")?;
        for item in fs::read_dir(from).map_err(|_| "disk")?.flatten() {
            let (name, kind) = (item.file_name(), item.file_type().map_err(|_| "disk")?);
            let text = name.to_string_lossy();
            if text.starts_with('.') || text == "node_modules" || kind.is_symlink() || (depth == 0 && reserved(&text)) { continue }
            if kind.is_dir() { if depth >= MAX_DEPTH { return Err("size") } walk(&item.path(), &to.join(&name), depth + 1, left)?; continue }
            let size = item.metadata().map_err(|_| "disk")?.len();
            left.0 = left.0.checked_sub(1).ok_or("size")?;
            left.1 = left.1.checked_sub(size).ok_or("size")?;
            fs::copy(item.path(), to.join(&name)).map_err(|_| "disk")?;
        }
        Ok(())
    }
    walk(from, to, 0, &mut (MAX_FILES, MAX_TOTAL))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut out, mut list) = (vec![], vec![]);
        for (name, data) in files {
            let mut packed = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::fast());
            packed.write_all(data).unwrap();
            let (packed, start) = (packed.finish().unwrap(), out.len() as u32);
            let mut sum = Crc::new();
            sum.update(data);
            let mut info = vec![20, 0, 0, 0, 8, 0, 0, 0, 0, 0];
            for n in [sum.sum(), packed.len() as u32, data.len() as u32] { info.extend(n.to_le_bytes()) }
            info.extend((name.len() as u16).to_le_bytes());
            info.extend([0, 0]);
            out.extend([b"PK\x03\x04", &info[..], name.as_bytes(), &packed].concat());
            list.extend([b"PK\x01\x02\x14\0", &info[..], &[0; 10], &start.to_le_bytes(), name.as_bytes()].concat());
        }
        let (n, at) = ((files.len() as u16).to_le_bytes(), (out.len() as u32).to_le_bytes());
        out.extend([&list[..], b"PK\x05\x06\0\0\0\0", &n, &n, &(list.len() as u32).to_le_bytes(), &at, &[0, 0]].concat());
        out
    }
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pellucid-crx-{}-{name}", std::process::id()));
        _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn unpacks_only_into_its_folder() {
        let dir = folder("gut");
        unpack(&zip(&[("manifest.json", b"{}"), ("_metadata/x.json", b"weg"), ("_locales/de/m.json", b"da"), ("js/a.js", &[7; 5000])]), &dir).unwrap();
        assert_eq!(fs::read(dir.join("js/a.js")).unwrap(), [7; 5000]);
        assert!(dir.join("_locales/de/m.json").exists() && !dir.join("_metadata").exists());
        _ = fs::remove_dir_all(&dir);
        for name in ["../a", "a/../../b", "/a", "C:/a", "a\\b", "a:b", "nul.txt", "x/COM1", "a.", "a//b"] {
            assert_eq!(unpack(&zip(&[(name, b"x")]), &folder("boese")), Err("path"), "{name}");
        }
        for name in ["a/".repeat(30) + "x", ["x".repeat(150), "y".repeat(150)].join("/")] { assert_eq!(unpack(&zip(&[(&name, b"x")]), &folder("tief")), Err("path"), "{name}") }
        assert_eq!(unpack(&zip(&[("a.js", b"1"), ("A.js", b"2")]), &folder("doppelt")), Err("path"));
        _ = fs::remove_dir_all(folder("doppelt"));
    }

    #[test]
    fn broken_archives_fail_quietly() {
        let good = zip(&[("a.js", &[1; 300]), ("b.js", &[2; 300])]);
        let dir = folder("kaputt");
        for cut in 0..good.len() { _ = unpack(&good[..cut], &dir); }
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 0xff;
            _ = unpack(&bad, &dir);
        }
        // Größe im Verzeichnis kleiner als der wirkliche Inhalt
        let mut lie = good.clone();
        let at = lie.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        lie[at + 24] = 10;
        lie[at + 25] = 0;
        assert_eq!(unpack(&lie, &dir), Err("format"));
        _ = fs::remove_dir_all(&dir);
    }

    /// Echte Pakete: `PELLUCID_CRX=<ordner mit kennung.crx> cargo test -p pellucid -- --ignored real_packages`
    #[test]
    #[ignore = "braucht Pakete aus dem Store"]
    fn real_packages() {
        for file in fs::read_dir(std::env::var("PELLUCID_CRX").unwrap()).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "crx")) {
            let (data, id) = (fs::read(file.path()).unwrap(), file.path().file_stem().unwrap().to_string_lossy().into_owned());
            let (key, archive) = verify(&data, &id).unwrap();
            assert_eq!(id_of(key), id);
            let dir = folder(&id);
            unpack(archive, &dir).unwrap();
            assert!(dir.join("manifest.json").exists());
            _ = fs::remove_dir_all(&dir);
            assert_eq!(verify(&data, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"), Err("identity"));
            let mut bad = data.clone();
            *bad.last_mut().unwrap() ^= 1;
            assert_eq!(verify(&bad, &id), Err("signature"));
            for cut in (0..2000).step_by(7) { assert!(verify(&data[..cut], &id).is_err()) }
        }
    }
}
