//! Was im Rechtsklickmenü steht und in welcher Reihenfolge. Reine Zusammenstellung, ohne WebView2 und ohne Fenster.
use serde_json::{Value, json};

/// Eintrag des eingebauten Menüs. Seine Texte stehen in der Sprache von Windows und zählen nur bei Erweiterungen.
#[derive(Default, Clone)]
pub struct Item { pub name: String, pub label: String, pub image: String, pub command: i32, pub line: bool, pub off: bool, pub check: Option<bool>, pub sub: Vec<Item> }

#[derive(PartialEq, Clone, Copy, Default, Debug)]
pub enum Media { #[default] None, Image, Video, Audio }

/// Worauf geklickt wurde und was drumherum gilt.
#[derive(Default)]
pub struct Seen {
    pub items: Vec<Item>,
    /// Vorschläge der Rechtschreibprüfung mit ihren Befehlen.
    pub words: Vec<(String, i32)>,
    pub media: Media,
    pub link: String,
    pub source: String,
    pub selected: String,
    pub editable: bool,
    pub german: bool,
    /// Echter Tab, nicht das Popup einer Erweiterung oder ein Feld der Oberfläche.
    pub tab: bool,
    pub internet: bool,
    /// Gibt es ein Zurück und ein Vor? WebView2 sperrt die Einträge nicht zuverlässig.
    pub way: Option<(bool, bool)>,
    pub pdf: bool,
    pub ai: bool,
    /// Zwei Seiten nebeneinander haben Platz.
    pub wide: bool,
    /// Schon im privaten Fenster. Dort ist jeder Tab privat.
    pub private: bool,
    /// Kennung, Name und Farbe.
    pub groups: Vec<(u32, String, String)>,
}

#[derive(Debug, PartialEq, Clone)]
pub enum Act {
    /// Eingebauter Befehl von WebView2.
    Command(i32),
    Open(String),
    Beside(String),
    /// In einem privaten Fenster.
    Private(String),
    /// Ohne Kennung in eine neue Gruppe.
    Group(String, Option<u32>),
    Search(String),
    /// `explain`, `translate` oder `ask`.
    Ai(&'static str),
    Mini, Source, Bookmark,
    /// Knopf der PDF-Anzeige.
    Pdf(&'static str),
    Window(&'static str), NewTab, Reopen,
}

#[derive(Default)]
pub struct Entry { label: String, icon: &'static str, image: String, dot: String, hint: String, check: Option<bool>, off: bool, act: Option<Act>, sub: Vec<Vec<Entry>> }

impl Entry {
    pub fn new(label: impl Into<String>, icon: &'static str, act: Act) -> Entry { Entry { label: label.into(), icon, act: Some(act), ..Default::default() } }
    pub fn hint(self, hint: impl Into<String>) -> Entry { Entry { hint: hint.into(), ..self } }
    pub fn off(self, off: bool) -> Entry { Entry { off, ..self } }
}

/// Teile, zwischen denen eine Linie steht. Die Stelle in der zweiten Liste ist die Kennung für die Oberfläche.
pub fn json(parts: Vec<Vec<Entry>>, acts: &mut Vec<Act>) -> Value {
    let mut out = vec![];
    for part in parts.into_iter().filter(|p| !p.is_empty()) {
        if !out.is_empty() { out.push(json!({"sep": true})) }
        for e in part {
            let mut v = json!({"label": e.label});
            for (key, text) in [("icon", e.icon), ("image", &e.image), ("dot", &e.dot), ("hint", &e.hint)] { if !text.is_empty() { v[key] = json!(text) } }
            if let Some(on) = e.check { v["check"] = json!(on) }
            if e.off { v["off"] = json!(true) }
            if !e.sub.is_empty() { v["sub"] = json(e.sub, acts) }
            else if let Some(act) = e.act { v["id"] = json!(acts.len()); acts.push(act) }
            out.push(v);
        }
    }
    json!(out)
}

/// Webseiten dürfen über diesen Weg weder Skripte noch lokale Dateien oder interne Seiten öffnen.
fn web_address(url: &str) -> bool { ["https://", "http://", "blob:"].iter().any(|s| url.starts_with(s)) }

/// Der Text eines Eintrags ohne die Tastenzeichen von Windows: `&` steht vor dem Kürzel, `&&` für ein echtes.
fn plain(label: &str) -> String {
    let mut out = String::new();
    let mut chars = label.chars();
    while let Some(c) = chars.next() { if c != '&' { out.push(c) } else if let Some(next) = chars.next() { out.push(next) } }
    out
}

/// Die Einträge der Erweiterungen, samt Untermenüs.
fn foreign(items: &[Item]) -> Vec<Vec<Entry>> {
    items.split(|i| i.line).map(|part| part.iter().filter(|i| !i.label.is_empty()).map(|i| Entry {
        label: plain(&i.label), icon: if i.image.is_empty() && i.check.is_none() { "puzzle" } else { "" }, image: i.image.clone(), check: i.check, off: i.off,
        act: Some(Act::Command(i.command)), sub: foreign(&i.sub), ..Default::default()
    }).collect()).filter(|p: &Vec<Entry>| !p.is_empty()).collect()
}

pub fn page(s: &Seen) -> Vec<Vec<Entry>> {
    let say = |de: &str, en: &str| if s.german { de.to_owned() } else { en.to_owned() };
    let (ctrl, shift) = if s.german { ("Strg+", "Umschalt+") } else { ("Ctrl+", "Shift+") };
    // Fehlt ein Befehl hier, bietet ihn WebView2 an dieser Stelle nicht an.
    let own = |name: &str, de: &str, en: &str, icon: &'static str| s.items.iter().find(|i| i.name == name).map(|i| Entry { check: i.check, ..Entry::new(say(de, en), icon, Act::Command(i.command)).off(i.off) });
    let key = |name: &str, de: &str, en: &str, icon, keys: &str| own(name, de, en, icon).map(|e| e.hint(keys.replace('^', shift).replace('*', ctrl)));
    let mut parts: Vec<Vec<Entry>> = vec![];
    let link = web_address(&s.link);

    if s.editable { parts.push(s.words.iter().map(|(word, id)| Entry::new(word.clone(), "pen", Act::Command(*id))).collect()) }

    let mut one = vec![];
    if link && s.tab {
        one.push(Entry::new(say("Link in neuem Tab öffnen", "Open link in new tab"), "tab", Act::Open(s.link.clone())));
        one.push(Entry::new(say("Link daneben öffnen", "Open link in split view"), "split", Act::Beside(s.link.clone())).off(!s.wide));
        if !s.private && !s.link.starts_with("blob:") { one.push(Entry::new(say("Link in privatem Fenster öffnen", "Open link in new private window"), "private", Act::Private(s.link.clone()))) }
        let fresh = Entry::new(say("Neue Gruppe", "New group"), "plus", Act::Group(s.link.clone(), None));
        if s.groups.is_empty() { one.push(Entry { label: say("Link in neuer Gruppe öffnen", "Open link in new group"), icon: "group", ..fresh }) }
        else {
            let all = s.groups.iter().map(|(id, name, color)| Entry { dot: color.clone(), ..Entry::new(if name.is_empty() { say("Ohne Namen", "Unnamed group") } else { name.clone() }, "", Act::Group(s.link.clone(), Some(*id))) }).collect();
            one.push(Entry { label: say("Link in Gruppe öffnen", "Open link in group"), icon: "group", sub: vec![all, vec![fresh]], ..Default::default() });
        }
    } else if link { one.push(Entry::new(say("Link in neuem Tab öffnen", "Open link in new tab"), "tab", Act::Open(s.link.clone()))) }
    parts.push(one);
    parts.push([own("copyLinkLocation", "Adresse des Links kopieren", "Copy link address", "copy"), own("saveLinkAs", "Ziel speichern unter …", "Save link as…", "download")].into_iter().flatten().collect());

    let mut one = vec![];
    if s.media == Media::Image && web_address(&s.source) { one.push(Entry::new(say("Bild in neuem Tab öffnen", "Open image in new tab"), "tab", Act::Open(s.source.clone()))) }
    one.extend([
        own("copyImage", "Bild kopieren", "Copy image", "copy"), own("saveImageAs", "Bild speichern unter …", "Save image as…", "download"),
        own("copyImageLocation", "Adresse des Bilds kopieren", "Copy image address", ""),
    ].into_iter().flatten());
    // Die PDF-Anzeige malt ihre Seiten als Bild, gemeint ist trotzdem das Dokument.
    if !s.pdf { parts.push(one) }

    let video = s.media == Media::Video;
    let mut one = vec![];
    if video && s.tab { one.push(Entry::new(say("Im Mini-Player ansehen", "Play in mini player"), "mini", Act::Mini)) }
    one.extend([
        own("loop", "Wiederholen", "Loop", ""), own("showAllControls", "Bedienung zeigen", "Show controls", ""),
        own("copyVideoFrame", "Bild aus dem Video kopieren", "Copy video frame", "copy"), own("saveVideoFrameAs", "Bild aus dem Video speichern …", "Save video frame as…", ""),
        own("saveMediaAs", if video { "Video speichern unter …" } else { "Ton speichern unter …" }, if video { "Save video as…" } else { "Save audio as…" }, "download"),
        own("copyMediaLocation", if video { "Adresse des Videos kopieren" } else { "Adresse des Tons kopieren" }, if video { "Copy video address" } else { "Copy audio address" }, ""),
    ].into_iter().flatten());
    parts.push(one);

    if s.editable {
        parts.push([key("undo", "Rückgängig", "Undo", "undo", "*Z"), key("redo", "Wiederholen", "Redo", "redo", "*Y")].into_iter().flatten().collect());
        parts.push([
            key("cut", "Ausschneiden", "Cut", "cut", "*X"), key("copy", "Kopieren", "Copy", "copy", "*C"), key("paste", "Einfügen", "Paste", "clipboard", "*V"),
            key("pasteAndMatchStyle", "Als reinen Text einfügen", "Paste as plain text", "", "*^V"), key("selectAll", "Alles auswählen", "Select all", "", "*A"),
        ].into_iter().flatten().collect());
    } else {
        let words = s.selected.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut one: Vec<Entry> = key("copy", "Kopieren", "Copy", "copy", "*C").filter(|_| !words.is_empty()).into_iter().collect();
        if !words.is_empty() && s.tab {
            let mut short: String = words.chars().take(24).collect();
            if short.len() < words.len() { short = format!("{}…", short.trim_end()) }
            one.push(Entry::new(say(&format!("Nach „{short}“ suchen"), &format!("Search for “{short}”")), "search", Act::Search(words.chars().take(500).collect())));
        }
        parts.push(one);
        if !words.is_empty() && s.tab && s.ai {
            parts.push(vec![
                Entry::new(say("Erklären", "Explain"), "assistant", Act::Ai("explain")), Entry::new(say("Übersetzen", "Translate"), "globe", Act::Ai("translate")),
                Entry::new(say("Den Assistenten fragen", "Ask assistant"), "", Act::Ai("ask")),
            ]);
        }
    }

    let bare = parts.iter().all(Vec::is_empty);
    if bare {
        let way = |e: Option<Entry>, on: fn((bool, bool)) -> bool| e.map(|e| match s.way { Some(w) => e.off(!on(w)), None => e });
        parts.push([way(key("back", "Zurück", "Back", "back", "Alt+←"), |w| w.0), way(key("forward", "Vor", "Forward", "forward", "Alt+→"), |w| w.1), key("reload", "Neu laden", "Reload", "reload", "*R")].into_iter().flatten().collect());
        if s.pdf { parts.push(vec![Entry::new(say("Speichern", "Save"), "download", Act::Pdf("save")), Entry::new(say("Drucken …", "Print…"), "print", Act::Pdf("print")).hint(format!("{ctrl}P"))]) }
        else {
            let mut one: Vec<Entry> = if s.tab && s.internet { vec![Entry::new(say("Lesezeichen setzen", "Bookmark this page"), "star", Act::Bookmark).hint(format!("{ctrl}D"))] } else { vec![] };
            one.extend([own("saveAs", "Seite speichern unter …", "Save page as…", "download"), key("print", "Drucken …", "Print…", "print", "*P")].into_iter().flatten());
            parts.push(one);
        }
    }
    parts.extend(foreign(&s.items.iter().filter(|i| i.name == "extension").cloned().collect::<Vec<_>>()));
    if !s.pdf {
        let mut one = vec![];
        if bare && s.tab && s.internet { one.push(Entry::new(say("Quelltext anzeigen", "View page source"), "code", Act::Source).hint(format!("{ctrl}U"))) }
        one.extend(key("inspectElement", "Untersuchen", "Inspect", "", "*^I"));
        parts.push(one);
    }
    parts
}

/// Feld der Oberfläche: nur, was mit Text zu tun hat.
pub fn field(s: &Seen) -> Vec<Vec<Entry>> {
    const TEXT: [&str; 6] = ["undo", "redo", "cut", "copy", "paste", "selectAll"];
    let items = s.items.iter().filter(|i| TEXT.contains(&i.name.as_str())).cloned().collect();
    page(&Seen { items, editable: true, german: s.german, ..Default::default() })
}

/// Freie Stelle der Tab-Leiste, die zugleich Titelleiste ist.
pub fn caption(german: bool, zoomed: bool, closed: bool) -> Vec<Vec<Entry>> {
    let say = |de: &str, en: &str| if german { de.to_owned() } else { en.to_owned() };
    let ctrl = if german { "Strg+" } else { "Ctrl+" };
    vec![
        vec![
            Entry::new(say("Neuer Tab", "New tab"), "plus", Act::NewTab).hint(format!("{ctrl}T")),
            Entry::new(say("Tab wieder öffnen", "Reopen closed tab"), "undo", Act::Reopen).hint(format!("{ctrl}{}T", if german { "Umschalt+" } else { "Shift+" })).off(!closed),
        ],
        vec![
            Entry::new(say("Minimieren", "Minimize"), "winmin", Act::Window("win.min")),
            if zoomed { Entry::new(say("Verkleinern", "Restore"), "winrestore", Act::Window("win.max")) } else { Entry::new(say("Maximieren", "Maximize"), "winmax", Act::Window("win.max")) },
            Entry::new(say("Fenster schließen", "Close window"), "winclose", Act::Window("win.close")).hint("Alt+F4"),
        ],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(names: &[&str]) -> Vec<Item> { names.iter().enumerate().map(|(i, n)| Item { name: (*n).into(), label: format!("&{n}"), command: i as i32 + 100, ..Default::default() }).collect() }
    fn labels(v: &Value) -> Vec<&str> { v.as_array().unwrap().iter().map(|e| e["label"].as_str().unwrap_or("-")).collect() }
    const ALL: &[&str] = &["back", "forward", "reload", "saveAs", "print", "webCapture", "undo", "redo", "cut", "copy", "paste", "selectAll", "copyLinkLocation", "saveLinkAs", "copyImage", "inspectElement"];

    #[test]
    fn plain_page_is_short_and_ordered() {
        let mut acts = vec![];
        let v = json(page(&Seen { items: items(&["back", "forward", "reload", "saveAs", "print", "webCapture", "inspectElement"]), tab: true, internet: true, ..Default::default() }), &mut acts);
        assert_eq!(labels(&v), ["Back", "Forward", "Reload", "-", "Bookmark this page", "Save page as…", "Print…", "-", "View page source", "Inspect"]);
        // Die Kennung führt zum eingebauten Befehl. Was Edge dazuerfindet, fehlt.
        assert_eq!(acts[v[0]["id"].as_u64().unwrap() as usize], Act::Command(100));
        assert!(!acts.contains(&Act::Command(105)));
    }
    #[test]
    fn links_open_nothing_dangerous() {
        let menu = |link: &str| { let mut acts = vec![]; json(page(&Seen { items: items(&["copyLinkLocation"]), link: link.into(), tab: true, wide: true, ..Default::default() }), &mut acts); acts };
        assert_eq!(menu("javascript:alert(1)"), [Act::Command(100)]);
        assert_eq!(menu("file:///C:/x"), [Act::Command(100)]);
        assert_eq!(menu("https://a.at/"), [Act::Open("https://a.at/".into()), Act::Beside("https://a.at/".into()), Act::Private("https://a.at/".into()), Act::Group("https://a.at/".into(), None), Act::Command(100)]);
        // Im privaten Fenster ist jeder Tab schon privat.
        let mut acts = vec![];
        json(page(&Seen { link: "https://a.at/".into(), tab: true, private: true, ..Default::default() }), &mut acts);
        assert!(!acts.contains(&Act::Private("https://a.at/".into())));
    }
    #[test]
    fn fields_offer_no_ai_and_no_navigation() {
        let s = Seen { items: items(ALL), words: vec![("Fehler".into(), 7)], selected: "Feler".into(), editable: true, ai: true, tab: true, german: true, ..Default::default() };
        let mut acts = vec![];
        let v = json(page(&s), &mut acts);
        assert_eq!(labels(&v)[..3], ["Fehler", "-", "Adresse des Links kopieren"]);
        assert!(!acts.iter().any(|a| matches!(a, Act::Ai(_) | Act::Search(_))));
        assert!(!labels(&v).contains(&"Zurück"));
        assert_eq!(labels(&json(field(&s), &mut vec![])), ["Rückgängig", "Wiederholen", "-", "Ausschneiden", "Kopieren", "Einfügen", "Alles auswählen"]);
    }
    #[test]
    fn selection_offers_ai_only_when_it_is_on() {
        let menu = |ai| { let mut acts = vec![]; json(page(&Seen { items: items(&["copy"]), selected: " ein \n Wort ".into(), tab: true, ai, ..Default::default() }), &mut acts); acts };
        assert_eq!(menu(false), [Act::Command(100), Act::Search("ein Wort".into())]);
        assert_eq!(menu(true).len(), 5);
    }
    #[test]
    fn documents_are_no_pictures() {
        let v = json(page(&Seen { items: items(&["copyImage", "saveImageAs", "inspectElement"]), media: Media::Image, tab: true, pdf: true, ..Default::default() }), &mut vec![]);
        assert_eq!(labels(&v), ["Save", "Print…"]);
    }
    #[test]
    fn extensions_keep_submenus_checks_and_locks() {
        let sub = vec![Item { name: "x".into(), label: "A && &B".into(), command: 5, check: Some(true), ..Default::default() }, Item { line: true, ..Default::default() }, Item { label: "C".into(), command: 6, off: true, ..Default::default() }];
        let mut acts = vec![];
        let v = json(page(&Seen { items: vec![Item { name: "extension".into(), label: "Mehr".into(), sub, ..Default::default() }], selected: "x".into(), ..Default::default() }), &mut acts);
        let sub = &v[0]["sub"];
        assert_eq!((labels(sub), &sub[0]["check"], &sub[2]["off"]), (vec!["A & B", "-", "C"], &json!(true), &json!(true)));
        assert_eq!(acts, [Act::Command(5), Act::Command(6)]);
    }
}
