//! Alles, was Pellucid sich merkt. Von mehreren Threads nutzbar.
//!
//! Zwei Datenbanken im Profilordner:
//! - `state.db`: Einstellungen, Sitzung, Blockzähler. Winzig, wird in `open` gelesen und direkt geschrieben.
//! - `data.db`: Verlauf und Lesezeichen. Wird auf einem eigenen Thread geöffnet, damit `open` nicht wartet,
//!   und nie vom Fenster-Thread angefasst.
mod db;
mod import;
pub mod search;
mod settings;
mod suggest;
#[cfg(test)]
mod tests;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub use import::{ImportDirs, Installed, Job, Outcome, Progress, Source, Want, sources as import_sources};
pub use suggest::{Found, page_text, strip as bare, weigh};
use suggest::Index;

pub type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    /// "history" | "bookmark" | "site" (mitgelieferte bekannte Seiten) | "search"
    pub kind: &'static str,
    pub title: String,
    pub url: String,
    /// Vervollständigung für die Leiste: Text, der mit der Eingabe beginnt. Leer, wenn nicht geeignet.
    pub fill: String,
}

/// So viele Verlaufseinträge bleiben höchstens erhalten, ältere fallen beim Start weg.
const HISTORY_CAP: usize = 100_000;
const FLUSH_AFTER: Duration = Duration::from_secs(2);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}
/// Je Website ein Eintrag mit der Startadresse, gezählt über alle ihre Seiten.
fn top_sites(rows: Vec<(String, String, i64)>, limit: usize) -> Value {
    let mut sites: Vec<(String, String, i64)> = Vec::new();
    for (url, title, visits) in rows {
        let Some((scheme, rest)) = url.split_once("://") else {
            continue;
        };
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let home = format!("{scheme}://{host}/");
        let name = if url == home { title } else { String::new() };
        match sites.iter_mut().find(|s| s.0 == home) {
            Some(s) => {
                s.2 += visits;
                if s.1.is_empty() {
                    s.1 = name;
                }
            }
            None => sites.push((home, name, visits)),
        }
    }
    sites.sort_by_key(|s| std::cmp::Reverse(s.2));
    sites
        .into_iter()
        .filter(|s| s.2 > 1)
        .take(limit)
        .map(|(url, title, _)| json!({"url": url, "title": title}))
        .collect()
}
fn err(e: rusqlite::Error) -> String {
    format!("err.db\n{e}")
}

/// Setzt oder löscht ein Lesezeichen, siehe `bookmark.set`.
fn set_bookmark(db: &Connection, args: &Value) -> Result<bool> {
    let text = |k: &str| args[k].as_str().unwrap_or_default();
    let url = suggest::clean_url(text("url"));
    let on = args["on"].as_bool().ok_or("on fehlt")?;
    if on {
        let url = url.ok_or("err.address")?;
        // Ohne Ordner im Aufruf bleibt der bisherige.
        db.execute(
            "INSERT INTO bookmarks(url,title,folder,added) VALUES(?1,?2,COALESCE(?3,''),?4)
             ON CONFLICT(url) DO UPDATE SET title=?2, folder=COALESCE(?3,folder)",
            params![url, text("title"), args["folder"].as_str(), args["added"].as_i64().unwrap_or_else(now_ms)],
        )
        .map_err(err)?;
    } else {
        db.execute("DELETE FROM bookmarks WHERE url=?1", [url.unwrap_or_default()]).map_err(err)?;
    }
    Ok(on)
}
/// Trägt ein Lesezeichen aus einem privaten Fenster in den Datenordner `home` ein. Sonst ändert sich dort nichts.
pub fn share_bookmark(home: &Path, args: &Value) -> Result<()> {
    let db = db::join(&home.join("data.db")).map_err(err)?;
    set_bookmark(&db, args).map(|_| ())
}

/// Der Teil, den auch der Schreib-Thread für den Blockzähler braucht.
struct State {
    db: Mutex<Connection>,
    blocked: AtomicU64,
    /// Ein Schreibauftrag für den Zähler ist schon unterwegs.
    pending: AtomicBool,
}

impl State {
    fn put(db: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
        db.prepare_cached(
            "INSERT INTO kv(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2",
        )?
        .execute(params![key, value])?;
        Ok(())
    }
    fn flush_blocked(&self) {
        let db = lock(&self.db);
        // Erst zurücksetzen, dann lesen: ein gleichzeitiges add_blocked stößt sonst nichts mehr an.
        self.pending.store(false, Ordering::SeqCst);
        _ = Self::put(
            &db,
            "blocked",
            &self.blocked.load(Ordering::SeqCst).to_string(),
        );
    }
}

/// Verlauf und Lesezeichen.
#[derive(Default)]
struct Data {
    db: OnceLock<Mutex<Connection>>,
    index: RwLock<Index>,
    /// Warum sich die Datei nicht öffnen ließ. Steht vor `db` fest.
    broken: OnceLock<String>,
}

pub struct Store {
    settings: Mutex<Value>,
    session: Mutex<Value>,
    state: Arc<State>,
    wake: mpsc::Sender<()>,
    data: Arc<Data>,
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let path = dir.join("data.db");
        Self::with(db::open_state(&dir.join("state.db")).map_err(|e| e.to_string())?, move || db::open_data(&path))
    }
    /// Speicher für ein privates Fenster: liest Einstellungen und Lesezeichen aus `home` und hält alles nur im Arbeitsspeicher.
    pub fn open_private(home: &Path) -> Result<Self> {
        let state = db::memory_state();
        let kept = db::join(&home.join("state.db")).and_then(|db| db.query_row("SELECT value FROM kv WHERE key='settings'", [], |r| r.get::<_, String>(0)));
        let settings = settings::private(kept.ok().and_then(|s| serde_json::from_str(&s).ok()));
        State::put(&state, "settings", &settings.to_string()).map_err(err)?;
        let path = home.join("data.db");
        Self::with(state, move || Ok(db::memory_data(&path)))
    }
    fn with(conn: Connection, open_data: impl FnOnce() -> rusqlite::Result<Connection> + Send + 'static) -> Result<Self> {
        let read = |key: &str| -> Option<String> {
            conn.query_row("SELECT value FROM kv WHERE key=?1", [key], |r| r.get(0))
                .ok()
        };
        let parse = |key: &str| read(key).and_then(|s| serde_json::from_str::<Value>(&s).ok());
        let settings = settings::complete(parse("settings"));
        let session = parse("session").unwrap_or(Value::Null);
        let blocked = read("blocked").and_then(|s| s.parse().ok()).unwrap_or(0);

        let state = Arc::new(State {
            db: Mutex::new(conn),
            blocked: AtomicU64::new(blocked),
            pending: AtomicBool::new(false),
        });
        let (wake, woken) = mpsc::channel::<()>();
        let writer = state.clone();
        std::thread::Builder::new()
            .name("store-zaehler".into())
            .spawn(move || {
                while woken.recv().is_ok() {
                    std::thread::sleep(FLUSH_AFTER);
                    writer.flush_blocked();
                }
            })
            .map_err(|e| e.to_string())?;

        let data = Arc::new(Data::default());
        let loader = data.clone();
        std::thread::Builder::new()
            .name("store-verlauf".into())
            .spawn(move || {
                let conn = open_data().unwrap_or_else(|e| { _ = loader.broken.set(e.to_string()); db::no_data() });
                if let Ok(index) = Index::load(&conn) {
                    *loader.index.write().unwrap_or_else(PoisonError::into_inner) = index;
                }
                _ = loader.db.set(Mutex::new(conn));
            })
            .map_err(|e| e.to_string())?;

        Ok(Self {
            settings: Mutex::new(settings),
            session: Mutex::new(session),
            state,
            wake,
            data,
        })
    }

    /// Immer vollständig, fehlende Werte sind mit Vorgaben gefüllt.
    pub fn settings(&self) -> Value {
        lock(&self.settings).clone()
    }
    /// Keine erneute Einrichtung und keine Änderung an den hinterlegten Zugangsdaten.
    pub fn reset_preferences(&self) -> Result<Value> {
        let mut current = lock(&self.settings);
        let mut next = settings::complete(None);
        for key in ["setup_done", "ai", "variant"] { next[key] = current[key].clone() }
        State::put(&lock(&self.state.db), "settings", &next.to_string()).map_err(err)?;
        *current = next.clone();
        Ok(next)
    }
    /// Prüft Schlüssel und Wert. Gibt die neuen Einstellungen zurück.
    pub fn set(&self, key: &str, value: Value) -> Result<Value> {
        let value = settings::check(key, value)?;
        let mut current = lock(&self.settings);
        let mut next = current.clone();
        next[key] = value;
        State::put(&lock(&self.state.db), "settings", &next.to_string()).map_err(err)?;
        *current = next.clone();
        Ok(next)
    }

    /// Wartet, bis Verlauf und Lesezeichen offen sind, und nennt den Grund, falls das nicht geht. Nicht auf dem Fenster-Thread.
    pub fn data_error(&self) -> Option<String> {
        self.data.db.wait();
        self.data.broken.get().cloned()
    }
    /// Verbindung zum Verlauf. Wartet kurz, falls sie noch geöffnet wird.
    fn db(&self) -> MutexGuard<'_, Connection> {
        lock(self.data.db.wait())
    }
    fn reload(&self, db: &Connection) -> Result<()> {
        let index = Index::load(db).map_err(err)?;
        *self
            .data
            .index
            .write()
            .unwrap_or_else(PoisonError::into_inner) = index;
        Ok(())
    }

    pub fn visit(&self, url: &str, title: &str) {
        let Some(url) = suggest::clean_url(url) else {
            return;
        };
        self.record(&url, title.trim(), now_ms());
    }
    fn record(&self, url: &str, title: &str, time: i64) {
        let db = self.db();
        let row = db.query_row(
            "INSERT INTO history(url,title,visits,last) VALUES(?1,?2,1,?3)
             ON CONFLICT(url) DO UPDATE SET visits=visits+1, last=?3, title=CASE WHEN ?2='' THEN title ELSE ?2 END
             RETURNING id,title,visits",
            params![url, title, time],
            |r| Ok((r.get(0)?, r.get::<_, String>(1)?, r.get(2)?)),
        );
        if let Ok((id, title, visits)) = row {
            self.data
                .index
                .write()
                .unwrap_or_else(PoisonError::into_inner)
                .upsert(id, url, &title, visits, time);
        }
    }
    pub fn set_title(&self, url: &str, title: &str) {
        let (Some(url), title) = (suggest::clean_url(url), title.trim()) else {
            return;
        };
        if title.is_empty() {
            return;
        }
        let db = self.db();
        if db
            .execute(
                "UPDATE history SET title=?2 WHERE url=?1",
                params![url, title],
            )
            .is_ok_and(|n| n > 0)
        {
            self.data
                .index
                .write()
                .unwrap_or_else(PoisonError::into_inner)
                .set_title(&url, title);
        }
    }

    pub fn suggest(&self, text: &str, limit: usize) -> Vec<Suggestion> {
        self.data.db.wait();
        self.data
            .index
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .suggest(text, limit, now_ms())
    }

    /// Der Verlauf ist gelesen. Davor warten `suggest` und `find`.
    pub fn ready(&self) -> bool {
        self.data.db.get().is_some()
    }
    /// Verlauf und Lesezeichen für die Schnellsuche. `loose` lässt bei wenigen Treffern Tippfehler durch.
    /// `None`, sobald `stop` wahr wird. Auf einem Hintergrund-Thread rufen.
    pub fn find(&self, words: &search::Words, loose: bool, limit: usize, stop: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Found>> {
        self.data.db.wait();
        let index = self.data.index.read().unwrap_or_else(PoisonError::into_inner);
        index.find(words, loose, limit, now_ms(), stop)
    }
    /// Titel einer besuchten Seite, ohne zu warten: Wird der Verlauf gerade geschrieben, gibt es keinen.
    pub fn title_of(&self, url: &str) -> Option<String> {
        let index = self.data.index.try_read().ok()?;
        index.title(url).filter(|t| !t.is_empty()).map(Into::into)
    }

    /// `{tabs:[{url,title,pinned,favicon}], active:usize, window:{x,y,w,h,maximized}}`
    pub fn session(&self) -> Value {
        lock(&self.session).clone()
    }
    /// Merkt sich den Stand, ohne die Platte anzufassen. `false`: Es hat sich nichts geändert.
    pub fn keep_session(&self, value: Value) -> bool {
        let mut session = lock(&self.session);
        let changed = *session != value;
        *session = value;
        changed
    }
    /// Schreibt sofort (WAL ohne fsync, unter einer Millisekunde), samt Blockzähler.
    /// Danach darf der Prozess jederzeit enden.
    pub fn save_session(&self, value: &Value) {
        self.keep_session(value.clone());
        self.write_session();
    }
    /// Schreibt immer den zuletzt gemerkten Stand. So überschreibt ein verspäteter Auftrag nie einen neueren.
    pub fn write_session(&self) {
        let db = lock(&self.state.db);
        let value = lock(&self.session).to_string();
        let write = || -> rusqlite::Result<()> {
            let tx = db.unchecked_transaction()?;
            State::put(&tx, "session", &value)?;
            State::put(
                &tx,
                "blocked",
                &self.state.blocked.load(Ordering::SeqCst).to_string(),
            )?;
            tx.commit()
        };
        _ = write();
    }

    pub fn add_blocked(&self, count: u64) {
        self.state.blocked.fetch_add(count, Ordering::SeqCst);
        if !self.state.pending.swap(true, Ordering::SeqCst) {
            _ = self.wake.send(());
        }
    }
    pub fn blocked_total(&self) -> u64 {
        self.state.blocked.load(Ordering::SeqCst)
    }

    /// Übernimmt aus einem Browser. Dauert bei großen Verläufen Sekunden, läuft auf einem Hintergrund-Thread.
    /// Der Fehler ist eine kurze Kennung, siehe docs/ipc.md.
    pub fn import(&self, source: &Source, profiles: &[String], want: Want, job: &mut Job) -> std::result::Result<Outcome, &'static str> {
        import::run(source, profiles, want, job, |found, job| self.write_import(found, job))
    }
    /// Lesezeichen aus einer exportierten HTML-Datei.
    pub fn import_file(&self, path: &Path, job: &mut Job) -> std::result::Result<Outcome, &'static str> {
        import::run_file(path, job, |found, job| self.write_import(found, job))
    }
    /// Die Verbindung wird erst nach dem Lesen geholt, damit solange niemand auf sie wartet.
    fn write_import(&self, found: &import::Found, job: &mut Job) -> std::result::Result<(usize, usize), &'static str> {
        let mut db = self.db();
        let new = import::write(&mut db, found, job)?;
        self.reload(&db).map_err(|_| "write")?;
        Ok(new)
    }

    /// Befehle der Oberfläche, die nur Daten betreffen: `history.*`, `bookmark.*`, `data.*`.
    /// Läuft auf einem Hintergrund-Thread.
    pub fn command(&self, cmd: &str, args: &Value) -> Result<Value> {
        let text = |k: &str| args[k].as_str().unwrap_or_default();
        match cmd {
            "history.list" => {
                let offset = args["offset"].as_u64().unwrap_or(0) as usize;
                let limit = args["limit"].as_u64().unwrap_or(100).min(1000) as usize;
                self.data.db.wait();
                let index = self
                    .data
                    .index
                    .read()
                    .unwrap_or_else(PoisonError::into_inner);
                Ok(index.history(text("query"), offset, limit))
            }
            "history.top" => {
                let limit = args["limit"].as_u64().unwrap_or(8).min(20) as usize;
                let db = self.db();
                let mut q = db
                    .prepare("SELECT url,title,visits FROM history ORDER BY visits DESC, last DESC LIMIT 500")
                    .map_err(err)?;
                let rows = q
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .and_then(|rows| rows.collect::<rusqlite::Result<Vec<(String, String, i64)>>>())
                    .map_err(err)?;
                Ok(top_sites(rows, limit))
            }
            "history.delete" => {
                let (id, url) = (args["id"].as_i64(), args["url"].as_str());
                if id.is_none() && url.is_none() {
                    return Err("id oder url fehlt".into());
                }
                let db = self.db();
                let gone = db.query_row(
                    "DELETE FROM history WHERE id=?1 OR (?1 IS NULL AND url=?2) RETURNING url,title,visits,last",
                    params![id, url],
                    |r| {
                        Ok(json!({
                            "url": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?,
                            "visits": r.get::<_, i64>(2)?, "time": r.get::<_, i64>(3)?,
                        }))
                    },
                );
                let gone = gone.optional().map_err(err)?;
                self.after_delete(&db)?;
                Ok(gone.unwrap_or(Value::Null))
            }
            "history.restore" => {
                let url = suggest::clean_url(text("url")).ok_or("url fehlt")?;
                let visits = args["visits"].as_i64().unwrap_or(1).max(1);
                let time = args["time"].as_i64().ok_or("time fehlt")?;
                let db = self.db();
                // Inzwischen wieder besucht? Dann zählt beides zusammen.
                let id: i64 = db
                    .query_row(
                        "INSERT INTO history(url,title,visits,last) VALUES(?1,?2,?3,?4)
                         ON CONFLICT(url) DO UPDATE SET visits=visits+?3, last=max(last,?4)
                         RETURNING id",
                        params![url, text("title"), visits, time],
                        |r| r.get(0),
                    )
                    .map_err(err)?;
                self.reload(&db)?;
                Ok(json!({ "id": id }))
            }
            "history.clear" => {
                self.clear_history(args["since"].as_i64().ok_or("since fehlt")?)?;
                Ok(Value::Null)
            }
            "data.clear" => {
                // Cookies und Cache gehören der WebView, die übernimmt die App.
                if args["what"]
                    .as_array()
                    .is_some_and(|w| w.iter().any(|v| v == "history"))
                {
                    self.clear_history(args["since"].as_i64().unwrap_or(0))?;
                }
                Ok(Value::Null)
            }
            "bookmark.list" => {
                let db = self.db();
                let mut q = db
                    .prepare("SELECT id,url,title,folder,added FROM bookmarks ORDER BY folder, added, id")
                    .map_err(err)?;
                let rows = q
                    .query_map([], |r| {
                        Ok(json!({
                            "id": r.get::<_, i64>(0)?, "url": r.get::<_, String>(1)?,
                            "title": r.get::<_, String>(2)?, "folder": r.get::<_, String>(3)?,
                            "added": r.get::<_, i64>(4)?,
                        }))
                    })
                    .and_then(|rows| rows.collect::<rusqlite::Result<Vec<_>>>())
                    .map_err(err)?;
                Ok(Value::Array(rows))
            }
            "bookmark.has" => {
                let url = suggest::clean_url(text("url")).unwrap_or_default();
                let db = self.db();
                let has: bool = db
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM bookmarks WHERE url=?1)",
                        [url],
                        |r| r.get(0),
                    )
                    .map_err(err)?;
                Ok(Value::Bool(has))
            }
            "bookmark.set" => {
                let db = self.db();
                let on = set_bookmark(&db, args)?;
                self.reload(&db)?;
                Ok(json!({ "on": on }))
            }
            _ => Err(format!("Unbekannter Befehl: {cmd}")),
        }
    }

    /// Ein anderer Prozess hat in die Datenbank geschrieben.
    pub fn refresh(&self) { _ = self.reload(&self.db()) }

    fn clear_history(&self, since: i64) -> Result<()> {
        let db = self.db();
        db.execute("DELETE FROM history WHERE last>=?1", [since])
            .map_err(err)?;
        self.after_delete(&db)?;
        drop(db);
        self.scrub_session();
        Ok(())
    }
    /// Ältere Fassungen der Sitzung nennen Seiten, die gerade gelöscht wurden. Danach steht in der Datei nur noch die jetzige.
    fn scrub_session(&self) {
        self.write_session();
        _ = lock(&self.state.db).execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);");
    }
    /// Gelöschtes soll auch nicht im Protokoll der Datenbank liegen bleiben.
    fn after_delete(&self, db: &Connection) -> Result<()> {
        _ = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        self.reload(db)
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        self.state.flush_blocked();
    }
}
