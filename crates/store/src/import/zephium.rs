//! Zephium: eine SQLite-Datei je Profil, die Namen in `meta.sqlite`.
use std::{collections::HashMap, path::{Path, PathBuf}, sync::atomic::AtomicBool};

use super::{Found, Job, Step, Visit, folder_path, snapshot::{Snapshot, int, text}, to_ms};
use crate::HISTORY_CAP;

/// (Datei, Kennung, Name)
pub fn profiles(root: &Path) -> Vec<(PathBuf, String, String)> {
    let mut names = HashMap::new();
    let never = AtomicBool::new(false);
    if let Ok(db) = Snapshot::of(&root.join("meta.sqlite"), &mut Job::new(&never, &mut |_| {})) {
        _ = db.rows("SELECT id, name FROM profiles", |r| {
            names.insert(text(r, 0), text(r, 1));
            Ok(())
        });
    }
    let files = std::fs::read_dir(root).into_iter().flatten().flatten();
    files
        .filter_map(|e| {
            let file = e.file_name().into_string().ok()?;
            let id = file.strip_prefix("profile-")?.strip_suffix(".sqlite")?.to_owned();
            let name = names.remove(&id).unwrap_or_default();
            Some((e.path(), id, name))
        })
        .collect()
}

pub fn history(file: &Path, job: &mut Job) -> Step<Vec<Visit>> {
    let sql = format!(
        "SELECT url, max(title), count(*), max(visited_at) AS last FROM history GROUP BY url ORDER BY last DESC LIMIT {HISTORY_CAP}"
    );
    Snapshot::of(file, job)?.visits("history", &sql, to_ms, job)
}

pub fn bookmarks(file: &Path, found: &mut Found, job: &mut Job) -> Step<()> {
    let copy = Snapshot::of(file, job)?;
    let mut folders = HashMap::new();
    copy.rows("SELECT id, parent_id, title FROM bookmarks WHERE url IS NULL", |r| {
        folders.insert(int(r, 0), (int(r, 1), text(r, 2)));
        Ok(())
    })?;
    copy.rows("SELECT url, title, parent_id, added_at FROM bookmarks WHERE url IS NOT NULL ORDER BY parent_id, position", |r| {
        found.bookmark(&text(r, 0), &text(r, 1), &folder_path(&folders, int(r, 2)), to_ms(int(r, 3)));
        Ok(())
    })
}
