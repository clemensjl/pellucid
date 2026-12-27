//! Eine Datei, wie sie beim Öffnen war. Andere Programme dürfen sie weiter ändern, wir müssen es nur merken.
use std::{fs::{File, OpenOptions}, os::windows::{fs::{FileExt, OpenOptionsExt}, io::AsRawHandle}, path::Path, sync::OnceLock};
use windows::Win32::{Foundation::HANDLE, Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle}};

use crate::library::Hash;

/// Länge, Änderungszeit und Kennung. Sind sie gleich, ist es dieselbe unveränderte Datei.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stamp { len: u64, at: u64, id: (u32, u64) }
impl Stamp {
    fn of(file: &File) -> Option<Stamp> {
        let mut i = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut i) }.ok()?;
        let both = |high: u32, low: u32| (high as u64) << 32 | low as u64;
        Some(Stamp { len: both(i.nFileSizeHigh, i.nFileSizeLow), at: both(i.ftLastWriteTime.dwHighDateTime, i.ftLastWriteTime.dwLowDateTime), id: (i.dwVolumeSerialNumber, both(i.nFileIndexHigh, i.nFileIndexLow)) })
    }
    /// Was gerade an diesem Ort liegt.
    pub fn at(path: &Path) -> Option<Stamp> { Stamp::of(&open(path).ok()?) }
}

/// Zum Lesen, ohne jemanden zu stören: Andere dürfen die Datei weiter ändern, ersetzen und löschen.
fn open(path: &Path) -> std::io::Result<File> { OpenOptions::new().read(true).share_mode(7).open(path) }
/// Prüfsumme über den ganzen Inhalt.
fn sum(file: &File) -> Option<String> {
    let (mut hash, mut piece, mut at) = (Hash::new()?, vec![0; 1 << 20], 0);
    loop {
        let n = file.seek_read(&mut piece, at).ok()?;
        if n == 0 { return hash.end() }
        if !hash.add(piece.get(..n)?) { return None }
        at += n as u64;
    }
}

pub struct Base { pub file: File, pub len: u64, stamp: Stamp, mark: OnceLock<String> }
impl Base {
    pub fn open(path: &Path) -> Option<Base> {
        let file = open(path).ok()?;
        let stamp = Stamp::of(&file)?;
        Some(Base { len: stamp.len, stamp, file, mark: OnceLock::new() })
    }
    fn fresh(&self) -> bool { Stamp::of(&self.file) == Some(self.stamp) }
    /// Prüfsumme des Inhalts von damals. Gerechnet wird erst, wenn sie jemand braucht. `None`: Da war er schon ein anderer.
    pub fn mark(&self) -> Option<String> {
        if let Some(m) = self.mark.get() { return Some(m.clone()) }
        let m = sum(&self.file)?;
        self.fresh().then(|| self.mark.get_or_init(|| m).clone())
    }
    /// Steht in der offenen Datei noch, was beim Öffnen darin stand? Ersetzt jemand sie am selben Ort, bleibt unsere, wie sie war.
    pub fn intact(&self) -> bool { self.fresh() || self.mark.get().is_some_and(|m| sum(&self.file).as_ref() == Some(m)) }
    /// Liegt an diesem Ort noch genau dieser Inhalt?
    pub fn is_at(&self, path: &Path) -> bool { lies_at(path, self.stamp, || self.mark()) }
    /// Zum Wiedererkennen, ohne die Datei offen zu halten.
    pub fn seal(&self) -> Option<Seal> { Some(Seal { stamp: self.stamp, mark: self.mark()? }) }
}
fn lies_at(path: &Path, stamp: Stamp, mark: impl FnOnce() -> Option<String>) -> bool {
    let Ok(there) = open(path) else { return false };
    let Some(now) = Stamp::of(&there) else { return false };
    now == stamp || now.len == stamp.len && mark().is_some_and(|m| sum(&there) == Some(m))
}

/// Eine selbst gespeicherte Datei. Offen gehalten ließe sie sich auf manchen Laufwerken nicht noch einmal ersetzen.
#[derive(Clone, Debug)]
pub struct Seal { stamp: Stamp, pub mark: String }
impl Seal { pub fn is_at(&self, path: &Path) -> bool { lies_at(path, self.stamp, || Some(self.mark.clone())) } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_foreign_change_shows() {
        let dir = std::env::temp_dir().join(format!("pellucid-base-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.pdf"), dir.join("b.pdf"));
        let mut bytes = vec![7u8; 300_000];
        std::fs::write(&a, &bytes).unwrap();
        let base = Base::open(&a).unwrap();
        let mark = base.mark().unwrap();
        assert_eq!(mark, crate::library::sha256(&bytes));
        assert!(base.intact() && base.is_at(&a) && !base.is_at(&b));
        // Neu geschrieben, aber derselbe Inhalt: keine Änderung.
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(&a, &bytes).unwrap();
        assert!(base.intact() && base.is_at(&a));
        // Ein paar Bytes in der Mitte, gleiche Länge. Die Prüfsumme bleibt die von damals.
        bytes[150_000] = 1;
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(&a, &bytes).unwrap();
        assert!(!base.intact() && !base.is_at(&a) && base.mark() == Some(mark));
        // Kam die Änderung vor der ersten Prüfsumme, gibt es keine mehr.
        let late = Base::open(&a).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(&a, b"kurz").unwrap();
        assert!(late.mark().is_none() && !late.intact());
        // Am selben Ort ersetzt: Was offen ist, bleibt ganz, dort liegt aber etwas anderes.
        let kept = Base::open(&a).unwrap();
        std::fs::write(&b, b"lang").unwrap();
        std::fs::rename(&b, &a).unwrap();
        assert!(kept.intact() && !kept.is_at(&a));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
