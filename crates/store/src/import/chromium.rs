//! Alles, was auf Chromium aufbaut: `Bookmarks` ist JSON, `History` SQLite.
use serde_json::Value;
use std::path::Path;

use super::{Found, Job, Step, Visit, arc, engine, io, snapshot::Snapshot};
use crate::HISTORY_CAP;

/// Lesezeichen des Kontos liegen bei neueren Versionen in einer zweiten Datei.
const BOOKMARKS: [&str; 2] = ["Bookmarks", "AccountBookmarks"];
/// Neuere Versionen legen zusätzlich eine verschlüsselte Fassung ab. Die bleibt zu.
const ENCRYPTED: [&str; 2] = ["EncryptedBookmarks", "EncryptedBookmarks2"];

/// Mikrosekunden seit 1601 in Millisekunden seit 1970.
fn ms(t: i64) -> i64 {
    (t / 1000 - 11_644_473_600_000).max(0)
}

pub fn has_bookmarks(profile: &Path) -> bool {
    BOOKMARKS
        .iter()
        .chain(&ENCRYPTED)
        .any(|f| profile.join(f).is_file())
}
pub fn has_data(profile: &Path) -> bool {
    profile.join("History").is_file() || has_bookmarks(profile)
}

pub fn read_json(path: &Path) -> Step<Value> {
    let bytes = std::fs::read(path).map_err(io)?;
    serde_json::from_slice(&bytes).map_err(|_| "damaged")
}

pub fn bookmarks(profile: &Path, found: &mut Found) -> Step<()> {
    let mut any = false;
    for file in BOOKMARKS {
        let json = match read_json(&profile.join(file)) {
            Err("gone") => continue,
            json => json?,
        };
        any = true;
        for (root, node) in json["roots"].as_object().into_iter().flatten() {
            // Die Lesezeichenleiste ist die oberste Ebene, alles andere behält seinen Ordnernamen.
            let folder = if root == "bookmark_bar" {
                ""
            } else {
                node["name"].as_str().unwrap_or_default()
            };
            match root.as_str() {
                "trash" => {}
                // Opera sammelt hier weitere Wurzeln, auch den Papierkorb.
                "custom_root" => {
                    for (name, node) in node.as_object().into_iter().flatten() {
                        if name != "trash" {
                            walk(node, node["name"].as_str().unwrap_or_default(), found);
                        }
                    }
                }
                _ => walk(node, folder, found),
            }
        }
    }
    // Arc hat statt Lesezeichen angeheftete Tabs in der Seitenleiste.
    if let Some(sidebar) = arc::sidebar(profile) {
        arc::bookmarks(&read_json(&sidebar)?, found);
        any = true;
    }
    if !any && ENCRYPTED.iter().any(|f| profile.join(f).is_file()) {
        return Err("encrypted");
    }
    Ok(())
}

/// Die Tiefe begrenzt schon serde_json.
fn walk(node: &Value, folder: &str, found: &mut Found) {
    for child in node["children"].as_array().into_iter().flatten() {
        let name = child["name"].as_str().unwrap_or_default();
        if child["type"] == "url" {
            let added = child["date_added"]
                .as_str()
                .and_then(|s| s.parse().ok())
                .map_or(0, ms);
            found.bookmark(
                child["url"].as_str().unwrap_or_default(),
                name,
                folder,
                added,
            );
        } else if folder.is_empty() {
            walk(child, name, found);
        } else {
            walk(child, &format!("{folder}/{name}"), found);
        }
    }
}

pub fn history(profile: &Path, job: &mut Job) -> Step<Vec<Visit>> {
    let path = profile.join("History");
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let sql = format!(
        "SELECT url, title, visit_count, last_visit_time FROM urls
         WHERE hidden=0 AND last_visit_time>0 ORDER BY last_visit_time DESC LIMIT {HISTORY_CAP}"
    );
    Snapshot::of(&path, job)?.visits("urls", &sql, ms, job)
}

/// Nur wenn jemand die Suchmaschine selbst gewählt hat, steht sie im Profil.
pub fn search(profile: &Path) -> Option<&'static str> {
    ["Secure Preferences", "Preferences"].iter().find_map(|f| {
        let json = read_json(&profile.join(f)).ok()?;
        let data = &json["default_search_provider_data"];
        ["template_url_data", "mirrored_template_url_data"]
            .iter()
            .find_map(|k| engine(data[*k]["url"].as_str()?.split('?').next()?))
    })
}
