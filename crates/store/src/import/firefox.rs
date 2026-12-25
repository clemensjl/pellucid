//! Firefox und seine Verwandten: `places.sqlite` für Lesezeichen und Verlauf, `profiles.ini` für die Profile.
use serde_json::Value;
use std::{collections::HashMap, path::{Path, PathBuf}, sync::atomic::AtomicBool};

use super::{Found, Job, Step, Visit, engine, folder_path, snapshot::{Snapshot, int, text}};
use crate::HISTORY_CAP;

fn ms(t: i64) -> i64 {
    t / 1000
}

/// (Ordner, Name, Standard). Der Name ist leer, wenn keiner bekannt ist.
pub fn profiles(root: &Path) -> Vec<(PathBuf, String, bool)> {
    let mut all: Vec<(PathBuf, String, bool)> = Vec::new();
    let mut groups = Vec::new();
    let mut preferred = Vec::new();
    let ini = std::fs::read(root.join("profiles.ini")).unwrap_or_default();
    let mut section = HashMap::new();
    let mut head = String::new();
    // Ein leerer Abschnitt am Ende schließt den letzten ab.
    for line in String::from_utf8_lossy(&ini).lines().chain(["[]"]) {
        let line = line.trim();
        if let Some((key, value)) = line.split_once('=').filter(|_| !line.starts_with('[')) {
            section.insert(key.trim().to_owned(), value.trim().to_owned());
        } else if line.starts_with('[') {
            let s = std::mem::take(&mut section);
            let head = std::mem::replace(&mut head, line.to_owned());
            // Welches Profil diese Installation wirklich öffnet, steht im Abschnitt [Install…].
            if head.starts_with("[Install") {
                preferred.extend(s.get("Default").map(|d| root.join(d)));
            } else if let Some(path) = s.get("Path") {
                // `join` nimmt einen vollständigen Pfad so, wie er ist.
                all.push((root.join(path), s.get("Name").cloned().unwrap_or_default(), s.contains_key("Default")));
                groups.extend(s.get("StoreID").cloned());
            }
        }
    }
    if !preferred.is_empty() {
        for p in &mut all {
            p.2 = preferred.contains(&p.0);
        }
    }
    // Neuere Versionen führen die im Browser angelegten Profile in einer eigenen Datenbank.
    for id in groups {
        let file = root.join("Profile Groups").join(format!("{id}.sqlite"));
        let never = AtomicBool::new(false);
        let rows = Snapshot::of(&file, &mut Job::new(&never, &mut |_| {})).and_then(|db| {
            let mut rows = Vec::new();
            db.rows("SELECT path, name FROM Profiles", |r| {
                rows.push((root.join(text(r, 0)), text(r, 1)));
                Ok(())
            })?;
            Ok(rows)
        });
        for (path, name) in rows.unwrap_or_default() {
            match all.iter_mut().find(|p| p.0 == path) {
                Some(p) => p.1 = name,
                None => all.push((path, name, false)),
            }
        }
    }
    // Und was sonst noch daliegt, etwa ohne lesbare profiles.ini.
    for dir in [root.join("Profiles"), root.to_owned()] {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if !all.iter().any(|p| p.0 == path) {
                // Der Ordner heißt `zufall.name`.
                let name = e.file_name().to_string_lossy().split_once('.').map(|n| n.1.to_owned());
                all.push((path, name.unwrap_or_default(), false));
            }
        }
    }
    all.retain(|p| p.0.join("places.sqlite").is_file());
    all
}

pub fn history(profile: &Path, job: &mut Job) -> Step<Vec<Visit>> {
    let sql = format!(
        "SELECT url, title, visit_count, last_visit_date FROM moz_places
         WHERE hidden=0 AND visit_count>0 AND last_visit_date IS NOT NULL
         ORDER BY last_visit_date DESC LIMIT {HISTORY_CAP}"
    );
    Snapshot::of(&profile.join("places.sqlite"), job)?.visits("moz_places", &sql, ms, job)
}

pub fn bookmarks(profile: &Path, found: &mut Found, job: &mut Job) -> Step<()> {
    let copy = Snapshot::of(&profile.join("places.sqlite"), job)?;
    let mut folders = HashMap::new();
    // Schlagwörter sind intern als Ordner mit Lesezeichen angelegt.
    let mut tags = 0;
    copy.rows("SELECT id, parent, title, guid FROM moz_bookmarks WHERE type=2", |r| {
        let name = match text(r, 3).as_str() {
            "tags________" => {
                tags = int(r, 0);
                String::new()
            }
            // Die festen Wurzeln haben nur interne Namen wie "unfiled".
            "root________" | "toolbar_____" | "menu________" | "unfiled_____" => String::new(),
            _ => text(r, 2),
        };
        folders.insert(int(r, 0), (int(r, 1), name));
        Ok(())
    })?;
    copy.rows(
        "SELECT p.url, b.title, b.parent, b.dateAdded
         FROM moz_bookmarks b JOIN moz_places p ON p.id=b.fk WHERE b.type=1 ORDER BY b.parent, b.position",
        |r| {
            let parent = int(r, 2);
            let is_tag = tags != 0 && folders.get(&parent).is_some_and(|f| f.0 == tags);
            if !is_tag {
                found.bookmark(&text(r, 0), &text(r, 1), &folder_path(&folders, parent), ms(int(r, 3)));
            }
            Ok(())
        },
    )
}

/// Steht nur drin, wenn jemand die Vorgabe geändert hat.
pub fn search(profile: &Path) -> Option<&'static str> {
    let bytes = std::fs::read(profile.join("search.json.mozlz4")).ok()?;
    let json: Value = serde_json::from_slice(&unpack(&bytes)?).ok()?;
    let meta = &json["metaData"];
    let id = ["defaultEngineId", "current"].iter().find_map(|k| meta[*k].as_str().filter(|s| !s.is_empty()))?;
    // Bei nachgerüsteten Suchmaschinen sagt erst der Name, welche es ist.
    let named = json["engines"].as_array().into_iter().flatten().find(|e| e["id"] == id);
    named.and_then(|e| engine(e["_name"].as_str()?)).or_else(|| engine(id))
}

/// Mozillas Verpackung: Kennung, Länge, ein LZ4-Block. Von Hand, weil lz4_flex bei falscher Länge abbricht
/// und ein Abbruch hier den Browser beendet.
pub fn unpack(bytes: &[u8]) -> Option<Vec<u8>> {
    let rest = bytes.strip_prefix(b"mozLz40\0")?;
    let (size, mut rest) = rest.split_first_chunk::<4>()?;
    let size = u32::from_le_bytes(*size) as usize;
    if size > 64 << 20 {
        return None;
    }
    let mut out: Vec<u8> = Vec::with_capacity(size);
    fn length(first: u8, rest: &mut &[u8]) -> Option<usize> {
        let mut n = first as usize;
        if first == 15 {
            loop {
                let (b, more) = rest.split_first()?;
                *rest = more;
                n += *b as usize;
                if *b != 255 {
                    break;
                }
            }
        }
        Some(n)
    }
    while let Some((token, more)) = rest.split_first() {
        rest = more;
        let n = length(token >> 4, &mut rest)?;
        let (literal, more) = rest.split_at_checked(n)?;
        out.extend_from_slice(literal);
        rest = more;
        // Der letzte Abschnitt endet nach den Zeichen.
        let Some((back, more)) = rest.split_first_chunk::<2>() else { break };
        rest = more;
        let back = u16::from_le_bytes(*back) as usize;
        let n = length(token & 15, &mut rest)? + 4;
        let start = out.len().checked_sub(back).filter(|_| back > 0)?;
        if out.len() + n > size {
            return None;
        }
        for i in 0..n {
            let b = *out.get(start + i)?;
            out.push(b);
        }
    }
    (out.len() == size).then_some(out)
}
