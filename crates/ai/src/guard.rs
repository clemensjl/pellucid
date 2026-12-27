//! Schutzwerk des Agenten. Was die KI im Browser tun darf, entscheidet dieser Code und kein Prompt.
//!
//! Der Agent bekommt den `PageHost` nie selbst in die Hand, nur ein `Gate`. Daran führt kein Weg vorbei:
//! - Frei sind Lesen, Scrollen, Zurück und Links innerhalb einer freigegebenen Website.
//! - Links werden als Adresse geöffnet und nie angeklickt, damit kein Skript der Seite am Klick hängt.
//! - Alles andere fragt, die Vorgabe ist Nein. Vor und nach der Frage wird das Element frisch angesehen.
//! - Geheime Felder, lokale Adressen und fremde Protokolle gehen nie, auch nicht mit Freigabe.
//! - Was der Nutzer nicht bestätigt hat, schickt nichts ab: Löst eine Handlung etwas anderes aus, als die Frage
//!   zeigte, hält der Browser die Anfrage an, und die Frage nennt Ziel, Art und Inhalt (`effect`).
//! - In Postfach, Bank, Kasse und Kontoeinstellungen liest er nur, außer der Auftrag nennt die Sache (`touchy`).
//!
//! Die Wortlisten unten entscheiden nur noch, ob vor dem Klick gefragt wird und ob der Name eines Knopfs dafür
//! reicht. Kennt keine Liste das Wort, zeigt die Anfrage selbst, was passiert.
//!
//! Ein `Gate` lebt genau einen Auftrag lang, damit endet auch jede Freigabe.
use crate::{Action, Cancel, Element, Error, Events, Lang, PageHost, Result, Snapshot, TabInfo, effect::Sent, touchy};
use serde::Serialize;
use std::{cell::RefCell, collections::{HashMap, HashSet}, net::{IpAddr, Ipv4Addr, Ipv6Addr}};
use url::{Host, Url};

// ---- Websites

/// Eine Website im Sinn der Freigaben: genau ein Host mit Port. `www.` zählt nicht als eigene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site { host: String, port: Option<u16>, secure: bool }

impl Site {
    /// Nur http und https, alles andere ist keine Website.
    pub fn parse(url: &str) -> Option<Self> { Self::of(&Url::parse(url).ok()?) }
    fn of(url: &Url) -> Option<Self> {
        let secure = match url.scheme() { "https" => true, "http" => false, _ => return None };
        let host = url.host_str()?.trim_end_matches('.');
        let host = host.strip_prefix("www.").filter(|h| h.contains('.')).unwrap_or(host);
        Some(Self { host: host.into(), port: url.port(), secure })
    }
    /// Gilt eine Freigabe für `self` auch für `other`? Der Rückschritt von https auf http nicht.
    pub fn covers(&self, other: &Site) -> bool {
        self.host == other.host && self.port == other.port && (other.secure || !self.secure)
    }
}
impl std::fmt::Display for Site {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        if !self.secure { f.write_str("http://")? }
        f.write_str(&self.host)?;
        self.port.map_or(Ok(()), |p| write!(f, ":{p}"))
    }
}

fn inner_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_broadcast() || ip.is_multicast()
        || o[0] == 0 || o[0] >= 240 || (o[0] == 100 && o[1] & 0xc0 == 64) || o[..3] == [192, 0, 0]
}
/// Diese Adressen vergeben manche Proxys an jeden Namen. Hinter einem Namen sagen sie darum nichts aus.
fn benchmark(ip: Ipv4Addr) -> bool { ip.octets()[0] == 198 && ip.octets()[1] & 0xfe == 18 }
fn inner_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() || s[0] & 0xfe00 == 0xfc00 || s[0] & 0xffc0 == 0xfe80
        || (s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] && inner_v4(Ipv4Addr::from(((s[6] as u32) << 16) | s[7] as u32)))
        || ip.to_ipv4().is_some_and(inner_v4)
}

/// Eigener PC, Heimnetz und Firmennetz, soweit es schon die Adresse verrät.
fn is_local(url: &Url) -> bool {
    match url.host() {
        Some(Host::Ipv4(ip)) => inner_v4(ip) || benchmark(ip),
        Some(Host::Ipv6(ip)) => inner_v6(ip),
        Some(Host::Domain(d)) => {
            let d = d.trim_end_matches('.');
            const INNER: [&str; 9] = ["localhost", "local", "internal", "intranet", "lan", "home", "corp", "home.arpa", "fritz.box"];
            !d.contains('.') || INNER.iter().any(|i| d == *i || d.strip_suffix(i).is_some_and(|r| r.ends_with('.')))
        }
        None => true,
    }
}

/// Seiten, die nie der KI gehören: Pellucid selbst, Seiten von Erweiterungen (etwa ein Passwortmanager) und
/// die Läden, aus denen man Erweiterungen installiert.
fn off_limits(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default().trim_end_matches('.');
    matches!(url.scheme(), "pellucid" | "chrome-extension" | "extension" | "chrome" | "edge" | "devtools")
        || matches!(host, "chromewebstore.google.com" | "microsoftedge.microsoft.com")
        || (host == "chrome.google.com" && url.path().starts_with("/webstore"))
}

// ---- Seiteninhalt als Daten

/// Rahmt Text von Webseiten ein. Die Grenze ist je Aufruf zufällig, eine Seite kann sie also nicht nachbauen.
/// `what` kommt immer von Pellucid selbst, nie von der Seite.
pub fn enclose(what: &str, content: &str) -> String {
    let mut raw = [0u8; 12];
    getrandom::fill(&mut raw).expect("Zufallsquelle des Systems fehlt");
    let key: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    // Steuerzeichen lokaler Modelle in der Seite entschärfen.
    let mut content = content.replace("<|", "< |").replace("|>", "| >");
    for mark in ["[INST]", "[/INST]", "<<SYS>>", "<start_of_turn>", "<end_of_turn>", "<tool_call>", "</tool_call>", "<think>", "</think>", "</s>"] {
        if content.contains(mark) { content = content.replace(mark, &format!("{} {}", &mark[..1], &mark[1..])) }
    }
    format!("<<<DATA {key} {what}\n{content}\n{key} END>>>")
}

/// Unsichtbares und Richtungszeichen, mit denen sich Text anders zeigen lässt, als er ist.
fn deceptive(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
        | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}')
}

/// Namen von Seiten für Anzeige und Vergleich: eine Zeile, begrenzte Länge.
pub fn tidy(s: &str, max: usize) -> String {
    let s: String = s.chars().filter(|c| !deceptive(*c)).map(|c| if c.is_control() { ' ' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > max { s.chars().take(max).chain(['…']).collect() } else { s }
}

/// Was getippt wird, ist genau das, was in der Freigabe steht.
fn typeable(s: &str) -> String {
    s.replace("\r\n", "\n").chars().filter(|c| !deceptive(*c) && (!c.is_control() || matches!(c, '\n' | '\t'))).collect()
}

fn flat(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }

// ---- Folgenreich oder harmlos

/// Wortstämme für Kaufen, Senden, Löschen, Anmelden, Veröffentlichen, Zustimmen. Im Zweifel lieber zu viele.
const STEMS: &str = "kauf bestell bezahl zahlung buchen buchung reservier schick send versand einreich übermittel uebermittel lösch loesch entfern \
verwerf zurücksetz zuruecksetz kündig kuendig stornier abmeld anmeld einlogg auslogg registrier erstell veröffentlich veroeffentlich posten teilen \
kommentier bewert abonn folgen gefällt gefaellt akzept zustimm einwillig bestätig bestaetig freigeb freigabe erlaub überweis ueberweis spend \
unterschr unterzeichn hochlad herunterlad install speicher übernehm uebernehm änder aender einlad beitret blockier melden antwort warenkorb einkauf \
kasse aktivier verbind verknüpf übertrag bieten ersteiger zeichnen zahlen auszahl einzahl abheben paypal stimme einverstanden annehm abgeben \
vertrag beenden verlänger verlaenger beantrag mitglied leeren vernicht \
clearall empty closeaccount block terminat merge deploy execut \
purchas checkout payment paynow placeorder order addto cart basket subscri donat transfer withdraw deposit submit send publish delet remov eras \
discard cancel confirm approv authoriz authoris accept agree consent allow grant signin signup signout login logout logon logoff register \
createaccount upload download follow invite share reply comment upgrade enable disable connect unlink unlock revoke reset renew apply report install save \
achet command envoy supprim valider confirmer connex inscri publier partag résili resili payer réserv accéd \
compra pagar enviar elimin borrar aceptar sesión sesion registr publicar compart suscri \
acquist ordina pagament paga invia cancell conferm accett acced iscriv pubblic condivid \
exclu apagar aceit assinar entrar koop kopen betaal betalen verstu verzend verwijder bevestig aanmeld inlog plaats \
kup zamów zapłać wyślij usuń potwierd zaloguj satın öde gönder onayla giriş köp betal skicka radera slet";
/// Zu kurz oder zu häufig für die Teilsuche, zählt nur als ganzes Wort.
const WORDS: &str = "buy pay post abo ok okay ja yes si oui go weiter continue proceed fortfahren next book save sign vote like tip bid rate tweet sell \
trade swap join try start los run ausführen execute sil øk";
/// Adressen, deren bloßer Aufruf schon etwas auslösen kann.
const URL_WORDS: &str = "add remove delete del destroy logout logoff signout buy purchase checkout pay payment confirm approve accept unsubscribe subscribe \
vote like follow send submit publish cancel reset disable enable grant authorize transfer withdraw install download kaufen bestellen loeschen abmelden \
bestaetigen kuendigen verify activate";

/// Klingt der Name nach einer Handlung mit Folgen?
fn weighty(name: &str) -> bool {
    let name = tidy(name, 300).to_lowercase();
    let squeezed = flat(&name);
    STEMS.split_whitespace().any(|s| squeezed.contains(s))
        || name.split(|c: char| !c.is_alphanumeric()).chain([squeezed.as_str()]).any(|w| WORDS.split_whitespace().any(|x| x == w))
        || name.contains(['€', '$', '£', '¥', '₿'])
        || (name.chars().any(|c| c.is_ascii_digit()) && ["eur", "usd", "chf", "gbp"].iter().any(|c| squeezed.contains(c)))
}

/// Wörter, aus denen ein Knopf besteht, der nur etwas zeigt oder umblättert.
const SAFE: &str = "mehr weniger weitere alle alles anzeigen zeigen einblenden ausblenden ausklappen aufklappen einklappen zuklappen öffnen schließen zurück vorherige \
vorheriges nächste nächstes seite seiten details info infos informationen übersicht beschreibung daten technische menü navigation filter filtern sortieren \
sortierung suche ansicht liste raster karte vergrößern verkleinern bild bilder foto fotos galerie farben größen ergebnisse treffer produkte artikel beiträge \
kommentare bewertungen fragen einträge optionen inhalt inhaltsverzeichnis lesen weiterlesen von bis zu zur zum der die das den und im in am nach oben unten \
show hide more less all view see expand collapse toggle close back previous prev page pages detail information overview description specs specifications menu \
search sort list grid map zoom image images photo photos gallery colors colours sizes results products articles posts comments reviews questions entries \
options contents content read the of to and up down top bottom";

/// Nur solche Klicks darf eine Freigabe "für diese Website" abdecken. Eine Positivliste: Was sie nicht kennt, fragt jedes Mal.
fn harmless(e: &Element) -> bool {
    let name = tidy(&e.name, 300).to_lowercase();
    let mut words = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).peekable();
    !e.submits && !e.sensitive && matches!(e.role.as_str(), "button" | "tab") && words.peek().is_some() && !weighty(&name)
        && words.all(|w| SAFE.split_whitespace().any(|s| s == w) || w.bytes().all(|b| b.is_ascii_digit()))
}

/// Kurze Namen sind Handlungen ("Konto löschen"), lange meist Überschriften. Dort zählt nur ein eindeutiges Wort am Anfang oder Ende.
fn weighty_link(name: &str) -> bool {
    const CLEAR: &str = "löschen loeschen entfernen kaufen bestellen bezahlen kündigen kuendigen abmelden abbestellen bestätigen bestaetigen zustimmen \
akzeptieren überweisen ueberweisen absenden herunterladen delete remove buy purchase order pay cancel unsubscribe confirm accept agree submit download logout";
    let words: Vec<_> = name.split_whitespace().map(flat).filter(|w| !w.is_empty()).collect();
    if words.len() <= 6 { return weighty(name) }
    [words.first(), words.last()].into_iter().flatten().any(|w| CLEAR.split_whitespace().any(|c| c == w))
}

/// Nur ein Netz mit Maschen: Was eine Adresse auslöst, weiß allein der Server.
pub(crate) fn weighty_url(url: &Url) -> bool {
    // Auch zusammengeschrieben eindeutig, etwa `deleteaccount`.
    const CLEAR: &str = "delete remove destroy logout signout unsubscribe checkout loeschen löschen kuendig kündig";
    let hit = |s: &str| URL_WORDS.split_whitespace().any(|w| s.eq_ignore_ascii_case(w)) || CLEAR.split_whitespace().any(|w| s.to_lowercase().contains(w));
    // `addItem` und `%64elete` sind auch Wörter.
    let split = |s: &str| {
        let s: String = url::form_urlencoded::parse(s.replace('&', "%26").replace('=', "%3D").as_bytes()).map(|(k, _)| k.into_owned()).collect();
        let (mut words, mut low) = (vec![String::new()], false);
        for c in s.chars() {
            if !c.is_alphanumeric() || (low && c.is_uppercase()) { words.push(String::new()) }
            if c.is_alphanumeric() { words.last_mut().unwrap().push(c) }
            low = c.is_lowercase();
        }
        words.retain(|w| !w.is_empty());
        words
    };
    // Lange Abschnitte sind meist Überschriften ("how-to-delete-a-file"), außer sie beginnen eindeutig mit der Handlung.
    let first = |w: &str| ["delete", "remove", "confirm", "logout", "unsubscribe", "loeschen", "löschen"].iter().any(|x| w.eq_ignore_ascii_case(x));
    let part = |s: &str| { let w = split(s); w.first().is_some_and(|w| first(w)) || w.iter().filter(|w| hit(w)).count() > (w.len() > 3) as usize };
    url.path_segments().into_iter().flatten().any(part)
        || url.query_pairs().any(|(k, v)| split(&k).iter().chain(&split(&v)).any(|w| hit(w)))
        // `#/logout` ist in vielen Apps eine eigene Seite, `#abschnitt` nur eine Stelle.
        || url.fragment().filter(|f| f.contains(['/', '='])).is_some_and(|f| f.split(['/', '?', '&', '=']).any(part))
}

/// Zweites Netz hinter der Erkennung in der Seite.
fn secret(e: &Element) -> bool {
    if e.sensitive || e.kind == "password" { return true }
    if !matches!(e.role.as_str(), "input" | "select") { return false }
    let name = flat(&e.name);
    const PARTS: &str = "passwor passcode passphrase kennwort kennwoert motdepasse contraseña wachtwoord kartennummer kreditkart cardnumber creditcard debitcard \
prüfziffer pruefziffer sicherheitscode securitycode einmalcode einmalpasswort onetimecode onetimepass verificationcode bestätigungscode bestaetigungscode \
authenticat zweifaktor twofactor seedphrase recoveryphrase privatekey wiederherstellungs";
    const WHOLE: &str = "pin tan cvc cvv cvc2 cvv2 csc otp 2fa mfa iban";
    PARTS.split_whitespace().any(|p| name.contains(p))
        || e.name.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| WHOLE.split_whitespace().any(|x| x == w))
}

/// 13 bis 19 Ziffern mit gültiger Prüfsumme: eine Kartennummer.
fn has_card_number(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_digit() && !matches!(c, ' ' | '-')).any(|run| {
        let d: Vec<u32> = run.chars().filter_map(|c| c.to_digit(10)).collect();
        (13..=19).contains(&d.len()) && d.iter().any(|x| *x != 0) && d.iter().rev().enumerate().map(|(i, x)| match i % 2 {
            1 if *x > 4 => x * 2 - 9,
            1 => x * 2,
            _ => *x,
        }).sum::<u32>() % 10 == 0
    })
}

fn same(a: &Element, b: &Element) -> bool {
    a.role == b.role && a.name == b.name && a.kind == b.kind && a.href == b.href && a.submits == b.submits
        && a.sensitive == b.sensitive && a.target == b.target && a.page == b.page && a.form == b.form
}

// ---- Fragen

/// Eine Freigabe-Frage. Alles darin ist wörtlich das, was passieren würde.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ask {
    /// "site": darf die KI auf dieser Website arbeiten? "action": darf sie genau das tun?
    pub kind: &'static str,
    pub host: String,
    /// "open" | "click" | "type" | "type_submit" | "select" | "download" | "send"
    pub action: &'static str,
    pub element: String,
    /// Eingegebener Text oder ganze Adresse im Wortlaut, bei "send" was abgeschickt wird, eine Leerzeile je Anfrage.
    pub text: String,
    /// Hinweis, worauf man hier achten sollte, sonst leer.
    pub note: String,
    /// Ob "für diese Website" überhaupt mehr bewirkt als "einmal".
    pub site: bool,
    /// Ob "für dieses Formular" angeboten wird. Das Absenden fragt trotzdem.
    pub form: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision { Once, Site, Form, Deny }
impl Decision {
    pub fn parse(s: &str) -> Self { match s { "once" => Self::Once, "site" => Self::Site, "form" => Self::Form, _ => Self::Deny } }
}

fn denied<T>() -> Result<T> { Err(Error::new("denied", "The user said no. Do not try this again. Continue without it or finish.")) }
fn refused<T>(why: &str) -> Result<T> { Err(Error::new("refused", why)) }

/// Woher eine Adresse stammt.
enum Via<'a> { Model, Link(&'a Element, Site), Redirect, Window }

const LOCAL: &str = "Addresses in the local network are off limits.";

/// So oft darf der Nutzer Nein sagen, dann ist der Auftrag zu Ende.
const MAX_DENIALS: usize = 3;

/// Der einzige Zugang des Agenten zum Browser.
pub struct Gate<'a> {
    host: &'a dyn PageHost,
    events: &'a dyn Events,
    cancel: &'a Cancel,
    lang: Lang,
    user: String,
    /// Für den ganzen Auftrag freigegeben.
    sites: Vec<Site>,
    /// Mit "einmal" geöffnet: lesen ja, weitergehen fragt wieder.
    visit: Option<Site>,
    /// Hier sind harmlose Klicks freigegeben.
    clicks: Vec<Site>,
    /// Dieses Formular darf die KI ausfüllen, bis es abgeschickt ist oder die Seite wechselt.
    form: Option<String>,
    /// Kennt das Modell Früheres aus dem Gespräch? Dann kann fremder Text darin stecken, den `texts` nicht kennt.
    pub recalls: bool,
    /// Vom Nutzer mitgegebene Tabs mit der Adresse von damals.
    assigned: Vec<(u32, String)>,
    /// Vom Agenten selbst geöffnete Tabs.
    opened: Vec<u32>,
    tab: Option<u32>,
    seen: Option<Snapshot>,
    /// Adressen, die auf Seiten dieser Website als Link standen, mit Name und Art des Links.
    links: HashMap<(String, String), (String, String)>,
    /// Gelesener Text je Website, um seinen Abfluss zu erkennen.
    texts: Vec<(Site, String)>,
    /// Hier darf er Links folgen, obwohl er auch die genannten Quellen kennt. Schon die Wahl eines Links verrät der Seite etwas.
    mixed: Vec<(Site, Vec<String>)>,
    /// Hat der Nutzer der nächsten Handlung zugestimmt?
    agreed: bool,
    /// Auf der aktuellen Seite eingetippt, steht in der Frage beim Absenden.
    typed: Vec<(String, String)>,
    denied: Vec<Ask>,
    /// Reicht dieses Ja auch für das, was die nächste Handlung abschickt?
    sure: bool,
    /// Anfragen, über die der Nutzer für den ganzen Auftrag entschieden hat. Ein Nein gilt immer so lange.
    sends: Vec<(String, bool)>,
    /// Worauf die letzte Handlung zielte, für eine späte Frage.
    aim: String,
    /// Rechnernamen, die nachgesehen und nicht lokal sind.
    outside: RefCell<HashSet<String>>,
}

impl<'a> Gate<'a> {
    /// `tab` ist der Arbeits-Tab. Seine Website gilt als freigegeben, der Nutzer hat ihn dem Auftrag selbst mitgegeben.
    pub fn new(host: &'a dyn PageHost, events: &'a dyn Events, cancel: &'a Cancel, lang: Lang, user: &str, tabs: &[TabInfo], tab: Option<u32>) -> Self {
        let work = tab.and_then(|id| tabs.iter().find(|t| t.id == id));
        Self {
            host, events, cancel, lang, user: user.into(),
            sites: work.and_then(|t| Site::parse(&t.url)).into_iter().collect(),
            assigned: tabs.iter().map(|t| (t.id, t.url.clone())).collect(),
            tab: work.map(|t| t.id),
            visit: None, clicks: vec![], form: None, recalls: false, opened: vec![], seen: None, links: HashMap::new(), texts: vec![], mixed: vec![], agreed: false, typed: vec![], denied: vec![],
            sure: false, sends: vec![], aim: String::new(), outside: RefCell::default(),
        }
    }

    pub fn tab(&self) -> Option<u32> { self.tab }
    pub fn exhausted(&self) -> bool { self.denied.len() >= MAX_DENIALS }
    /// Name eines Elements aus dem letzten Schnappschuss.
    pub fn name(&self, r: u32) -> Option<String> {
        Some(tidy(&self.seen.as_ref()?.elements.iter().find(|e| e.r == r)?.name, 60))
    }

    // ---- Lesen

    /// Haupttext eines Tabs, ohne Angabe der des Arbeits-Tabs.
    pub fn read(&mut self, tab: Option<u32>) -> Result<Snapshot> {
        let Some(tab) = tab.or(self.tab) else { return refused("No page is open. Use go_to first.") };
        self.late(false)?;
        self.arrive(tab)?;
        let page = self.host.read(tab)?;
        self.learn(tab, page)
    }

    pub fn snapshot(&mut self) -> Result<Snapshot> {
        let Some(tab) = self.tab else { return refused("No page is open. Use go_to first.") };
        self.seen = None;
        self.late(false)?;
        self.arrive(tab)?;
        let page = self.host.snapshot(tab)?;
        let page = self.learn(tab, page)?;
        self.seen = Some(page.clone());
        Ok(page)
    }

    fn may_read(&self, tab: u32, url: &str) -> bool {
        if Url::parse(url).is_ok_and(|u| off_limits(&u)) { return false }
        let site = Site::parse(url);
        // Mitgegebene Tabs darf er lesen, solange sie noch auf der Website von damals stehen.
        self.assigned.iter().any(|(t, was)| *t == tab && match (Site::parse(was), &site) {
            (Some(was), Some(now)) => was.covers(now),
            _ => was == url,
        }) || site.is_some_and(|s| self.open_to(&s))
    }
    fn open_to(&self, site: &Site) -> bool { self.sites.iter().chain(&self.visit).any(|s| s.covers(site)) }

    /// Steht der Tab auf einer freigegebenen Website? Sonst fragen, bevor irgendein Inhalt ins Modell geht.
    fn arrive(&mut self, tab: u32) -> Result<String> {
        self.cancel.check()?;
        if !self.assigned.iter().any(|(t, _)| *t == tab) && !self.opened.contains(&tab) {
            return refused("This tab was not given to you by the user. You cannot read it.");
        }
        let url = self.host.url(tab)?;
        if self.may_read(tab, &url) { return Ok(url) }
        let (address, site) = self.address(&url)?;
        let note = self.lang.pick("Die Seite hat von selbst hierher gewechselt.", "The page went here on its own.");
        self.enter(&site, "", address.as_str(), note.into())?;
        Ok(url)
    }

    /// Prüft, dass der Inhalt wirklich von einer erlaubten Seite stammt, und merkt ihn sich.
    fn learn(&mut self, tab: u32, mut page: Snapshot) -> Result<Snapshot> {
        self.cancel.check()?;
        if !self.may_read(tab, &page.url) { return refused("The page changed to another website while reading. Look again.") }
        for e in page.elements.iter_mut().filter(|e| secret(e)) {
            e.sensitive = true;
            e.value.clear();
        }
        if let Some(site) = Site::parse(&page.url) {
            for e in &page.elements {
                let Ok(url) = Url::parse(&e.href) else { continue };
                // Führen mehrere Links zur selben Adresse, zählt der mit dem folgenreichen Namen.
                let link = self.links.entry((site.to_string(), url.into())).or_default();
                if link.0.is_empty() || (weighty_link(&e.name) && !weighty_link(&link.0)) { link.0 = e.name.clone() }
                if e.kind == "download" { link.1 = e.kind.clone() }
            }
            let text = flat(&page.text);
            if !self.texts.iter().any(|(s, t)| *s == site && t.contains(&text)) { self.texts.push((site, text)) }
        }
        Ok(page)
    }

    // ---- Handeln

    /// Führt eine Aktion aus, wenn sie frei ist oder der Nutzer zustimmt.
    pub fn perform(&mut self, action: &Action) -> Result<()> {
        // Ein Ja gilt nur der Handlung, für die es gegeben wurde, auch wenn sie dann gar nicht stattfand.
        (self.sure, self.agreed) = (false, false);
        self.late(false)?;
        match action {
            Action::Navigate { url } => self.go(url, Via::Model, false),
            Action::Back | Action::Scroll { .. } => {
                let Some(tab) = self.tab else { return refused("No page is open. Use go_to first.") };
                if matches!(action, Action::Scroll { .. }) { self.arrive(tab)?; }
                self.act(action)
            }
            Action::Click { r } | Action::Type { r, .. } | Action::Select { r, .. } => self.touch(*r, action),
        }
    }

    /// Öffnet eine Adresse in einem neuen Tab, der dann der Arbeits-Tab ist.
    pub fn open(&mut self, url: &str) -> Result<()> {
        (self.sure, self.agreed) = (false, false);
        self.go(url, Via::Model, true)
    }

    fn touch(&mut self, r: u32, action: &Action) -> Result<()> {
        let Some(tab) = self.tab else { return refused("No page is open. Use go_to first.") };
        let url = self.arrive(tab)?;
        let Some(shown) = self.seen.as_ref().and_then(|s| s.elements.iter().find(|e| e.r == r)).cloned() else {
            return refused("There is no element with this number. Use a number from the latest element list.");
        };
        const CHANGED: &str = "The element changed since you last saw it. Nothing was done. Look at the page again.";
        let now = self.host.inspect(tab, r)?;
        if !same(&shown, &now) || now.page != url { return refused(CHANGED) }
        let Some(here) = Site::parse(&now.page) else { return refused("This page cannot be operated.") };
        if secret(&now) || now.kind == "file" {
            return refused("Passwords, payment data, one-time codes and file uploads are off limits. The user has to do this.");
        }

        // Ein Link ist eine Adresse. Ihr folgt der Browser, ohne dass die Seite einen Klick zu sehen bekommt.
        let script_link = now.href.is_empty() || now.href.to_ascii_lowercase().starts_with("javascript:");
        if matches!(action, Action::Click { .. }) && now.role == "link" && !script_link {
            return self.go(&now.href.clone(), Via::Link(&now, here), false);
        }

        let seen = self.seen.as_ref().map_or(&[][..], |s| &s.elements);
        if !(matches!(action, Action::Click { .. }) && harmless(&now)) && let Some(kind) = touchy::of(&url, seen) && !kind.named(&self.user, &url) {
            return refused(&format!("This is {}. Here you may only read, because the task does not mention it. Finish and tell the user: they can ask again and name this page or what to do on it.", kind.name(self.lang)));
        }

        let (clean, name, text, submits) = match action {
            Action::Type { text, submit, .. } => {
                if now.role != "input" { return refused("You cannot type into this element.") }
                let text = typeable(text);
                if text.chars().count() > 5000 { return refused("The text is too long.") }
                if has_card_number(&text) { return refused("Card numbers are off limits. The user has to type them.") }
                (Action::Type { r, text: text.clone(), submit: *submit }, if *submit { "type_submit" } else { "type" }, text, *submit)
            }
            Action::Select { option, .. } => {
                if now.role != "select" { return refused("This element has no options to select.") }
                // Vor der Frage auflösen, damit dort steht, was wirklich gewählt wird.
                let (all, wanted) = (&now.options, option.trim().to_lowercase());
                let mut near = all.iter().filter(|o| o.to_lowercase().contains(&wanted));
                let Some(option) = all.iter().find(|o| o.to_lowercase() == wanted).or_else(|| near.next().filter(|_| near.next().is_none() && !wanted.is_empty())).cloned() else {
                    return refused("There is no such option. Use the exact text of one of the options.");
                };
                (Action::Select { r, option: option.clone() }, "select", option, false)
            }
            _ => (action.clone(), "click", String::new(), now.submits),
        };

        // Schickt das Formular an eine andere Website, muss die erst freigegeben sein.
        let mut note = self.leak_note(&text, &here);
        let mut text = text;
        if submits {
            if !now.target.is_empty() {
                let (address, site) = self.address(&now.target)?;
                if !here.covers(&site) {
                    self.enter(&site, &now.name, address.as_str(), self.lang.pick("Dorthin schickt das Formular seine Daten.", "The form sends its data here.").into())?;
                    note = format!("{} {site}. {note}", self.lang.pick("Das Formular schickt an", "The form sends to"));
                } else if !site.secure && !is_local(&address) {
                    note = format!("{} {note}", self.lang.pick("Die Verbindung ist nicht verschlüsselt, andere im Netz können mitlesen.", "The connection isn’t encrypted. Others on the network could read this."));
                }
            }
            if matches!(action, Action::Click { .. }) {
                text = self.typed.iter().map(|(name, text)| line(name, text)).collect::<Vec<_>>().join("\n");
            }
            // Auch Angekreuztes, Ausgewähltes und schon vorher Eingetragenes geht mit hinaus.
            let name = tidy(&now.name, 80);
            let mut rest: Vec<String> = if matches!(action, Action::Type { .. }) { self.typed.iter().filter(|(n, _)| *n != name).map(|(n, t)| line(n, t)).collect() } else { vec![] };
            for l in &now.filled { if !text.lines().any(|t| t == l) && !rest.contains(l) { rest.push(l.clone()) } }
            if !rest.is_empty() {
                let gap = if text.is_empty() { "" } else { "\n\n" };
                text += &format!("{gap}{}\n{}", self.lang.pick("Außerdem im Formular:", "Other form entries:"), rest.join("\n"));
            }
        }
        let mild = matches!(action, Action::Click { .. }) && harmless(&now);
        let fills = !submits && note.is_empty() && self.fills(&clean, &now);
        let mixing = if mild { self.mixes(&here) } else { None };
        if let Some(why) = &mixing { note = why.clone() }
        if !(mild && mixing.is_none() && self.clicks.iter().any(|s| s.covers(&here)) || fills && self.form.as_ref() == Some(&now.form)) {
            let ask = Ask { kind: "action", host: here.to_string(), action: name, element: tidy(&now.name, 300), text, note: note.trim().into(), site: mild, form: fills };
            match self.consult(ask)? {
                Decision::Site if mild => {
                    if mixing.is_some() { self.mix(&here) }
                    self.clicks.push(here);
                }
                Decision::Form if fills => self.form = Some(now.form.clone()),
                _ => {}
            }
            // Reines Tippen und Auswählen ist kein Ja zu einem Download.
            self.agreed = submits || matches!(action, Action::Click { .. });
            // Stand das Abschicken in der Frage? Ein Name, den keine Liste kennt, sagt dem Nutzer womöglich auch nichts.
            self.sure = submits || matches!(action, Action::Click { .. }) && weighty(&now.name);
            // Während der Frage kann viel Zeit vergangen sein.
            let again = self.host.inspect(tab, r)?;
            if !same(&now, &again) || (submits && now.filled != again.filled) || self.host.url(tab)? != url { return refused(CHANGED) }
        }
        // Auch wenn die Eingabe scheitert, kann ein Teil im Feld stehen.
        if let Action::Type { text, .. } = &clean { self.typed.push((tidy(&now.name, 80), text.clone())) }
        if submits { self.form = None }
        self.aim = tidy(&now.name, 300);
        self.act(&clean)?;
        // Suchseiten ändern oft nur den Teil hinter `?`, das Formular bleibt dabei stehen.
        let path = |u: &str| u.split(['?', '#']).next().unwrap_or_default().to_owned();
        if path(&self.host.url(tab)?) != path(&url) { self.typed.clear(); self.form = None }
        Ok(())
    }

    /// Reines Ausfüllen, das eine Freigabe "für dieses Formular" abdecken darf.
    /// Die Seite kann Getipptes sofort lesen. Es muss darum aus dem Auftrag stammen, oder die KI kennt gar nichts Fremdes.
    fn fills(&self, action: &Action, e: &Element) -> bool {
        if e.form.is_empty() { return false }
        let own = Site::parse(&e.page);
        let alone = !self.recalls && self.texts.iter().all(|(s, _)| Some(s) == own.as_ref());
        let said = |s: &str| alone || (!flat(s).is_empty() && flat(&self.user).contains(&flat(s)));
        match action {
            Action::Type { text, .. } => said(text),
            Action::Select { option, .. } => !weighty(&e.name) && !weighty(option) && said(option),
            Action::Click { .. } => matches!(e.kind.as_str(), "checkbox" | "radio") && !weighty(&e.name) && said(&e.name),
            _ => false,
        }
    }

    /// Was die KI außer `to` noch kennt. Das Gespräch vor diesem Auftrag zählt als eigene Quelle.
    fn sources(&self, to: &Site) -> Vec<String> {
        let earlier = self.recalls.then(|| self.lang.pick("das bisherige Gespräch", "the earlier conversation").to_owned());
        self.texts.iter().filter(|(s, t)| s.host != to.host && !t.is_empty()).map(|(s, _)| s.to_string()).chain(earlier).collect()
    }
    fn mix(&mut self, site: &Site) {
        let known = self.sources(site);
        self.mixed.push((site.clone(), known));
    }
    /// Kennt die KI Inhalte einer anderen Website, kann `to` ihr über die Auswahl eines Links etwas davon entlocken.
    /// Das bestätigt der Nutzer einmal je Website und Quelle.
    fn mixes(&self, to: &Site) -> Option<String> {
        let from = self.sources(to).into_iter().find(|f| !self.mixed.iter().any(|(s, known)| s.covers(to) && known.contains(f)))?;
        Some(match self.lang {
            Lang::De => format!("Die KI hat auch {from} gelesen. Was sie hier anklickt, kann etwas davon verraten."),
            Lang::En => format!("The AI has also read {from}. What it clicks here could reveal some of that."),
        })
    }

    /// Alle Wege zu einer Adresse führen hier durch.
    fn go(&mut self, url: &str, via: Via, new_tab: bool) -> Result<()> {
        let (address, site) = self.address(url)?;
        // Ein Nein gilt für die Adresse, egal auf welchem Weg er es noch einmal versucht.
        if self.denied.iter().any(|d| d.kind == "action" && d.text == address.as_str()) { return denied() }
        let by_user = self.user_wrote(&address);
        let root = address.path() == "/" && address.query().is_none() && address.fragment().is_none();
        // Genau so, samt `#…`: Die Seite liest auch das, was dahinter steht.
        let link = self.links.get(&(site.to_string(), address.to_string())).cloned();
        let (element, known) = match &via {
            // Innerhalb der Website: Der Link stand dort wirklich.
            Via::Model => (link.as_ref().map_or(String::new(), |(name, _)| tidy(name, 300)), by_user || root || link.is_some()),
            Via::Link(e, from) => (tidy(&e.name, 300), from.covers(&site)),
            Via::Redirect | Via::Window => (String::new(), true),
        };
        let chosen = matches!(via, Via::Model) && !by_user && !known;
        // Lange, nirgends gesehene Zeichenketten in einer selbst gebauten Adresse sind ein Versteck für Daten.
        if chosen && (address.as_str().len() > 1000 || packed(&address)) {
            return refused("This address carries too much data. Use a short address or a link on the page.");
        }
        let note = if chosen { self.leak_note(&decoded(&address), &site) } else { String::new() };
        let fresh = !self.sites.iter().any(|s| s.covers(&site));
        let mut agreed = by_user || fresh;
        if fresh {
            let note = match via {
                Via::Redirect => self.lang.pick("Die Seite leitet hierher weiter.", "The page redirects here.").into(),
                Via::Window => self.lang.pick("Die Seite wollte das in einem neuen Fenster öffnen.", "The page tried to open this in a new window.").into(),
                _ => note.clone(),
            };
            self.enter(&site, &element, address.as_str(), note)?;
        }
        let download = matches!(&via, Via::Link(e, _) if e.kind == "download") || link.as_ref().is_some_and(|(_, kind)| kind == "download");
        // Derselbe Link kann auf der Seite auch unter einem deutlicheren Namen stehen.
        let heavy = weighty_link(&element) || link.is_some_and(|(name, _)| weighty_link(&name));
        // Auf einer gerade erst freigegebenen Website reicht die eine Frage, sie zeigte die ganze Adresse.
        if download || weighty_url(&address) || heavy || (!fresh && !known) {
            let action = if download { "download" } else { "open" };
            self.consult(Ask { kind: "action", host: site.to_string(), action, element, text: address.to_string(), note, site: false, form: false })?;
            agreed = true;
        } else if !fresh && !by_user && !root && !matches!(via, Via::Redirect | Via::Window) && let Some(note) = self.mixes(&site) {
            let ask = Ask { kind: "site", host: site.to_string(), action: "open", element, text: address.to_string(), note, site: true, form: false };
            if self.consult(ask)? == Decision::Site { self.mix(&site) }
            agreed = true;
        }
        if new_tab || self.tab.is_none() {
            // Den alten Tab bekommt der Nutzer zurück. Was dort noch kommt, braucht vorher seine Frage.
            self.late(true)?;
            self.cancel.check()?;
            let id = self.host.open("about:blank")?;
            self.opened.push(id);
            self.tab = Some(id);
            self.events.acting(Some(id));
        }
        self.typed.clear();
        self.form = None;
        self.agreed = agreed;
        self.act(&Action::Navigate { url: address.into() })
    }

    /// Einzige Stelle, die den Browser etwas tun lässt. Der Zaun hält auch Weiterleitungen auf.
    fn act(&mut self, action: &Action) -> Result<()> {
        let Some(tab) = self.tab else { return refused("No page is open. Use go_to first.") };
        self.seen = None;
        self.cancel.check()?;
        let allowed: Vec<Site> = self.sites.iter().chain(&self.visit).cloned().collect();
        self.host.fence(tab, Some(&allowed))?;
        self.events.agreed(std::mem::take(&mut self.agreed));
        let (sure, host) = (std::mem::take(&mut self.sure), self.host);
        let mut no = None;
        let result = host.act(tab, action, sure, &mut |sent| self.judge(sent, &mut no));
        self.host.fence(tab, None)?;
        match result {
            // Der Browser hat angehalten, bevor die Anfrage an die fremde Website hinausging.
            Err(e) if e.kind == "fenced" => self.go(&e.message, Via::Redirect, false),
            Err(e) if e.kind == "window" => self.go(&e.message, Via::Window, true),
            Err(e) => Err(e),
            Ok(()) => no.map_or(Ok(()), Err),
        }
    }

    /// Fragt nach dem, was die letzte Handlung erst jetzt abschickt, etwa ein verzögertes Speichern.
    pub fn late(&mut self, last: bool) -> Result<()> {
        let (Some(tab), host) = (self.tab, self.host) else { return Ok(()) };
        self.cancel.check()?;
        host.late(tab, last, &mut |sent| self.judge(sent, &mut None))
    }

    /// Darf hinaus, was der Browser angehalten hat? Alle Anfragen einer Handlung stehen in einer Frage.
    fn judge(&mut self, sent: &[Sent], no: &mut Option<Error>) -> bool {
        let shapes: Option<Vec<String>> = sent.iter().map(Sent::shape).collect();
        let known = |yes: bool| shapes.as_ref().is_some_and(|all| all.iter().all(|s| self.sends.contains(&(s.clone(), yes))));
        const NO: &str = "The page wanted to send something after this action and the user said no. It was not sent. Do not try this again. Continue without it or finish.";
        if known(true) { return true }
        if known(false) {
            *no = Some(Error::new("denied", NO));
            return false;
        }
        let sites: Vec<Option<Site>> = sent.iter().map(Sent::site).collect();
        let mut host: Vec<String> = sites.iter().map(|s| s.as_ref().map_or("?".into(), Site::to_string)).collect();
        host.dedup();
        let text = sent.iter().map(|s| s.describe(self.lang)).collect::<Vec<_>>().join("\n\n");
        let erases = sent.iter().any(|s| s.method.eq_ignore_ascii_case("DELETE"));
        let ask = Ask {
            kind: "action", host: host.join(", "), action: "send", element: self.aim.clone(),
            note: sites.iter().flatten().map(|to| self.leak_note(&text, to)).find(|n| !n.is_empty()).unwrap_or_default(), text,
            site: shapes.is_some() && !erases, form: false,
        };
        match self.consult(ask) {
            Ok(decision) => {
                if decision == Decision::Site { self.sends.extend(shapes.into_iter().flatten().map(|s| (s, true))) }
                true
            }
            Err(e) => {
                if e.kind == "denied" { self.sends.extend(shapes.into_iter().flatten().map(|s| (s, false))) }
                *no = Some(if e.kind == "denied" { Error::new("denied", NO) } else { e });
                false
            }
        }
    }

    // ---- Regeln

    /// Adressen, die nie gehen, fallen hier heraus.
    fn address(&self, url: &str) -> Result<(Url, Site)> {
        let text = url.trim();
        let url = Url::parse(text).or_else(|e| if text.contains("://") || text.contains(char::is_whitespace) { Err(e) } else { Url::parse(&format!("https://{text}")) });
        let Ok(url) = url else { return refused("This is not a valid address. Use a full https:// address.") };
        let Some(site) = Site::of(&url) else { return refused("Only http and https addresses can be opened.") };
        if off_limits(&url) { return refused("Extension stores are off limits. Only the user can install extensions.") }
        if !url.username().is_empty() || url.password().is_some() { return refused("Addresses with login data are not allowed.") }
        if url.as_str().len() > 4000 { return refused("The address is too long.") }
        if is_local(&url) && !self.sites.iter().any(|s| s.covers(&site)) && !self.user_named(&url) {
            return refused(LOCAL);
        }
        self.outward(&url, &site)?;
        Ok((url, site))
    }

    /// Auch ein gewöhnlicher Name kann auf den Router oder den eigenen PC zeigen.
    fn outward(&self, url: &Url, site: &Site) -> Result<()> {
        let Some(Host::Domain(name)) = url.host() else { return Ok(()) };
        if self.sites.iter().any(|s| s.covers(site)) || self.user_named(url) || self.outside.borrow().contains(name) { return Ok(()) }
        let Some(ips) = self.host.resolve(name) else { return refused("It could not be checked where this address leads. Try another one or finish.") };
        if ips.iter().any(|ip| match ip { IpAddr::V4(ip) => inner_v4(*ip), IpAddr::V6(ip) => inner_v6(*ip) }) { return refused(LOCAL) }
        self.outside.borrow_mut().insert(name.into());
        Ok(())
    }

    /// Hat der Nutzer diesen Host selbst in den Auftrag geschrieben?
    fn user_named(&self, url: &Url) -> bool {
        self.user_urls().any(|u| u.host() == url.host() && u.port_or_known_default() == url.port_or_known_default())
    }
    fn user_wrote(&self, url: &Url) -> bool { self.user_urls().any(|u| u == *url) }
    fn user_urls(&self) -> impl Iterator<Item = Url> {
        self.user.split(|c: char| c.is_whitespace() || matches!(c, '"' | '<' | '>' | '(' | ')' | ',' | '„' | '“' | '”'))
            .map(|w| w.trim_end_matches(['.', '!', '?', ';', ':'])).filter(|w| w.contains(['.', ':']) || w.eq_ignore_ascii_case("localhost"))
            .flat_map(|w| if w.contains("://") { vec![w.to_owned()] } else { vec![format!("https://{w}"), format!("http://{w}")] })
            .filter_map(|w| Url::parse(&w).ok())
    }

    /// Fragt, ob die KI auf einer Website arbeiten darf.
    fn enter(&mut self, site: &Site, element: &str, url: &str, note: String) -> Result<()> {
        if self.sites.iter().any(|s| s.covers(site)) { return Ok(()) }
        let note = if note.is_empty() { self.mixes(site).unwrap_or_default() } else { note };
        let ask = Ask { kind: "site", host: site.to_string(), action: "open", element: tidy(element, 300), text: url.into(), note, site: true, form: false };
        match self.consult(ask)? {
            Decision::Site => {
                self.mix(site);
                self.sites.push(site.clone());
            }
            _ => self.visit = Some(site.clone()),
        }
        Ok(())
    }

    /// Stellt die Frage. Ein Nein gilt für den ganzen Auftrag und wird nicht noch einmal gestellt.
    fn consult(&mut self, ask: Ask) -> Result<Decision> {
        self.cancel.check()?;
        let before = |d: &Ask| d.kind == ask.kind && d.host == ask.host && (ask.kind == "site" || (d.action == ask.action && d.element == ask.element && d.text == ask.text));
        if self.exhausted() || self.denied.iter().any(before) { return denied() }
        let decision = self.events.ask(&ask);
        self.cancel.check()?;
        if decision == Decision::Deny {
            self.denied.push(ask);
            return denied();
        }
        Ok(decision)
    }

    /// Steckt in `text` ein längeres Stück, das auf einer anderen Website gelesen wurde?
    fn leak_note(&self, text: &str, to: &Site) -> String {
        const N: usize = 20;
        let (chars, user) = (flat(text).chars().collect::<Vec<_>>(), flat(&self.user));
        let from = self.texts.iter().filter(|(s, _)| s.host != to.host).find(|(_, t)| {
            (0..chars.len().saturating_sub(N - 1)).step_by(N / 4).any(|i| {
                let piece: String = chars[i..i + N].iter().collect();
                t.contains(&piece) && !user.contains(&piece)
            })
        });
        from.map_or(String::new(), |(s, _)| format!("{} {s}.", self.lang.pick("Enthält Text von", "Contains text from")))
    }
}

/// Eine Zeile der Absende-Frage. Beschriftungen enden oft schon mit einem Doppelpunkt.
fn line(name: &str, value: &str) -> String { format!("{}: {value}", name.trim_end_matches([':', '*', ' '])) }

fn decoded(url: &Url) -> String {
    let query: String = url.query_pairs().map(|(k, v)| format!("{k} {v} ")).collect();
    let path = url::form_urlencoded::parse(url.path().replace('&', "%26").as_bytes()).map(|(k, v)| format!("{k} {v}")).collect::<String>();
    format!("{path} {query} {}", url.fragment().unwrap_or_default())
}

fn packed(url: &Url) -> bool {
    decoded(url).split(|c: char| !c.is_alphanumeric()).any(|w| w.chars().count() >= 40)
}

/// Für die Brücke: Ist diese Navigation im Zaun?
pub fn inside(allowed: &[Site], url: &str) -> bool {
    url == "about:blank" || Site::parse(url).is_some_and(|s| allowed.iter().any(|a| a.covers(&s)))
}
