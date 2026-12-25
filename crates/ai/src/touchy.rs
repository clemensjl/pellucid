//! Heikle Seiten: Bank, Bezahlen, E-Mail, Konto. Dort liest die KI nur, außer der Auftrag nennt die Seite
//! oder die Sache selbst. Ein vager Auftrag plus fremder Text im Postfach reicht dann nicht für eine Handlung.
use crate::{Element, Lang};
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touchy { Bank, Pay, Mail, Account }

/// Teile eines Rechnernamens, je einer pro Punkt.
const BANKS: &str = "sparkasse raiffeisen volksbank erste bawag psk unicredit easybank commerzbank postbank comdirect dkb ing n26 revolut wise paypal klarna stripe \
skrill coinbase binance kraken bitpanda traderepublic flatex dadat elba george chase hsbc barclays";
const NO_BANKS: &str = "datenbank database powerbank wissensbank gedankenbank blutbank samenbank parkbank werkbank";
const MAILS: &str = "mail webmail email gmail outlook gmx protonmail posteo mailbox tutanota fastmail postfach";
const MAIL_HOSTS: &str = "outlook.live.com outlook.office.com outlook.office365.com proton.me web.de";
const PAYS: &str = "checkout kasse bezahlen zahlung zahlen payment payments pay billing";
const ACCOUNTS: &str = "settings einstellungen account konto myaccount mein-konto meinkonto accounts preferences security sicherheit";

fn has(list: &str, word: &str) -> bool { list.split_whitespace().any(|w| w == word) }
fn flat(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }

/// Ist diese Seite heikel? `elements` darf leer sein, dann entscheidet nur die Adresse.
pub fn of(url: &str, elements: &[Element]) -> Option<Touchy> {
    let url = Url::parse(url).ok()?;
    let host = url.host_str()?.trim_end_matches('.').trim_start_matches("www.").to_lowercase();
    let mut labels: Vec<&str> = host.split('.').collect();
    // Die Endung sagt nichts über den Anbieter, `.bank` aber schon.
    let end = if labels.len() > 1 { labels.pop().unwrap_or_default() } else { "" };
    let bank = |l: &str| has(BANKS, l) || (l.contains("bank") && !NO_BANKS.split_whitespace().any(|n| l.contains(n)));
    if end == "bank" || labels.iter().any(|l| bank(l) || l.split('-').any(|p| has(BANKS, p))) { return Some(Touchy::Bank) }
    if has(MAIL_HOSTS, &host) || labels.iter().any(|l| has(MAILS, l)) { return Some(Touchy::Mail) }
    let card = |e: &Element| e.sensitive && ["karte", "card", "iban", "cvc", "cvv", "prüfziffer"].iter().any(|w| flat(&e.name).contains(w));
    // Eine Überschrift im Pfad ("neue-einstellungen-in-windows") ist noch keine Kontoseite, darum nur ganze Abschnitte.
    let path = |list: &str| url.path_segments().into_iter().flatten().any(|s| has(list, s.split('.').next().unwrap_or(s).to_lowercase().as_str()));
    if labels.iter().any(|l| has(PAYS, l)) || path(PAYS) || elements.iter().any(card) { return Some(Touchy::Pay) }
    if labels.iter().any(|l| has(ACCOUNTS, l)) || path(ACCOUNTS) { return Some(Touchy::Account) }
    None
}

impl Touchy {
    /// Nennt der Auftrag diese Website oder die Sache? `user` ist allein der Text des Nutzers.
    pub fn named(self, user: &str, url: &str) -> bool {
        let user = flat(user);
        let host = Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_lowercase)).unwrap_or_default();
        let labels: Vec<&str> = host.trim_start_matches("www.").split('.').collect();
        if labels[..labels.len().saturating_sub(1)].iter().any(|l| flat(l).len() >= 3 && !has("com www app web online google microsoft live office", l) && user.contains(&flat(l))) { return true }
        let words = match self {
            Self::Bank => "bank konto überweis ueberweis zahlung transfer",
            Self::Pay => "bezahl zahl kauf bestell buch kasse checkout buy order pay purchase book",
            Self::Mail => "mail postfach nachricht antwort inbox reply message",
            Self::Account => "einstellung konto profil abo settings account profile preference subscription kündig kuendig",
        };
        words.split_whitespace().any(|w| user.contains(w))
    }
    pub fn name(self, lang: Lang) -> &'static str {
        match self {
            Self::Bank => lang.pick("eine Seite für Geldgeschäfte", "a banking page"),
            Self::Pay => lang.pick("eine Seite zum Bezahlen", "a payment page"),
            Self::Mail => lang.pick("ein Postfach", "a mailbox"),
            Self::Account => lang.pick("eine Seite mit Kontoeinstellungen", "an account settings page"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn touchy_pages_are_known_and_others_left_alone() {
        for (url, is) in [("https://banking.meinebank.at/", Touchy::Bank), ("https://www.sparkasse.at/x", Touchy::Bank), ("https://www.paypal.com/", Touchy::Bank), ("https://mail.google.com/mail/u/0", Touchy::Mail),
            ("https://outlook.live.com/", Touchy::Mail), ("https://shop.at/checkout/step2", Touchy::Pay), ("https://github.com/settings/profile", Touchy::Account), ("https://myaccount.google.com/", Touchy::Account)] {
            assert_eq!(of(url, &[]), Some(is), "{url}");
        }
        for url in ["https://datenbank.example.org/", "https://www.google.com/search?q=bank", "https://de.wikipedia.org/wiki/Bank", "https://blog.at/neue-einstellungen-in-windows", "https://www.ingame.com/", "https://shop.at/hosen"] {
            assert_eq!(of(url, &[]), None, "{url}");
        }
    }
    #[test]
    fn the_task_opens_them() {
        assert!(Touchy::Mail.named("Antworte Paul, dass ich komme", "https://mail.google.com/"));
        assert!(Touchy::Account.named("Stell auf GitHub den Namen um", "https://github.com/settings"));
        assert!(Touchy::Pay.named("Bestell zwei davon", "https://shop.at/checkout"));
        assert!(!Touchy::Mail.named("Fass das zusammen", "https://mail.google.com/"));
        assert!(!Touchy::Bank.named("Was steht hier?", "https://www.paypal.com/"));
    }
}
