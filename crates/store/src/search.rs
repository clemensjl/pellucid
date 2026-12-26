//! Der Vergleich hinter der Schnellsuche: ohne Rücksicht auf Groß und klein, Umlaute, Wortreihenfolge und kleine
//! Tippfehler. Ein Durchlauf über alles, verteilt auf wenige Threads, statt eines Index, der Speicher und Startzeit kostet.
use memchr::memmem::Finder;
use std::{
    cmp::Ordering,
    ops::Range,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    thread,
};

/// Klein und ohne Umlaute: „Köln“ und „koeln“ werden dasselbe.
pub fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    let mut out = String::with_capacity(text.len() + 4);
    text.chars().for_each(|c| fold_char(c, &mut out));
    out
}

fn fold_char(c: char, out: &mut String) {
    if c.is_ascii() {
        return out.push(c.to_ascii_lowercase());
    }
    for c in c.to_lowercase() {
        let plain = match c {
            'ä' | 'æ' => "ae",
            'ö' | 'œ' => "oe",
            'ü' => "ue",
            'ß' => "ss",
            'à' | 'á' | 'â' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' => "a",
            'ç' | 'ć' | 'č' => "c",
            'ď' | 'đ' => "d",
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
            'ğ' => "g",
            'ì' | 'í' | 'î' | 'ï' | 'ī' | 'ı' => "i",
            'ł' | 'ľ' => "l",
            'ñ' | 'ń' | 'ň' => "n",
            'ò' | 'ó' | 'ô' | 'õ' | 'ø' | 'ō' | 'ő' => "o",
            'ř' => "r",
            'ś' | 'š' | 'ş' | 'ș' => "s",
            'ť' | 'ţ' | 'ț' => "t",
            'ù' | 'ú' | 'û' | 'ū' | 'ů' | 'ű' => "u",
            'ý' | 'ÿ' => "y",
            'ź' | 'ż' | 'ž' => "z",
            // Zeichen, die aus Buchstabe und losem Akzent zusammengesetzt sind.
            '\u{300}'..='\u{36f}' => "",
            c => {
                out.push(c);
                continue;
            }
        };
        out.push_str(plain);
    }
}

/// Mehr als das tippt niemand, und jedes weitere Wort kostet Zeit.
const MAX_WORDS: usize = 8;
const MAX_LEN: usize = 200;
/// Länger ist kein getipptes Wort mehr, dort lohnt keine Suche nach Tippfehlern.
const MAX_FUZZY: usize = 24;

struct Word {
    text: Vec<u8>,
    find: Finder<'static>,
}

impl Word {
    /// So viele Tippfehler gehen durch. Bei kurzen Wörtern träfe sonst alles.
    fn slack(&self) -> usize {
        match self.text.len() {
            4..=7 => 1,
            8..=MAX_FUZZY => 2,
            _ => 0,
        }
    }
}

/// Die Eingabe, einmal für alle Vergleiche vorbereitet.
pub struct Words {
    words: Vec<Word>,
    /// Alles am Stück, nur bei mehreren Wörtern.
    phrase: Option<Finder<'static>>,
}

/// Ein Wort zählt nur, wenn davor kein Buchstabe steht. Alles jenseits von ASCII gilt als Buchstabe.
fn starts_word(hay: &[u8], at: usize) -> bool {
    at == 0 || hay.get(at - 1).is_none_or(|b| !b.is_ascii_alphanumeric() && *b < 0x80)
}
fn ends_word(hay: &[u8], at: usize) -> bool {
    hay.get(at).is_none_or(|b| !b.is_ascii_alphanumeric() && *b < 0x80)
}

impl Words {
    pub fn new(text: &str) -> Self {
        let mut text = fold(text.trim());
        for prefix in ["https://", "http://", "www."] {
            if let Some(rest) = text.strip_prefix(prefix) {
                text = rest.into();
            }
        }
        let mut end = text.len().min(MAX_LEN);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let words: Vec<Word> = text[..end]
            .split_whitespace()
            .take(MAX_WORDS)
            .map(|w| Word { text: w.into(), find: Finder::new(w).into_owned() })
            .collect();
        let phrase = (words.len() > 1).then(|| Finder::new(text[..end].trim()).into_owned());
        Self { words, phrase }
    }
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Wie gut passt die Eingabe? 0 = gar nicht, 1 = jedes Wort beginnt ein Wort.
    /// `hay` ist gefaltet und besteht aus Adresse, Zeilenumbruch, Titel. Die ersten `host` Bytes sind der Hostname,
    /// die ersten `key` die Adresse.
    pub fn rate(&self, hay: &str, host: usize, key: usize) -> f32 {
        let hay = hay.as_bytes();
        let mut sum = 0.0;
        for w in &self.words {
            let one = exact(w, hay, host, key);
            if one == 0.0 {
                return 0.0;
            }
            sum += one;
        }
        self.finish(sum, hay)
    }
    /// Wie `rate`, lässt aber Tippfehler durch. Deutlich teurer.
    pub fn rate_loose(&self, hay: &str, host: usize, key: usize) -> f32 {
        let hay = hay.as_bytes();
        // Erst alles Genaue: Fehlt ein Wort ohne Spielraum, ist der Eintrag ohne teuren Vergleich erledigt.
        let (mut sum, mut missing) = (0.0, 0_u32);
        for (i, w) in self.words.iter().enumerate() {
            let one = exact(w, hay, host, key);
            if one == 0.0 {
                if w.slack() == 0 {
                    return 0.0;
                }
                missing |= 1 << i;
            }
            sum += one;
        }
        for (_, w) in self.words.iter().enumerate().filter(|(i, _)| missing & (1 << i) != 0) {
            let near = |part: &[u8]| near(w, part).map_or(9, |n| n.2);
            let mut off = near(hay.get(key..).unwrap_or_default());
            if off > 1 {
                off = off.min(near(hay.get(..host).unwrap_or_default()));
            }
            sum += match off {
                0 | 1 => 0.42,
                2 => 0.3,
                _ => return 0.0,
            };
        }
        self.finish(sum, hay)
    }
    fn finish(&self, sum: f32, hay: &[u8]) -> f32 {
        let phrase = self.phrase.as_ref().is_some_and(|p| p.find(hay).is_some());
        sum / self.words.len().max(1) as f32 + if phrase { 0.1 } else { 0.0 }
    }

    /// Welche Stellen von `text` hervorzuheben sind, als Bereiche in UTF-16-Einheiten wie in JavaScript.
    pub fn marks(&self, text: &str) -> Vec<(usize, usize)> {
        // Zu jedem gefalteten Byte: wo sein Zeichen im Original beginnt und endet.
        let (mut hay, mut place, mut at) = (String::with_capacity(text.len()), Vec::with_capacity(text.len()), 0);
        for c in text.chars() {
            fold_char(c, &mut hay);
            place.resize(hay.len(), (at, at + c.len_utf16()));
            at += c.len_utf16();
        }
        let hay = hay.as_bytes();
        let mut found: Vec<(usize, usize)> = Vec::new();
        for w in &self.words {
            let len = w.text.len();
            let mut all = w.find.find_iter(hay);
            let first = all.next();
            let best = first.filter(|i| starts_word(hay, *i)).or_else(|| all.find(|i| starts_word(hay, *i))).or(first);
            let range = match best {
                Some(i) => Some((i, i + len)),
                None if w.slack() > 0 => near(w, hay).map(|(from, to, _)| (from, to)),
                None => None,
            };
            let Some((from, to)) = range else { continue };
            if let (Some(a), Some(b)) = (place.get(from), place.get(to.saturating_sub(1))) {
                found.push((a.0, b.1));
            }
        }
        found.sort_unstable();
        let mut merged: Vec<(usize, usize)> = Vec::new();
        for (from, to) in found {
            match merged.last_mut() {
                Some(last) if from <= last.1 => last.1 = last.1.max(to),
                _ => merged.push((from, to)),
            }
        }
        merged
    }
}

fn exact(w: &Word, hay: &[u8], host: usize, key: usize) -> f32 {
    let len = w.text.len();
    let mut best = 0.0_f32;
    for i in w.find.find_iter(hay).take(12) {
        let start = starts_word(hay, i);
        let one = if i < host {
            match (i, start) {
                (0, _) => 1.0,
                (_, true) => 0.9,
                _ if len > 2 => 0.5,
                _ => 0.0,
            }
        } else if i < key {
            match (len, start) {
                (0..=2, _) => 0.0,
                (_, true) => 0.4,
                _ => 0.25,
            }
        } else {
            match start {
                true if ends_word(hay, i + len) => 1.0,
                true => 0.9,
                false if len > 1 => 0.5,
                false => 0.0,
            }
        };
        best = best.max(one);
        if best >= 1.0 {
            break;
        }
    }
    best
}

/// Das erste Wort in `hay`, das so ähnlich beginnt wie `w`: (Anfang, Ende, Fehler). Der Anfangsbuchstabe muss
/// stimmen oder mit dem zweiten vertauscht sein, sonst wäre jedes Wort zu prüfen.
fn near(w: &Word, hay: &[u8]) -> Option<(usize, usize, usize)> {
    let (&a, &b) = (w.text.first()?, w.text.get(1)?);
    let slack = w.slack();
    let mut best: Option<(usize, usize, usize)> = None;
    for i in memchr::memchr2_iter(a, b, hay) {
        if !starts_word(hay, i) || hay[i] != a && hay.get(i + 1) != Some(&a) {
            continue;
        }
        let part = &hay[i..hay.len().min(i + w.text.len() + slack)];
        let line = part.iter().position(|c| *c == b'\n').unwrap_or(part.len());
        if let Some((off, len)) = distance(&w.text, &part[..line], slack)
            && best.is_none_or(|b| off < b.2)
        {
            best = Some((i, i + len, off));
            if off <= 1 {
                break;
            }
        }
    }
    best
}

/// Kleinster Abstand von `word` zu einem Anfang von `text`, mit Vertauschungen als einem Fehler: (Fehler, Länge).
fn distance(word: &[u8], text: &[u8], slack: usize) -> Option<(usize, usize)> {
    const N: usize = MAX_FUZZY + 1;
    let n = word.len();
    if n >= N {
        return None;
    }
    let (mut older, mut old, mut now) = ([0u8; N], [0u8; N], [0u8; N]);
    for (i, v) in old.iter_mut().enumerate() {
        *v = i as u8;
    }
    let mut best = (n, 0);
    for (j, &t) in text.iter().enumerate() {
        now[0] = j as u8 + 1;
        let mut least = now[0];
        for (i, &c) in word.iter().enumerate() {
            let mut v = (old[i] + u8::from(c != t)).min(old[i + 1] + 1).min(now[i] + 1);
            if i > 0 && j > 0 && c == text[j - 1] && word[i - 1] == t {
                v = v.min(older[i - 1] + 1);
            }
            now[i + 1] = v;
            least = least.min(v);
        }
        // Bei Gleichstand der längere Anfang: Hervorgehoben wird dann das ganze Wort.
        if usize::from(now[n]) <= best.0 {
            best = (now[n].into(), j + 1);
        }
        if usize::from(least) > slack {
            break;
        }
        (older, old, now) = (old, now, older);
    }
    (best.0 <= slack).then_some(best)
}

/// Die besten Treffer, ohne alle zu behalten. Bei einem Buchstaben trifft fast alles.
pub struct Best {
    keep: usize,
    list: Vec<(f32, u32)>,
    floor: f32,
}

fn by_score(a: &(f32, u32), b: &(f32, u32)) -> Ordering {
    b.0.total_cmp(&a.0).then(a.1.cmp(&b.1))
}

impl Best {
    pub fn new(keep: usize) -> Self {
        Self { keep: keep.max(1), list: Vec::with_capacity(keep.max(1) * 2), floor: f32::MIN }
    }
    pub fn push(&mut self, score: f32, index: usize) {
        if score <= self.floor {
            return;
        }
        self.list.push((score, index as u32));
        if self.list.len() >= self.keep * 2 {
            let (_, worst, _) = self.list.select_nth_unstable_by(self.keep - 1, by_score);
            self.floor = worst.0;
            self.list.truncate(self.keep);
        }
    }
    pub fn sorted(parts: Vec<Best>, keep: usize) -> Vec<(f32, usize)> {
        let mut all: Vec<_> = parts.into_iter().flat_map(|b| b.list).collect();
        all.sort_unstable_by(by_score);
        all.truncate(keep);
        all.into_iter().map(|(s, i)| (s, i as usize)).collect()
    }
}

/// Arbeitet `0..n` in Stücken ab, große Mengen auf mehreren Threads. Jeder holt sich das nächste freie Stück:
/// Lässt Windows einen davon warten, machen die anderen seine Arbeit. Die Ergebnisse stehen in der Reihenfolge der Stücke.
pub fn split<T: Send>(n: usize, work: impl Fn(Range<usize>) -> T + Sync) -> Vec<T> {
    const PIECE: usize = 5_000;
    let cores = thread::available_parallelism().map_or(1, |n| n.get());
    let threads = (n / PIECE).min(8).min(cores.div_ceil(2)).max(1);
    let next = AtomicUsize::new(0);
    let run = || {
        let mut done = Vec::new();
        loop {
            let from = next.fetch_add(PIECE, Relaxed);
            // Auch nichts ist ein Stück: Ohne Verlauf gibt es trotzdem Vorschläge.
            if from >= n && from > 0 {
                return done;
            }
            done.push((from, work(from..(from + PIECE).min(n))));
        }
    };
    let mut all = thread::scope(|s| {
        // Bekommt Windows gerade keinen Thread hin, erledigt es dieser hier allein.
        let more: Vec<_> = (1..threads).filter_map(|_| thread::Builder::new().spawn_scoped(s, run).ok()).collect();
        let mut all = run();
        more.into_iter().filter_map(|t| t.join().ok()).for_each(|part| all.extend(part));
        all
    });
    all.sort_unstable_by_key(|(from, _)| *from);
    all.into_iter().map(|(_, t)| t).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rate(q: &str, title: &str) -> f32 {
        let hay = format!("\n{}", fold(title));
        let q = Words::new(q);
        let hard = q.rate(&hay, 0, 0);
        if hard > 0.0 { hard } else { q.rate_loose(&hay, 0, 0) }
    }

    #[test]
    fn finds_despite_spelling() {
        for (q, title) in [
            ("münchen", "Wetter Muenchen"),
            ("muenchen", "Wetter München"),
            ("munchen", "Wetter München"),
            ("MÜNCHEN wetter", "Wetter in München"),
            ("strasse", "Lange Straße"),
            ("cafe", "Café Central"),
            ("wikpedia", "Wikipedia"),
            ("wikipdeia", "Wikipedia"),
            ("einstelungen", "Einstellungen"),
            ("lesezeihcen", "Lesezeichen"),
            ("yotube", "YouTube"),
            ("oyutube", "YouTube"),
        ] {
            assert!(rate(q, title) > 0.0, "{q} in {title}");
        }
        for (q, title) in [("wien", "Wetter München"), ("abc", "abd"), ("wetter graz", "Wetter in München")] {
            assert!(rate(q, title) == 0.0, "{q} in {title}");
        }
        assert!(Words::new("  ").is_empty());
        assert!(Words::new("https://").is_empty());
    }

    #[test]
    fn better_matches_rate_higher() {
        assert!(rate("glas", "Glas") > rate("glas", "Glasfaser"));
        assert!(rate("glas", "Glasfaser") > rate("glas", "Fensterglas"));
        assert!(rate("glas", "Fensterglas") > rate("glsa", "Glas"));
        assert!(rate("neuer tab", "Neuer Tab") > rate("tab neuer", "Neuer Tab"));
        assert_eq!(rate("e", "Glas im See"), 0.0);
    }

    #[test]
    fn marks_point_into_the_original() {
        let marks = |q: &str, t: &str| Words::new(q).marks(t);
        assert_eq!(marks("muenchen", "Wetter München"), [(7, 14)]);
        assert_eq!(marks("strasse", "Lange Straße 5"), [(6, 12)]);
        // Zeichen außerhalb der Grundebene zählen in JavaScript doppelt.
        assert_eq!(marks("glas", "🦀 Glas"), [(3, 7)]);
        assert_eq!(marks("glas", "Fensterglas, Glas"), [(13, 17)]);
        assert_eq!(marks("gla glas", "Glas"), [(0, 4)]);
        assert_eq!(marks("wikpedia", "Die Wikipedia"), [(4, 13)]);
        assert_eq!(marks("nichts", "Glas"), []);
        assert_eq!(marks("ü", ""), []);
    }

    #[test]
    fn splits_cover_everything_once() {
        for n in [0, 1, 11_999, 12_000, 50_001, 100_003] {
            let all: Vec<usize> = split(n, |r| r.collect::<Vec<_>>()).concat();
            assert_eq!(all, (0..n).collect::<Vec<_>>());
        }
        let parts = split(50_000, |r| { let mut b = Best::new(3); r.for_each(|i| b.push((i % 1000) as f32, i)); b });
        assert_eq!(Best::sorted(parts, 2), [(999.0, 999), (999.0, 1999)]);
    }
}
