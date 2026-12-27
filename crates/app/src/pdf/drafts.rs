//! Entwürfe: Änderungen, die noch in keiner Datei stehen, überleben ein hartes Ende von Pellucid.
//! Je PDF eine Datei im Datenordner mit den Schritten, die auf die gespeicherte Fassung fehlen. Siehe `docs/pdf.md`.
use pellucid_pdf::{library::sha256, stream::State};
use serde_json::{Value, json};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{Mutex, atomic::{AtomicU64, Ordering}}, time::{Duration, SystemTime, UNIX_EPOCH}};

use super::{Doc, Extra, Source, event, files, same, tell};
use crate::{background, browser::Browser, ui_thread};

/// So lange wartet ein Entwurf auf seine Datei.
const LIFE: Duration = Duration::from_secs(30 * 24 * 3600);
const MOST: usize = 32 << 20;

/// Dürfen Entwürfe auf die Platte? In privaten Fenstern nie.
fn allowed() -> bool { !crate::private::on() }

fn place(dir: &Path, key: &str) -> PathBuf { dir.join("pdf").join(format!("draft-{key}.json")) }
/// Hier wartet ein Entwurf, dem ein angehängtes PDF fehlt.
fn aside(dir: &Path, key: &str) -> PathBuf { place(dir, key).with_extension("wait.json") }

/// Woran der Entwurf seine Datei wiedererkennt: Prüfsumme über alles, was beim Öffnen darin stand.
fn mark_of(source: &Source) -> Option<String> {
    match source {
        Source::File(base) => base.mark(),
        Source::Net { stream, mark, .. } => mark.get().cloned().or_else(|| {
            let s = stream.lock().ok().filter(|s| s.state() == State::Done)?;
            Some(mark.get_or_init(|| sha256(s.bytes())).clone())
        }),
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
fn taken(b: &Browser, tab: u32, url: &str) -> bool {
    let name = files::plain(url);
    b.pdf.docs.iter().any(|(t, d)| *t != tab && d.draft && files::plain(&d.url) == name)
}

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
    let (id, saved, extra, dir, key) = (d.id, d.file.clone(), d.extra.clone(), b.dir.clone(), files::key(&d.url));
    if let Some(d) = b.pdf.docs.get_mut(&tab) { d.draft = true }
    in_turn(key, move |key| {
        if !source.intact() { ui_thread::remote(move |b| stale(b, tab, id)) }
        // Immer der Inhalt, auf den die Schritte sich beziehen, nie das, was gerade auf der Platte liegt.
        let Some(mark) = saved.map_or_else(|| mark_of(&source), |(_, seal)| Some(seal.mark)) else { return };
        let extra: Vec<Value> = extra.iter().map(|e| json!({"file": e.nr, "path": e.path, "mark": e.mark})).collect();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let text = json!({"mark": mark, "time": now, "steps": steps, "extra": extra}).to_string();
        if text.len() > MOST { return }
        let file = place(&dir, key);
        let part = file.with_extension("part");
        if let Err(e) = std::fs::write(&part, text).and_then(|_| std::fs::rename(&part, &file)) { eprintln!("PDF-Entwurf: {e}") }
    });
}
/// Ein anderes Programm hat in die offene Datei geschrieben. Einmal sagen, bevor jemand umsonst weiterarbeitet.
fn stale(b: &mut Browser, tab: u32, id: u64) {
    if let Some(d) = same(b, tab, id).filter(|d| !d.stale) { d.stale = true; event(b, tab, json!({"ev": "stale"})) }
}
/// Gespeichert oder verworfen.
pub fn forget(b: &mut Browser, tab: u32) {
    let Some(d) = b.pdf.docs.get_mut(&tab).filter(|d| d.draft) else { return };
    d.draft = false;
    let (file, key) = (b.dir.clone(), files::key(&d.url));
    in_turn(key, move |key| _ = std::fs::remove_file(place(&file, key)));
}

#[derive(Default)]
struct Found { steps: Vec<Value>, time: u64, extra: Vec<Extra>, missing: Vec<Value> }
/// `Err(true)`: Es gibt einen Entwurf, aber die Datei ist inzwischen eine andere. `Err(false)`: Es gibt keinen lesbaren.
/// Fehlt ein angehängtes PDF, enthält `steps` nur, was davor war. Danach wäre jede Seitenzahl geraten.
fn read(file: &Path, mark: impl FnOnce() -> Option<String>) -> Result<Found, bool> {
    let v: Value = std::fs::read(file).ok().and_then(|f| serde_json::from_slice(&f).ok()).ok_or(false)?;
    if v["mark"].as_str() != Some(mark().ok_or(false)?.as_str()) { return Err(true) }
    let mut f = Found { steps: v["steps"].as_array().cloned().filter(|s| !s.is_empty()).ok_or(false)?, time: v["time"].as_u64().unwrap_or(0), ..Default::default() };
    let all = f.steps.clone();
    for e in v["extra"].as_array().into_iter().flatten() {
        let (Some(nr), Some(path)) = (e["file"].as_u64(), e["path"].as_str()) else { continue };
        // Angehängt und wieder zurückgenommen: Dann braucht es niemand.
        let uses = |ops: &Value| ops.as_array().is_some_and(|o| o.iter().any(|o| o["do"] == "append" && o["file"] == nr));
        let Some(at) = all.iter().position(uses) else { continue };
        match files::extra(nr as u32, path.into()) {
            Some(x) if x.mark == e["mark"].as_str().unwrap_or_default() => f.extra.push(x),
            x => { f.steps.truncate(at); f.missing.push(json!({"path": path, "changed": x.is_some()})) }
        }
    }
    Ok(f)
}
/// Die Anzeige fragt, sobald das PDF ganz da ist, und noch einmal, wenn jemand ein fehlendes PDF zurückgebracht hat.
pub fn offer(b: &mut Browser, tab: u32, id: u64, nr: Value) {
    let Some(d) = same(b, tab, id) else { return };
    let (url, source) = (d.url.clone(), d.source.clone().filter(|_| !d.only_here && d.steps.is_empty()));
    let answer = move |b: &mut Browser, v: Value| {
        if let Some(d) = same(b, tab, id) { d.offered = true }
        tell(b, tab, json!({"id": nr, "ok": v}).to_string());
    };
    let Some(source) = source.filter(|_| allowed() && !taken(b, tab, &url)) else { return answer(b, Value::Null) };
    let (file, aside) = (place(&b.dir, &files::key(&url)), aside(&b.dir, &files::key(&url)));
    background(move || {
        // Ein zurückgelegter ist wieder an der Reihe, wenn es keinen neueren gibt.
        if !file.exists() { _ = std::fs::rename(&aside, &file) }
        let found = if file.exists() { read(&file, || mark_of(&source)) } else { Err(false) };
        ui_thread::remote(move |b| {
            let Some(d) = same(b, tab, id) else { return };
            match found {
                Ok(f) => {
                    d.draft = true;
                    for e in f.extra { files::attach(d, e) }
                    answer(b, json!({"steps": f.steps, "time": f.time, "missing": f.missing}));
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
/// „Später“: Der Entwurf wartet auf das fehlende PDF. Neue Änderungen bekommen ihren eigenen und überschreiben ihn nicht.
pub fn put_aside(b: &mut Browser, tab: u32) {
    let Some(d) = b.pdf.docs.get_mut(&tab).filter(|d| d.draft) else { return };
    d.draft = false;
    let (dir, key) = (b.dir.clone(), files::key(&d.url));
    in_turn(key, move |key| _ = std::fs::rename(place(&dir, key), aside(&dir, key)));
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
/// Letzte Änderung in Millisekunden. Unbekannt gilt als eben erst.
fn written(path: &Path) -> u64 {
    path.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(u64::MAX, |d| d.as_millis() as u64)
}
/// Mit dem Verlauf gehen auch die Entwürfe, außer von PDFs, an denen gerade gearbeitet wird.
/// `since` in Millisekunden: Nur Entwürfe ab dann, 0 heißt alle.
pub fn forget_since(b: &Browser, since: u64) {
    let (dir, open): (_, Vec<_>) = (b.dir.clone(), b.pdf.docs.values().filter(|d| d.draft).map(|d| place(&b.dir, &files::key(&d.url))).collect());
    background(move || for f in drafts(&dir) { if !open.contains(&f.path()) && written(&f.path()) >= since { _ = std::fs::remove_file(f.path()) } });
}

#[cfg(test)]
mod tests {
    use super::*;
    use pellucid_pdf::base::Base;
    use std::sync::Arc;
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pellucid-{name}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("pdf")).unwrap();
        dir
    }
    /// Ein anderes Programm schreibt zwischen zwei Änderungen in die offene Datei. Der Entwurf gehört trotzdem zur alten Fassung.
    #[test]
    fn a_draft_stays_with_what_was_opened() {
        let dir = folder("draft-base");
        let (pdf, draft) = (dir.join("a.pdf"), place(&dir, "k"));
        let mut bytes = [b"%PDF-1.7 ".as_slice(), &vec![7; 300_000]].concat();
        std::fs::write(&pdf, &bytes).unwrap();
        let open = || Source::File(Arc::new(Base::open(&pdf).unwrap()));
        let source = open();
        let first = mark_of(&source).unwrap();
        assert_eq!(first, sha256(&bytes));
        std::thread::sleep(Duration::from_millis(30));
        // Gleich lang, geändert nur in der Mitte.
        bytes[150_000..150_100].fill(1);
        std::fs::write(&pdf, &bytes).unwrap();
        assert!(mark_of(&source) == Some(first.clone()) && !source.intact());
        std::fs::write(&draft, json!({"mark": first, "time": 5, "steps": [[{"do": "turn"}]], "extra": []}).to_string()).unwrap();
        assert_eq!(read(&draft, || mark_of(&open())).err(), Some(true));
        // Gerade nicht lesbar ist nicht dasselbe wie geändert.
        assert_eq!(read(&draft, || None).err(), Some(false));
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn a_missing_append_keeps_the_draft() {
        let dir = folder("draft-more");
        let (more, draft) = (dir.join("b.pdf"), place(&dir, "k"));
        let body = b"%PDF-1.7 mehr";
        std::fs::write(&more, body).unwrap();
        let write = |steps: Value| std::fs::write(&draft, json!({"mark": "m", "time": 5, "steps": steps, "extra": [{"file": 1, "path": more, "mark": sha256(body)}]}).to_string()).unwrap();
        let now = || read(&draft, || Some("m".into())).ok().unwrap();
        let (note, append, turn) = (json!([{"do": "note"}]), json!([{"do": "append", "file": 1}]), json!([{"do": "turn"}]));
        write(json!([note, append, turn]));
        let f = now();
        assert_eq!((f.steps.len(), f.extra.len(), f.time, f.missing.len()), (3, 1, 5, 0));
        // Weg: Es bleibt, was davor war, und der Name dessen, was fehlt. Stand davor nichts, bleibt der Entwurf trotzdem.
        std::fs::remove_file(&more).unwrap();
        let f = now();
        assert_eq!((f.steps.len(), f.extra.len(), &f.missing[0]["path"], &f.missing[0]["changed"]), (1, 0, &json!(more), &json!(false)));
        write(json!([append, turn]));
        assert!(now().steps.is_empty() && now().missing.len() == 1);
        std::fs::write(&more, b"%PDF-1.7 anders").unwrap();
        assert_eq!(now().missing[0]["changed"], true);
        // Wieder da: alles wie zuvor.
        std::fs::write(&more, body).unwrap();
        assert_eq!((now().steps.len(), now().missing.len()), (2, 0));
        // Zurückgenommen, bevor es zum Absturz kam: Dann fehlt nichts.
        std::fs::remove_file(&more).unwrap();
        write(json!([note]));
        assert_eq!((now().steps.len(), now().missing.len()), (1, 0));
        std::fs::write(&draft, b"{kaputt").unwrap();
        assert_eq!(read(&draft, || Some("m".into())).err(), Some(false));
        sweep(&dir);
        assert!(draft.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
