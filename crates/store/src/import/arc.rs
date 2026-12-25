//! Arc: Was dort angeheftet ist, steht in `StorableSidebar.json` neben dem Ordner `User Data`.
//! Das Format ist nicht dokumentiert. Fehlt etwas, bleibt die Liste einfach kürzer.
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use super::Found;

pub fn sidebar(profile: &Path) -> Option<PathBuf> {
    let file = profile.parent()?.parent()?.join("StorableSidebar.json");
    file.is_file().then_some(file)
}

pub fn bookmarks(json: &Value, found: &mut Found) {
    for container in json["sidebar"]["containers"].as_array().into_iter().flatten() {
        // Listen aus Nummer und Objekt im Wechsel; die Objekte kennen ihre Nummer selbst.
        let list = |key: &str| container[key].as_array().into_iter().flatten().filter(|v| v.is_object());
        let items: HashMap<&str, &Value> = list("items").filter_map(|v| Some((v["id"].as_str()?, v))).collect();
        for space in list("spaces") {
            let name = space["title"].as_str().unwrap_or_default();
            let ids = space["containerIDs"].as_array().map(Vec::as_slice).unwrap_or_default();
            for pair in ids.windows(2) {
                if let [kind, id] = pair
                    && kind == "pinned"
                    && let Some(id) = id.as_str()
                {
                    walk(&items, id, name, &mut HashSet::new(), found);
                }
            }
        }
    }
}

/// `seen` fängt Ordner ab, die im Kreis oder mehrfach auf sich verweisen; sonst liefen die Daten endlos.
fn walk(items: &HashMap<&str, &Value>, id: &str, folder: &str, seen: &mut HashSet<String>, found: &mut Found) {
    if !seen.insert(id.to_owned()) {
        return;
    }
    let Some(item) = items.get(id) else { return };
    for child in item["childrenIds"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        let Some(item) = items.get(child) else { continue };
        let tab = &item["data"]["tab"];
        let title = item["title"].as_str().or(tab["savedTitle"].as_str()).unwrap_or_default();
        if let Some(url) = tab["savedURL"].as_str() {
            found.bookmark(url, title, folder, 0);
        } else {
            let inner = if folder.is_empty() { title.to_owned() } else { format!("{folder}/{title}") };
            walk(items, child, &inner, seen, found);
        }
    }
}
