//! Der ganze Browser-Zustand: Fenster, Tabs, Anordnung.
use pellucid_shield::Shield;
use pellucid_store::Store;
use serde_json::{Value, json};
use std::{cell::Cell, path::PathBuf, rc::Rc, sync::{Arc, atomic::Ordering}, time::{Duration, Instant}};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{BOOL, Interface, PCWSTR, Result},
};

use crate::{ai_bridge, background, brand, caption, extensions::{self, Extensions}, full, groups, icons, import_bridge, ipc::Reply, mini, open_file, overlay::Overlay, page::{self, safety}, palette, pdf, preload, private, reader, shield_bridge::Guard, single, split, trouble, turbo, ui_thread, update, view::{self, Hole, View, text}, wide, window};

/// Interne Seiten zeichnet die Oberfläche selbst, sie brauchen keine eigene WebView.
pub const START: &str = "pellucid:start";

pub struct Tab {
    pub id: u32,
    pub url: String,
    pub title: String,
    pub favicon: String,
    /// Von welcher Adresse das Symbol der Seite stammt, solange die eigene Kopie noch entsteht.
    pub icon_from: String,
    pub color: String,
    pub loading: bool,
    pub pinned: bool,
    pub audible: bool,
    pub muted: bool,
    pub back: bool,
    pub forward: bool,
    /// Welche Seite wirklich zu sehen ist und wie sicher ihre Verbindung ist. `url` kann ihr voraus sein.
    pub open: safety::Open,
    pub blocked: u32,
    pub opener: Option<u32>,
    pub view: Option<View>,
    pub guard: Rc<Guard>,
    pub last_used: Instant,
    /// View ist da, aber angehalten.
    pub napping: bool,
    /// Frische View, die noch nichts gezeichnet hat. Sie liegt neben dem Fenster, sonst blitzt sie weiß auf.
    pub veiled: bool,
    /// Zählt Adresswechsel, damit ein verspäteter Verlaufseintrag den nächsten nicht trifft.
    pub moves: u32,
    /// Warum die Seite sich nicht öffnen ließ: `{kind, code}`, sonst `null`. Solange zeichnet die Oberfläche an ihrer Stelle.
    pub error: Value,
    /// Kennung der Gruppe, 0 ohne.
    pub group: u32,
    /// Ein anderes Programm hat ihn geöffnet.
    pub outside: bool,
}

impl Tab {
    pub fn internal(&self) -> bool { self.url.starts_with("pellucid:") }
    /// Adresse zum Wiederöffnen. `url` nennt nur, was schon da ist.
    pub fn goal(&self) -> &str { self.open.goal(&self.url) }
    /// `shown`: Man sieht ihn gerade. `starting`: Die Laufzeit kommt erst noch, danach lädt er.
    pub fn json(&self, shown: bool, starting: bool) -> Value {
        let (loading, asleep) = self.rest(shown, starting);
        let safety = self.open.safety(&self.url);
        json!({
            "id": self.id, "url": self.url, "title": self.title, "favicon": self.favicon, "color": self.color,
            "loading": loading, "pinned": self.pinned, "audible": self.audible, "muted": self.muted,
            "back": self.back, "forward": self.forward, "secure": safety == "secure", "safety": safety, "blocked": self.blocked,
            "asleep": asleep, "group": self.group, "error": self.error,
        })
    }
    /// Lädt er, schläft er? Beides zugleich gibt es nicht: Wer noch keine Seite hat, aber gerade eine bekommt, lädt.
    fn rest(&self, shown: bool, starting: bool) -> (bool, bool) {
        if self.internal() { return (self.loading, false) }
        let loading = self.loading || shown && starting && self.view.is_none();
        (loading, !loading && !shown && (self.view.is_none() || self.napping))
    }
}

pub struct Browser {
    pub hwnd: HWND,
    pub dir: PathBuf,
    pub env: Option<ICoreWebView2Environment>,
    pub ui: Option<View>,
    pub overlay: Overlay,
    pub store: Arc<Store>,
    pub shield: Arc<Shield>,
    pub settings: Value,
    pub tabs: Vec<Tab>,
    pub active: u32,
    pub ai: ai_bridge::Ai,
    pub closed: Vec<groups::Closed>,
    pub groups: groups::Groups,
    pub split: split::Split,
    pub started: Instant,
    pub interrupted: bool,
    pub page: page::State,
    pub pdf: pdf::State,
    pub update: update::State,
    pub extensions: Extensions,
    pub mini: mini::Mini,
    pub palette: palette::State,
    pub preload: preload::State,
    pub turbo: turbo::State,
    pub reader: reader::State,
    pub full: full::Full,
    pub timing: bool,
    next_id: u32,
    /// Platz, den die Oberfläche braucht, in CSS-Pixeln: oben und rechts.
    pub top: f64,
    left: f64,
    right: f64,
    /// So breit liegt die KI-Spalte über der Seite, statt neben ihr. Nur in einem schmalen Fenster.
    over: f64,
    /// Unsichtbares Fenster über dem Maximieren-Knopf der Oberfläche, für die Andock-Vorschau von Windows.
    max_button: Option<caption::MaxButton>,
    max_place: Option<caption::Place>,
    /// Verlassene Tabs, die noch zu sehen sind, bis die neuen ihr erstes Bild haben. `turn` zählt die Wechsel.
    leaving: Vec<u32>,
    turn: u32,
    full_page: bool,
    /// Tab und Ausschnitt, in dem gerade das Suchfeld liegt.
    find_box: Option<(u32, Hole)>,
    /// Das Fenster ist nur wegen der Webseite im Vollbild, nicht wegen F11.
    full_for_page: bool,
    restore_placement: Option<WINDOWPLACEMENT>,
    /// Neue Tabs, bei denen noch offen ist, ob sie nach vorn kommen.
    undecided: Vec<u32>,
    /// Hält die abgelöste Laufzeit, bis ihr Prozess geendet hat, siehe `change_engine`.
    old_engine: Option<ICoreWebView2Environment>,
    /// Die Sitzung wird gleich geschrieben, siehe `save_soon`.
    saving: Cell<bool>,
}

/// Adresse oder Suche? Gibt immer eine ladbare Adresse zurück.
pub fn resolve(input: &str, search: &str) -> String {
    let t = input.trim();
    if t.is_empty() { return START.into() }
    let lower = t.to_ascii_lowercase();
    if ["http://", "https://", "file://", "pellucid:", "about:blank", "view-source:", "chrome-extension://"].iter().any(|p| lower.starts_with(p)) {
        return t.into();
    }
    // Lokale Datei oder Netzlaufwerk, etwa per Doppelklick auf eine .html.
    let start = match t.as_bytes() {
        [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic() => "file:///",
        [b'\\', b'\\', _, ..] => "file:",
        _ => "",
    };
    if !start.is_empty() {
        return format!("{start}{}", t.replace('\\', "/").replace('%', "%25").replace('#', "%23").replace('?', "%3F"));
    }
    let host = t.split(['/', '?', '#']).next().unwrap_or_default();
    let (name, port) = host.rsplit_once(':').map_or((host, None), |(n, p)| (n, Some(p)));
    let port_ok = port.is_none_or(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()));
    let is_ip = name.parse::<std::net::Ipv4Addr>().is_ok();
    let tld_ok = name.rsplit_once('.').is_some_and(|(n, tld)| {
        !n.is_empty() && !n.ends_with('.') && tld.chars().count() >= 2 && tld.chars().all(char::is_alphabetic)
    });
    let local = name.eq_ignore_ascii_case("localhost");
    if !t.contains(char::is_whitespace) && !host.contains('@') && port_ok && (is_ip || tld_ok || local) {
        return format!("{}://{t}", if is_ip || local { "http" } else { "https" });
    }
    search_url(t, search)
}

/// Wird daraus eine Adresse und keine Suche? `sure`: nur mit Protokoll, Laufwerk oder Netzpfad.
pub fn is_address(input: &str, sure: bool) -> bool {
    let (t, url) = (input.trim(), resolve(input, ""));
    !t.is_empty() && url != search_url(t, "") && (!sure || url == t || url.starts_with("file:"))
}

/// Die Startseite von Edge oder Chromium. WebView2 schickt Tabs von selbst dorthin, zeigen kann es sie nicht. Bei uns steht dort `START`.
fn own_new_tab(url: &str) -> bool {
    let url = url.to_ascii_lowercase();
    ["chrome-search://local-ntp", "edge://newtab", "edge://new-tab-page", "chrome://newtab", "chrome://new-tab-page"].iter().any(|s| url.starts_with(s))
}

pub fn search_url(text: &str, search: &str) -> String {
    let q = encode(text);
    let base = match search {
        "duckduckgo" => "https://duckduckgo.com/?q=",
        "bing" => "https://www.bing.com/search?q=",
        "brave" => "https://search.brave.com/search?q=",
        "ecosia" => "https://www.ecosia.org/search?q=",
        "startpage" => "https://www.startpage.com/do/search?q=",
        _ => "https://www.google.com/search?q=",
    };
    format!("{base}{q}")
}

/// Name einer internen Seite für den Fenstertitel, wie ihn auch ihr Tab trägt. Die Startseite braucht keinen.
fn page_name(url: &str, german: bool) -> Option<&'static str> {
    let (de, en) = match url.strip_prefix("pellucid:")?.split(['#', '?', '/']).next()? {
        "settings" => ("Einstellungen", "Settings"),
        "history" => ("Verlauf", "History"),
        "support" => ("Hilfe und Diagnose", "Help and diagnostics"),
        "performance" => ("Task-Manager", "Task manager"),
        "bookmarks" => ("Lesezeichen", "Bookmarks"),
        "downloads" => ("Downloads", "Downloads"),
        "extensions" => ("Erweiterungen", "Extensions"),
        "licenses" => ("Lizenzen", "Licenses"),
        _ => return None,
    };
    Some(if german { de } else { en })
}

/// Text für einen Adress-Parameter.
pub fn encode(text: &str) -> String {
    let mut q = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => q.push(byte as char),
            b' ' => q.push('+'),
            _ => q.push_str(&format!("%{byte:02X}")),
        }
    }
    q
}

/// Zum Datenordner läuft noch eine Laufzeit mit anderen Einstellungen, etwa mit Erweiterungen, deren letzte gerade entfernt
/// wurde. Sie geht gleich von selbst zu, so lange lohnt ein neuer Versuch.
fn refused(e: &windows::core::Error, waited: Duration) -> bool {
    e.code() == windows::Win32::Foundation::ERROR_INVALID_STATE.to_hresult() && waited < Duration::from_secs(20)
}

impl Browser {
    pub fn start(dir: PathBuf, urls: Vec<String>, started: Instant) -> Result<()> {
        _ = std::fs::create_dir_all(&dir);
        let opened = private::home().map_or_else(|| Store::open(&dir), Store::open_private);
        let store = match opened { Ok(store) => Arc::new(store), Err(e) => { trouble::no_store(None, &dir, &e); return Err(windows::core::Error::empty()) } };
        let shield = Arc::new(Shield::open(&dir));
        let session = store.session();
        let marker = dir.join("session.running");
        let interrupted = !private::on() && marker.is_file();
        if !private::on() { _ = std::fs::write(marker, b"1") }
        let place = &session["window"];
        let num = |k: &str| place[k].as_i64().map(|v| v as i32);
        let rect = match (num("x"), num("y"), num("w"), num("h")) {
            (Some(x), Some(y), Some(w), Some(h)) if w > 200 && h > 200 => Some(RECT { left: x, top: y, right: x + w, bottom: y + h }),
            _ => None,
        }.filter(window::reachable);
        let hwnd = window::create_main(rect)?;
        single::opened(hwnd);
        ui_thread::set_target(hwnd);
        unsafe { _ = ShowWindow(hwnd, if place["maximized"] == true { SW_SHOWMAXIMIZED } else { SW_SHOW }) };

        let mut b = Browser {
            hwnd, env: None, ui: None, overlay: Overlay::default(), settings: store.settings(), store, shield,
            tabs: vec![], active: 0, ai: Default::default(), closed: vec![], groups: Default::default(), split: Default::default(), next_id: 1, top: 90.0, left: 0.0, right: 0.0, over: 0.0, max_button: caption::MaxButton::create(hwnd).ok(), max_place: None, leaving: vec![], turn: 0, full_page: false, find_box: None, full_for_page: false,
            restore_placement: None, started, interrupted, extensions: Extensions::load(&dir), dir, page: Default::default(), mini: Default::default(), full: Default::default(), palette: Default::default(), pdf: Default::default(), preload: Default::default(), turbo: Default::default(), reader: Default::default(), update: Default::default(), undecided: vec![], old_engine: None, saving: Cell::new(false),
            timing: std::env::args().any(|a| a == "--timing"),
        };
        b.groups.restore_aside(&session);
        if b.settings["restore"] == true || update::restarted() {
            let groups = b.groups.restore(&session);
            let mut ids = vec![];
            for t in session["tabs"].as_array().into_iter().flatten() {
                let group = t["group"].as_u64().and_then(|i| groups.get(i as usize)).copied().unwrap_or(0);
                ids.push(b.restore_tab(t, group));
            }
            split::restore(&mut b, &ids, session["tabs"].as_array().map_or(&[], |t| t));
            let i = session["active"].as_u64().unwrap_or(0) as usize;
            b.active = b.tabs.get(i).or(b.tabs.last()).map_or(0, |t| t.id);
            groups::tidy(&mut b);
        }
        // Nach einem Absturz keine eventuell fehlerhafte Seite ungefragt neu laden.
        if urls.is_empty() && (crate::safe_mode() || interrupted && !b.tabs.is_empty()) {
            b.active = b.tabs.iter().find(|t| t.url == "pellucid:support").map(|t| t.id)
                .unwrap_or_else(|| b.add_tab("pellucid:support", None));
        }
        for url in &urls {
            b.active = b.add_tab(&resolve(url, ""), None);
            if let Some(t) = b.tabs.last_mut() { t.outside = true }
        }
        if b.tabs.is_empty() { b.active = b.add_tab(START, None) }

        let first = b.active;
        groups::show(&mut b, first);

        b.start_shield();
        // Verlauf und Lesezeichen öffnen sich nebenher. Ohne sie ginge still verloren, was dazukommt.
        let store = b.store.clone();
        background(move || if let Some(e) = store.data_error() {
            ui_thread::remote(move |b| {
                trouble::no_store(Some(b.hwnd), &b.dir, &e);
                unsafe { _ = DestroyWindow(b.hwnd) };
            });
        });
        page::start(&b);
        icons::start(&b.dir);
        mini::start(&b);
        b.mark("Fenster sichtbar");
        if let Err(e) = b.create_environment() { b.no_engine(&e); return Err(e) }
        b.mark("Laufzeit angefordert");
        ui_thread::install(b);
        Ok(())
    }

    fn create_environment(&self) -> Result<()> { self.request_environment(Instant::now()) }
    /// `since`: seit wann es versucht wird, siehe `refused`.
    fn request_environment(&self, since: Instant) -> Result<()> {
        let options = CoreWebView2EnvironmentOptions::default();
        unsafe {
            // Eigener Blocker, darum kein zweiter. Edge-Zusätze braucht hier niemand.
            options.set_enable_tracking_prevention(false);
            options.set_are_browser_extensions_enabled(self.extensions.engine);
            view::OWN_PROFILE.store(self.extensions.engine, Ordering::Relaxed);
            // Ein Prozess in Reserve: Ohne ihn startet jeder Klick auf eine andere Website erst einen neuen, und der
            // hält sein erstes Bild gut 100 ms zurück. Chrome und Edge machen es von Haus aus so, WebView2 nicht.
            // Farbraum und Videodecoder wählt WebView2 je nach Ausgabe. Ein festes Profil würde auch SDR-Seiten verändern.
            options.set_additional_browser_arguments("--disable-features=msWebOOUI,msPdfOOUI --enable-features=SpareRendererForSitePerProcess --autoplay-policy=user-gesture-required".into());
        }
        if let Some(name) = engine_language(self.settings["language"].as_str().unwrap_or("auto"), &language()) { unsafe { options.set_language(name.into()) } }
        unsafe { options.set_scheme_registrations(vec![Some(pdf::scheme())]) }
        let options: ICoreWebView2EnvironmentOptions = options.into();
        let data = wide(&self.dir.join("web").to_string_lossy());
        let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env| {
            ui_thread::later(move |b| match (hr, env) {
                (Ok(()), Some(env)) => b.environment_ready(env, since),
                (hr, _) => b.no_engine(&hr.err().unwrap_or_else(windows::core::Error::empty)),
            });
            Ok(())
        }));
        unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), PCWSTR(data.as_ptr()), &options, &handler) }
    }

    /// Mit `--timing`: hält fest, wann welcher Startabschnitt fertig war.
    pub fn mark(&self, step: &str) {
        if !self.timing { return }
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(self.dir.join("start.log")) {
            _ = writeln!(f, "{:>5} ms  {step}", self.started.elapsed().as_millis());
        }
    }

    /// Ohne WebView2 geht es nicht weiter.
    fn no_engine(&self, e: &windows::core::Error) {
        trouble::no_engine(self.hwnd, self.german(), e);
        unsafe { _ = DestroyWindow(self.hwnd) };
    }
    pub fn fatal(&self, message: &str) {
        trouble::tell(self.hwnd, message);
        unsafe { _ = DestroyWindow(self.hwnd) };
    }

    fn environment_ready(&mut self, env: ICoreWebView2Environment, since: Instant) {
        self.mark("Laufzeit bereit");
        let env2 = env.clone();
        View::create(&env, self.hwnd, true, move |b, view| match view {
            Ok(view) => {
                b.mark("Oberfläche angelegt");
                if let Err(e) = view.make_ui(&env2, "index.html", false) { return b.no_engine(&e) }
                private::engine(&view.web);
                b.watch_keys(&view, None);
                page::watch_ui(&view.web);
                page::color_scheme(b, &view.web);
                unsafe { _ = view.controller.SetZoomFactor(b.ui_zoom()) }
                b.ui = Some(view);
                b.arrange();
                // Erst jetzt steht fest, dass die Laufzeit unsere Einstellungen angenommen hat.
                extensions::engine_ready(b);
            }
            Err(e) if refused(&e, since.elapsed()) => {
                b.env = None;
                for t in b.tabs.iter_mut().filter(|t| t.view.is_none()) { t.loading = false }
                ui_thread::after(300, move |b| if b.env.is_none() && let Err(e) = b.request_environment(since) { b.no_engine(&e) });
            }
            Err(e) => b.no_engine(&e),
        });
        self.env = Some(env);
        // Die Seite des aktiven Tabs lädt gleichzeitig mit der Oberfläche.
        for t in self.visible_tabs() { self.wake(t) }
        turbo::settings_changed(self);
    }

    /// Der WebView2-Prozess ist weg und mit ihm alle Views. Tabs und Fenster bleiben, alles lädt neu.
    pub fn restart_engine(&mut self) {
        self.drop_engine();
        if let Err(e) = self.create_environment() { self.no_engine(&e) }
    }
    /// Startet die Laufzeit mit anderen Einstellungen neu. Dafür muss ihr alter Prozess erst ganz weg sein.
    pub fn change_engine(&mut self) {
        let Some(env) = self.env.clone() else { return };
        let again: fn(&mut Browser) = |b| if b.env.is_none() && b.old_engine.take().is_some() && let Err(e) = b.create_environment() { b.no_engine(&e) };
        let mut pid = 0;
        if let Some(ui) = &self.ui { unsafe { _ = ui.web.BrowserProcessId(&mut pid) } }
        let mut token = 0;
        if let Ok(env) = env.cast::<ICoreWebView2Environment5>() {
            let gone = BrowserProcessExitedEventHandler::create(Box::new(move |_, _| { ui_thread::later(again); Ok(()) }));
            unsafe { _ = env.add_BrowserProcessExited(&gone, &mut token) };
        }
        // Solange die Seiten noch da sind: Ein Auftrag der KI liefe sonst ohne ihren Zaun in den neu geladenen weiter.
        ai_bridge::end_all(self);
        page::engine_gone(self);
        self.drop_engine();
        self.old_engine = Some(env);
        // Falls die Nachricht ausbleibt. Lebt der alte Prozess noch, lehnt WebView2 die neuen Einstellungen ab.
        fn check(pid: u32, left: u32, again: fn(&mut Browser)) {
            ui_thread::after(1000, move |b| if b.old_engine.is_some() {
                if left > 0 && (turbo::runs(pid) || pid == 0 && left > 50) { check(pid, left - 1, again) } else { again(b) }
            });
        }
        check(pid, 60, again);
    }
    fn drop_engine(&mut self) {
        extensions::engine_gone(self);
        self.overlay.hide();
        self.page_fullscreen(false);
        self.env = None;
        self.ui = None;
        self.overlay = Overlay::default();
        for t in &mut self.tabs {
            t.view = None;
            t.open = Default::default();
            t.error = Value::Null;
            (t.loading, t.audible, t.napping) = (false, false, false);
        }
        mini::reset(self);
    }

    // ---- Nachrichten an die Oberfläche

    pub fn send_ui(&self, json: &str) {
        if let Some(ui) = &self.ui { ui.send(json) }
    }
    pub fn emit(&self, event: &str, data: Value) {
        self.send_ui(&json!({"event": event, "data": data}).to_string());
    }
    fn tab_json(&self, t: &Tab) -> Value { t.json(t.id == self.active || self.partner(t.id) == Some(self.active), self.env.is_none()) }
    /// Alles, was die Tab-Leiste zeigt.
    fn strip(&self) -> Value {
        json!({"tabs": self.tabs.iter().map(|t| self.tab_json(t)).collect::<Vec<_>>(), "active": self.active, "groups": self.groups.json(), "aside": self.groups.aside_json(), "split": self.pairs_json(), "closed": self.closed.len()})
    }
    /// Tabs oder Gruppen haben sich geändert.
    pub fn changed(&self) {
        self.emit("tabs", self.strip());
        self.name_window();
        self.save_soon();
    }
    pub fn emit_tab(&self, id: u32) {
        if let Some(t) = self.tab(id) { self.emit("tab", self.tab_json(t)) }
        if id == self.active { self.name_window() }
    }
    /// Seitentitel für Taskleiste und Alt+Tab.
    fn name_window(&self) {
        let name = if !private::on() { brand::NAME.into() } else { format!("{} ({})", brand::NAME, if self.german() { "Privat" } else { "Private" }) };
        let title = match self.tab(self.active) {
            Some(t) if t.internal() => page_name(&t.url, self.german()).unwrap_or_default(),
            Some(t) => &t.title,
            None => "",
        };
        let title = if title.is_empty() { name } else { format!("{title} – {name}") };
        unsafe { _ = SetWindowTextW(self.hwnd, PCWSTR(wide(&title).as_ptr())) }
    }
    fn win_state(&self) -> Value {
        json!({"maximized": unsafe { IsZoomed(self.hwnd) }.as_bool(), "fullscreen": self.restore_placement.is_some(),
               "page_fullscreen": self.full_page, "dark": self.dark()})
    }
    pub fn dark(&self) -> bool {
        // Das private Fenster ist immer dunkel, damit man es nie verwechselt.
        if private::on() { return true }
        match self.settings["theme"].as_str() { Some("dark") => true, Some("light") => false, _ => window::dark_mode() }
    }

    pub fn german(&self) -> bool {
        match self.settings["language"].as_str() { Some("de") => true, Some("en") => false, _ => language().starts_with("de") }
    }
    pub fn minimized(&self) -> bool { unsafe { IsIconic(self.hwnd) }.as_bool() }

    // ---- Tabs

    pub fn tab(&self, id: u32) -> Option<&Tab> { self.tabs.iter().find(|t| t.id == id) }
    pub fn tab_mut(&mut self, id: u32) -> Option<&mut Tab> { self.tabs.iter_mut().find(|t| t.id == id) }
    fn index(&self, id: u32) -> Option<usize> { self.tabs.iter().position(|t| t.id == id) }

    /// Neben den Tab, aus dem er kommt, sonst ans Ende.
    fn add_tab(&mut self, url: &str, opener: Option<u32>) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let at = opener.and_then(|o| self.index(o)).map_or(self.tabs.len(), |i| {
            i + 1 + self.tabs[i + 1..].iter().take_while(|t| t.opener == opener).count()
        });
        self.tabs.insert(at, Tab {
            id, url: if own_new_tab(url) { START } else { url }.into(), title: String::new(), favicon: String::new(), icon_from: String::new(), color: String::new(), loading: false,
            pinned: false, audible: false, muted: false, back: false, forward: false, open: Default::default(), blocked: 0,
            opener, view: None, guard: Rc::default(), last_used: Instant::now(), napping: false, veiled: false, moves: 0, error: Value::Null, outside: false,
            // Ein Link bleibt in der Gruppe, aus der er kommt.
            group: opener.and_then(|o| self.tab(o)).map_or(0, |t| t.group),
        });
        // Ein Tab aus einem angehefteten gehört hinter alle Angehefteten.
        if opener.is_some() { groups::tidy(self) }
        id
    }
    /// Aufgehobener Tab ans Ende, ohne ihn zu laden. Danach räumt `groups::tidy` auf.
    pub fn restore_tab(&mut self, saved: &Value, group: u32) -> u32 {
        let id = self.add_tab(saved["url"].as_str().unwrap_or(START), None);
        if let Some(tab) = self.tab_mut(id) {
            if saved["url"] == tab.url {
                tab.title = saved["title"].as_str().unwrap_or_default().into();
                tab.favicon = icons::saved(saved);
            }
            tab.pinned = saved["pinned"] == true;
            tab.group = group;
        }
        id
    }

    /// Nur normale Links verzögern. Downloads und Fenster mit Skriptverbindung brauchen sofort eine View.
    pub fn background_link(&mut self, url: &str, opener: u32) -> u32 {
        if (url.starts_with("https://") || url.starts_with("http://")) && page::defer_link(self, url) {
            let id = self.add_tab(url, Some(opener));
            self.changed();
            return id
        }
        self.open(url, Some(opener), true)
    }

    pub fn open(&mut self, url: &str, opener: Option<u32>, background: bool) -> u32 {
        let id = self.add_tab(url, opener);
        if background { self.wake(id); self.changed() } else { self.select(id) }
        id
    }

    pub fn open_from_outside(&mut self, url: &str) {
        // Im Setup bleibt vorn, was dort gerade zu sehen ist, etwa eine Anmeldung.
        if !url.is_empty() {
            let id = self.open(&resolve(url, ""), None, self.setting_up() && !self.covered());
            if let Some(t) = self.tab_mut(id) { t.outside = true }
        }
        unsafe {
            if IsIconic(self.hwnd).as_bool() { _ = ShowWindow(self.hwnd, SW_RESTORE) }
            _ = SetForegroundWindow(self.hwnd);
        }
    }

    pub fn select(&mut self, id: u32) {
        if self.tab(id).is_none() { return }
        self.activate(id);
        self.focus_content();
    }
    /// Wie `select`, lässt aber die Tastatur, wo sie ist.
    pub fn activate(&mut self, id: u32) {
        if self.tab(id).is_none() { return }
        extensions::close_popup(self);
        let before = std::mem::replace(&mut self.active, id);
        for t in [before, id] { self.palette.used(t) }
        for i in [Some(before), Some(id), self.partner(before), self.partner(id)].into_iter().flatten() {
            if let Some(t) = self.tab_mut(i) { t.last_used = Instant::now() }
        }
        self.overlay.hide();
        groups::show(self, id);
        self.wake(id);
        // Das Vollbild gehört dem Video im alten Tab.
        if before != id && self.full_page {
            if let Some(v) = self.tab(before).and_then(|t| t.view.as_ref()) { v.eval("document.exitFullscreen()", |_, _| {}) }
            self.page_fullscreen(false);
        }
        if before != id { full::settle(self) }
        let (old, now) = (std::mem::take(&mut self.split.shown), self.visible_tabs());
        let gone: Vec<u32> = old.iter().copied().filter(|t| !now.contains(t)).collect();
        let fresh: Vec<u32> = now.iter().copied().filter(|t| !old.contains(t)).collect();
        self.split.shown = now;
        if before != id { self.hand_over(&gone, &fresh) }
        // Weckt den Tab daneben und legt den Teiler an.
        split::refresh(self);
        self.arrange();
        for t in fresh.into_iter().chain([id]) { mini::release(self, t) }
        for t in gone { ai_bridge::switched(self, t) }
        self.changed();
        // Erst wenn die alte Fläche ganz zu ist.
        ui_thread::later(move |b| page::dialogs::show(b, id));
    }

    /// Die alten Seiten bleiben stehen, bis die neuen gezeichnet haben, sonst klafft dazwischen das leere Fenster.
    fn hand_over(&mut self, gone: &[u32], fresh: &[u32]) {
        self.leave();
        self.turn += 1;
        let turn = self.turn;
        let view = |id: &u32| self.tab(*id).and_then(|t| t.view.as_ref());
        let new: Vec<&View> = fresh.iter().filter(|t| self.tab(**t).is_some_and(|t| !t.veiled)).filter_map(view).collect();
        let ready = !new.is_empty() && new.len() == fresh.len();
        // Steckt eine alte schon im Mini-Player, klafft hier nichts, was sie verdecken könnte.
        let (stay, hide): (Vec<u32>, Vec<u32>) = gone.iter().filter(|t| view(t).is_some())
            .partition(|t| ready && view(t).is_some_and(|v| v.parent() == self.hwnd) && !ai_bridge::acting(self, **t));
        if let Some(low) = stay.first().and_then(view) {
            for v in stay.iter().filter_map(view) { v.raise() }
            let done = move |b: &mut Browser| if b.turn == turn { b.leave() };
            if new.iter().all(|v| v.parent() == self.hwnd) {
                let open = Rc::new(Cell::new(new.len()));
                for v in new {
                    v.below(low);
                    let open = open.clone();
                    v.painted(false, move |b, _| { open.set(open.get().saturating_sub(1)); if open.get() == 0 { done(b) } });
                }
                ui_thread::after(150, done);
            } else {
                // Kommt erst noch aus dem Mini-Player zurück und legt sich dann selbst obenauf.
                ui_thread::after(450, done);
            }
        }
        self.leaving = stay;
        for t in hide { mini::left(self, t) }
    }
    fn leave(&mut self) {
        for id in std::mem::take(&mut self.leaving) {
            if self.visible(id) { continue }
            mini::left(self, id);
            // Die KI kann inzwischen dort angefangen haben.
            ai_bridge::switched(self, id);
        }
    }

    /// Schaut nach, ob die frische Seite schon Inhalt zeigt.
    fn look(&self, id: u32) {
        let Some(tab) = self.tab(id).filter(|t| t.veiled) else { return };
        if let Some(v) = &tab.view { v.painted(true, move |b, ok| if ok { b.unveil(id) }) }
    }
    fn unveil(&mut self, id: u32) {
        let Some(tab) = self.tab_mut(id) else { return };
        if std::mem::take(&mut tab.veiled) && self.visible(id) { self.arrange() }
    }

    pub fn close(&mut self, id: u32) {
        let Some(i) = self.index(id) else { return };
        if !pdf::may_close(self, id) { return }
        mini::forget(self, id);
        let beside = self.partner(id);
        let gone = self.tabs.remove(i);
        if !gone.internal() { groups::closing(self, &gone, i) }
        page::closing(self, id, gone.view);
        ai_bridge::closed(self, id);
        if self.tabs.is_empty() {
            self.quit();
            // Beenden kann an laufenden Downloads hängen. Dann bleibt eine Startseite.
            if self.ui.is_some() { self.open(START, None, false); }
            return;
        }
        if self.active == id {
            // Wie in Chrome: zurück zum Ausgangs-Tab, sonst zum Nachbarn.
            let next = beside.or(gone.opener).filter(|o| self.tab(*o).is_some()).unwrap_or_else(|| self.tabs[i.min(self.tabs.len() - 1)].id);
            groups::tidy(self);
            self.select(next);
        } else {
            groups::tidy(self);
            split::refresh(self);
            self.arrange();
            self.changed();
        }
    }

    /// Schließt einen Tab, der nie eine Seite gezeigt hat. Den braucht niemand zum Wiederöffnen.
    pub fn close_unused(&mut self, id: u32) {
        let n = self.closed.len();
        self.close(id);
        self.closed.truncate(n);
    }

    pub fn go(&mut self, id: u32, url: &str) {
        if !pdf::may_go(self, id, url) { return self.emit_tab(id) }
        self.wake_view(id);
        mini::release(self, id);
        self.save_soon();
        let Some(tab) = self.tab_mut(id) else { return };
        tab.url = url.into();
        tab.open.leaving();
        tab.moves += 1;
        let failed = !std::mem::take(&mut tab.error).is_null();
        if url.starts_with("pellucid:") {
            mini::forget(self, id);
            let Some(tab) = self.tab_mut(id) else { return };
            let view = tab.view.take();
            tab.open = Default::default();
            (tab.title, tab.favicon, tab.color) = Default::default();
            (tab.loading, tab.back, tab.forward, tab.audible) = (false, false, false, false);
            page::closing(self, id, view);
            if self.active == id { self.page_fullscreen(false) }
            self.arrange();
        } else if tab.view.is_some() {
            pdf::open(self, id, url);
            self.focus_tab(id);
        } else {
            self.wake(id);
        }
        if failed { self.arrange() }
        self.emit_tab(id);
    }

    pub fn wake_view(&mut self, id: u32) {
        if let Some(t) = self.tab_mut(id) { page::rouse(t) }
        pdf::roused(self, id);
    }

    /// Weckt einen schlafenden Tab oder legt seine WebView an, falls er noch keine hat.
    pub fn wake(&mut self, id: u32) {
        self.wake_view(id);
        let Some(env) = self.env.clone() else { return };
        let hwnd = self.hwnd;
        let Some(tab) = self.tab_mut(id) else { return };
        if tab.internal() || tab.view.is_some() || tab.loading { return }
        tab.loading = true;
        pdf::prepare(self, id);
        View::create(&env, hwnd, false, move |b, view| {
            let Ok(view) = view else { return b.patch(id, |t| t.loading = false) };
            let Some(url) = b.awaits_view(id) else { return };
            b.adopt(id, view);
            if let Some(t) = b.tab_mut(id) { t.veiled = true }
            // Länger als das wartet niemand vor einer leeren Fläche, ohne zu wissen, ob etwas kommt.
            ui_thread::after(1000, move |b| b.unveil(id));
            pdf::open(b, id, &url);
            if b.visible(id) { b.arrange() }
            if b.active == id { b.focus_page() }
        });
    }

    /// Adresse eines Tabs, der noch auf seine View wartet. Inzwischen kann er zu oder auf einer internen Seite sein.
    fn awaits_view(&self, id: u32) -> Option<String> {
        self.tab(id).filter(|t| t.view.is_none() && !t.internal()).map(|t| t.url.clone())
    }

    /// Verdrahtet eine frische View mit ihrem Tab.
    fn adopt(&mut self, id: u32, view: View) {
        self.mark("Webseiten-View angelegt");
        if let Err(e) = page::repost::watch(self, id, &view.web) { eprintln!("Formulare: {e}") }
        if let Err(e) = self.watch(id, &view) { eprintln!("Ereignisse: {e}") }
        self.watch_keys(&view, Some(id));
        page::attach(self, id, &view);
        full::attach(id, &view);
        extensions::attach(self, id, &view.web);
        ai_bridge::attach(self, id, &view);
        preload::attach(self, id, &view);
        reader::attach(self, id, &view);
        view.show(false);
        let mut token = 0;
        let focused = FocusChangedEventHandler::create(Box::new(move |_, _| { ui_thread::later(move |b| split::focused(b, id)); Ok(()) }));
        unsafe { _ = view.controller.add_GotFocus(&focused, &mut token) };
        if let Some(t) = self.tab_mut(id) { t.view = Some(view) }
    }

    fn watch(&self, id: u32, view: &View) -> Result<()> {
        let web = &view.web;
        let mut token = 0;
        unsafe {
            let s = web.Settings()?;
            s.SetIsStatusBarEnabled(false)?;
            page::save_forms(web, self.settings["save_passwords"] != false);
            web.add_SourceChanged(&SourceChangedEventHandler::create(Box::new(move |web, args| {
                let mut fresh = BOOL(1);
                if let Some(a) = args { a.IsNewDocument(&mut fresh)? }
                if let Some(web) = web {
                    let url = text(|p| web.Source(p));
                    ui_thread::later(move |b| b.navigated(id, url, fresh.as_bool()));
                }
                Ok(())
            })), &mut token)?;
            web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, args| {
                if page::repost::stopped(args.as_ref()) { return Ok(()) }
                let mut load = 0;
                if let Some(a) = args {
                    // „Zurück“ auf der Warnung vor einem falschen Zertifikat, wenn es davor nichts gab.
                    if own_new_tab(&text(|p| a.Uri(p))) {
                        a.SetCancel(true)?;
                        ui_thread::later(move |b| b.go(id, START));
                        return Ok(());
                    }
                    a.NavigationId(&mut load)?
                }
                ui_thread::later(move |b| b.page_says(id, |t| { t.loading = true; t.blocked = 0; t.open.started(load) }));
                Ok(())
            })), &mut token)?;
            web.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |web, args| {
                let (mut ok, mut load) = (BOOL(0), 0);
                if let Some(a) = args { a.IsSuccess(&mut ok)?; a.NavigationId(&mut load)? }
                let title = web.map(|w| text(|p| w.DocumentTitle(p))).unwrap_or_default();
                ui_thread::later(move |b| {
                    let latest = safety::ended(b, id, load);
                    b.page_says(id, |t| t.loading = false);
                    // Fertig geladen ist nicht gezeichnet. Eine leere Seite zeichnet aber nie etwas.
                    ui_thread::after(300, move |b| b.unveil(id));
                    // Fehlerseiten, Downloads und Quelltext gehören nicht in den Verlauf.
                    if ok.as_bool() && latest { b.visited(id, title) }
                });
                Ok(())
            })), &mut token)?;
            web.add_ContentLoading(&ContentLoadingEventHandler::create(Box::new(move |web, args| {
                let mut load = 0;
                if let Some(a) = args { a.NavigationId(&mut load)? }
                let url = web.map(|w| text(|p| w.Source(p))).unwrap_or_default();
                ui_thread::later(move |b| {
                    // Bleibt die Adresse gleich, kommt kein `SourceChanged`: beim Neuladen, nach „Trotzdem weiter“, bei einer Umleitung hierher zurück.
                    if safety::unannounced(b, id, load) { b.navigated(id, url, true) }
                    b.look(id)
                });
                Ok(())
            })), &mut token)?;
            if let Ok(web) = web.cast::<ICoreWebView2_2>() {
                web.add_DOMContentLoaded(&DOMContentLoadedEventHandler::create(Box::new(move |_, _| {
                    ui_thread::later(move |b| b.look(id));
                    Ok(())
                })), &mut token)?;
            }
            web.add_HistoryChanged(&HistoryChangedEventHandler::create(Box::new(move |web, _| {
                if let Some(web) = web {
                    let (mut back, mut forward) = (BOOL(0), BOOL(0));
                    _ = web.CanGoBack(&mut back);
                    _ = web.CanGoForward(&mut forward);
                    ui_thread::later(move |b| b.page_says(id, |t| (t.back, t.forward) = (back.as_bool(), forward.as_bool())));
                }
                Ok(())
            })), &mut token)?;
            web.add_DocumentTitleChanged(&DocumentTitleChangedEventHandler::create(Box::new(move |web, _| {
                if let Some(web) = web {
                    let title = text(|p| web.DocumentTitle(p));
                    ui_thread::later(move |b| b.page_says(id, |t| t.title = title));
                }
                Ok(())
            })), &mut token)?;
            web.add_ContainsFullScreenElementChanged(&ContainsFullScreenElementChangedEventHandler::create(Box::new(move |web, _| {
                let mut on = BOOL(0);
                if let Some(web) = web { _ = web.ContainsFullScreenElement(&mut on) }
                ui_thread::later(move |b| {
                    if on.as_bool() && ai_bridge::no_fullscreen(b, id) { b.leave_page_fullscreen(id) }
                    else if b.visible(id) {
                        // Das Video der anderen Seite bekommt das ganze Fenster, dafür muss sie die aktive sein.
                        if on.as_bool() && b.active != id { b.activate(id) }
                        if b.active == id { b.page_wants_fullscreen(on.as_bool()) }
                    }
                });
                Ok(())
            })), &mut token)?;
            web.add_WindowCloseRequested(&WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                ui_thread::later(move |b| b.close(id));
                Ok(())
            })), &mut token)?;
            // Neue Fenster werden immer Tabs. `window.opener` bleibt erhalten, sonst brechen Anmeldungen.
            web.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                args.SetHandled(true)?;
                let mut by_user = BOOL(0);
                args.IsUserInitiated(&mut by_user)?;
                let url = text(|p| args.Uri(p));
                if extensions::is_worker(&url) {
                    let by_user = by_user.as_bool();
                    ui_thread::later(move |b| extensions::from_worker(b, &url, by_user));
                    return Ok(());
                }
                if !by_user.as_bool() {
                    ui_thread::later(move |b| b.emit("popup.blocked", json!({"tab": id, "url": url})));
                    return Ok(());
                }
                let down = |k: VIRTUAL_KEY| GetAsyncKeyState(k.0 as i32) < 0;
                let quiet = page::in_background(down(VK_CONTROL) || down(VK_MBUTTON), down(VK_SHIFT));
                let deferral = args.GetDeferral()?;
                ui_thread::later(move |b| b.open_child(id, args, deferral, quiet));
                Ok(())
            })), &mut token)?;
        }
        Ok(())
    }

    fn open_child(&mut self, opener: u32, args: ICoreWebView2NewWindowRequestedEventArgs, deferral: ICoreWebView2Deferral, quiet: bool) {
        let Some(env) = self.env.clone() else { unsafe { _ = deferral.Complete() }; return };
        let url = text(|p| unsafe { args.Uri(p) });
        let scheme = url.split(':').next().unwrap_or_default().to_ascii_lowercase();
        if scheme == "chrome-extension" {
            // Nur eine Erweiterung selbst darf ihre Seiten öffnen, keine Webseite.
            if extensions::same_owner(self.tab(opener).map_or("", |t| &t.url), &url) { self.open(&url, Some(opener), quiet); }
            unsafe { _ = deferral.Complete() };
            return;
        }
        if !matches!(scheme.as_str(), "" | "http" | "https" | "about" | "blob" | "data" | "file" | "javascript") {
            // mailto: und Ähnliches startet ein Programm, dafür braucht es keinen leeren Tab.
            // Interne Seiten darf eine Website gar nicht öffnen.
            // Die Seite öffnet selbst, damit die Nachfrage von WebView2 ihre Herkunft kennt.
            if scheme != "pellucid" && let Some(v) = self.tab(opener).and_then(|t| t.view.as_ref()) {
                v.eval(&format!("location.href = {}", json!(url)), |_, _| {});
            }
            unsafe { _ = deferral.Complete() };
            return;
        }
        if !ai_bridge::may_open(self, opener, &url) { unsafe { _ = deferral.Complete() }; return }
        // Die Adresse kommt erst nach oben, wenn ihre Seite da ist. Bis dahin kann die öffnende Seite selbst hineinschreiben.
        let id = self.add_tab(safety::BLANK, Some(opener));
        ai_bridge::opened(self, opener, id);
        // Bei `data:` und `javascript:` bleibt das Fenster leer, und kein Ereignis beendet das Laden.
        if let Some(t) = self.tab_mut(id) { (t.loading, t.open) = (matches!(scheme.as_str(), "http" | "https" | "blob" | "file"), safety::Open::window(&url)) }
        self.changed();
        // Ob Mittelklick oder Strg im Spiel war, weiß die Seite am besten. Sie kann aber stillstehen, bis das
        // neue Fenster da ist, darum entsteht der Tab sofort und kommt erst mit der Antwort nach vorn.
        if !quiet {
            let decide = move |b: &mut Browser, answer: &str| {
                let click: Option<(bool, bool)> = serde_json::from_str(answer).unwrap_or(None);
                let Some(i) = b.undecided.iter().position(|t| *t == id) else { return };
                b.undecided.swap_remove(i);
                if b.tab(id).is_some() && !click.is_some_and(|(c, s)| page::in_background(c, s)) { b.select(id) }
            };
            self.undecided.push(id);
            page::ask_click(self, opener, &args, move |b, a| decide(b, &a));
            ui_thread::after(500, move |b| decide(b, "null"));
        }
        View::create(&env, self.hwnd, false, move |b, view| {
            // Ohne View gehört der Tab uns allein und lädt beim nächsten Ansehen selbst.
            if view.is_err() { b.patch(id, |t| { t.loading = false; t.url = t.goal().into(); t.open = Default::default() }) }
            if let Ok(view) = view && b.awaits_view(id).is_some() {
                // Erst verdrahten, dann übergeben: Danach lädt die Seite schon.
                let web = view.web.clone();
                b.adopt(id, view);
                unsafe { _ = args.SetNewWindow(&web) };
                b.arrange();
                if b.active == id { b.focus_page() }
            }
            unsafe { _ = deferral.Complete() };
        });
    }

    pub fn patch(&mut self, id: u32, change: impl FnOnce(&mut Tab)) {
        if let Some(t) = self.tab_mut(id) { change(t); self.emit_tab(id) }
    }

    /// Wie `patch`, für Meldungen der Webseite. Eine abgelegte View, die nur noch einen Download zu Ende
    /// bringt, ändert am Tab nichts mehr.
    pub fn page_says(&mut self, id: u32, change: impl FnOnce(&mut Tab)) {
        if self.tab(id).is_some_and(|t| t.view.is_some()) { self.patch(id, change) }
    }

    /// `fresh`: neues Dokument. Sonst hat die Seite nur ihre Adresse gewechselt, wie YouTube beim nächsten Video.
    fn navigated(&mut self, id: u32, url: String, fresh: bool) {
        let url = pdf::navigated(self, id, url);
        let page = |url: &str| url.split('#').next().unwrap_or_default().to_owned();
        let Some(tab) = self.tab_mut(id) else { return };
        if page(&tab.url) != page(&url) {
            tab.moves += 1;
            let moves = tab.moves;
            self.save_soon();
            let Some(tab) = self.tab(id) else { return };
            // Neue und noch ladende Dokumente trägt `NavigationCompleted` ein. Der Titel kommt meist erst nach der Adresse.
            if !fresh && !tab.loading {
                ui_thread::after(1500, move |b| {
                    let title = b.tab(id).filter(|t| t.moves == moves && !t.loading).map(|t| t.title.clone());
                    if let Some(title) = title { b.visited(id, title) }
                });
            }
        }
        safety::arrived(self, id, url, fresh);
        mini::navigated(self, id);
    }

    /// Trägt die Seite in den Verlauf ein. Ihr Titel gehört auch in die Sitzung, spätere Titelwechsel nicht: Manche Seiten blinken damit.
    pub fn visited(&self, id: u32, title: String) {
        self.save_soon();
        if private::on() { return }
        let Some(t) = self.tab(id).filter(|t| t.view.is_some() && !t.url.starts_with("view-source:")) else { return };
        let (store, url) = (self.store.clone(), t.url.clone());
        // Die Anzeige eines PDFs heißt anfangs nur „PDF“.
        let title = pdf::name(self, id).unwrap_or(title);
        background(move || store.visit(&url, &title));
    }

    // ---- Anordnung und Fenster

    pub fn arrange(&self) {
        if self.minimized() {
            if let Some(ui) = &self.ui { ui.show(false) }
            for id in self.visible_tabs() {
                if let Some(view) = self.tab(id).and_then(|t| t.view.as_ref()).filter(|v| v.parent() == self.hwnd) {
                    view.show(false);
                }
            }
            return
        }
        let c = window::client(self.hwnd);
        if c.right == 0 || c.bottom == 0 || self.turbo.covered() { return }
        if let Some(ui) = &self.ui { ui.bounds(c); ui.show(true) }
        if let Some(m) = &self.max_button { m.place(self.max_place, c.right, self.ui_scale()) }
        for id in self.visible_tabs() {
            let Some(tab) = self.tab(id) else { continue };
            let Some(view) = &tab.view else { continue };
            if !tab.error.is_null() { view.show(false); continue }
            if tab.veiled {
                // Gleich groß, aber links neben dem Fenster: Die Seite rechnet und zeichnet, zu sehen ist sie nicht.
                let r = self.area_of(id);
                view.bounds(RECT { left: r.left - r.right, right: 0, ..r });
            } else {
                self.place(id, view);
            }
            view.show(true);
        }
        self.place_handle();
    }
    /// Legt eine Webseite an ihren Platz, ohne sie zu zeigen.
    pub fn place(&self, id: u32, view: &View) {
        // Im Mini-Player bestimmt der die Größe.
        if view.parent() != self.hwnd { return }
        view.hole(self.find_box.filter(|f| f.0 == id).map(|f| f.1));
        let r = self.area_of(id);
        view.bounds(r);
        // Was die KI-Spalte verdeckt, liegt in der Seite frei. Ihre Breite bleibt, sonst bräche sie auf ein paar Pixel um.
        let free = window::client(self.hwnd).right - (self.over * window::scale(self.hwnd)).round() as i32;
        view.cover(if self.page_full() { 0 } else { (r.right - free).max(0) });
    }
    /// Platz für Webseiten in der Fensterfläche.
    pub fn page_area(&self) -> RECT {
        let (c, s) = (window::client(self.hwnd), window::scale(self.hwnd));
        if let Some((w, h)) = full::ahead(self) { return RECT { left: 0, top: (self.top * s).round() as i32, right: w, bottom: (self.top * s).round() as i32 + h } }
        if self.full_page { return c }
        RECT { left: (self.left * s).round() as i32, top: (self.top * s).round() as i32, right: c.right - (self.right * s).round() as i32, bottom: c.bottom }
    }

    pub fn window_changed(&mut self) {
        extensions::close_popup(self);
        self.overlay.hide();
        split::refresh(self);
        self.arrange();
        if self.minimized() { mini::main_left(self) } else if window::is_active(self.hwnd) { mini::main_back(self) }
        self.emit("win", self.win_state());
        self.save_soon();
    }
    pub fn window_moved(&mut self) {
        extensions::close_popup(self);
        self.overlay.hide();
        self.save_soon();
        let pages = self.visible_tabs();
        for v in self.ui.iter().chain(pages.iter().filter_map(|t| self.tab(*t)?.view.as_ref())) { unsafe { _ = v.controller.NotifyParentWindowPositionChanged() } }
    }
    pub fn window_active(&mut self, active: bool) {
        if active { turbo::back(self); mini::main_back(self) } else { self.overlay.hide(); full::settle(self); mini::main_left(self) }
        self.emit("focus", json!(active));
    }
    /// Ein privates Fenster hat ein Lesezeichen gesetzt oder gelöscht.
    pub fn bookmarks_changed(&self) {
        let store = self.store.clone();
        background(move || {
            store.refresh();
            ui_thread::remote(|b| b.emit("bookmarks", Value::Null));
        });
    }
    pub fn theme_changed(&mut self) {
        let dark = self.dark();
        window::apply_glass(self.hwnd, dark, false);
        self.overlay.theme(dark);
        self.emit("win", self.win_state());
    }
    /// Die Leisten und Menüs haben ihren eigenen Zoom, unabhängig vom Zoom der Website.
    pub fn ui_zoom(&self) -> f64 { self.settings["ui_zoom"].as_f64().unwrap_or(100.0) / 100.0 }
    pub fn ui_scale(&self) -> f64 { window::scale(self.hwnd) * self.ui_zoom() }

    pub fn settings_changed(&mut self, all: Value) {
        self.switch_shield(all["shield"] == true);
        let resize = self.settings["ui_zoom"] != all["ui_zoom"];
        self.settings = all;
        if resize && let Some(view) = &self.ui { unsafe { _ = view.controller.SetZoomFactor(self.ui_zoom()) } }
        self.overlay.preferences(&self.settings);
        page::settings_changed(self);
        mini::settings_changed(self);
        preload::settings_changed(self);
        turbo::settings_changed(self);
        reader::settings_changed(self);
        self.emit("settings", self.settings.clone());
        ai_bridge::settings_changed(self);
        self.theme_changed();
    }

    /// Die Seite selbst wechselt, das geht als eine Bewegung. Alles andere, was ein Vollbild beendet, schaltet direkt um.
    fn page_wants_fullscreen(&mut self, on: bool) {
        let moves = self.full_page != on && if on { self.restore_placement.is_none() } else { self.full_for_page };
        if !moves { return self.page_fullscreen(on) }
        self.full_page = false;
        if !(if on { full::enter(self) } else { full::leave(self) }) {
            self.full_page = !on;
            return self.page_fullscreen(on);
        }
        (self.full_page, self.full_for_page) = (on, true);
    }
    pub fn page_is_full(&self) -> bool { self.full_page }
    /// Hat eine Seite allein den ganzen Platz? Auf dem Weg ins Vollbild schon, bevor das Fenster so groß ist.
    pub fn page_full(&self) -> bool { self.full_page || full::ahead(self).is_some() }
    /// Liegt die Seite des aktiven Tabs im Hauptfenster? Sie kann auch fehlen oder im Mini-Player stecken.
    pub fn shows_page(&self) -> bool { self.tab(self.active).is_some_and(|t| !t.veiled && t.view.as_ref().is_some_and(|v| v.parent() == self.hwnd)) }
    /// Platz der Leisten, siehe `top` und `right`.
    pub fn room(&self) -> (f64, f64, f64) { (self.top, self.left, self.right) }
    pub fn set_room(&mut self, room: (f64, f64, f64)) { (self.top, self.left, self.right) = room }

    /// Video im Vollbild. War das Fenster schon vorher mit F11 im Vollbild, bleibt es danach dabei.
    fn page_fullscreen(&mut self, on: bool) {
        if std::mem::replace(&mut self.full_page, on) == on { return }
        full::cut(self);
        if on { self.full_for_page = self.restore_placement.is_none() }
        split::refresh(self);
        if on == self.restore_placement.is_some() || !self.full_for_page {
            self.arrange();
            self.emit("win", self.win_state());
        } else {
            self.fullscreen(on);
        }
    }
    pub fn toggle_max(&self) {
        unsafe { _ = ShowWindow(self.hwnd, if IsZoomed(self.hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }) }
    }
    /// Holt die Oberfläche zurück, wenn eine Seite alles verdeckt.
    pub fn leave_page_fullscreen(&mut self, id: u32) {
        if let Some(v) = self.tab(id).and_then(|t| t.view.as_ref()) { v.eval("document.fullscreenElement && document.exitFullscreen()", |_, _| {}) }
        if self.active == id { self.page_fullscreen(false) }
    }
    /// F11. Was der Nutzer selbst wählt, macht das Ende eines Videos nicht rückgängig.
    fn toggle_fullscreen(&mut self) {
        full::settle(self);
        self.full_for_page = false;
        self.fullscreen(self.restore_placement.is_none());
    }

    pub fn fullscreen(&mut self, on: bool) {
        if on == self.restore_placement.is_some() { return }
        unsafe {
            let style = GetWindowLongW(self.hwnd, GWL_STYLE) as u32;
            if on {
                let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                _ = GetWindowPlacement(self.hwnd, &mut place);
                self.restore_placement = Some(place);
                let m = window::monitor(self.hwnd);
                SetWindowLongW(self.hwnd, GWL_STYLE, (style & !WS_OVERLAPPEDWINDOW.0) as i32);
                _ = SetWindowPos(self.hwnd, Some(HWND_TOP), m.left, m.top, m.right - m.left, m.bottom - m.top, SWP_FRAMECHANGED);
            } else if let Some(place) = self.restore_placement.take() {
                SetWindowLongW(self.hwnd, GWL_STYLE, (style | WS_OVERLAPPEDWINDOW.0 & !WS_SYSMENU.0) as i32);
                _ = SetWindowPlacement(self.hwnd, &place);
                _ = SetWindowPos(self.hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
            }
        }
        self.arrange();
        self.emit("win", self.win_state());
    }

    fn session(&self) -> Value {
        let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        unsafe { _ = GetWindowPlacement(self.hwnd, &mut place) };
        let place = self.restore_placement.unwrap_or(place);
        let r = place.rcNormalPosition;
        // Minimiert steht nur im Merker, ob das Fenster davor maximiert war.
        let maximized = place.showCmd == SW_SHOWMAXIMIZED.0 as u32 || place.showCmd == SW_SHOWMINIMIZED.0 as u32 && place.flags.contains(WPF_RESTORETOMAXIMIZED);
        let mut tabs: Vec<_> = self.tabs.iter().map(|t| {
            let mut tab = groups::record(t);
            if let Some(i) = self.groups.place(t.group) { tab["group"] = json!(i) }
            tab
        }).collect();
        split::mark(self, &self.tabs.iter().map(|t| t.id).collect::<Vec<_>>(), &mut tabs);
        json!({
            "tabs": tabs, "active": self.index(self.active).unwrap_or(0), "groups": self.groups.session(), "aside": self.groups.session_aside(),
            "window": {"x": r.left, "y": r.top, "w": r.right - r.left, "h": r.bottom - r.top, "maximized": maximized},
        })
    }

    /// Hält die Sitzung auf der Platte aktuell, für Absturz und Stromausfall. Höchstens alle zwei Sekunden und nur,
    /// wenn sich etwas geändert hat. Ohne Tabs ist der Browser gerade am Beenden und hat schon gespeichert.
    pub fn save_soon(&self) {
        if self.saving.replace(true) { return }
        ui_thread::after(2000, |b| {
            b.saving.set(false);
            if b.tabs.is_empty() || !b.store.keep_session(b.session()) { return }
            let store = b.store.clone();
            background(move || store.write_session());
        });
    }

    /// Etwa, wenn Windows herunterfährt oder abmeldet. Danach darf der Prozess jederzeit weg sein.
    pub fn save_now(&self) {
        if !self.tabs.is_empty() { self.store.save_session(&self.session()) }
    }

    pub fn clean_exit(&self) {
        if !private::on() { _ = std::fs::remove_file(self.dir.join("session.running")); }
    }

    pub fn quit(&mut self) {
        if !pdf::may_quit(self) || !page::may_quit(self) || update::before_quit(self) { return }
        // Nach einem Update bleibt dieser Prozess noch kurz. Er darf dann nichts mehr tun, auch nicht in der Datenbank.
        ai_bridge::end_all(self);
        import_bridge::cancel();
        self.store.save_session(&self.session());
        self.clean_exit();
        self.tabs.clear();
        self.pdf = Default::default();
        extensions::engine_gone(self);
        self.mini = Default::default();
        self.preload = Default::default();
        self.ui = None;
        self.overlay = Overlay::default();
        unsafe { _ = DestroyWindow(self.hwnd) };
    }

    pub fn focus_page(&self) { self.focus_tab(self.active) }
    fn focus_tab(&self, id: u32) {
        let Some(v) = self.tab(id).filter(|t| t.error.is_null()).and_then(|t| t.view.as_ref()) else { return };
        if v.parent() == self.hwnd { v.focus() } else { self.mini.focus_later() }
    }
    /// Tastatur in die Leiste oder in die Webseite.
    pub fn focus(&self, bar: bool) {
        if bar || self.tab(self.active).is_none_or(|t| t.view.is_none() || !t.error.is_null()) {
            if let Some(ui) = &self.ui { ui.focus() }
        } else {
            self.focus_page();
        }
    }
    /// Auf der Startseite tippt man eine Adresse, in Verlauf oder Einstellungen will man lesen.
    fn focus_content(&self) {
        match self.tab(self.active) {
            Some(t) if t.url == START => self.focus_address(),
            Some(t) if t.internal() => { if let Some(ui) = &self.ui { ui.focus() } self.emit("focus.page", Value::Null) }
            _ => self.focus_page(),
        }
    }
    pub fn focus_address(&self) {
        if let Some(ui) = &self.ui { ui.focus() }
        self.emit("focus.address", Value::Null);
    }

    // ---- Tastatur

    /// `tab`: Die View zeigt eine Webseite, nicht die Oberfläche.
    pub fn watch_keys(&self, view: &View, tab: Option<u32>) {
        // Wann die Seite Strg+K zuletzt bekommen hat.
        let passed = Cell::new(None::<Instant>);
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            unsafe {
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP;
                args.KeyEventKind(&mut kind)?;
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN { return Ok(()) }
                let mut key = 0;
                args.VirtualKey(&mut key)?;
                let down = |k: VIRTUAL_KEY| GetKeyState(k.0 as i32) < 0;
                if let Some(name) = shortcut(key as u16, down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU)) {
                    if name == "palette" {
                        let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                        args.PhysicalKeyStatus(&mut status)?;
                        // Gehalten soll sie nicht auf und zu flattern.
                        if status.WasKeyDown.as_bool() { return if tab.is_none() { args.SetHandled(true) } else { Ok(()) } }
                        let at = Instant::now();
                        ui_thread::later(move |b| palette::pressed(b, at));
                        // Beim ersten Mal gehört Strg+K der Webseite, beim zweiten kurz darauf immer uns.
                        if let Some(tab) = tab && !down(VK_SHIFT) && !passed.take().is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
                            passed.set(Some(at));
                            ui_thread::later(move |b| palette::ask_page(b, tab));
                            return Ok(());
                        }
                    }
                    args.SetHandled(true)?;
                    if name == "private" {
                        let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                        args.PhysicalKeyStatus(&mut status)?;
                        // Gehalten soll nicht ein Fenster nach dem anderen aufgehen.
                        if status.WasKeyDown.as_bool() { return Ok(()) }
                    }
                    let name = if name == "palette" && tab.is_some() { "palette.page" } else { name };
                    ui_thread::later(move |b| b.shortcut(name));
                }
            }
            Ok(())
        }));
        let mut token = 0;
        unsafe { _ = view.controller.add_AcceleratorKeyPressed(&handler, &mut token) };
    }

    fn setting_up(&self) -> bool { self.settings["setup_done"] != true }
    /// Liegt die Oberfläche über der ganzen Seite?
    fn covered(&self) -> bool { self.top * window::scale(self.hwnd) >= f64::from(window::client(self.hwnd).bottom - 2) }

    pub fn shortcut(&mut self, name: &'static str) {
        // Hinter dem Setup sieht niemand, was in den Tabs passiert. Tritt es für eine Website zur Seite,
        // gelten nur Kürzel für diese Website.
        let here = matches!(name, "close" | "page.zoom_in" | "page.zoom_out" | "page.zoom_reset") || name.starts_with("nav.");
        if self.setting_up() && name != "fullscreen" && (self.covered() || !here) { return }
        extensions::close_popup(self);
        if name.starts_with("palette") { return palette::toggle(self, name == "palette.page") }
        self.overlay.hide();
        // Eingeklappte Gruppen überspringt die Tastatur.
        let seen: Vec<u32> = self.tabs.iter().filter(|t| t.id == self.active || !self.groups.collapsed(t.group)).map(|t| t.id).collect();
        let (i, n) = (seen.iter().position(|t| *t == self.active).unwrap_or(0), seen.len().max(1));
        let pick = |b: &mut Browser, i: usize| if let Some(id) = seen.get(i) { b.select(*id) };
        match name {
            "new" => { self.open(START, None, false); }
            "close" => self.close(self.active),
            "reopen" => groups::reopen(self, None),
            "next" => pick(self, (i + 1) % n),
            "previous" => pick(self, (i + n - 1) % n),
            "last" => pick(self, n - 1),
            "open_file" => open_file::ask(self, None),
            "address" => self.focus_address(),
            "private" => private::open(self, None),
            "fullscreen" => self.toggle_fullscreen(),
            "window_menu" => caption::ask_menu(self.hwnd),
            "window_close" => unsafe { _ = PostMessageW(Some(self.hwnd), WM_CLOSE, Default::default(), Default::default()) },
            _ => if let Some(d) = name.strip_prefix("tab") {
                if let Ok(d) = d.parse::<usize>() { pick(self, d - 1) }
            } else if let Some(cmd) = name.strip_prefix("nav.") {
                self.navigate_command(self.active, cmd, false);
            } else if name.starts_with("page.") {
                page::shortcut(self, name);
            } else {
                // Alles Übrige (Suchen, Lesezeichen, Verlauf, Downloads, Assistent) regelt die Oberfläche.
                // Für ihre Eingabefelder braucht sie die Tastatur, die sonst bei der Webseite bliebe.
                if matches!(name, "assistant" | "find" | "beside" | "group") && let Some(ui) = &self.ui { ui.focus() }
                self.emit("shortcut", json!(name));
            }
        }
    }

    /// Suchleiste, verlangt aus einer eigenen Anzeige im Tab.
    pub fn command_find(&mut self) { self.shortcut("find") }

    fn navigate_command(&mut self, id: u32, cmd: &str, auto: bool) {
        if matches!(cmd, "reload" | "hard") {
            page::dialogs::forgive(self, id);
            if pdf::reload(self, id) { return }
            return page::repost::reload(self, id, cmd == "hard", auto);
        }
        let Some(tab) = self.tab(id) else { return };
        let Some(view) = &tab.view else { return };
        unsafe {
            _ = match cmd {
                "back" => view.web.GoBack(),
                "forward" => view.web.GoForward(),
                _ => view.web.Stop(),
            };
        }
    }

    // ---- Befehle: app, tab, nav, win, layout, overlay

    pub fn command(&mut self, cmd: &str, args: &Value, reply: Reply) {
        let id = args["id"].as_u64().map_or(self.active, |v| v as u32);
        match cmd {
            "app.boot" => {
                self.mark("Oberfläche geladen");
                // Nach einem Wechsel der Sprache lädt sie neu.
                self.name_window();
                // Wer gerade einen Tab an den Rand zog, hat ihn nicht mehr in der Hand.
                if split::drop_preview(self) { self.arrange() }
                ai_bridge::end_all(self);
                let mut all = self.strip();
                for (key, value) in [("brand", json!(brand::NAME)), ("version", json!(brand::VERSION)), ("language", json!(language())), ("settings", self.settings.clone()),
                    ("win", self.win_state()), ("extensions", extensions::json(self)), ("blocked_total", json!(self.store.blocked_total())), ("private", json!(private::on()))] { all[key] = value }
                return reply.send(Ok(all));
            }
            // Oberfläche hat ihr erstes Bild gezeichnet.
            "app.painted" => {
                self.mark("Erstes Bild");
                if self.tab(self.active).is_some_and(Tab::internal) { self.focus_content() }
                if let Some(env) = self.env.clone() { self.overlay.prepare(&env, self.hwnd) }
                private::painted(self);
                self.name_window();
                if !private::on() { update::painted(self) }
            }
            "app.focus" => self.focus(args["to"] == "bar"),
            "app.open_file" => open_file::ask(self, None),
            "app.quit" => self.quit(),
            "app.private" => private::open(self, None),
            "app.is_default" | "app.default_browser" | "tab.mute" => return page::command(self, cmd, args, reply),
            "tab.new" => {
                let url = args["url"].as_str().map_or(START.into(), |u| resolve(u, self.settings["search"].as_str().unwrap_or("")));
                let id = self.open(&url, None, args["background"] == true);
                return reply.send(Ok(json!(id)));
            }
            "tab.select" => self.select(id),
            "tab.focus" => self.focus_page(),
            "tab.close" => self.close(id),
            "tab.closed" => return reply.send(Ok(groups::closed(self))),
            "tab.reopen" if args["closed"].is_u64() => groups::reopen_entry(self, args["closed"].as_u64().unwrap_or(0) as u32),
            "tab.reopen" => groups::reopen(self, args["group"].as_u64().map(|v| v as u32)),
            "tab.move" => if self.tab(id).is_some() {
                let index = args["index"].as_u64().unwrap_or(0) as usize;
                let ids = split::whole(self, &[id]);
                let group = args["group"].as_u64().map_or_else(|| groups::group_at(self, &ids, index), |g| g as u32);
                for id in &ids { if let Some(t) = self.tab_mut(*id) { t.group = group } }
                groups::shift(self, &ids, index);
                self.changed();
            },
            "tab.pin" => if let Some(t) = self.tab_mut(id) {
                (t.pinned, t.group) = (args["on"] == true, 0);
                let pins = self.tabs.iter().filter(|t| t.pinned && t.id != id).count();
                groups::shift(self, &[id], pins);
                self.changed();
            },
            "tab.duplicate" => if let Some(url) = self.tab(id).map(|t| t.goal().to_owned()) { self.open(&url, Some(id), false); },
            "nav.go" => {
                let (words, engine) = (args["text"].as_str().unwrap_or_default(), self.settings["search"].as_str().unwrap_or(""));
                let url = if args["search"] == true { search_url(words, engine) } else { resolve(words, engine) };
                self.overlay.hide();
                self.go(id, &url);
            }
            "win.min" => unsafe { _ = ShowWindow(self.hwnd, SW_MINIMIZE) },
            "win.max" => self.toggle_max(),
            "win.menu" => {
                let mut at = Default::default();
                if unsafe { GetCursorPos(&mut at) }.is_err() { at = window::to_screen(self.hwnd, at) }
                page::menu::caption(self, at)
            }
            "win.close" => self.quit(),
            "win.resize_top" => window::resize_top(self.hwnd, args["corner"] == true),
            "win.fullscreen" => self.toggle_fullscreen(),
            "layout.set" => {
                // Intern bleiben diese Abstände in Windows-DIPs, auch für Vollbild und Downloads.
                let zoom = self.ui_zoom();
                if let Some(top) = args["top"].as_f64() { self.top = top * zoom }
                if let Some(left) = args["left"].as_f64() { self.left = left * zoom }
                if let Some(right) = args["right"].as_f64() { self.right = right * zoom }
                if let Some(over) = args["over"].as_f64() { self.over = over * zoom }
                if let Some(max) = args.get("max") { self.max_place = caption::Place::read(max) }
                split::refresh(self);
                self.arrange();
            }
            // Platz für das Suchfeld, das die Oberfläche über eine Seite zeichnet. Ohne `w` ist er wieder zu.
            "layout.find" => {
                let s = self.ui_scale();
                let px = |k: &str| args[k].as_f64().map(|v| (v.clamp(0.0, 4000.0) * s).round() as i32);
                self.find_box = px("w").zip(px("h")).map(|(w, h)| (args["tab"].as_u64().unwrap_or(0) as u32, Hole { w, h, top: px("top").unwrap_or(0), right: px("right").unwrap_or(0), round: px("round").unwrap_or(0) }));
                for t in &self.tabs { if let Some(v) = &t.view && v.parent() == self.hwnd { v.hole(self.find_box.filter(|f| f.0 == t.id).map(|f| f.1)) } }
            }
            "overlay.ready" => {
                self.overlay.loaded();
                self.emit("overlay.ready", Value::Null);
            }
            "overlay.warm" => self.overlay.warm(self.hwnd, args),
            "overlay.warmed" => self.overlay.warmed(),
            "overlay.show" => self.overlay.show(args.clone()),
            "overlay.place" => self.overlay.place(self.hwnd, args),
            // Esc meldet sich doppelt, von der Fläche und als Taste. Das zweite Mal gilt nicht der nächsten Fläche.
            "overlay.hide" => if args["nr"].is_null() || self.overlay.is_nr(&args["nr"]) { self.overlay.hide() },
            // Nachricht der einen vertrauenswürdigen Fläche an die andere.
            "overlay.post" => self.overlay.send(&json!({"event": "overlay.post", "data": args}).to_string()),
            // Das Rechtsklickmenü hat Rust geöffnet, seine Antwort bleibt hier.
            "overlay.pick" => if !page::menu::pick(self, args) { self.emit("overlay.pick", args.clone()) },
            "overlay.seen" => page::menu::seen_now(self),
            _ => match cmd.strip_prefix("nav.") {
                Some(nav) => { self.wake_view(id); self.navigate_command(id, nav, args["auto"] == true) }
                None => return reply.send(Err(format!("{cmd} gibt es nicht"))),
            },
        }
        reply.ok();
    }
}

/// Sprache für die Texte von WebView2 und für `Accept-Language`. Passt die von Windows schon, bleibt sie samt ihrem Land:
/// `de-AT` sagt einer Website mehr als `de`.
fn engine_language(chosen: &str, windows: &str) -> Option<&'static str> {
    let name = match chosen { "de" => "de", "en" => "en-US", _ => return None };
    (windows.split('-').next() != Some(chosen)).then_some(name)
}
pub fn language() -> String {
    let mut buffer = [0u16; 85];
    let n = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut buffer) } as usize;
    String::from_utf16_lossy(&buffer[..n.saturating_sub(1)])
}

fn shortcut(key: u16, ctrl: bool, shift: bool, alt: bool) -> Option<&'static str> {
    const TABS: [&str; 8] = ["tab1", "tab2", "tab3", "tab4", "tab5", "tab6", "tab7", "tab8"];
    Some(match (ctrl, shift, alt, VIRTUAL_KEY(key)) {
        (true, false, false, VK_T) => "new",
        (true, false, false, VK_O) => "open_file",
        (true, false, false, VK_W) | (true, false, false, VK_F4) => "close",
        (true, true, false, VK_T) => "reopen",
        (true, true, false, VK_N) => "private",
        (true, false, false, VK_TAB) | (true, false, false, VK_NEXT) => "next",
        (true, true, false, VK_TAB) | (true, false, false, VK_PRIOR) => "previous",
        (true, false, false, VK_L) | (false, false, true, VK_D) | (false, false, false, VK_F6) => "address",
        (true, false, false, VK_R) | (false, false, false, VK_F5) => "nav.reload",
        (true, true, false, VK_R) | (true, false, false, VK_F5) => "nav.hard",
        (false, false, true, VK_LEFT) => "nav.back",
        (false, false, true, VK_RIGHT) => "nav.forward",
        (false, false, false, VK_F11) => "fullscreen",
        (false, false, true, VK_SPACE) => "window_menu",
        (false, false, true, VK_F4) => "window_close",
        (true, false, false, VK_OEM_PLUS | VK_ADD) | (true, true, false, VK_OEM_PLUS) => "page.zoom_in",
        (true, false, false, VK_OEM_MINUS | VK_SUBTRACT) => "page.zoom_out",
        (true, false, false, VK_0 | VK_NUMPAD0) => "page.zoom_reset",
        (true, false, false, VK_P) => "page.print",
        (true, false, false, VK_U) => "page.source",
        (false, false, false, VK_F12) | (true, true, false, VK_I) => "page.devtools",
        (false, false, false, VK_F3) | (true, false, false, VK_G) => "page.find_next",
        (false, true, false, VK_F3) | (true, true, false, VK_G) => "page.find_previous",
        (true, false, false, VK_F) => "find",
        (true, false, false, VK_D) => "bookmark",
        (true, true, false, VK_D) => "beside",
        (true, false, false, VK_H) => "history",
        (false, true, false, VK_ESCAPE) => "performance",
        (true, false, false, VK_J) => "downloads",
        (true, _, false, VK_K) => "palette",
        (true, false, false, VK_E) => "assistant",
        (true, false, false, VK_OEM_COMMA) => "settings",
        (true, false, false, VK_9) => "last",
        (true, false, false, VIRTUAL_KEY(k @ 0x31..=0x38)) => TABS[(k - 0x31) as usize],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_start_page_of_the_engine_is_ours() {
        for url in ["chrome-search://local-ntp/local-ntp.html", "edge://newtab/", "Edge://NewTab", "chrome://new-tab-page/"] { assert!(own_new_tab(url), "{url}") }
        for url in ["https://newtab.example/", "https://a.example/?u=edge://newtab/", START, "about:blank", ""] { assert!(!own_new_tab(url), "{url}") }
    }
    #[test]
    fn a_tab_that_loads_is_not_asleep() {
        let mut t = Tab {
            id: 1, url: "https://example.org/".into(), title: String::new(), favicon: String::new(), icon_from: String::new(), color: String::new(), loading: false,
            pinned: false, audible: false, muted: false, back: false, forward: false, open: Default::default(), blocked: 0,
            opener: None, view: None, guard: Rc::default(), last_used: Instant::now(), napping: false, veiled: false, moves: 0, group: 0, error: Value::Null, outside: false,
        };
        // (lädt, schläft)
        assert_eq!(t.rest(false, false), (false, true));
        // Beim Start kommt die Laufzeit erst nach dem Fenster.
        assert_eq!((t.rest(true, true), t.rest(false, true)), ((true, false), (false, true)));
        assert_eq!(t.rest(true, false), (false, false));
        // Adresse abgeschickt, die Seite entsteht gerade.
        t.loading = true;
        assert_eq!((t.rest(true, false), t.rest(false, false)), ((true, false), (true, false)));
        (t.loading, t.url) = (false, START.into());
        assert_eq!(t.rest(true, true), (false, false));
    }
    #[test]
    fn a_leftover_engine_is_worth_another_try() {
        let error = |code: u32| windows::core::Error::from_hresult(windows::core::HRESULT(code as i32));
        let now = Duration::from_secs(1);
        assert!(refused(&error(0x8007139F), now) && !refused(&error(0x8007139F), Duration::from_secs(20)));
        // Fehlt WebView2, hilft kein Warten.
        assert!(!refused(&error(0x80070002), now));
    }
    #[test]
    fn own_pages_have_names() {
        assert_eq!((page_name("pellucid:licenses", true), page_name("pellucid:history", false)), (Some("Lizenzen"), Some("History")));
        assert_eq!((page_name(START, true), page_name("https://example.org/settings", true)), (None, None));
    }
    #[test]
    fn the_engine_keeps_the_country() {
        assert_eq!(engine_language("auto", "fr-FR"), None);
        assert_eq!(engine_language("de", "de-AT"), None);
        assert_eq!(engine_language("en", "de-AT"), Some("en-US"));
        assert_eq!(engine_language("de", ""), Some("de"));
    }
    #[test]
    fn page_shortcuts() {
        let key = |k: VIRTUAL_KEY, ctrl, shift| shortcut(k.0, ctrl, shift, false);
        assert_eq!(key(VK_ESCAPE, false, true), Some("performance"));
        assert_eq!(key(VK_OEM_PLUS, true, false), Some("page.zoom_in"));
        assert_eq!(key(VK_SUBTRACT, true, false), Some("page.zoom_out"));
        assert_eq!(key(VK_0, true, false), Some("page.zoom_reset"));
        assert_eq!(key(VK_G, true, true), Some("page.find_previous"));
        assert_eq!(key(VK_N, true, true), Some("private"));
        assert_eq!(key(VK_I, true, true), Some("page.devtools"));
        assert_eq!(key(VK_K, true, false), Some("palette"));
        assert_eq!(key(VK_K, true, true), Some("palette"));
        assert_eq!((key(VK_O, true, false), key(VK_O, false, false)), (Some("open_file"), None));
        assert_eq!(key(VK_0, false, false), None);
    }
    #[test]
    fn address_or_search() {
        assert_eq!(resolve("orf.at", "google"), "https://orf.at");
        assert_eq!(resolve("localhost:3000/x", "google"), "http://localhost:3000/x");
        assert_eq!(resolve("192.168.0.1", "google"), "http://192.168.0.1");
        assert_eq!(resolve("was ist rust", "google"), "https://www.google.com/search?q=was+ist+rust");
        assert_eq!(resolve(r"C:\Alte Seiten\a#1.html", "google"), "file:///C:/Alte Seiten/a%231.html");
        assert_eq!(resolve(r"\\nas\docs\a b.html", "google"), "file://nas/docs/a b.html");
        assert_eq!(resolve("3.14", "google"), "https://www.google.com/search?q=3.14");
        assert_eq!(resolve("a@b.at", "duckduckgo"), "https://duckduckgo.com/?q=a%40b.at");
        assert_eq!(resolve("javascript:alert(1)", "google"), "https://www.google.com/search?q=javascript%3Aalert%281%29");
    }
}
