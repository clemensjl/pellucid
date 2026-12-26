//! Öffnen der Datenbanken. Eine kaputte Datei wird beiseitegelegt, der Browser startet trotzdem.
use rusqlite::{Connection, ErrorCode, OpenFlags};
use std::{path::Path, time::Duration};

use crate::{HISTORY_CAP, now_ms};

const STATE: &str = "CREATE TABLE IF NOT EXISTS kv(key TEXT PRIMARY KEY, value TEXT NOT NULL);";
const DATA: &str = "
    CREATE TABLE IF NOT EXISTS history(
        id INTEGER PRIMARY KEY, url TEXT NOT NULL UNIQUE, title TEXT NOT NULL, visits INTEGER NOT NULL, last INTEGER NOT NULL);
    CREATE INDEX IF NOT EXISTS history_last ON history(last);
    CREATE TABLE IF NOT EXISTS bookmarks(
        id INTEGER PRIMARY KEY, url TEXT NOT NULL UNIQUE, title TEXT NOT NULL, folder TEXT NOT NULL, added INTEGER NOT NULL);
";

pub fn open_state(path: &Path) -> Connection {
    // Großzügig: gewartet wird nur, wenn gerade ein zweiter Prozess schließt, und ohne die
    // Datei gäbe es nur Vorgaben, die nicht gespeichert werden.
    open(path, STATE, Duration::from_secs(2))
}

pub fn open_data(path: &Path) -> Connection {
    let db = open(path, DATA, Duration::from_secs(3));
    _ = db.execute_batch("PRAGMA secure_delete=ON;");
    _ = prune(&db);
    db
}

/// Eine Datenbank, die schon einem anderen Pellucid gehört. Legt nie eine an und ändert nichts an ihr.
pub fn join(path: &Path) -> rusqlite::Result<Connection> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    db.busy_timeout(Duration::from_secs(3))?;
    Ok(db)
}

fn memory(schema: &str) -> Connection {
    let db = Connection::open_in_memory().expect("kein Speicher für SQLite");
    db.execute_batch(schema).expect("festes Schema");
    db
}
pub fn memory_state() -> Connection { memory(STATE) }
/// Nur die Lesezeichen von dort, kein Verlauf.
pub fn memory_data(path: &Path) -> Connection {
    let db = memory(DATA);
    let copy = || -> rusqlite::Result<()> {
        let from = join(path)?;
        let mut all = from.prepare("SELECT url,title,folder,added FROM bookmarks")?;
        let mut rows = all.query([])?;
        let tx = db.unchecked_transaction()?;
        while let Some(r) = rows.next()? {
            tx.execute("INSERT INTO bookmarks(url,title,folder,added) VALUES(?1,?2,?3,?4)", rusqlite::params![r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?])?;
        }
        tx.commit()
    };
    if let Err(e) = copy() { eprintln!("Lesezeichen: {e}") }
    db
}

/// Behält die neuesten Einträge.
pub fn prune(db: &Connection) -> rusqlite::Result<usize> {
    db.execute(
        "DELETE FROM history WHERE id IN (SELECT id FROM history ORDER BY last DESC LIMIT -1 OFFSET ?1)",
        [HISTORY_CAP as i64],
    )
}

enum Failure {
    Broken,
    Other,
}

fn attempt(path: &Path, schema: &str, busy: Duration) -> Result<Connection, Failure> {
    let classify = |e: rusqlite::Error| match e.sqlite_error_code() {
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => Failure::Broken,
        _ => Failure::Other,
    };
    let db = Connection::open(path).map_err(classify)?;
    db.busy_timeout(busy).map_err(classify)?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")
        .map_err(classify)?;
    let check: String = db
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
        .map_err(classify)?;
    if check != "ok" {
        return Err(Failure::Broken);
    }
    db.execute_batch(schema).map_err(classify)?;
    Ok(db)
}

fn open(path: &Path, schema: &str, busy: Duration) -> Connection {
    let mut result = attempt(path, schema, busy);
    // Nur bei nachweislich kaputter Datei, nie weil sie gerade gesperrt ist.
    if matches!(result, Err(Failure::Broken)) {
        let stamp = now_ms();
        for suffix in ["", "-wal", "-shm"] {
            let mut from = path.as_os_str().to_owned();
            from.push(suffix);
            let mut to = path.as_os_str().to_owned();
            to.push(format!(".kaputt-{stamp}{suffix}"));
            _ = std::fs::rename(from, to);
        }
        result = attempt(path, schema, busy);
    }
    // Letzter Ausweg: nur im Speicher, bis zum nächsten Start.
    result.unwrap_or_else(|_| memory(schema))
}
