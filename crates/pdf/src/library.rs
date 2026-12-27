//! Die mitgelieferte PDFium-DLL: liegt gepackt in der exe und wird beim ersten PDF in den Datenordner gelegt.
//! Geladen wird sie nur, wenn ihre Prüfsumme stimmt. Danach bleibt sie für alle anderen schreibgeschützt offen,
//! damit niemand sie zwischen Prüfen und Laden austauscht.
use std::{fs::{File, OpenOptions}, io::{Read, Write}, os::windows::fs::OpenOptionsExt, path::{Path, PathBuf}, sync::Mutex};
use windows::{
    Win32::{Security::{*, Authorization::*, Cryptography::*}, Foundation::{HLOCAL, LocalFree}, Storage::FileSystem::FILE_SHARE_READ},
    core::{PCWSTR, w},
};

const PACKED: &[u8] = include_bytes!("../../../assets/pdfium/pdfium.dll.gz");
/// SHA-256 der entpackten DLL. Herkunft in `assets/pdfium/HERKUNFT.md`.
pub const SHA256: &str = "1e87882fd4e480fc1ced12d6fb5c1b39f0d920f00a228832422cc8bbc128cb8f";

static READY: Mutex<Option<(PathBuf, File)>> = Mutex::new(None);

fn hex(hash: &[u8]) -> String { hash.iter().map(|b| format!("{b:02x}")).collect() }
pub fn sha256(data: &[u8]) -> String {
    let mut hash = [0u8; 32];
    let ok = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash) }.is_ok();
    if ok { hex(&hash) } else { String::new() }
}
/// Dieselbe Prüfsumme Stück für Stück, für Dateien, die nicht im Speicher liegen.
pub struct Hash(BCRYPT_HASH_HANDLE);
impl Hash {
    pub fn new() -> Option<Hash> {
        let mut h = BCRYPT_HASH_HANDLE::default();
        unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0) }.is_ok().then_some(Hash(h))
    }
    pub fn add(&mut self, data: &[u8]) -> bool { unsafe { BCryptHashData(self.0, data, 0) }.is_ok() }
    pub fn end(self) -> Option<String> {
        let mut hash = [0u8; 32];
        unsafe { BCryptFinishHash(self.0, &mut hash, 0) }.is_ok().then(|| hex(&hash))
    }
}
impl Drop for Hash { fn drop(&mut self) { unsafe { _ = BCryptDestroyHash(self.0) } } }

/// Öffnet die Datei so, dass sie niemand mehr ändern oder löschen kann, und prüft dann ihren Inhalt.
fn check(path: &Path) -> Option<File> {
    let mut file = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(path).ok()?;
    let mut data = Vec::with_capacity(8 << 20);
    file.read_to_end(&mut data).ok()?;
    (sha256(&data) == SHA256).then_some(file)
}

/// Der abgesicherte Prozess darf nur lesen, was für alle App-Container freigegeben ist.
fn share_with_sandbox(path: &Path) -> bool {
    let name: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
    unsafe {
        let mut parsed = PSECURITY_DESCRIPTOR::default();
        // Eigentümer und System alles, App-Container nur lesen und ausführen.
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(w!("D:P(A;;FA;;;OW)(A;;FA;;;SY)(A;;FA;;;BA)(A;;GRGX;;;AC)"), SDDL_REVISION_1, &mut parsed, None).is_err() { return false }
        let ok = SetFileSecurityW(PCWSTR(name.as_ptr()), DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION, parsed).as_bool();
        LocalFree(Some(HLOCAL(parsed.0)));
        ok
    }
}

/// Pfad der geprüften DLL. Blockiert, beim allerersten Mal rund eine Zehntelsekunde.
pub fn ready(dir: &Path) -> Result<PathBuf, String> {
    let mut ready = READY.lock().map_err(|_| "lock")?;
    if let Some((path, _)) = &*ready { return Ok(path.clone()) }
    let (path, file) = install(dir)?;
    *ready = Some((path.clone(), file));
    Ok(path)
}
fn install(dir: &Path) -> Result<(PathBuf, File), String> {
    let folder = dir.join("pdf");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let path = folder.join(format!("pdfium-{}.dll", &SHA256[..12]));
    let file = match check(&path) {
        Some(file) => file,
        None => {
            // Alte Fassungen gehören zu einer früheren Version.
            for old in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                if old.file_name().to_string_lossy().starts_with("pdfium-") { _ = std::fs::remove_file(old.path()) }
            }
            let part = folder.join(format!("pdfium-{}.part", std::process::id()));
            let mut data = Vec::with_capacity(8 << 20);
            flate2::read::GzDecoder::new(PACKED).read_to_end(&mut data).map_err(|e| e.to_string())?;
            File::create(&part).and_then(|mut f| f.write_all(&data)).map_err(|e| e.to_string())?;
            if !share_with_sandbox(&part) { return Err("acl".into()) }
            // Scheitert auch, wenn ein zweites Fenster sie gerade hingelegt hat. Dann zählt dessen Datei, geprüft wird sie genauso.
            let moved = std::fs::rename(&part, &path);
            if moved.is_err() { _ = std::fs::remove_file(&part) }
            match (check(&path), moved) { (Some(file), _) => file, (None, Err(e)) => return Err(e.to_string()), _ => return Err("checksum".into()) }
        }
    };
    Ok((path, file))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_changed_library_is_replaced_and_then_locked() {
        let dir = std::env::temp_dir().join(format!("pellucid-pdf-{}", std::process::id()));
        let file = dir.join("pdf").join(format!("pdfium-{}.dll", &super::SHA256[..12]));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"MZ something else").unwrap();
        assert!(super::check(&file).is_none());
        let (path, open) = super::install(&dir).unwrap();
        assert_eq!(path, file);
        // Ein zweites Fenster nimmt dieselbe Datei, obwohl das erste sie hält.
        assert_eq!(super::install(&dir).unwrap().0, file);
        assert!(std::fs::write(&file, b"x").is_err() && std::fs::remove_file(&file).is_err());
        drop(open);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
