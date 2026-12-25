//! Lesezeichen und Verlauf aus anderen Browsern. Passwörter und Cookies werden nie angefasst.
use rusqlite::{Connection, OpenFlags, params};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use crate::{Result, now_ms, suggest::clean_url};

/// `%LOCALAPPDATA%` und `%APPDATA%`, für Tests austauschbar.
#[derive(Clone)]
pub struct ImportDirs {
    pub local: PathBuf,
    pub roaming: PathBuf,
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
        }
    }
}

const BROWSERS: [(&str, &str, bool, &str); 8] = [
    // (Kennung, Name, unter %APPDATA%, Ordner)
    ("chrome", "Google Chrome", false, "Google/Chrome/User Data"),
    ("edge", "Microsoft Edge", false, "Microsoft/Edge/User Data"),
    (
        "brave",
        "Brave",
        false,
        "BraveSoftware/Brave-Browser/User Data",
    ),
    ("comet", "Comet", false, "Perplexity/Comet/User Data"),
    ("vivaldi", "Vivaldi", false, "Vivaldi/User Data"),
    ("opera", "Opera", true, "Opera Software/Opera Stable"),
    (
        "operagx",
        "Opera GX",
        true,
        "Opera Software/Opera GX Stable",
    ),
    ("firefox", "Firefox", true, "Mozilla/Firefox/Profiles"),
];
const PER_PROFILE: i64 = 50_000;

fn profiles(dirs: &ImportDirs, id: &str) -> Vec<PathBuf> {
    let Some(&(_, _, roaming, folder)) = BROWSERS.iter().find(|b| b.0 == id) else {
        return Vec::new();
    };
    // Ohne Basisordner nicht relativ zum Arbeitsverzeichnis suchen.
    let base = if roaming { &dirs.roaming } else { &dirs.local };
    if base.as_os_str().is_empty() {
        return Vec::new();
    }
    let root = base.join(folder);
    let has_data = |p: &PathBuf| {
        if id == "firefox" {
            p.join("places.sqlite").is_file()
        } else {
            p.join("Bookmarks").is_file() || p.join("History").is_file()
        }
    };
    // Opera legt das erste Profil direkt in den Ordner, alle anderen eine Ebene tiefer.
    let mut all = vec![root.clone()];
    all.extend(
        std::fs::read_dir(&root)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path()),
    );
    all.retain(|p| has_data(p) && !p.ends_with("System Profile") && !p.ends_with("Guest Profile"));
    all.sort();
    all
}

pub fn sources(dirs: &ImportDirs) -> Value {
    BROWSERS
        .iter()
        .filter(|(id, ..)| !profiles(dirs, id).is_empty())
        .map(|(id, name, ..)| json!({"id": id, "name": name}))
        .collect()
}

#[derive(Default)]
pub struct Found {
    /// Adresse → (Titel, Ordner, Zeit in ms)
    bookmarks: HashMap<String, (String, String, i64)>,
    /// Adresse → (Titel, Besuche, letzter Besuch in ms)
    history: HashMap<String, (String, i64, i64)>,
    /// Eine vorhandene Datei ließ sich nicht lesen.
    pub failed: Option<String>,
}

impl Found {
    fn bookmark(&mut self, url: &str, title: &str, folder: &str, added: i64) {
        if let Some(url) = clean_url(url) {
            self.bookmarks
                .entry(url)
                .or_insert_with(|| (title.into(), folder.into(), added));
        }
    }
    fn visit(&mut self, url: &str, title: &str, visits: i64, last: i64) {
        if let Some(url) = clean_url(url) {
            let e = self.history.entry(url).or_default();
            if e.0.is_empty() {
                e.0 = title.into();
            }
            e.1 = e.1.saturating_add(visits.max(1));
            e.2 = e.2.max(last);
        }
    }
}

pub fn read(dirs: &ImportDirs, id: &str) -> Result<Found> {
    let profiles = profiles(dirs, id);
    if profiles.is_empty() {
        return Err("Keine Daten dieses Browsers gefunden".into());
    }
    let mut found = Found::default();
    let mut read_any = false;
    for profile in profiles {
        let results = if id == "firefox" {
            vec![firefox(&profile, &mut found)]
        } else {
            vec![
                chromium_bookmarks(&profile, &mut found),
                chromium_history(&profile, &mut found),
            ]
        };
        for result in results {
            match result {
                Ok(did) => read_any |= did,
                Err(e) => found.failed = Some(e),
            }
        }
    }
    match &found.failed {
        Some(e) if !read_any => Err(format!(
            "Import nicht möglich, schließe den Browser und versuche es noch einmal ({e})"
        )),
        _ => Ok(found),
    }
}

/// Mikrosekunden seit 1601 in Millisekunden seit 1970.
fn chrome_ms(t: i64) -> i64 {
    (t / 1000 - 11_644_473_600_000).max(0)
}

fn chromium_bookmarks(profile: &Path, found: &mut Found) -> Result<bool> {
    let path = profile.join("Bookmarks");
    if !path.is_file() {
        return Ok(false);
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let json: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    for (root, node) in json["roots"].as_object().into_iter().flatten() {
        // Die Lesezeichenleiste ist die oberste Ebene, alles andere behält seinen Ordnernamen.
        let folder = if root == "bookmark_bar" {
            ""
        } else {
            node["name"].as_str().unwrap_or_default()
        };
        walk(node, folder, found);
    }
    Ok(true)
}

fn walk(node: &Value, folder: &str, found: &mut Found) {
    for child in node["children"].as_array().into_iter().flatten() {
        let name = child["name"].as_str().unwrap_or_default();
        if child["type"] == "url" {
            let added = child["date_added"]
                .as_str()
                .and_then(|s| s.parse().ok())
                .map_or(0, chrome_ms);
            found.bookmark(
                child["url"].as_str().unwrap_or_default(),
                name,
                folder,
                added,
            );
        } else {
            let inner = if folder.is_empty() {
                name.to_owned()
            } else {
                format!("{folder}/{name}")
            };
            walk(child, &inner, found);
        }
    }
}

/// Kopie einer Datenbank in einem eigenen Temp-Ordner, verschwindet mit dem Wert.
struct Snapshot {
    dir: PathBuf,
    db: Option<Connection>,
}

impl Snapshot {
    fn of(source: &Path) -> Result<Self> {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "pellucid-import-{}-{}-{n}",
            std::process::id(),
            now_ms()
        ));
        std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
        let mut copy = Self { dir, db: None };
        let target = copy.dir.join("kopie.db");
        std::fs::copy(source, &target).map_err(|e| e.to_string())?;
        // Noch nicht zurückgeschriebene Änderungen gehören dazu.
        for suffix in ["-wal", "-journal"] {
            let mut from = source.as_os_str().to_owned();
            from.push(suffix);
            let from = PathBuf::from(from);
            if from.is_file() {
                std::fs::copy(from, copy.dir.join(format!("kopie.db{suffix}")))
                    .map_err(|e| e.to_string())?;
            }
        }
        let db = Connection::open_with_flags(target, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(|e| e.to_string())?;
        copy.db = Some(db);
        Ok(copy)
    }
    fn rows(
        &self,
        sql: &str,
        mut each: impl FnMut(&rusqlite::Row) -> rusqlite::Result<()>,
    ) -> Result<()> {
        let db = self.db.as_ref().ok_or("keine Kopie")?;
        let mut run = || -> rusqlite::Result<()> {
            let mut q = db.prepare(sql)?;
            let mut rows = q.query([])?;
            while let Some(row) = rows.next()? {
                each(row)?;
            }
            Ok(())
        };
        run().map_err(|e| e.to_string())
    }
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        self.db = None; // Windows löscht keine offenen Dateien.
        _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn chromium_history(profile: &Path, found: &mut Found) -> Result<bool> {
    let path = profile.join("History");
    if !path.is_file() {
        return Ok(false);
    }
    let sql = format!(
        "SELECT url, IFNULL(title,''), visit_count, last_visit_time FROM urls
         WHERE hidden=0 ORDER BY last_visit_time DESC LIMIT {PER_PROFILE}"
    );
    Snapshot::of(&path)?.rows(&sql, |r| {
        found.visit(
            &r.get::<_, String>(0)?,
            &r.get::<_, String>(1)?,
            r.get(2)?,
            chrome_ms(r.get(3)?),
        );
        Ok(())
    })?;
    Ok(true)
}

fn firefox(profile: &Path, found: &mut Found) -> Result<bool> {
    let copy = Snapshot::of(&profile.join("places.sqlite"))?;
    let sql = format!(
        "SELECT url, IFNULL(title,''), visit_count, last_visit_date FROM moz_places
         WHERE hidden=0 AND visit_count>0 AND last_visit_date IS NOT NULL
         ORDER BY last_visit_date DESC LIMIT {PER_PROFILE}"
    );
    copy.rows(&sql, |r| {
        found.visit(
            &r.get::<_, String>(0)?,
            &r.get::<_, String>(1)?,
            r.get(2)?,
            r.get::<_, i64>(3)? / 1000,
        );
        Ok(())
    })?;

    // Ordner: id → (Elternordner, Name, feste Kennung)
    let mut folders: HashMap<i64, (i64, String, String)> = HashMap::new();
    copy.rows(
        "SELECT id, parent, IFNULL(title,''), IFNULL(guid,'') FROM moz_bookmarks WHERE type=2",
        |r| {
            folders.insert(r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?));
            Ok(())
        },
    )?;
    copy.rows(
        "SELECT p.url, IFNULL(b.title,''), b.parent, IFNULL(b.dateAdded,0)
         FROM moz_bookmarks b JOIN moz_places p ON p.id=b.fk WHERE b.type=1",
        |r| {
            let mut at: i64 = r.get(2)?;
            let mut path = Vec::new();
            for _ in 0..32 {
                let Some((parent, name, guid)) = folders.get(&at) else {
                    break;
                };
                match guid.as_str() {
                    // Schlagwörter sind intern als Lesezeichen angelegt.
                    "tags________" => return Ok(()),
                    // Die festen Wurzeln haben nur interne Namen wie "unfiled".
                    "root________" | "toolbar_____" | "menu________" | "unfiled_____" => {}
                    _ => path.push(name.as_str()),
                }
                at = *parent;
            }
            path.reverse();
            let folder = path.join("/");
            found.bookmark(
                &r.get::<_, String>(0)?,
                &r.get::<_, String>(1)?,
                &folder,
                r.get::<_, i64>(3)? / 1000,
            );
            Ok(())
        },
    )?;
    Ok(true)
}

/// Gibt (Lesezeichen, Verlaufseinträge) zurück. Ein zweiter Import verdoppelt nichts.
pub fn write(db: &mut Connection, found: &Found) -> rusqlite::Result<(usize, usize)> {
    let tx = db.transaction()?;
    {
        let mut q = tx.prepare(
            "INSERT OR IGNORE INTO bookmarks(url,title,folder,added) VALUES(?1,?2,?3,?4)",
        )?;
        for (url, (title, folder, added)) in &found.bookmarks {
            q.execute(params![url, title, folder, added])?;
        }
        let mut q = tx.prepare(
            "INSERT INTO history(url,title,visits,last) VALUES(?1,?2,?3,?4) ON CONFLICT(url) DO UPDATE SET
             visits=max(visits,?3), last=max(last,?4), title=CASE WHEN title='' THEN ?2 ELSE title END",
        )?;
        for (url, (title, visits, last)) in &found.history {
            q.execute(params![url, title, (*visits).min(u32::MAX as i64), last])?;
        }
    }
    tx.commit()?;
    Ok((found.bookmarks.len(), found.history.len()))
}
