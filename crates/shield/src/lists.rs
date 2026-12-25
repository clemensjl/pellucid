//! Die Filterlisten: Adressen, eingebauter Startbestand, Bedingungen.
use flate2::read::GzDecoder;
use std::{collections::HashSet, io::Read};

pub struct List {
    pub id: &'static str,
    pub url: &'static str,
    /// Nur die Listen von uBlock Origin dürfen `trusted-*`-Scriptlets benutzen.
    pub trusted: bool,
    seed: &'static [u8],
}

macro_rules! list {
    ($id:literal, $url:literal, $trusted:literal) => {
        List { id: $id, url: $url, trusted: $trusted, seed: include_bytes!(concat!("../../../assets/lists/", $id, ".txt.gz")) }
    };
}

// `tools/filterlisten.mjs` liest diese Zeilen.
pub static LISTS: [List; 8] = [
    list!("easylist", "https://easylist.to/easylist/easylist.txt", false),
    list!("easyprivacy", "https://easylist.to/easylist/easyprivacy.txt", false),
    list!("easylist-germany", "https://easylist.to/easylistgermany/easylistgermany.txt", false),
    list!("ublock-filters", "https://ublockorigin.github.io/uAssets/filters/filters.min.txt", true),
    list!("ublock-badware", "https://ublockorigin.github.io/uAssets/filters/badware.min.txt", true),
    list!("ublock-privacy", "https://ublockorigin.github.io/uAssets/filters/privacy.min.txt", true),
    list!("ublock-unbreak", "https://ublockorigin.github.io/uAssets/filters/unbreak.min.txt", true),
    list!("ublock-quick-fixes", "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt", true),
];

/// Eigene Ausnahmen, wo die Listen eine Seite kaputt machen.
/// Googles Zustimmungsseite nimmt keine Auswahl an, solange dieser Aufruf scheitert. Ohne sie kommt man in der EU weder in den Web Store noch zu YouTube.
pub static OWN: &str = "@@||play.google.com/log?$xmlhttprequest,domain=consent.google.com|consent.youtube.com\n";

static SCRIPTLETS: &[u8] = include_bytes!("../../../assets/lists/scriptlets.json.gz");
/// Erste Zahl: Zeitpunkt des Startbestands in Millisekunden.
static STAND: &str = include_str!("../../../assets/lists/stand.txt");

pub fn seed_time() -> u64 {
    STAND.split(' ').next().and_then(|t| t.parse().ok()).unwrap_or(0)
}

pub fn unpack(data: &[u8]) -> Option<String> {
    let mut text = String::new();
    GzDecoder::new(data).read_to_string(&mut text).ok()?;
    Some(text)
}

impl List {
    pub fn seed(&self) -> String { unpack(self.seed).unwrap_or_default() }

    /// Fehlerseite oder abgeschnittener Download? Echte Listen haben einen Titel und schrumpfen nicht auf die Hälfte.
    pub fn plausible(&self, text: &str) -> bool {
        let head: String = text.chars().take(1024).collect();
        head.contains("! Title:") && text.len() > self.seed().len() / 2
    }
}

pub fn scriptlets() -> Vec<adblock::resources::Resource> {
    unpack(SCRIPTLETS).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Wertet `!#if` aus. Das übernimmt `adblock` nicht, ohne das gälten Regeln für Firefox und Safari mit.
pub fn conditions(text: &str) -> String {
    let on: HashSet<&str> = ["ext_ublock", "env_chromium", "cap_user_stylesheet", "true"].into();
    let mut out = String::with_capacity(text.len());
    // Je Ebene: gilt der umgebende Block, gilt der eigene Zweig.
    let mut stack: Vec<(bool, bool)> = vec![];
    for line in text.lines() {
        let live = stack.last().is_none_or(|(outer, own)| *outer && *own);
        if let Some(cond) = line.strip_prefix("!#if ") {
            let one = |t: &str| {
                let t = t.trim();
                t.strip_prefix('!').map_or(on.contains(t), |t| !on.contains(t.trim()))
            };
            stack.push((live, cond.split("||").any(|c| c.split("&&").all(one))));
        } else if line.starts_with("!#else") {
            if let Some((_, own)) = stack.last_mut() { *own = !*own }
        } else if line.starts_with("!#endif") {
            stack.pop();
        } else if live && !line.starts_with('!') {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}
