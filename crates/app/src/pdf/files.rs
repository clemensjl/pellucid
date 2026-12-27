//! Speichern, Anhängen, Merken. Alles, was Platte oder Dialog braucht, läuft neben dem Fenster-Thread.
use pellucid_pdf::{base::{Base, Seal, Stamp}, stream::Stream};
use serde_json::{Value, json};
use std::{fs::{File, OpenOptions}, io::Write, os::windows::fs::{FileExt, OpenOptionsExt}, path::{Path, PathBuf}, sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}}, time::{Duration, SystemTime, UNIX_EPOCH}};
use windows::{
    Win32::{System::Com::*, UI::Shell::*},
    core::PCWSTR,
};

use super::{Doc, Extra, SERVED, Source, ask, belongs, event, is_head, same, saved};
use crate::{background, browser::{Browser, resolve}, file_dialog::{self, Ask}, private, trouble, ui_thread, wide};

// ---- Gemerktes: letzte Stelle je Datei, Unterschriften

const PLACES: usize = 300;

pub fn load_book(dir: &Path) -> Value {
    let file = dir.join("pdf.json");
    match std::fs::read(&file) {
        Ok(f) => serde_json::from_slice(&f).ok().filter(Value::is_object).unwrap_or_else(|| {
            // Unlesbar: beiseite legen statt überschreiben, Unterschriften kommen sonst nicht wieder.
            _ = std::fs::rename(&file, file.with_extension("json.alt"));
            json!({})
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        // Gerade gesperrt oder kaputte Platte: nichts merken, damit nichts verloren geht.
        Err(_) => Value::Bool(false),
    }
}
fn write_book(b: &Browser) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    static WRITTEN: Mutex<u64> = Mutex::new(0);
    if private::on() { return }
    let Some(book) = b.pdf.book.as_ref().filter(|b| b.is_object()) else { return };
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
pub fn key(url: &str) -> String { digest(&plain(url)) }
fn digest(name: &str) -> String { pellucid_pdf::library::sha256(name.as_bytes()).chars().take(24).collect() }
/// Eine Datei hat viele Schreibweisen: `C:\A b.pdf`, `file:///c:/a%20b.pdf`. Hier haben alle dieselbe.
pub fn plain(url: &str) -> String {
    match super::file_of(url) { Some(path) => flat(&path), None => url.split('#').next().unwrap_or_default().into() }
}
fn flat(path: &Path) -> String { path.to_string_lossy().replace('/', "\\").to_lowercase() }
/// Unter welchen Namen die Stelle früher stand: so, wie die Adresse gerade geschrieben war.
fn old_keys(url: &str) -> Vec<String> {
    let spelled = super::file_of(url).map(|p| resolve(&p.to_string_lossy(), ""));
    [Some(url.to_owned()), spelled.as_ref().map(|s| s.replace(' ', "%20")), spelled].into_iter().flatten().map(|u| digest(u.split('#').next().unwrap_or_default())).collect()
}
fn find_place(places: &Value, url: &str) -> Value {
    std::iter::once(key(url)).chain(old_keys(url)).map(|k| &places[k]).find(|p| !p.is_null()).cloned().unwrap_or_default()
}

pub fn place(b: &Browser, tab: u32) -> Value {
    let Some(d) = b.pdf.docs.get(&tab) else { return Value::Null };
    b.pdf.book.as_ref().map_or(Value::Null, |book| find_place(&book["places"], &d.url))
}
pub fn keep_place(b: &mut Browser, tab: u32, v: &Value) {
    let Some(d) = b.pdf.docs.get(&tab).filter(|d| !d.only_here) else { return };
    let (key, old) = (key(&d.url), old_keys(&d.url));
    let Some(book) = b.pdf.book.as_mut().filter(|b| b.is_object()) else { return };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if !book["places"].is_object() { book["places"] = json!({}) }
    // Umgezogen, sobald die Datei wieder offen war.
    if let Some(all) = book["places"].as_object_mut() { for k in old { if k != key { all.remove(&k); } } }
    book["places"][key] = json!({"page": v["page"], "y": v["y"], "fit": v["fit"], "zoom": v["zoom"], "turn": v["turn"], "dark": v["dark"], "t": now});
    if let Some(all) = book["places"].as_object_mut() && all.len() > PLACES {
        let oldest = all.iter().min_by_key(|(_, p)| p["t"].as_u64().unwrap_or(0)).map(|(k, _)| k.clone());
        if let Some(k) = oldest { all.remove(&k); }
    }
    write_book(b);
}
/// Vergisst die Lesestellen seit `since` (ms seit 1970).
pub fn forget_places(b: &mut Browser, since: u64) {
    if let Some(book) = b.pdf.book.as_mut().filter(|b| b.is_object()) {
        if let Some(all) = book["places"].as_object_mut() { all.retain(|_, place| place["t"].as_u64().is_some_and(|t| (t + 1) * 1000 <= since)) }
        return write_book(b);
    }
    let dir = b.dir.clone();
    background(move || {
        let book = load_book(&dir);
        ui_thread::remote(move |b| if book.is_object() { b.pdf.book = Some(book); forget_places(b, since) });
    });
}
pub fn signs(b: &Browser) -> Value { b.pdf.book.as_ref().map_or(Value::Null, |book| book["signs"].clone()) }
pub fn keep_signs(b: &mut Browser, list: &Value) {
    if list.as_array().is_none_or(|l| l.len() > 5) || list.to_string().len() > 400_000 { return }
    if let Some(book) = b.pdf.book.as_mut().filter(|b| b.is_object()) { book["signs"] = list.clone(); write_book(b) }
}

/// Ein Name, den Windows annimmt.
fn clean(name: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(120).collect();
    let name = name.trim().trim_end_matches('.');
    if name.is_empty() { super::untitled() } else if name.to_ascii_lowercase().ends_with(".pdf") { name.into() } else { format!("{name}.pdf") }
}

// ---- Speichern

/// Daneben schreiben, prüfen, dann erst an den Platz setzen. Bis dahin bleibt eine vorhandene Datei unberührt.
/// `seen`: was dort lag, als jemand den Ort gewählt hat.
struct Part { file: Option<File>, part: PathBuf, path: PathBuf, seen: Option<Stamp>, guard: bool }
impl Part {
    fn new(path: PathBuf) -> std::io::Result<Part> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // `create_new`: Was dort schon liegt, gehört jemand anderem.
        let mut tries = 0;
        loop {
            let part = path.with_file_name(format!("~{name}.{}-{}.part", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            match OpenOptions::new().read(true).write(true).create_new(true).open(&part) {
                Ok(file) => return Ok(Part { file: Some(file), part, seen: Stamp::at(&path), path, guard: false }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && tries < 20 => tries += 1,
                Err(e) => return Err(e),
            }
        }
    }
    fn file(&mut self) -> std::io::Result<&mut File> { self.file.as_mut().ok_or_else(|| std::io::ErrorKind::NotFound.into()) }
    /// `web`: kam aus dem Netz. Windows merkt sich das wie bei jedem Download.
    fn finish(mut self, web: bool) -> std::io::Result<(PathBuf, Seal)> {
        drop(self.file.take());
        // Ganz für uns allein: Hielte der PDF-Prozess die Datei noch, könnte er sie nach der Prüfung ändern. Ein Virenscanner
        // hält sie auch, aber nur kurz.
        let mut tries = 0;
        let file = loop {
            match OpenOptions::new().read(true).write(true).share_mode(0).open(&self.part) {
                Err(e) if e.raw_os_error() == Some(32) && tries < 60 => { tries += 1; std::thread::sleep(Duration::from_millis(50)) }
                r => break r?,
            }
        };
        let mut head = [0; 1024];
        let n = file.seek_read(&mut head, 0)?;
        if !is_head(head.get(..n).unwrap_or_default()) { return Err(std::io::ErrorKind::InvalidData.into()) }
        file.sync_all()?;
        drop(file);
        if web {
            let mut mark = self.part.clone().into_os_string();
            mark.push(":Zone.Identifier");
            // Nicht jedes Laufwerk kann das.
            _ = std::fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n");
        }
        // Vor dem Umbenennen, danach könnte dort schon wieder etwas anderes liegen.
        let seal = Base::open(&self.part).and_then(|b| b.seal()).ok_or(std::io::ErrorKind::NotFound)?;
        if self.guard && Stamp::at(&self.path) != self.seen { return Err(RACED.into()) }
        std::fs::rename(&self.part, &self.path)?;
        self.part.clear();
        Ok((std::mem::take(&mut self.path), seal))
    }
}
impl Drop for Part {
    fn drop(&mut self) {
        drop(self.file.take());
        if !self.part.as_os_str().is_empty() { _ = std::fs::remove_file(&self.part) }
    }
}

/// Ein anderes Programm hat das Ziel geändert, während wir schrieben.
const RACED: std::io::ErrorKind = std::io::ErrorKind::AlreadyExists;
/// Ein anderes Programm hat in die Datei geschrieben, die hier offen ist. Die Änderungen passen nicht mehr dazu.
const CHANGED: std::io::ErrorKind = std::io::ErrorKind::InvalidInput;

/// Ein fertiges PDF auf der Platte, das nur dieser Tab laden kann. Verschwindet mit dem Dokument.
pub struct Raw(PathBuf);
impl Raw {
    pub fn stream(&self) -> Option<IStream> {
        let path = wide(&self.0.to_string_lossy());
        unsafe { SHCreateStreamOnFileEx(PCWSTR(path.as_ptr()), (STGM_READ | STGM_SHARE_DENY_NONE).0, 0, false, None) }.ok()
    }
}
impl Drop for Raw {
    fn drop(&mut self) {
        let path = std::mem::take(&mut self.0);
        // Der eingebaute Viewer liest vielleicht noch. Was dann liegen bleibt, holt `sweep` beim nächsten Mal.
        background(move || for _ in 0..20 {
            if std::fs::remove_file(&path).is_ok() || !path.exists() { return }
            std::thread::sleep(Duration::from_secs(3));
        });
    }
}
/// Reste vom letzten Programmlauf, etwa nach einem Absturz. Einmal, vor dem ersten eigenen.
pub fn sweep(dir: &Path) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| { super::drafts::sweep(dir); for f in std::fs::read_dir(dir.join("pdf")).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        if name.starts_with("raw-") || name.starts_with("~raw-") { _ = std::fs::remove_file(f.path()) }
    } });
}

fn copy(source: &Source, out: &mut File) -> std::io::Result<()> {
    match source {
        Source::File(base) => {
            let (file, len) = (&base.file, &base.len);
            let (mut at, mut piece) = (0, vec![0; 1 << 20]);
            while at < *len {
                let n = file.seek_read(&mut piece, at)?;
                if n == 0 { return Err(std::io::ErrorKind::UnexpectedEof.into()) }
                out.write_all(piece.get(..n).unwrap_or_default())?;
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

/// Schreibt das Dokument nach `part`. `done` läuft im Hintergrund und kommt genau einmal.
fn write(b: &mut Browser, tab: u32, id: u64, edited: bool, mut part: Part, mark: bool, done: impl FnOnce(std::io::Result<(PathBuf, Seal)>) + Send + 'static) {
    let lost = || std::io::Error::from(std::io::ErrorKind::Other);
    let Some(source) = same(b, tab, id).and_then(|d| d.source.clone()) else { return background(move || done(Err(lost()))) };
    let web = mark && matches!(source, Source::Net { .. });
    // Erst nach dem Schreiben gefragt: Auch währenddessen kann jemand die Datei ändern.
    let whole = move |source: &Source| if source.intact() { Ok(()) } else { Err(std::io::Error::from(CHANGED)) };
    if !edited { return background(move || done(part.file().and_then(|f| copy(&source, f)).and_then(|_| whole(&source)).and_then(|_| part.finish(web)))) }
    let handle = same(b, tab, id).and_then(|d| Some(d.worker.as_ref()?.give_output(part.file.as_ref()?))).unwrap_or(0);
    if handle == 0 { return background(move || done(Err(lost()))) }
    ask(b, tab, json!({"cmd": "save", "handle": handle}), move |b, v| {
        // Antwortet er, lebt er noch und könnte weiterschreiben. Ohne Antwort ist er zu Ende.
        if !v.is_null() && let Some(w) = same(b, tab, id).and_then(|d| d.worker.as_ref()) { w.take_back(handle) }
        let good = v["good"] == true;
        background(move || done(if let Err(e) = whole(&source) { drop(part); Err(e) } else if good { part.finish(web) } else { drop(part); Err(lost()) }));
    });
}

/// Liegt an diesem Ort noch, was wir kennen?
type Unchanged = Box<dyn Fn(&Path) -> bool + Send>;
pub fn save(b: &mut Browser, tab: u32, id: u64, v: &Value) {
    let german = b.german();
    let Some(d) = same(b, tab, id) else { return };
    d.saving = true;
    let edited = v["edited"] == true;
    // Eine unveränderte Kopie aus dem Netz ist nur ein Download, dann bleibt der Tab bei der Website.
    let moves = edited || d.only_here || d.file.is_some();
    let name = clean(&d.name);
    // Noch einmal gespeichert wird unter demselben Namen, nicht als „bearbeitet bearbeitet“.
    let name = if edited && d.file.is_none() { format!("{} {}.pdf", name.trim_end_matches(".pdf").trim_end_matches(".PDF"), if german { "bearbeitet" } else { "edited" }) } else { name };
    let source = d.source.clone();
    let folder = d.file.as_ref().map(|f| f.0.clone()).or_else(|| super::file_of(&d.url)).and_then(|p| p.parent().map(PathBuf::from));
    // Die Datei, der dieser Tab gehört, so wie wir sie zuletzt kannten.
    let ours: Option<(PathBuf, Unchanged)> = match (d.file.clone(), &source) {
        (Some((path, seal)), _) => Some((path, Box::new(move |p| seal.is_at(p)))),
        (None, Some(Source::File(base))) => super::file_of(&d.url).map(|path| { let base = base.clone(); (path, Box::new(move |p: &Path| base.is_at(p)) as _) }),
        _ => None,
    };
    let (owner, title) = (b.hwnd.0 as isize, if german { "PDF speichern" } else { "Save PDF" });
    background(move || {
        let told = move |r: std::io::Result<(PathBuf, Seal)>| {
            let v = match &r {
                Ok((path, _)) => json!({"ev": "saved", "name": path.file_name().unwrap_or_default().to_string_lossy(), "moved": moves}),
                Err(e) => json!({"ev": "saved", "error": match e.kind() { std::io::ErrorKind::PermissionDenied => "denied", std::io::ErrorKind::StorageFull => "full", std::io::ErrorKind::WouldBlock => "loading", RACED => "raced", CHANGED => "changed", _ => "other" }}),
            };
            ui_thread::remote(move |b| {
                let good = r.is_ok();
                if moves && let Ok((path, seal)) = r { belongs(b, tab, id, path, seal) }
                if same(b, tab, id).is_some() { event(b, tab, v) }
                saved(b, tab, id, good);
            });
        };
        if source.is_some_and(|s| !s.intact()) { return told(Err(CHANGED.into())) }
        let part = loop {
            let Some(path) = file_dialog::ask(owner, title, Ask::SavePdf(&name, folder.as_deref())) else { return ui_thread::remote(move |b| { event(b, tab, json!({"ev": "saved", "cancelled": true})); saved(b, tab, id, false) }) };
            let part = Part::new(path);
            if let (Ok(p), Some((own, unchanged))) = (&part, &ours) && flat(own) == flat(&p.path) && p.seen.is_some() && !unchanged(&p.path) {
                let name = p.path.file_name().unwrap_or_default().to_string_lossy();
                let text = if german { format!("Ein anderes Programm hat „{name}“ geändert, seit du die Datei geöffnet hast.\n\nWenn du sie ersetzt, geht diese Fassung verloren. Trotzdem ersetzen?") } else { format!("Another app changed “{name}” after you opened it.\n\nIf you replace the file, that version will be lost. Replace it anyway?") };
                // Nein führt zurück zur Wahl, damit niemand seine Änderungen dafür aufgeben muss.
                if !trouble::sure(owner, &text) { continue }
            }
            break part;
        };
        match part {
            Ok(mut part) => { part.guard = true; ui_thread::remote(move |b| write(b, tab, id, edited, part, true, told)) }
            Err(e) => told(Err(e)),
        }
    });
}

/// Legt das PDF unter einer Adresse bereit, die nur dieser Tab öffnen kann: zum Drucken und für den eingebauten Viewer.
pub fn raw(b: &mut Browser, tab: u32, id: u64, edited: bool, then: impl FnOnce(&mut Browser, u32, &str) + Send + 'static) {
    b.pdf.next += 1;
    let nr = b.pdf.next;
    let part = b.dir.join("pdf").join(format!("raw-{}-{nr}.pdf", std::process::id()));
    let name = same(b, tab, id).map(|d| clean(&d.name)).unwrap_or_default();
    background(move || {
        let ready = move |r: std::io::Result<(PathBuf, Seal)>| {
            let raw = r.map(|(path, _)| Raw(path));
            ui_thread::remote(move |b| {
                if same(b, tab, id).is_none() { return }
                let Ok(raw) = raw else { return event(b, tab, json!({"ev": "raw"})) };
                let path = format!("raw/{nr}/{}", crate::browser::encode(&name).replace('+', "%20"));
                let url = format!("{}{path}", super::ORIGIN);
                SERVED.with_borrow_mut(|s| if let Some(s) = s.get_mut(&tab).filter(|s| s.id == id) { s.raw = Some((path, raw)) });
                then(b, tab, &url);
            });
        };
        match Part::new(part) {
            Ok(part) => ui_thread::remote(move |b| write(b, tab, id, edited, part, false, ready)),
            Err(e) => ready(Err(e)),
        }
    });
}

/// Ein ganzes PDF im Speicher.
fn whole(path: &Path) -> Option<Arc<Stream>> {
    std::fs::metadata(path).ok().filter(|m| m.len() < 500 << 20)?;
    let mut s = Stream::new().ok()?;
    s.push(&std::fs::read(path).ok()?).then(|| { s.finish(true); Arc::new(s) })
}
/// Liest ein PDF, das als Nummer `nr` an ein anderes soll.
pub fn extra(nr: u32, path: PathBuf) -> Option<Extra> {
    let stream = whole(&path)?;
    Some(Extra { nr, mark: pellucid_pdf::library::sha256(stream.bytes()), stream, path })
}
pub fn attach(d: &mut Doc, e: Extra) {
    if d.extra.iter().any(|x| x.nr == e.nr) { return }
    if let Some(w) = &d.worker { w.send(&json!({"cmd": "file", "file": e.nr, "handle": w.give_memory(e.stream.handle(), false)})) }
    d.extra.push(e);
}
/// Ein weiteres PDF zum Anhängen. Es geht als Speicher an den Prozess, der selbst keine Datei öffnen kann.
pub fn append(b: &mut Browser, tab: u32, id: u64) {
    let (owner, title) = (b.hwnd.0 as isize, if b.german() { "PDF anhängen" } else { "Add pages from another PDF" });
    background(move || {
        let Some(path) = file_dialog::ask(owner, title, Ask::OpenPdf) else { return };
        let more = extra(0, path);
        ui_thread::remote(move |b| {
            let Some(more) = more else { return event(b, tab, json!({"ev": "file"})) };
            let Some(d) = same(b, tab, id) else { return };
            // Nach einem Entwurf können Nummern fehlen.
            let nr = d.extra.iter().map(|e| e.nr).max().unwrap_or(0) + 1;
            attach(d, Extra { nr, ..more });
            event(b, tab, json!({"ev": "file", "file": nr}));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_file_has_one_key() {
        let all = [r"file:///C:/Mein Ordner/A b.pdf", "file:///c:/mein%20ordner/a%20B.PDF#page=2", "file:///C:\\Mein%20Ordner\\A b.pdf"];
        assert!(all.iter().all(|u| key(u) == key(all[0])) && key(all[0]) != key("file:///C:/Mein Ordner/A c.pdf"));
        assert!(key("https://a.at/A.pdf#page=2") == key("https://a.at/A.pdf") && key("https://a.at/A.pdf") != key("https://a.at/a.pdf"));
        // Was unter der alten Schreibweise gemerkt ist, gilt weiter, egal wie die Datei jetzt aufgeht.
        for old in [all[0], "file:///C:/Mein%20Ordner/A%20b.pdf"] {
            let mut places = json!({});
            places[digest(old)] = json!({"page": 3});
            assert!([all[0], "file:///C:/Mein%20Ordner/A%20b.pdf"].iter().all(|u| find_place(&places, u)["page"] == 3), "{old}");
        }
    }
    #[test]
    fn a_target_changed_meanwhile_stays() {
        let dir = std::env::temp_dir().join(format!("pellucid-raced-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.pdf");
        std::fs::write(&path, b"%PDF-alt").unwrap();
        let mut p = Part::new(path.clone()).unwrap();
        p.guard = true;
        p.file().unwrap().write_all(b"%PDF-unser").unwrap();
        std::fs::write(&path, b"%PDF-fremd").unwrap();
        assert_eq!(p.finish(false).err().map(|e| e.kind()), Some(RACED));
        assert!(std::fs::read(&path).unwrap() == b"%PDF-fremd" && std::fs::read_dir(&dir).unwrap().count() == 1);
        let mut p = Part::new(path.clone()).unwrap();
        p.guard = true;
        p.file().unwrap().write_all(b"%PDF-unser").unwrap();
        let (_, seal) = p.finish(false).unwrap();
        assert!(seal.is_at(&path) && seal.mark == pellucid_pdf::library::sha256(b"%PDF-unser"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn a_failed_save_leaves_the_old_file() {
        let dir = std::env::temp_dir().join(format!("pellucid-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.pdf");
        std::fs::write(&path, b"%PDF-alt").unwrap();
        let mut p = Part::new(path.clone()).unwrap();
        p.file().unwrap().write_all(b"kaputt").unwrap();
        assert!(p.finish(false).is_err() && std::fs::read(&path).unwrap() == b"%PDF-alt" && std::fs::read_dir(&dir).unwrap().count() == 1);
        let mut p = Part::new(path.clone()).unwrap();
        p.file().unwrap().write_all(b"%PDF-neu").unwrap();
        assert!(p.finish(true).is_ok() && std::fs::read(&path).unwrap() == b"%PDF-neu");
        assert!(std::fs::read_to_string(dir.join("a.pdf:Zone.Identifier")).unwrap().contains("ZoneId=3"));
        // Ein Handle, das jemand behalten hat, verhindert das Umbenennen. Aufgegeben wird mit dem Drop, ohne Reste.
        let mut p = Part::new(path.clone()).unwrap();
        p.file().unwrap().write_all(b"%PDF-boese").unwrap();
        let kept = p.file().unwrap().try_clone().unwrap();
        assert!(p.finish(false).is_err() && std::fs::read(&path).unwrap() == b"%PDF-neu");
        drop(kept);
        drop((Part::new(path.clone()).unwrap(), Part::new(path.clone()).unwrap()));
        // Über die Datei, die gerade offen ist: Die Anzeige liest weiter die alte.
        let mut open = OpenOptions::new().read(true).share_mode(7).open(&path).unwrap();
        let mut p = Part::new(path.clone()).unwrap();
        p.file().unwrap().write_all(b"vorweg %PDF-3").unwrap();
        let mut old = String::new();
        use std::io::Read;
        assert!(p.finish(false).is_ok() && open.read_to_string(&mut old).is_ok() && old == "%PDF-neu" && std::fs::read(&path).unwrap() == b"vorweg %PDF-3");
        drop(open);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((clean("a:b"), clean("x.PDF"), clean(" ")), ("a_b.pdf".into(), "x.PDF".into(), super::super::untitled()));
    }
}
