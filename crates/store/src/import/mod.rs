//! Umzug aus anderen Browsern: Lesezeichen, Verlauf und Suchmaschine.
//! Passwörter, Cookies und Zahlungsdaten werden nie gelesen. Fremde Ordner werden nur gelesen, nie beschrieben.
mod arc;
mod chromium;
mod detect;
mod firefox;
mod html;
mod snapshot;
#[cfg(test)]
mod tests;
mod zephium;

use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime},
};

use crate::{HISTORY_CAP, suggest::clean_url};
pub use detect::sources;

/// Kurze Kennungen statt Sätzen, die Oberfläche übersetzt sie (docs/ipc.md):
/// locked, gone, damaged, encrypted, space, format, empty, zip, write, cancelled.
type Step<T> = std::result::Result<T, &'static str>;

/// Wo gesucht wird, für Tests austauschbar.
#[derive(Clone, Default)]
pub struct ImportDirs {
    /// `%LOCALAPPDATA%`
    pub local: PathBuf,
    /// `%APPDATA%`
    pub roaming: PathBuf,
    /// Tor Browser entpackt sich dorthin.
    pub desktop: PathBuf,
    /// `%ProgramFiles%` und `%ProgramFiles(x86)%`, nur für die Symbole.
    pub programs: Vec<PathBuf>,
}

impl ImportDirs {
    pub fn system() -> Self {
        let var = |name| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .unwrap_or_default()
        };
        Self {
            local: var("LOCALAPPDATA"),
            roaming: var("APPDATA"),
            desktop: var("USERPROFILE").join("Desktop"),
            programs: vec![var("ProgramFiles"), var("ProgramFiles(x86)")],
        }
    }
}

/// Ein Browser, der bei Windows angemeldet ist.
#[derive(Clone, Default)]
pub struct Installed {
    pub name: String,
    pub exe: PathBuf,
    /// Wie in der Registrierung: `pfad,nummer`
    pub icon: String,
    pub default: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Chromium,
    Firefox,
    /// Führt keinen Verlauf, darum nur Lesezeichen.
    Tor,
    Zephium,
}

#[derive(Clone)]
struct Profile {
    id: String,
    name: String,
    path: PathBuf,
    /// Zuletzt oder als Standard benutzt, wird vorausgewählt.
    main: bool,
    used: SystemTime,
    search: Option<&'static str>,
}

/// Ein Browser, aus dem sich etwas übernehmen lässt. Ohne Profile: installiert, aber nichts Lesbares da.
#[derive(Clone)]
pub struct Source {
    id: String,
    name: String,
    /// Wie in der Registrierung: `pfad,nummer`. Leer, wenn das Programm nicht zu finden ist.
    pub icon: String,
    default: bool,
    kind: Kind,
    profiles: Vec<Profile>,
}

impl Source {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn json(&self) -> Value {
        let what: &[&str] = match self.kind {
            _ if self.profiles.is_empty() => &[],
            Kind::Tor => &["bookmarks"],
            _ => &["bookmarks", "history"],
        };
        json!({
            "id": self.id, "name": self.name, "default": self.default, "what": what,
            "profiles": self.profiles.iter()
                .map(|p| json!({"id": p.id, "name": p.name, "main": p.main, "search": p.search}))
                .collect::<Vec<_>>(),
        })
    }
}

/// Was übernommen werden soll.
#[derive(Clone, Copy, Default)]
pub struct Want {
    pub bookmarks: bool,
    pub history: bool,
    pub search: bool,
}

pub struct Outcome {
    pub bookmarks: usize,
    pub history: usize,
    /// Davon vorher noch nicht da.
    pub new_bookmarks: usize,
    pub new_history: usize,
    /// Der Verlauf war länger, als Pellucid aufhebt. Die neuesten Einträge sind da.
    pub capped: bool,
    pub search: Option<&'static str>,
    /// Was sich nicht lesen ließ, mit Grund. Der Rest ist übernommen.
    pub missing: Vec<(&'static str, &'static str)>,
}

impl Outcome {
    pub fn json(&self) -> Value {
        json!({
            "bookmarks": self.bookmarks, "history": self.history,
            "new_bookmarks": self.new_bookmarks, "new_history": self.new_history,
            "capped": self.capped, "search": self.search,
            "missing": self.missing.iter().map(|(what, why)| json!({"what": what, "why": why})).collect::<Vec<_>>(),
        })
    }
}

#[derive(Clone, Copy)]
pub struct Progress {
    /// 0 bis 1
    pub share: f32,
    pub bookmarks: usize,
    pub history: usize,
}

/// Lesen füllt den Balken bis hier, Schreiben den Rest.
const READ: f32 = 0.6;

/// Fortschritt und Abbruch eines Laufs.
pub struct Job<'a> {
    cancel: &'a AtomicBool,
    tell: &'a mut dyn FnMut(Progress),
    now: Progress,
    /// Abschnitt des Balkens, in dem gerade gearbeitet wird.
    span: (f32, f32),
    told: Option<Instant>,
}

impl<'a> Job<'a> {
    pub fn new(cancel: &'a AtomicBool, tell: &'a mut dyn FnMut(Progress)) -> Self {
        Self {
            cancel,
            tell,
            now: Progress {
                share: 0.0,
                bookmarks: 0,
                history: 0,
            },
            span: (0.0, 1.0),
            told: None,
        }
    }
    /// `part` von 0 bis 1 innerhalb des Abschnitts. Fehler heißt: abgebrochen.
    fn step(&mut self, part: f32) -> Step<()> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err("cancelled");
        }
        let share = self.span.0 + (self.span.1 - self.span.0) * part.clamp(0.0, 1.0);
        self.now.share = self.now.share.max(share);
        // Zwölfmal in der Sekunde reicht dem Auge.
        if self
            .told
            .is_none_or(|t| t.elapsed() > Duration::from_millis(80))
        {
            self.told = Some(Instant::now());
            (self.tell)(self.now);
        }
        Ok(())
    }
}

struct Bookmark {
    url: String,
    title: String,
    folder: String,
    added: i64,
}

/// Eine Zeile Verlauf: Adresse, Titel, Besuche, letzter Besuch in ms.
type Visit = (String, String, i64, i64);

#[derive(Default)]
pub(crate) struct Found {
    /// In der Reihenfolge des alten Browsers.
    bookmarks: Vec<Bookmark>,
    seen: HashSet<String>,
    /// Adresse → (Titel, Besuche, letzter Besuch)
    history: HashMap<String, (String, i64, i64)>,
    capped: bool,
}

impl Found {
    fn bookmark(&mut self, url: &str, title: &str, folder: &str, added: i64) {
        if let Some(url) = clean_url(url)
            && self.seen.insert(url.clone())
        {
            self.bookmarks.push(Bookmark {
                url,
                title: title.trim().into(),
                folder: folder.into(),
                added,
            });
        }
    }
    fn visits(&mut self, rows: Vec<Visit>) {
        for (url, title, visits, last) in rows {
            if let Some(url) = clean_url(&url) {
                let e = self.history.entry(url).or_default();
                if e.0.is_empty() {
                    e.0 = title;
                }
                e.1 = e.1.saturating_add(visits.max(1));
                e.2 = e.2.max(last);
            }
        }
    }
}

/// Zeitstempel ohne bekannte Einheit in Millisekunden seit 1970.
fn to_ms(t: i64) -> i64 {
    match t {
        ..=0 => 0,
        1..=99_999_999_999 => t * 1000,
        100_000_000_000..=99_999_999_999_999 => t,
        _ => t / 1000,
    }
}

fn io(e: std::io::Error) -> &'static str {
    match e.raw_os_error() {
        Some(5 | 32 | 33) => "locked",
        Some(2 | 3) => "gone",
        Some(39 | 112) => "space",
        _ => "damaged",
    }
}

/// Ordnerpfad aus einer Tabelle Nummer → (Elternordner, Name). Leere Namen sind unsichtbare Wurzeln.
fn folder_path(folders: &HashMap<i64, (i64, String)>, mut at: i64) -> String {
    let mut path = Vec::new();
    // Begrenzt, falls die Daten im Kreis verweisen.
    for _ in 0..32 {
        let Some((parent, name)) = folders.get(&at) else {
            break;
        };
        if !name.is_empty() {
            path.push(name.as_str());
        }
        at = *parent;
    }
    path.reverse();
    path.join("/")
}

/// Liest die gewählten Profile und gibt alles auf einmal an `write_to`.
pub(crate) fn run(
    source: &Source,
    profiles: &[String],
    want: Want,
    job: &mut Job,
    write_to: impl FnOnce(&Found, &mut Job) -> Step<(usize, usize)>,
) -> Step<Outcome> {
    let chosen: Vec<&Profile> = source
        .profiles
        .iter()
        .filter(|p| profiles.contains(&p.id))
        .collect();
    if chosen.is_empty() {
        return Err("gone");
    }
    let mut found = Found::default();
    let mut missing: Vec<(&'static str, &'static str)> = Vec::new();
    let mut read_any = false;
    let width = READ / chosen.len() as f32;
    for (i, profile) in chosen.iter().enumerate() {
        job.span = (width * i as f32, width * (i + 1) as f32);
        let path = &profile.path;
        let mut results = Vec::new();
        if want.bookmarks {
            results.push((
                "bookmarks",
                match source.kind {
                    Kind::Chromium => chromium::bookmarks(path, &mut found),
                    Kind::Firefox | Kind::Tor => firefox::bookmarks(path, &mut found, job),
                    Kind::Zephium => zephium::bookmarks(path, &mut found, job),
                },
            ));
            job.now.bookmarks = found.bookmarks.len();
        }
        if want.history && source.kind != Kind::Tor {
            // Schreibt der Browser genau während des Kopierens, passt die Kopie nicht zusammen. Dann noch einmal.
            let mut rows = Err("damaged");
            for _ in 0..2 {
                rows = match source.kind {
                    Kind::Chromium => chromium::history(path, job),
                    Kind::Zephium => zephium::history(path, job),
                    _ => firefox::history(path, job),
                };
                if !matches!(rows, Err("damaged")) {
                    break;
                }
            }
            results.push((
                "history",
                rows.map(|rows| {
                    found.capped |= rows.len() >= HISTORY_CAP;
                    found.visits(rows);
                }),
            ));
            job.now.history = found.history.len();
        }
        for (what, result) in results {
            match result {
                Ok(()) => read_any = true,
                Err("cancelled") => return Err("cancelled"),
                Err(why) if !missing.iter().any(|m| m.0 == what) => missing.push((what, why)),
                Err(_) => {}
            }
        }
        job.step(1.0)?;
    }
    if !read_any && let Some((_, why)) = missing.first() {
        return Err(why);
    }
    if found.history.len() > HISTORY_CAP {
        let mut times: Vec<i64> = found.history.values().map(|h| h.2).collect();
        let (_, limit, _) =
            times.select_nth_unstable_by_key(HISTORY_CAP - 1, |t| std::cmp::Reverse(*t));
        let limit = *limit;
        found.history.retain(|_, h| h.2 >= limit);
        found.capped = true;
    }
    job.span = (READ, 1.0);
    let (new_bookmarks, new_history) = write_to(&found, job)?;
    Ok(Outcome {
        bookmarks: found.bookmarks.len(),
        history: found.history.len(),
        new_bookmarks,
        new_history,
        capped: found.capped,
        search: chosen
            .iter()
            .find_map(|p| p.search)
            .filter(|_| want.search),
        missing,
    })
}

/// Lesezeichen aus einer Datei, wie sie jeder Browser exportiert.
pub(crate) fn run_file(
    path: &Path,
    job: &mut Job,
    write_to: impl FnOnce(&Found, &mut Job) -> Step<(usize, usize)>,
) -> Step<Outcome> {
    let mut found = Found::default();
    html::read(path, &mut found)?;
    job.now.bookmarks = found.bookmarks.len();
    job.span = (READ, 1.0);
    let (new_bookmarks, _) = write_to(&found, job)?;
    Ok(Outcome {
        bookmarks: found.bookmarks.len(),
        history: 0,
        new_bookmarks,
        new_history: 0,
        capped: false,
        search: None,
        missing: Vec::new(),
    })
}

/// Schreibt alles oder nichts und gibt zurück, wie viel davon neu war. Ein zweiter Lauf verdoppelt nichts:
/// Vorhandene Lesezeichen bleiben, wie sie sind, beim Verlauf gilt der höhere Zähler.
pub(crate) fn write(db: &mut Connection, found: &Found, job: &mut Job) -> Step<(usize, usize)> {
    let bad = |_: rusqlite::Error| "write";
    let total = (found.bookmarks.len() + found.history.len()).max(1) as f32;
    let mut done = 0usize;
    // Ein Abbruch lässt die Transaktion fallen, dann bleibt alles wie vorher.
    let tx = db.transaction().map_err(bad)?;
    let rows = |table: &str| -> Step<usize> {
        tx.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
            r.get::<_, i64>(0)
        })
        .map(|n| n as usize)
        .map_err(bad)
    };
    let before = (rows("bookmarks")?, rows("history")?);
    let mut tick = |job: &mut Job| {
        done += 1;
        if done.is_multiple_of(256) {
            job.step(done as f32 / total)
        } else {
            Ok(())
        }
    };
    {
        let mut q = tx
            .prepare("INSERT OR IGNORE INTO bookmarks(url,title,folder,added) VALUES(?1,?2,?3,?4)")
            .map_err(bad)?;
        for b in &found.bookmarks {
            q.execute(params![b.url, b.title, b.folder, b.added])
                .map_err(bad)?;
            tick(job)?;
        }
        let mut q = tx
            .prepare(
                "INSERT INTO history(url,title,visits,last) VALUES(?1,?2,?3,?4) ON CONFLICT(url) DO UPDATE SET
                 visits=max(visits,?3), last=max(last,?4), title=CASE WHEN title='' THEN ?2 ELSE title END",
            )
            .map_err(bad)?;
        for (url, (title, visits, last)) in &found.history {
            q.execute(params![url, title, (*visits).clamp(0, i32::MAX as i64), last])
                .map_err(bad)?;
            tick(job)?;
        }
    }
    let after = (rows("bookmarks")?, rows("history")?);
    crate::db::prune(&tx).map_err(bad)?;
    job.step(1.0)?;
    tx.commit().map_err(bad)?;
    Ok((
        after.0.saturating_sub(before.0),
        after.1.saturating_sub(before.1),
    ))
}

/// Erkennt eine der unterstützten Suchmaschinen an Adresse, Kennung oder Name.
fn engine(text: &str) -> Option<&'static str> {
    let text = text.to_ascii_lowercase();
    [
        ("duckduckgo", "duckduckgo"),
        ("ddg", "duckduckgo"),
        ("search.brave", "brave"),
        ("ecosia", "ecosia"),
        ("startpage", "startpage"),
        ("bing", "bing"),
        ("google", "google"),
    ]
    .into_iter()
    .find(|(part, _)| text.contains(part))
    .map(|(_, id)| id)
}
