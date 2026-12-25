//! Kopie einer fremden Datenbank. Der Browser darf dabei offen sein, am Original ändert sich nichts.
use rusqlite::{Connection, OpenFlags, Row, types::ValueRef};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

use super::{Job, Step, io};

const PREFIX: &str = "pellucid-import-";

/// Liegt in einem eigenen Temp-Ordner und verschwindet mit dem Wert.
pub struct Snapshot {
    dir: PathBuf,
    db: Option<Connection>,
}

impl Snapshot {
    pub fn of(source: &Path, job: &mut Job) -> Step<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        remove_leftovers();
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "{PREFIX}{}-{}-{n}",
            std::process::id(),
            crate::now_ms()
        ));
        std::fs::create_dir(&dir).map_err(io)?;
        let mut copy = Self { dir, db: None };
        let target = copy.dir.join("kopie.db");
        // Noch nicht zurückgeschriebene Änderungen gehören dazu.
        for suffix in ["", "-wal", "-journal"] {
            let mut from = source.as_os_str().to_owned();
            from.push(suffix);
            let to = copy.dir.join(format!("kopie.db{suffix}"));
            match copy_file(Path::new(&from), &to, job) {
                Err("gone") if !suffix.is_empty() => {}
                result => result?,
            }
        }
        let db = Connection::open_with_flags(target, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(|_| "damaged")?;
        copy.db = Some(db);
        Ok(copy)
    }

    pub fn rows(&self, sql: &str, mut each: impl FnMut(&Row) -> Step<()>) -> Step<()> {
        let db = self.db.as_ref().ok_or("damaged")?;
        let bad = |_: rusqlite::Error| "damaged";
        let mut q = db.prepare(sql).map_err(bad)?;
        let mut rows = q.query([]).map_err(bad)?;
        while let Some(row) = rows.next().map_err(bad)? {
            each(row)?;
        }
        Ok(())
    }

    /// Verlauf aus einer Abfrage mit Adresse, Titel, Besuchen und Zeit; `ms` rechnet die Zeit um.
    pub fn visits(&self, table: &str, sql: &str, ms: fn(i64) -> i64, job: &mut Job) -> Step<Vec<super::Visit>> {
        let mut total = 0;
        self.rows(&format!("SELECT count(*) FROM {table}"), |r| {
            total = int(r, 0);
            Ok(())
        })?;
        let total = total.clamp(1, crate::HISTORY_CAP as i64) as f32;
        let (mut list, before) = (Vec::new(), job.now.history);
        self.rows(sql, |r| {
            list.push((text(r, 0), text(r, 1), int(r, 2), ms(int(r, 3))));
            if list.len().is_multiple_of(256) {
                job.now.history = before + list.len();
                job.step(0.3 + 0.7 * list.len() as f32 / total)?;
            }
            Ok(())
        })?;
        Ok(list)
    }
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        self.db = None; // Windows löscht keine offenen Dateien.
        _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Fremde Daten: Ein unerwarteter Typ oder kaputtes UTF-8 darf nicht die ganze Übernahme kippen.
pub fn text(row: &Row, i: usize) -> String {
    match row.get_ref(i) {
        Ok(ValueRef::Text(t) | ValueRef::Blob(t)) => String::from_utf8_lossy(t).into_owned(),
        _ => String::new(),
    }
}
pub fn int(row: &Row, i: usize) -> i64 {
    match row.get_ref(i) {
        Ok(ValueRef::Integer(n)) => n,
        Ok(ValueRef::Real(n)) => n as i64,
        _ => 0,
    }
}

/// In Stücken, damit ein Abbruch auch bei sehr großen Dateien sofort wirkt.
fn copy_file(from: &Path, to: &Path, job: &mut Job) -> Step<()> {
    let mut from = std::fs::File::open(from).map_err(io)?;
    let size = from.metadata().map_or(1, |m| m.len().max(1)) as f32;
    let mut to = std::fs::File::create(to).map_err(io)?;
    let mut buffer = vec![0; 1 << 20];
    let mut done = 0f32;
    loop {
        let n = from.read(&mut buffer).map_err(io)?;
        let Some(part) = buffer.get(..n).filter(|p| !p.is_empty()) else {
            return Ok(());
        };
        to.write_all(part).map_err(io)?;
        done += n as f32;
        job.step(0.3 * done / size)?;
    }
}

/// Wurde Pellucid mitten in einer Übernahme beendet, liegt noch eine Kopie herum. Sie enthält Verlauf.
fn remove_leftovers() {
    let old = |e: &std::fs::DirEntry| {
        e.file_name().to_string_lossy().starts_with(PREFIX)
            && e.metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|t| t > Duration::from_secs(3600)))
    };
    for e in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        if old(&e) {
            _ = std::fs::remove_dir_all(e.path());
        }
    }
}
