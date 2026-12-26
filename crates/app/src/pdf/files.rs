//! Speichern, Anhängen, Merken. Alles, was Platte oder Dialog braucht, läuft neben dem Fenster-Thread.
use serde_json::{Value, json};
use std::{fs::{File, OpenOptions}, io::{Read, Seek, SeekFrom, Write}, path::{Path, PathBuf}, rc::Rc, sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}}, time::{SystemTime, UNIX_EPOCH}};
use windows::{
    Win32::{Foundation::HWND, System::Com::*, UI::Shell::{Common::COMDLG_FILTERSPEC, *}},
    core::{HSTRING, PCWSTR, w},
};

use super::{SERVED, Source, ask, event, same};
use crate::{background, browser::Browser, ui_thread, wide};

// ---- Gemerktes: letzte Stelle je Datei, Unterschriften

const PLACES: usize = 300;

pub fn load_book(dir: &Path) -> Value {
    std::fs::read(dir.join("pdf.json")).ok().and_then(|f| serde_json::from_slice(&f).ok()).unwrap_or_else(|| json!({}))
}
fn write_book(b: &Browser) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    static WRITTEN: Mutex<u64> = Mutex::new(0);
    let Some(book) = &b.pdf.book else { return };
    let (file, text, nr) = (b.dir.join("pdf.json"), book.to_string(), NEXT.fetch_add(1, Ordering::Relaxed));
    background(move || {
        let Ok(mut written) = WRITTEN.lock() else { return };
        if *written > nr { return }
        *written = nr;
        let part = file.with_extension("part");
        if let Err(e) = std::fs::write(&part, text).and_then(|_| std::fs::rename(&part, &file)) { eprintln!("pdf.json: {e}") }
    });
}
/// Gemerkt wird unter einer Prüfsumme, damit die Datei keinen zweiten Verlauf ergibt.
fn key(url: &str) -> String { pellucid_pdf::library::sha256(url.split('#').next().unwrap_or_default().as_bytes()).chars().take(24).collect() }

pub fn place(b: &Browser, tab: u32) -> Value {
    let Some(d) = b.pdf.docs.get(&tab) else { return Value::Null };
    b.pdf.book.as_ref().map_or(Value::Null, |book| book["places"][key(&d.url)].clone())
}
pub fn keep_place(b: &mut Browser, tab: u32, v: &Value) {
    let Some(d) = b.pdf.docs.get(&tab).filter(|d| !d.only_here) else { return };
    let key = key(&d.url);
    let Some(book) = &mut b.pdf.book else { return };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if !book["places"].is_object() { book["places"] = json!({}) }
    book["places"][key] = json!({"page": v["page"], "y": v["y"], "fit": v["fit"], "zoom": v["zoom"], "turn": v["turn"], "dark": v["dark"], "t": now});
    if let Some(all) = book["places"].as_object_mut() && all.len() > PLACES {
        let oldest = all.iter().min_by_key(|(_, p)| p["t"].as_u64().unwrap_or(0)).map(|(k, _)| k.clone());
        if let Some(k) = oldest { all.remove(&k); }
    }
    write_book(b);
}
pub fn forget_places(b: &mut Browser) {
    if let Some(book) = &mut b.pdf.book { book["places"] = json!({}); return write_book(b) }
    let dir = b.dir.clone();
    background(move || {
        let book = load_book(&dir);
        ui_thread::remote(move |b| { b.pdf.book.get_or_insert(book)["places"] = json!({}); write_book(b) });
    });
}
pub fn signs(b: &Browser) -> Value { b.pdf.book.as_ref().map_or(Value::Null, |book| book["signs"].clone()) }
pub fn keep_signs(b: &mut Browser, list: &Value) {
    if list.as_array().is_none_or(|l| l.len() > 5) || list.to_string().len() > 400_000 { return }
    if let Some(book) = &mut b.pdf.book { book["signs"] = list.clone(); write_book(b) }
}

// ---- Dialoge

fn dialog(owner: isize, save: Option<&str>, title: &str) -> Option<PathBuf> {
    unsafe {
        let ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let pick = || -> windows::core::Result<PathBuf> {
            let dialog: IFileDialog = if save.is_some() { CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)? } else { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)? };
            let title = wide(title);
            dialog.SetTitle(PCWSTR(title.as_ptr()))?;
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("PDF"), pszSpec: w!("*.pdf") }])?;
            dialog.SetDefaultExtension(w!("pdf"))?;
            if let Some(name) = save { dialog.SetFileName(&HSTRING::from(name))? }
            let more = if save.is_some() { FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST } else { FOS_FILEMUSTEXIST };
            dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | more)?;
            dialog.Show(Some(HWND(owner as _)))?;
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_hstring().to_os_string();
            CoTaskMemFree(Some(name.0 as _));
            Ok(path.into())
        };
        let path = pick().ok();
        if ready { CoUninitialize() }
        path
    }
}
/// Ein Name, den Windows annimmt.
fn clean(name: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(120).collect();
    let name = name.trim().trim_end_matches('.');
    if name.is_empty() { "Dokument.pdf".into() } else if name.to_ascii_lowercase().ends_with(".pdf") { name.into() } else { format!("{name}.pdf") }
}

// ---- Speichern

/// Daneben schreiben, prüfen, dann erst an den Platz setzen. Bis dahin bleibt eine vorhandene Datei unberührt.
struct Part { file: File, part: PathBuf, path: PathBuf }
impl Part {
    fn new(path: PathBuf) -> std::io::Result<Part> {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let part = path.with_file_name(format!("~{name}.{}.part", std::process::id()));
        let file = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&part)?;
        Ok(Part { file, part, path })
    }
    fn finish(mut self) -> std::io::Result<PathBuf> {
        let mut head = [0; 5];
        let done = self.file.seek(SeekFrom::Start(0)).and_then(|_| self.file.read_exact(&mut head)).and_then(|_| self.file.sync_all());
        let good = done.and_then(|_| if &head == b"%PDF-" { Ok(()) } else { Err(std::io::ErrorKind::InvalidData.into()) });
        let Part { file, part, path } = self;
        drop(file);
        match good.and_then(|_| std::fs::rename(&part, &path)) {
            Ok(()) => Ok(path),
            Err(e) => { _ = std::fs::remove_file(&part); Err(e) }
        }
    }
}

fn copy(source: &Source, out: &mut File) -> std::io::Result<()> {
    match source {
        Source::File { file, len, .. } => {
            let (mut at, mut piece) = (0, vec![0; 1 << 20]);
            while at < *len {
                let n = std::os::windows::fs::FileExt::seek_read(file.as_ref(), &mut piece, at)?;
                if n == 0 { return Err(std::io::ErrorKind::UnexpectedEof.into()) }
                out.write_all(&piece[..n])?;
                at += n as u64;
            }
            Ok(())
        }
        Source::Net { stream, .. } => {
            let s = stream.lock().map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
            if s.state() != pellucid_pdf::stream::State::Done { return Err(std::io::ErrorKind::WouldBlock.into()) }
            out.write_all(s.bytes())
        }
    }
}

/// Schreibt das Dokument nach `part`. `done` läuft im Hintergrund.
fn write(b: &mut Browser, tab: u32, id: u64, edited: bool, mut part: Part, done: impl FnOnce(std::io::Result<PathBuf>) + Send + 'static) {
    let Some(d) = same(b, tab, id) else { return };
    if !edited {
        let Some(source) = d.source.clone() else { return };
        return background(move || done(match copy(&source, &mut part.file) { Ok(()) => part.finish(), Err(e) => { _ = part.finish(); Err(e) } }));
    }
    let handle = d.worker.as_ref().map_or(0, |w| w.give_file(&part.file));
    ask(b, tab, json!({"cmd": "save", "handle": handle}), move |_, v| {
        let good = v["good"] == true;
        background(move || {
            let Part { part: temp, .. } = &part;
            let temp = temp.clone();
            done(if good { part.finish() } else { drop(part); _ = std::fs::remove_file(temp); Err(std::io::ErrorKind::Other.into()) });
        });
    });
}

pub fn save(b: &mut Browser, tab: u32, id: u64, v: &Value) {
    let Some(d) = same(b, tab, id) else { return };
    let edited = v["edited"] == true;
    let name = clean(&d.name);
    let german = b.german();
    let name = if edited { format!("{} {}.pdf", name.trim_end_matches(".pdf").trim_end_matches(".PDF"), if german { "bearbeitet" } else { "edited" }) } else { name };
    let (owner, title) = (b.hwnd.0 as isize, if german { "PDF speichern" } else { "Save PDF" });
    background(move || {
        let Some(path) = dialog(owner, Some(&name), title) else { return ui_thread::remote(move |b| event(b, tab, json!({"ev": "saved", "cancelled": true}))) };
        let told = move |r: std::io::Result<PathBuf>| {
            let v = match r {
                Ok(path) => json!({"ev": "saved", "name": path.file_name().unwrap_or_default().to_string_lossy()}),
                Err(e) => json!({"ev": "saved", "error": match e.kind() { std::io::ErrorKind::PermissionDenied => "denied", std::io::ErrorKind::StorageFull => "full", std::io::ErrorKind::WouldBlock => "loading", _ => "other" }}),
            };
            ui_thread::remote(move |b| event(b, tab, v));
        };
        match Part::new(path) {
            Ok(part) => ui_thread::remote(move |b| write(b, tab, id, edited, part, told)),
            Err(e) => told(Err(e)),
        }
    });
}

/// Legt das PDF unter einer Adresse bereit, die nur dieser Tab öffnen kann: zum Drucken und für den eingebauten Viewer.
pub fn raw(b: &mut Browser, tab: u32, id: u64, edited: bool, then: impl FnOnce(&mut Browser, u32, &str) + Send + 'static) {
    let part = b.dir.join("pdf").join(format!("raw-{id}.pdf"));
    let name = same(b, tab, id).map(|d| clean(&d.name)).unwrap_or_default();
    background(move || {
        let ready = move |r: std::io::Result<PathBuf>| {
            let bytes = r.and_then(|p| { let bytes = std::fs::read(&p); _ = std::fs::remove_file(p); bytes });
            ui_thread::remote(move |b| {
                let Ok(bytes) = bytes else { return event(b, tab, json!({"ev": "raw"})) };
                b.pdf.next += 1;
                let path = format!("raw/{}/{}", b.pdf.next, crate::browser::encode(&name).replace('+', "%20"));
                let url = format!("{}{path}", super::ORIGIN);
                SERVED.with_borrow_mut(|s| if let Some(s) = s.get_mut(&tab).filter(|s| s.id == id) { s.raw = Some((path, Rc::new(bytes))) });
                then(b, tab, &url);
            });
        };
        match Part::new(part) {
            Ok(part) => ui_thread::remote(move |b| write(b, tab, id, edited, part, ready)),
            Err(e) => ready(Err(e)),
        }
    });
}

/// Ein weiteres PDF zum Anhängen. Es geht als Speicher an den Prozess, der selbst keine Datei öffnen kann.
pub fn append(b: &mut Browser, tab: u32, id: u64) {
    let (owner, title) = (b.hwnd.0 as isize, if b.german() { "PDF anhängen" } else { "Append PDF" });
    background(move || {
        let Some(path) = dialog(owner, None, title) else { return };
        let bytes = std::fs::metadata(&path).ok().filter(|m| m.len() < 500 << 20).and_then(|_| std::fs::read(&path).ok());
        let stream = bytes.and_then(|b| { let mut s = pellucid_pdf::stream::Stream::new().ok()?; s.push(&b).then(|| { s.finish(true); Arc::new(s) }) });
        ui_thread::remote(move |b| {
            let Some(stream) = stream else { return event(b, tab, json!({"ev": "file"})) };
            let Some(d) = same(b, tab, id) else { return };
            let nr = d.extra.len() as u32 + 1;
            if let Some(w) = &d.worker { w.send(&json!({"cmd": "file", "file": nr, "handle": w.give_memory(stream.handle(), false)})) }
            d.extra.push((nr, stream));
            event(b, tab, json!({"ev": "file", "file": nr}));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_failed_save_leaves_the_old_file() {
        let dir = std::env::temp_dir().join(format!("pellucid-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.pdf");
        std::fs::write(&path, b"%PDF-alt").unwrap();
        let mut p = Part::new(path.clone()).unwrap();
        p.file.write_all(b"kaputt").unwrap();
        assert!(p.finish().is_err() && std::fs::read(&path).unwrap() == b"%PDF-alt" && std::fs::read_dir(&dir).unwrap().count() == 1);
        let mut p = Part::new(path.clone()).unwrap();
        p.file.write_all(b"%PDF-neu").unwrap();
        assert!(p.finish().is_ok() && std::fs::read(&path).unwrap() == b"%PDF-neu");
        // Über die Datei, die gerade offen ist: Die Anzeige liest weiter die alte.
        use std::os::windows::fs::OpenOptionsExt;
        let mut open = OpenOptions::new().read(true).share_mode(7).open(&path).unwrap();
        let mut p = Part::new(path.clone()).unwrap();
        p.file.write_all(b"%PDF-3").unwrap();
        let mut old = String::new();
        assert!(p.finish().is_ok() && open.read_to_string(&mut old).is_ok() && old == "%PDF-neu" && std::fs::read(&path).unwrap() == b"%PDF-3");
        drop(open);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((clean("a:b"), clean("x.PDF"), clean(" ")), ("a_b.pdf".into(), "x.PDF".into(), "Dokument.pdf".into()));
    }
}
