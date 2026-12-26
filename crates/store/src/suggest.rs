//! Vorschläge für die Adressleiste aus Verlauf, Lesezeichen und bekannten Websites.
//! Alles liegt klein geschrieben im Speicher, ein Durchlauf reicht auch bei 100.000 Einträgen.
use memchr::memmem::Finder;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    cmp::Ordering,
    collections::{HashMap, hash_map::Entry as MapEntry},
    sync::LazyLock,
};

use crate::{Suggestion, search::{Best, Words, fold, split}};

/// Zeilen der Form `domain=Name|domain=Name`, nach Bekanntheit geordnet.
const SITES: &str = include_str!("sites.txt");

pub struct Site {
    pub host: &'static str,
    pub name: &'static str,
    name_lc: String,
}

pub static KNOWN: LazyLock<Vec<Site>> = LazyLock::new(|| {
    SITES
        .lines()
        .filter(|l| !l.starts_with('#'))
        .flat_map(|l| l.split('|'))
        .filter_map(|e| e.split_once('='))
        .map(|(host, name)| Site {
            host,
            name,
            name_lc: fold(name),
        })
        .collect()
});

/// Was in den Verlauf darf: echte Webseiten und Dateien, ohne Zugangsdaten in der Adresse.
pub fn clean_url(url: &str) -> Option<String> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https" | "file") || rest.is_empty() || url.len() > 4096
        // Anmeldedaten in der Adresse gehören nicht auf die Platte.
        || url.contains("id_token_hint=")
    {
        return None;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let host = authority.rsplit('@').next().unwrap_or(authority);
    Some(format!("{scheme}://{host}{tail}"))
}

/// Suchtext einer Seite außerhalb des Verlaufs, dazu die Länge von Hostname und Adresse darin.
pub fn page_text(url: &str, title: &str) -> (String, usize, usize) {
    let e = Entry::new(0, url, title, 0, 0, false);
    (e.hay, e.host, e.key)
}

/// Ohne `http(s)://`, `www.` und Schrägstrich am Ende.
pub fn strip(url: &str) -> &str {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    rest.strip_suffix('/').unwrap_or(rest)
}

struct Entry {
    id: i64,
    url: String,
    title: String,
    /// Suchtext am Stück: `strip(url)` und Titel, gefaltet (`search::fold`), mit Zeilenumbruch dazwischen.
    /// Heißt das Lesezeichen anders als die Seite, steht sein Name dahinter.
    /// Die ersten `host` Bytes sind der Hostname, die ersten `key` die Adresse.
    hay: String,
    host: usize,
    key: usize,
    visits: u32,
    last: i64,
    bookmark: bool,
    /// Name des Lesezeichens, wenn er vom Titel der Seite abweicht.
    name: Option<Box<str>>,
}

impl Entry {
    fn new(id: i64, url: &str, title: &str, visits: u32, last: i64, bookmark: bool) -> Self {
        let key = fold(strip(url));
        // Dateien haben keinen Hostnamen, nach dem man tippt.
        let host = if url.starts_with("file:") {
            0
        } else {
            key.find(['/', '?', '#']).unwrap_or(key.len())
        };
        Self {
            id,
            url: url.into(),
            title: title.into(),
            host,
            key: key.len(),
            hay: haystack(&key, title),
            visits,
            last,
            bookmark,
            name: None,
        }
    }
    /// Kennzeichnet den Eintrag als Lesezeichen mit diesem Namen.
    fn mark(&mut self, name: &str) {
        self.bookmark = true;
        self.name = (!name.is_empty() && name != self.title).then(|| name.into());
        self.write();
    }
    /// Schreibt den Suchtext neu, die Adresse darin bleibt.
    fn write(&mut self) {
        self.hay = haystack(&self.hay[..self.key], &self.title);
        if let Some(name) = &self.name {
            self.hay.push('\n');
            self.hay.push_str(&fold(name));
        }
    }
    fn shown(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.title)
    }
    fn key(&self) -> &str {
        &self.hay[..self.key]
    }
    fn title_lc(&self) -> &str {
        &self.hay[self.key + 1..]
    }
    fn host(&self) -> &str {
        &self.hay[..self.host]
    }
}

#[derive(Default)]
pub struct Index {
    history: Vec<Entry>,
    by_url: HashMap<String, usize>,
    /// Lesezeichen, die (noch) nicht im Verlauf stehen.
    bookmarks: Vec<Entry>,
}

fn haystack(key: &str, title: &str) -> String {
    let title = fold(title);
    let mut hay = String::with_capacity(key.len() + 1 + title.len());
    hay.push_str(key);
    hay.push('\n');
    hay.push_str(&title);
    hay
}

/// Die Eingabe, einmal für alle Vergleiche vorbereitet (SIMD-Suche).
struct Query<'q> {
    text: &'q str,
    whole: Finder<'q>,
    /// Nur bei mehreren Wörtern gefüllt.
    words: Vec<Finder<'q>>,
}

impl<'q> Query<'q> {
    fn new(text: &'q str) -> Self {
        let words = if text.contains(' ') {
            text.split_whitespace().map(Finder::new).collect()
        } else {
            Vec::new()
        };
        Self {
            text,
            whole: Finder::new(text),
            words,
        }
    }
    /// Billiger Vorfilter: kann dieser Suchtext überhaupt treffen?
    fn possible(&self, hay: &str) -> bool {
        let has = |f: &Finder| f.find(hay.as_bytes()).is_some();
        if self.words.is_empty() {
            has(&self.whole)
        } else {
            self.words.iter().all(has)
        }
    }
    /// 3 = Anfang der Adresse, 2 = Wortanfang in Titel oder Hostname, 1 = irgendwo, 0 = kein Treffer.
    fn tier(&self, key: &str, host: usize, title: &str) -> u8 {
        if key.starts_with(self.text) {
            return 3;
        }
        if !self.words.is_empty() {
            return if self.words.iter().all(|w| word_start(title, w)) {
                2
            } else {
                1
            };
        }
        let in_title = self.whole.find(title.as_bytes()).is_some();
        if (in_title && word_start(title, &self.whole)) || word_start(&key[..host], &self.whole) {
            2
        } else if (in_title && self.text.len() >= 2)
            || (self.text.len() >= 3 && self.whole.find(key.as_bytes()).is_some())
        {
            1
        } else {
            0
        }
    }
}

fn word_start(text: &str, needle: &Finder) -> bool {
    needle.find_iter(text.as_bytes()).any(|i| {
        !text[..i]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
    })
}

/// Häufigkeit mal Aktualität: ein Besuch von heute zählt voll, nach zwei Wochen gut die Hälfte.
fn frecency(visits: u32, last: i64, now: i64) -> f32 {
    if visits == 0 {
        return 0.0;
    }
    let days = (now - last).max(0) as f32 / 86_400_000.0;
    (1.0 + (visits as f32).ln()) * (0.1 + 0.9 / (1.0 + days / 14.0))
}

/// Übereinstimmung zählt am meisten. Häufigkeit und Aktualität ordnen, was ähnlich gut passt.
pub fn weigh(fit: f32, visits: u32, last: i64, now: i64) -> f32 {
    fit * 10.0 + frecency(visits, last, now).min(6.0) * 0.6
}

/// Treffer der Schnellsuche aus Verlauf und Lesezeichen.
#[derive(Debug, Clone)]
pub struct Found {
    pub url: String,
    pub title: String,
    pub bookmark: bool,
    pub last: i64,
    pub score: f32,
}

fn bonus(bookmark: bool) -> f32 {
    if bookmark { 1.5 } else { 0.0 }
}

/// Alle Seiten eines Hosts zusammen, daraus wird der Vorschlag für die Startseite des Hosts.
struct Root<'a> {
    tier: u8,
    visits: u32,
    last: i64,
    bookmark: bool,
    /// Zuletzt besuchte Seite: liefert Schema und Schreibweise des Hosts.
    latest: &'a Entry,
    title: Option<&'a str>,
}

impl Root<'_> {
    fn join(&mut self, other: Self) {
        self.visits = self.visits.saturating_add(other.visits);
        self.bookmark |= other.bookmark;
        self.title = other.title.or(self.title);
        if other.last > self.last {
            (self.last, self.latest) = (other.last, other.latest);
        }
    }
}

struct Hit<'a> {
    tier: u8,
    score: f32,
    kind: &'static str,
    title: &'a str,
    url: Url<'a>,
}

fn order(a: &Hit, b: &Hit) -> Ordering {
    b.tier
        .cmp(&a.tier)
        .then_with(|| b.score.total_cmp(&a.score))
}

/// Nur die Spitze behalten. Bei einem Buchstaben trifft fast alles, eine Liste aller Treffer wäre teuer.
struct Top<'a> {
    hits: Vec<Hit<'a>>,
    keep: usize,
    /// Ab hier lohnt sich ein Treffer nicht mehr: (Stufe, Punkte) des schlechtesten behaltenen.
    floor: (u8, f32),
}

impl<'a> Top<'a> {
    fn push(&mut self, hit: Hit<'a>) {
        if (hit.tier, hit.score) <= self.floor {
            return;
        }
        self.hits.push(hit);
        if self.hits.len() >= self.keep * 2 {
            let (_, worst, _) = self.hits.select_nth_unstable_by(self.keep - 1, order);
            self.floor = (worst.tier, worst.score);
            self.hits.truncate(self.keep);
        }
    }
}

enum Url<'a> {
    Page(&'a str),
    /// Startseite des Hosts dieser Adresse.
    Root(&'a str),
    Known(&'a str),
}

impl Url<'_> {
    fn text(&self) -> String {
        match self {
            Url::Page(u) => (*u).into(),
            Url::Root(u) => {
                let start = u.find("://").map_or(0, |i| i + 3);
                let end = u[start..]
                    .find(['/', '?', '#'])
                    .map_or(u.len(), |i| start + i);
                format!("{}/", &u[..end])
            }
            Url::Known(h) => format!("https://{h}/"),
        }
    }
}

/// Der Text für die Leiste: eine Schreibweise der Adresse, die mit dem Getippten beginnt.
fn fill(url: &str, typed: &str) -> String {
    let short = strip(url);
    if short.len() > 100 {
        return String::new();
    }
    let slash = if url.ends_with('/') && !short.contains('/') {
        "/"
    } else {
        ""
    };
    [
        "",
        "www.",
        "https://",
        "https://www.",
        "http://",
        "http://www.",
    ]
    .iter()
    .map(|p| format!("{p}{short}{slash}"))
    .find(|f| f.to_lowercase().starts_with(typed))
    .map(|f| {
        if !slash.is_empty() && !typed.ends_with('/') {
            f.trim_end_matches('/').into()
        } else {
            f
        }
    })
    .unwrap_or_default()
}

impl Index {
    pub fn load(db: &Connection) -> rusqlite::Result<Self> {
        let mut index = Index::default();
        let mut q = db.prepare("SELECT id,url,title,visits,last FROM history")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let url: String = r.get(1)?;
            index.upsert(
                r.get(0)?,
                &url,
                &r.get::<_, String>(2)?,
                r.get(3)?,
                r.get(4)?,
            );
        }
        let mut q = db.prepare("SELECT url,title FROM bookmarks")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let (url, title): (String, String) = (r.get(0)?, r.get(1)?);
            match index.by_url.get(&url) {
                Some(&i) => index.history[i].mark(&title),
                None => index
                    .bookmarks
                    .push(Entry::new(0, &url, &title, 0, 0, true)),
            }
        }
        Ok(index)
    }

    fn len(&self) -> usize {
        self.history.len() + self.bookmarks.len()
    }
    /// Verlauf, danach die nie besuchten Lesezeichen.
    fn entry(&self, i: usize) -> Option<&Entry> {
        self.history
            .get(i)
            .or_else(|| self.bookmarks.get(i - self.history.len()))
    }
    pub fn title(&self, url: &str) -> Option<&str> {
        let i = *self.by_url.get(url)?;
        self.history.get(i).map(Entry::shown)
    }

    /// Für die Schnellsuche. `None`: `stop` hat sich gemeldet, die Antwort will niemand mehr.
    pub fn find(
        &self,
        words: &Words,
        loose: bool,
        limit: usize,
        now: i64,
        stop: &(dyn Fn() -> bool + Sync),
    ) -> Option<Vec<Found>> {
        // Bei weniger genauen Treffern sind Tippfehler wahrscheinlich.
        const FEW: usize = 4;
        let pass = |loose: bool| {
            let parts = split(self.len(), |range| {
                let mut best = Best::new(limit);
                for i in range {
                    if i % 1024 == 0 && stop() {
                        break;
                    }
                    let Some(e) = self.entry(i) else { break };
                    let fit = if loose {
                        words.rate_loose(&e.hay, e.host, e.key)
                    } else {
                        words.rate(&e.hay, e.host, e.key)
                    };
                    if fit > 0.0 {
                        best.push(weigh(fit, e.visits, e.last, now) + bonus(e.bookmark), i);
                    }
                }
                best
            });
            Best::sorted(parts, limit)
        };
        let mut hits = pass(false);
        if loose && hits.len() < FEW && !stop() {
            hits = pass(true);
        }
        if stop() {
            return None;
        }
        let found = |(score, i): (f32, usize)| {
            let e = self.entry(i)?;
            Some(Found {
                url: e.url.clone(),
                title: e.shown().into(),
                bookmark: e.bookmark,
                last: e.last,
                score,
            })
        };
        Some(hits.into_iter().filter_map(found).collect())
    }

    pub fn upsert(&mut self, id: i64, url: &str, title: &str, visits: u32, last: i64) {
        let found = self.by_url.get(url).copied();
        // Der Name eines Lesezeichens überlebt den ersten Besuch.
        let bookmark = match found {
            Some(i) => {
                let old = &mut self.history[i];
                old.bookmark.then(|| old.name.take().unwrap_or_else(|| old.title.as_str().into()))
            }
            None => {
                let at = self.bookmarks.iter().position(|b| b.url == url);
                at.map(|i| self.bookmarks.swap_remove(i).title.into())
            }
        };
        let mut entry = Entry::new(id, url, title, visits, last, false);
        if let Some(name) = bookmark {
            entry.mark(&name);
        }
        match found {
            Some(i) => self.history[i] = entry,
            None => {
                self.by_url.insert(url.into(), self.history.len());
                self.history.push(entry);
            }
        }
    }

    pub fn set_title(&mut self, url: &str, title: &str) {
        if let Some(&i) = self.by_url.get(url) {
            let entry = &mut self.history[i];
            // Bisher hieß das Lesezeichen wie die Seite. Das bleibt sein Name.
            if entry.bookmark && entry.name.is_none() && !entry.title.is_empty() && entry.title != title {
                entry.name = Some(entry.title.as_str().into());
            }
            entry.title = title.into();
            if entry.name.as_deref() == Some(title) {
                entry.name = None;
            }
            entry.write();
        }
    }

    /// `history.list`: neueste zuerst.
    pub fn history(&self, query: &str, offset: usize, limit: usize) -> Value {
        let query = fold(query.trim());
        let mut list: Vec<&Entry> = self
            .history
            .iter()
            .filter(|e| {
                query
                    .split_whitespace()
                    .all(|w| e.title_lc().contains(w) || e.key().contains(w))
            })
            .collect();
        list.sort_unstable_by_key(|e| std::cmp::Reverse((e.last, e.id)));
        list.iter()
            .skip(offset)
            .take(limit)
            .map(|e| json!({"id": e.id, "url": e.url, "title": e.title, "time": e.last}))
            .collect()
    }

    pub fn suggest(&self, text: &str, limit: usize, now: i64) -> Vec<Suggestion> {
        let typed = text.trim_start().to_lowercase();
        let folded = fold(&typed);
        let q = folded.trim_end();
        let q = q
            .strip_prefix("https://")
            .or_else(|| q.strip_prefix("http://"))
            .unwrap_or(q);
        let q = q.strip_prefix("www.").unwrap_or(q);
        if q.is_empty() || q.len() > 200 || limit == 0 {
            return Vec::new();
        }
        let host_only = !q.contains(['/', '?', '#', ' ']);

        // Der Überhang fängt Dubletten auf.
        let keep = limit.min(100) * 8;
        let query = Query::new(q);
        let parts = split(self.len(), |range| {
            let mut top = Top {
                hits: Vec::with_capacity(keep * 2),
                keep,
                floor: (0, 0.0),
            };
            let mut roots: HashMap<&str, Root> = HashMap::new();
            for i in range {
                let Some(e) = self.entry(i) else { break };
                if !query.possible(&e.hay) {
                    continue;
                }
                let host = e.host();
                if host_only
                    && !host.is_empty()
                    && (host.starts_with(q) || word_start(host, &query.whole))
                {
                    let tier = if host.starts_with(q) { 3 } else { 2 };
                    let root = roots.entry(host).or_insert(Root {
                        tier,
                        visits: 0,
                        last: i64::MIN,
                        bookmark: false,
                        latest: e,
                        title: None,
                    });
                    root.visits = root.visits.saturating_add(e.visits);
                    root.bookmark |= e.bookmark;
                    if e.last > root.last {
                        (root.last, root.latest) = (e.last, e);
                    }
                    if e.key == e.host && !e.title.is_empty() {
                        root.title = Some(&e.title);
                    }
                }
                let tier = query.tier(e.key(), e.host, e.title_lc());
                if tier > 0 {
                    top.push(Hit {
                        tier,
                        score: 1.0 + frecency(e.visits, e.last, now) + bonus(e.bookmark),
                        kind: if e.bookmark { "bookmark" } else { "history" },
                        title: e.shown(),
                        url: Url::Page(&e.url),
                    });
                }
            }
            (top, roots)
        });
        let mut parts = parts.into_iter();
        let Some((mut top, mut roots)) = parts.next() else {
            return Vec::new();
        };
        for (more, hosts) in parts {
            more.hits.into_iter().for_each(|h| top.push(h));
            for (host, r) in hosts {
                match roots.entry(host) {
                    MapEntry::Vacant(slot) => _ = slot.insert(r),
                    MapEntry::Occupied(mut slot) => slot.get_mut().join(r),
                }
            }
        }

        for (rank, site) in KNOWN.iter().enumerate() {
            if let Some(root) = roots.get_mut(site.host) {
                root.title = Some(site.name);
                continue;
            }
            if !query.possible(site.host) && !query.possible(&site.name_lc) {
                continue;
            }
            let tier = query.tier(site.host, site.host.len(), &site.name_lc);
            if tier > 0 {
                let score = 0.5 - rank as f32 * 1e-5;
                top.push(Hit {
                    tier,
                    score,
                    kind: "site",
                    title: site.name,
                    url: Url::Known(site.host),
                });
            }
        }

        for (host, r) in &roots {
            top.push(Hit {
                tier: r.tier,
                // Der winzige Zuschlag stellt die Startseite vor ihre einzige Unterseite.
                score: 1.001 + frecency(r.visits, r.last, now) + bonus(r.bookmark),
                kind: if r.bookmark {
                    "bookmark"
                } else if r.visits > 0 {
                    "history"
                } else {
                    "site"
                },
                title: r.title.unwrap_or(host),
                url: Url::Root(&r.latest.url),
            });
        }
        let mut hits = top.hits;
        hits.sort_by(order);

        let mut seen: Vec<String> = Vec::new();
        let mut out = Vec::new();
        for hit in hits {
            let url = hit.url.text();
            let key = strip(&url).to_lowercase();
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            out.push(Suggestion {
                kind: hit.kind,
                title: if hit.title.is_empty() {
                    strip(&url).into()
                } else {
                    hit.title.into()
                },
                fill: if hit.tier == 3 {
                    fill(&url, &typed)
                } else {
                    String::new()
                },
                url,
            });
            if out.len() == limit {
                break;
            }
        }
        out
    }
}
