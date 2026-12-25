//! Lesezeichen-Datei im Netscape-Format. Jeder Browser kann sie schreiben, auch Safari und Internet Explorer.
use std::path::Path;

use super::{Found, Step, io, to_ms};

/// Mehr als jede echte Lesezeichen-Datei, auch mit eingebetteten Symbolen.
const MAX: u64 = 200 << 20;

pub fn read(path: &Path, found: &mut Found) -> Step<()> {
    if std::fs::metadata(path).map_err(io)?.len() > MAX {
        return Err("format");
    }
    parse(&std::fs::read(path).map_err(io)?, found)
}

fn decode(bytes: &[u8]) -> String {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| unit(*c)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        // Sehr alte Browser schrieben Latin-1, da ist jedes Byte ein Zeichen.
        _ => String::from_utf8(bytes.to_vec()).unwrap_or_else(|_| bytes.iter().map(|b| *b as char).collect()),
    }
}

enum Open {
    Nothing,
    Folder { toolbar: bool },
    Link { url: String, added: i64 },
}

pub fn parse(bytes: &[u8], found: &mut Found) -> Step<()> {
    if bytes.starts_with(b"PK\x03\x04") {
        return Err("zip");
    }
    let text = decode(bytes);
    let mut rest = text.as_str();
    let (mut open, mut title) = (Open::Nothing, String::new());
    // Der Ordnerpfad wird mitgeführt statt je Lesezeichen neu zusammengesetzt; `marks` merkt sich die
    // Länge vor jeder Ebene, damit tiefe oder verschachtelte Dateien nicht quadratisch werden.
    let (mut path, mut marks) = (String::new(), Vec::<usize>::new());
    let mut next_folder = String::new();
    let (mut lists, mut links) = (false, false);

    while let Some((before, tag)) = rest.split_once('<') {
        title.push_str(before);
        if let Some(comment) = tag.strip_prefix("!--") {
            rest = comment.split_once("-->").map_or("", |c| c.1);
            continue;
        }
        let end = tag_end(tag);
        let (tag, after) = (tag.get(..end).unwrap_or_default(), tag.get(end + 1..).unwrap_or_default());
        rest = after;
        let (name, attributes) = tag.split_once(|c: char| c.is_ascii_whitespace()).unwrap_or((tag, ""));
        let name = name.to_ascii_lowercase();
        if !matches!(name.as_str(), "dl" | "/dl" | "dt" | "h3" | "/h3" | "a" | "/a") {
            continue; // etwa ein <b> im Titel
        }
        // Jedes dieser Zeichen beendet, was gerade offen ist, auch wenn das Schluss-Zeichen fehlt.
        match std::mem::replace(&mut open, Open::Nothing) {
            Open::Folder { toolbar } => {
                // Die Lesezeichenleiste ist bei uns die oberste Ebene.
                next_folder = if toolbar { String::new() } else { entities(title.trim()) };
            }
            Open::Link { url, added } => {
                found.bookmark(&url, &entities(title.trim()), &path, added);
            }
            Open::Nothing => {}
        }
        title.clear();
        match name.as_str() {
            "dl" => {
                lists = true;
                marks.push(path.len());
                let name = std::mem::take(&mut next_folder);
                if !name.is_empty() {
                    if !path.is_empty() {
                        path.push('/');
                    }
                    path.push_str(&name);
                }
            }
            "/dl" => {
                if let Some(mark) = marks.pop() {
                    path.truncate(mark);
                }
            }
            "h3" => {
                let toolbar = attribute(attributes, "personal_toolbar_folder").is_some_and(|v| v.eq_ignore_ascii_case("true"));
                open = Open::Folder { toolbar };
            }
            "a" => {
                links = true;
                let added = attribute(attributes, "add_date").and_then(|d| d.trim().parse().ok()).map_or(0, to_ms);
                open = Open::Link { url: entities(attribute(attributes, "href").unwrap_or_default()), added };
            }
            _ => {}
        }
    }
    match (lists, links) {
        (true, true) if !found.bookmarks.is_empty() => Ok(()),
        (true, _) => Err("empty"),
        _ => Err("format"),
    }
}

/// Ende des Zeichens; ein `>` in Anführungszeichen zählt nicht, außer sie gehen nie zu.
fn tag_end(tag: &str) -> usize {
    let mut quote = None;
    for (i, b) in tag.bytes().enumerate() {
        match (quote, b) {
            (None, b'>') => return i,
            (None, b'"' | b'\'') => quote = Some(b),
            (Some(q), b) if q == b => quote = None,
            _ => {}
        }
    }
    tag.find('>').unwrap_or(tag.len())
}

fn attribute<'a>(mut rest: &'a str, wanted: &str) -> Option<&'a str> {
    loop {
        let (name, after) = rest.split_once('=')?;
        // Davor können Angaben ohne Wert stehen, etwa FOLDED.
        let name = name.split_ascii_whitespace().next_back().unwrap_or_default();
        let after = after.trim_start();
        let (value, more) = match after.chars().next() {
            Some(q @ ('"' | '\'')) => after.get(1..)?.split_once(q)?,
            _ => after.split_once(|c: char| c.is_ascii_whitespace()).unwrap_or((after, "")),
        };
        if name.eq_ignore_ascii_case(wanted) {
            return Some(value);
        }
        rest = more;
    }
}

fn entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        let known = after.split_once(';').and_then(|(name, more)| {
            let c = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                _ => {
                    let n = name.strip_prefix('#')?;
                    let n = match n.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16),
                        None => n.parse(),
                    };
                    char::from_u32(n.ok()?)?
                }
            };
            Some((c, more))
        });
        match known {
            Some((c, more)) => {
                out.push(c);
                rest = more;
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}
