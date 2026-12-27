//! Entwürfe: Änderungen, die noch in keiner Datei stehen, überleben ein hartes Ende von Pellucid.
//! Je PDF eine Datei im Datenordner mit den Schritten, die auf die gespeicherte Fassung fehlen. Siehe `docs/pdf.md`.
use pellucid_pdf::{library::sha256, stream::{State, Stream}};
use serde_json::{Value, json};
use std::{collections::HashMap, fs::File, os::windows::fs::FileExt, path::{Path, PathBuf}, sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}}, time::{Duration, SystemTime, UNIX_EPOCH}};

use super::{Doc, Source, files, same, tell};
use crate::{background, browser::Browser, ui_thread};

/// So lange wartet ein Entwurf auf seine Datei.
const LIFE: Duration = Duration::from_secs(30 * 24 * 3600);
const MOST: usize = 32 << 20;

/// Dürfen Entwürfe auf die Platte? In privaten Fenstern nie.
fn allowed() -> bool { !crate::private::on() }

fn place(dir: &Path, key: &str) -> PathBuf { dir.join("pdf").join(format!("draft-{key}.json")) }

/// Woran der Entwurf seine Datei wiedererkennt: Länge und beide Enden. Am Ende steht bei PDFs das Verzeichnis, jede Änderung trifft es.
fn mark(len: u64, read: impl Fn(&mut [u8], u64) -> Option<()>) -> Option<String> {
    const PIECE: u64 = 64 << 10;
    let n = len.min(PIECE);
    let mut ends = vec![0; 2 * n as usize];
    let (head, tail) = ends.split_at_mut(n as usize);
    read(head, 0)?;
    read(tail, len - n)?;
    Some(format!("{len}-{}", sha256(&ends)))
}
fn of_file(file: &File) -> Option<String> { mark(file.metadata().ok()?.len(), |out, at| whole(file, out, at)) }
fn whole(file: &File, mut out: &mut [u8], mut at: u64) -> Option<()> {
    while !out.is_empty() {
        let n = file.seek_read(out, at).ok().filter(|n| *n > 0)?;
        out = out.get_mut(n..)?;
        at += n as u64;
    }
    Some(())
}
fn of_bytes(bytes: &[u8]) -> Option<String> {
    mark(bytes.len() as u64, |out, at| { out.copy_from_slice(bytes.get(at as usize..at as usize + out.len())?); Some(()) })
}
fn of_source(source: &Source) -> Option<String> {
    match source {
        Source::File { file, .. } => of_file(file),
        Source::Net { stream, .. } => stream.lock().ok().filter(|s| s.state() == State::Done).and_then(|s| of_bytes(s.bytes())),
    }
}

/// Schreiben und Löschen laufen nebeneinander im Hintergrund. Je Datei zählt nur der jüngste Auftrag.
fn in_turn(key: String, job: impl FnOnce(&str) + Send + 'static) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    static DONE: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);
    let nr = NEXT.fetch_add(1, Ordering::Relaxed);
    background(move || {
        let Ok(mut done) = DONE.lock() else { return };
        let last = done.get_or_insert_default().entry(key.clone()).or_default();
        if *last > nr { return }
        *last = nr;
        job(&key);
    });
}

/// Ein anderer Tab hat dieselbe Datei offen und schon einen Entwurf. Dann gehört er ihm.
fn taken(b: &Browser, tab: u32, url: &str) -> bool { b.pdf.docs.iter().any(|(t, d)| *t != tab && d.draft && d.url == url) }

/// Nach jedem neuen Stand. Geschrieben wird höchstens alle zwei Sekunden, ein alter Entwurf geht sofort.
pub fn changed(b: &mut Browser, tab: u32, id: u64) {
    let Some(d) = same(b, tab, id) else { return };
    if !d.dirty { return forget(b, tab) }
    if std::mem::replace(&mut d.draft_due, true) { return }
    ui_thread::after(2000, move |b| if let Some(d) = same(b, tab, id) { d.draft_due = false; write(b, tab) });
}
/// Was der gespeicherten Fassung fehlt. `None`: Jemand hat weiter zurückgenommen, als gespeichert war, das lässt sich nicht nachtragen.
fn missing(d: &Doc) -> Option<Vec<Value>> { Some(d.steps.get(usize::try_from(d.kept).ok()?..)?.to_vec()).filter(|s| !s.is_empty()) }
fn write(b: &mut Browser, tab: u32) {
    let Some(d) = b.pdf.docs.get(&tab) else { return };
    // Ein PDF aus einem Formular oder nur aus der Seite ist unter seiner Adresse nicht wiederzufinden.
    if !d.dirty || d.only_here || !d.offered || !allowed() || taken(b, tab, &d.url) { return }
    let (Some(steps), Some(source)) = (missing(d), d.source.clone()) else { return forget(b, tab) };
    let (saved, extra, dir, key) = (d.file.clone(), d.extra.clone(), b.dir.clone(), files::key(&d.url));
    if let Some(d) = b.pdf.docs.get_mut(&tab) { d.draft = true }
    in_turn(key, move |key| {
        let mark = match saved { Some(path) => File::open(path).ok().and_then(|f| of_file(&f)), None => of_source(&source) };
        let Some(mark) = mark else { return };
        let extra: Vec<Value> = extra.iter().map(|(nr, s, path)| json!({"file": nr, "path": path, "mark": of_bytes(s.bytes())})).collect();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let text = json!({"mark": mark, "time": now, "steps": steps, "extra": extra}).to_string();
        if text.len() > MOST { return }
        let file = place(&dir, key);
        let part = file.with_extension("part");
        if let Err(e) = std::fs::write(&part, text).and_then(|_| std::fs::rename(&part, &file)) { eprintln!("PDF-Entwurf: {e}") }
    });
}
/// Gespeichert oder verworfen.
pub fn forget(b: &mut Browser, tab: u32) {
    let Some(d) = b.pdf.docs.get_mut(&tab).filter(|d| d.draft) else { return };
    d.draft = false;
    let (file, key) = (b.dir.clone(), files::key(&d.url));
    in_turn(key, move |key| _ = std::fs::remove_file(place(&file, key)));
}

struct Found { steps: Vec<Value>, time: u64, extra: Vec<(u32, Arc<Stream>, PathBuf)>, cut: bool }
/// `Err(true)`: Es gibt einen Entwurf, aber die Datei ist inzwischen eine andere.
fn read(file: &Path, mark: Option<String>) -> Result<Found, bool> {
    let v: Value = std::fs::read(file).ok().and_then(|f| serde_json::from_slice(&f).ok()).ok_or(false)?;
    if mark.is_none() || v["mark"].as_str() != mark.as_deref() { return Err(true) }
    let mut steps = v["steps"].as_array().cloned().filter(|s| !s.is_empty()).ok_or(false)?;
    let mut extra = vec![];
    let mut cut = false;
    for e in v["extra"].as_array().into_iter().flatten() {
        let (Some(nr), Some(path)) = (e["file"].as_u64(), e["path"].as_str().map(PathBuf::from)) else { continue };
        match files::whole(&path).filter(|s| of_bytes(s.bytes()).as_deref() == e["mark"].as_str()) {
            Some(s) => extra.push((nr as u32, s, path)),
            // Das angehängte PDF ist weg. Was danach kam, baut darauf auf.
            None => if let Some(at) = steps.iter().position(|ops| ops.as_array().is_some_and(|o| o.iter().any(|o| o["do"] == "append" && o["file"] == nr))) { steps.truncate(at); cut = true },
        }
    }
    if steps.is_empty() { return Err(true) }
    Ok(Found { steps, time: v["time"].as_u64().unwrap_or(0), extra, cut })
}
/// Die Anzeige fragt einmal, sobald das PDF ganz da ist.
pub fn offer(b: &mut Browser, tab: u32, id: u64, nr: Value) {
    let Some(d) = same(b, tab, id) else { return };
    let (url, source) = (d.url.clone(), d.source.clone().filter(|_| !d.only_here && d.steps.is_empty()));
    let answer = move |b: &mut Browser, v: Value| {
        if let Some(d) = same(b, tab, id) { d.offered = true }
        tell(b, tab, json!({"id": nr, "ok": v}).to_string());
    };
    let Some(source) = source.filter(|_| allowed() && !taken(b, tab, &url)) else { return answer(b, Value::Null) };
    let file = place(&b.dir, &files::key(&url));
    background(move || {
        let found = if file.exists() { read(&file, of_source(&source)) } else { Err(false) };
        ui_thread::remote(move |b| {
            let Some(d) = same(b, tab, id) else { return };
            match found {
                Ok(f) => {
                    d.draft = true;
                    for (nr, stream, path) in f.extra { files::attach(d, nr, stream, path) }
                    answer(b, json!({"steps": f.steps, "time": f.time, "cut": f.cut}));
                }
                Err(changed) => {
                    // Er passt nie wieder. Die Anzeige sagt es einmal.
                    if changed { d.draft = true; forget(b, tab) }
                    answer(b, if changed { json!({"changed": true}) } else { Value::Null });
                }
            }
        });
    });
}

fn drafts(dir: &Path) -> impl Iterator<Item = std::fs::DirEntry> {
    std::fs::read_dir(dir.join("pdf")).into_iter().flatten().flatten().filter(|f| f.file_name().to_string_lossy().starts_with("draft-"))
}
/// Was niemand mehr abgeholt hat.
pub fn sweep(dir: &Path) {
    for f in drafts(dir) {
        let old = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t > LIFE);
        if old || f.path().extension().is_some_and(|e| e == "part") { _ = std::fs::remove_file(f.path()) }
    }
}
/// Mit dem Verlauf gehen auch die Entwürfe, außer von PDFs, an denen gerade gearbeitet wird.
/// Letzte Änderung in Millisekunden. Unbekannt gilt als eben erst.
fn written(path: &Path) -> u64 {
    path.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(u64::MAX, |d| d.as_millis() as u64)
}
/// `since` in Millisekunden: Nur Entwürfe ab dann, 0 heißt alle.
pub fn forget_since(b: &Browser, since: u64) {
    let (dir, open): (_, Vec<_>) = (b.dir.clone(), b.pdf.docs.values().filter(|d| d.draft).map(|d| place(&b.dir, &files::key(&d.url))).collect());
    background(move || for f in drafts(&dir) { if !open.contains(&f.path()) && written(&f.path()) >= since { _ = std::fs::remove_file(f.path()) } });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_draft_knows_its_file() {
        let dir = std::env::temp_dir().join(format!("pellucid-draft-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("pdf")).unwrap();
        let (pdf, more, draft) = (dir.join("a.pdf"), dir.join("b.pdf"), place(&dir, "k"));
        let bytes = [b"%PDF-1.7 ".as_slice(), &vec![7; 200_000]].concat();
        std::fs::write(&pdf, &bytes).unwrap();
        std::fs::write(&more, b"%PDF-1.7 mehr").unwrap();
        let now = || of_file(&File::open(&pdf).unwrap());
        // Von der Platte und aus dem Netz ist es dieselbe Datei.
        assert_eq!(now(), of_bytes(&bytes));
        assert!(of_bytes(b"").is_some() && of_bytes(b"a") != of_bytes(b"b"));
        let steps = json!([[{"do": "note"}], [{"do": "append", "file": 1}], [{"do": "turn"}]]);
        std::fs::write(&draft, json!({"mark": now(), "time": 5, "steps": steps, "extra": [{"file": 1, "path": more, "mark": of_bytes(b"%PDF-1.7 mehr")}]}).to_string()).unwrap();
        let f = read(&draft, now()).ok().unwrap();
        assert_eq!((f.steps.len(), f.extra.len(), f.time, f.cut), (3, 1, 5, false));
        // Fehlt das angehängte PDF, bleibt, was davor war.
        std::fs::remove_file(&more).unwrap();
        let f = read(&draft, now()).ok().unwrap();
        assert_eq!((f.steps.len(), f.extra.len(), f.cut), (1, 0, true));
        std::fs::write(&pdf, [&bytes[..], b"neu"].concat()).unwrap();
        assert_eq!(read(&draft, now()).err(), Some(true));
        std::fs::write(&draft, b"{kaputt").unwrap();
        assert_eq!(read(&draft, now()).err(), Some(false));
        assert_eq!(read(&dir.join("fehlt"), now()).err(), Some(false));
        sweep(&dir);
        assert!(draft.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
