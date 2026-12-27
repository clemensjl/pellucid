//! Abgeschickte Formulare gehen nie ungefragt ein zweites Mal hinaus: Es könnte eine Bestellung oder Zahlung sein.
//! Alles, was eine Seite neu lädt, kommt hier vorbei, auch `location.reload()` der Seite selbst, das Schild oder eine Erweiterung.
//! Nur eingebettete Rahmen nicht: Neu laden kann sie allein das Skript der Website, das könnte ebenso gut noch einmal absenden,
//! und Zahlungsanbieter tun es mit Absicht.
//! Zurück und Vor brauchen das nicht: Dabei sendet die Laufzeit nie, sie zeigt ihre Kopie oder die Fehlerseite `form`.
use std::{cell::Cell, rc::Rc, time::{Duration, Instant}};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{BOOL, Interface, Result, w};

use super::dialogs;
use crate::{browser::Browser, ui_thread};

/// Was über das nächste Neuladen eines Tabs schon feststeht.
#[derive(Default)]
pub struct Gate {
    /// Wann der Mensch Ja gesagt hat. Gilt für das eine Neuladen, das sofort folgt.
    allowed: Cell<Option<Instant>>,
    /// Kommt von selbst, etwa weil das Netz wieder da ist. Dann wird nicht gefragt, sondern gelassen.
    auto: Cell<bool>,
    /// Vom Menschen verlangt, nicht von der Seite.
    asked_for: Cell<bool>,
    /// Hier hieß es schon Nein. Die Seite selbst darf danach nicht weiter drängen.
    refused: Cell<bool>,
    /// Auch am Zwischenspeicher vorbei.
    hard: Cell<bool>,
    /// Was im Tab steht oder scheiterte, war ein abgeschicktes Formular.
    form: Cell<bool>,
}

/// Beginnt das Neuladen so lange nicht, wird nichts mehr daraus. Ein späteres muss neu fragen.
const YES: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq)]
enum Way { Go, Ask, Stop }

impl Gate {
    fn agreed(&self) -> bool { self.allowed.get().is_some_and(|at| at.elapsed() < YES) }
    /// Aus dem Neuladen wird nichts, etwa weil jemand auf der Seite bleibt.
    fn dropped(&self) { self.allowed.set(None); self.auto.set(false); self.asked_for.set(false) }
    /// Eine Navigation beginnt. `form`: Sie schickt ein Formular mit.
    fn starts(&self, reload: bool, form: bool) -> Way {
        let (allowed, auto, asked_for) = (self.agreed(), self.auto.take(), self.asked_for.take());
        if !reload || !form || allowed {
            self.allowed.set(None);
            self.form.set(form);
            self.refused.set(false);
            return Way::Go;
        }
        if auto || self.refused.get() && !asked_for { Way::Stop } else { Way::Ask }
    }
}

/// Muss vor allen anderen am Beginn einer Navigation hängen, damit sie sehen, dass daraus nichts wird.
pub fn watch(b: &mut Browser, tab: u32, web: &ICoreWebView2) -> Result<()> {
    let gate = Rc::new(Gate::default());
    b.page.gates.insert(tab, gate.clone());
    let mut token = 0;
    unsafe {
        web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_NAVIGATION_KIND_RELOAD;
            _ = args.cast::<ICoreWebView2NavigationStartingEventArgs3>().and_then(|a| a.NavigationKind(&mut kind));
            // Eine Umleitung gehört zu dem, was schon entschieden ist. Ob sie das Formular mitnimmt, ist hier nicht zu sehen.
            let mut moved = BOOL(0);
            _ = args.IsRedirected(&mut moved);
            if moved.as_bool() { return Ok(()) }
            match gate.starts(kind == COREWEBVIEW2_NAVIGATION_KIND_RELOAD, carries_form(&args)) {
                Way::Go => return Ok(()),
                Way::Ask => ui_thread::later(move |b| dialogs::resend(b, tab)),
                Way::Stop => {}
            }
            args.SetCancel(true)
        })), &mut token)
    }
}

/// Nur eine Anfrage mit Inhalt nennt dessen Art. Lässt es sich nicht lesen, gilt sie als Formular.
fn carries_form(args: &ICoreWebView2NavigationStartingEventArgs) -> bool {
    let mut has = BOOL(1);
    unsafe { _ = args.RequestHeaders().and_then(|h| h.Contains(w!("Content-Type"), &mut has)) };
    has.as_bool()
}

/// Wird nichts aus der Navigation, hat sich für den Tab nichts geändert.
pub fn stopped(args: Option<&ICoreWebView2NavigationStartingEventArgs>) -> bool {
    let mut off = BOOL(0);
    if let Some(a) = args { unsafe { _ = a.Cancel(&mut off) } }
    off.as_bool()
}

/// War das, was in diesem Tab scheiterte, ein Formular?
pub fn was_form(b: &Browser, tab: u32) -> bool { b.page.gates.get(&tab).is_some_and(|g| g.form.get()) }

/// Neu laden auf Wunsch (`auto: false`) oder von selbst.
pub fn reload(b: &Browser, tab: u32, hard: bool, auto: bool) {
    if let Some(g) = b.page.gates.get(&tab) {
        g.allowed.set(None);
        g.auto.set(auto);
        g.asked_for.set(!auto);
        g.hard.set(hard);
    }
    load(b, tab, hard);
}
/// Antwort auf die Frage.
pub fn answered(b: &Browser, tab: u32, yes: bool) {
    let Some(g) = b.page.gates.get(&tab) else { return };
    let hard = g.hard.take();
    g.allowed.set(yes.then(Instant::now));
    g.refused.set(!yes);
    if yes { load(b, tab, hard) }
}
/// Das Ja zum Senden schließt das Verlassen der Seite ein, noch einmal fragen muss sie nicht.
pub fn agreed(b: &Browser, tab: u32) -> bool { b.page.gates.get(&tab).is_some_and(|g| g.agreed()) }
pub fn dropped(b: &Browser, tab: u32) { if let Some(g) = b.page.gates.get(&tab) { g.dropped() } }
fn load(b: &Browser, tab: u32, hard: bool) {
    let Some(view) = b.tab(tab).and_then(|t| t.view.as_ref()) else { return };
    unsafe { _ = if hard { view.web.CallDevToolsProtocolMethod(w!("Page.reload"), w!("{\"ignoreCache\":true}"), None) } else { view.web.Reload() } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_never_goes_out_twice_unasked() {
        let g = Gate::default();
        assert_eq!(g.starts(false, true), Way::Go, "das erste Absenden");
        assert!(g.form.get());
        assert_eq!(g.starts(true, true), Way::Ask, "auch wenn die Seite selbst neu lädt");
        g.auto.set(true);
        assert_eq!(g.starts(true, true), Way::Stop, "von selbst nie");
        g.asked_for.set(true);
        assert_eq!(g.starts(true, true), Way::Ask);
    }
    #[test]
    fn a_yes_counts_once() {
        let g = Gate::default();
        g.allowed.set(Some(Instant::now()));
        assert_eq!(g.starts(true, true), Way::Go);
        assert_eq!(g.starts(true, true), Way::Ask);
        // Ist inzwischen eine andere Seite da, gilt das Ja nicht mehr.
        g.allowed.set(Some(Instant::now()));
        assert_eq!(g.starts(false, false), Way::Go);
        assert_eq!(g.starts(true, true), Way::Ask);
    }
    #[test]
    fn a_yes_does_not_linger() {
        let g = Gate::default();
        // „Hier bleiben“ nach dem Ja: Später lädt die Seite selbst neu.
        g.allowed.set(Some(Instant::now()));
        g.dropped();
        assert_eq!(g.starts(true, true), Way::Ask);
        // Das Neuladen begann aus einem anderen Grund nie.
        g.allowed.set(Instant::now().checked_sub(YES));
        assert!(!g.agreed());
        assert_eq!(g.starts(true, true), Way::Ask);
    }
    #[test]
    fn after_a_no_only_the_user_can_ask_again() {
        let g = Gate::default();
        g.refused.set(true);
        assert_eq!(g.starts(true, true), Way::Stop);
        g.asked_for.set(true);
        assert_eq!(g.starts(true, true), Way::Ask);
        assert_eq!(g.starts(false, false), Way::Go);
        assert_eq!(g.starts(true, true), Way::Ask, "neue Seite, neue Frage");
    }
    #[test]
    fn ordinary_pages_reload_freely() {
        let g = Gate::default();
        for auto in [false, true] { g.auto.set(auto); assert_eq!(g.starts(true, false), Way::Go) }
        assert!(!g.form.get());
    }
}
