//! Dünne Hülle um eine WebView2-Instanz.
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use std::{cell::Cell, rc::Rc, sync::atomic::{AtomicBool, Ordering}};
use windows::{
    Win32::{Foundation::{HWND, POINT, RECT}, Graphics::Gdi::*, UI::{Shell::SHCreateMemStream, WindowsAndMessaging::*}},
    core::{Interface, PCWSTR, PWSTR, Result},
};

use crate::{assets, browser::Browser, icons, private, ui_thread, wide, window};

pub struct View {
    host: HWND,
    pub controller: ICoreWebView2Controller,
    pub web: ICoreWebView2,
    /// Zuletzt gesetzt. Dieselbe Größe noch einmal zu setzen kostet beim Tabwechsel Bilder.
    at: Cell<Option<RECT>>,
    shown: Cell<Option<bool>>,
    hole: Cell<Option<Hole>>,
    /// So viel ist rechts verdeckt, in Pixeln.
    cover: Cell<i32>,
}

/// Ausschnitt oben rechts in einer Seite. Darin liegt die Oberfläche frei, die immer unter den Seiten steht.
/// Gemessen von der rechten oberen Ecke, in Pixeln.
#[derive(Clone, Copy, PartialEq)]
pub struct Hole { pub top: i32, pub right: i32, pub w: i32, pub h: i32, pub round: i32 }

impl Drop for View {
    fn drop(&mut self) {
        unsafe {
            _ = self.controller.Close();
            _ = DestroyWindow(self.host);
        }
    }
}

/// Liest eine Zeichenkette, die WebView2 selbst anlegt.
pub fn text(get: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
    let mut out = PWSTR::null();
    if get(&mut out).is_err() || out.is_null() { return String::new() }
    take_pwstr(out)
}

/// Läuft die Laufzeit mit Erweiterungen, leben Oberfläche und Overlay in einem eigenen Profil: Erweiterungen gelten je
/// Profil und sehen sie so nie. Ohne Erweiterungen bleibt es bei einem, ein zweites kostet beim Start gut 100 ms.
/// Darf nur zusammen mit `set_are_browser_extensions_enabled` gesetzt werden.
pub static OWN_PROFILE: AtomicBool = AtomicBool::new(true);
fn controller(env: &ICoreWebView2Environment, host: HWND, ui: bool, handler: &ICoreWebView2CreateCoreWebView2ControllerCompletedHandler) -> Result<()> {
    unsafe {
        let own = ui && OWN_PROFILE.load(Ordering::Relaxed);
        if !own && !private::on() { return env.CreateCoreWebView2Controller(host, handler) }
        let env: ICoreWebView2Environment10 = env.cast()?;
        let options = env.CreateCoreWebView2ControllerOptions()?;
        if own { options.SetProfileName(UI_PROFILE)? }
        options.SetIsInPrivateModeEnabled(private::on())?;
        env.CreateCoreWebView2ControllerWithOptions(host, &options, handler)
    }
}
const UI_PROFILE: PCWSTR = windows::core::w!("ui");

impl View {
    /// `transparent` für Oberfläche und Overlay, damit das Fensterglas durchscheint.
    /// `done` kommt genau einmal, auch wenn schon der Aufruf scheitert.
    pub fn create(
        env: &ICoreWebView2Environment,
        parent: HWND,
        transparent: bool,
        done: impl FnOnce(&mut Browser, Result<View>) + 'static,
    ) {
        let host = match window::create_host(parent, !transparent) {
            Ok(host) => host,
            Err(e) => return ui_thread::later(move |b| done(b, Err(e))),
        };
        let done = Rc::new(Cell::new(Some(done)));
        let failed = done.clone();
        let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, controller| {
            let view = hr.and_then(|_| {
                let controller = controller.ok_or_else(windows::core::Error::empty)?;
                let web = unsafe { controller.CoreWebView2()? };
                if transparent {
                    let c2: ICoreWebView2Controller2 = controller.cast()?;
                    unsafe { c2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 0, R: 0, G: 0, B: 0 })? };
                }
                Ok(View { host, controller, web, at: Cell::new(None), shown: Cell::new(None), hole: Cell::new(None), cover: Cell::new(0) })
            });
            if view.is_err() { unsafe { _ = DestroyWindow(host) } }
            if let Some(done) = done.take() {
                ui_thread::later(move |b| done(b, view));
            }
            Ok(())
        }));
        if let Err(e) = controller(env, host, transparent, &handler) {
            eprintln!("WebView konnte nicht angelegt werden: {e}");
            unsafe { _ = DestroyWindow(host) };
            if let Some(done) = failed.take() { ui_thread::later(move |b| done(b, Err(e))) }
        }
    }

    pub fn bounds(&self, r: RECT) {
        if self.at.replace(Some(r)) == Some(r) { return }
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        unsafe {
            _ = SetWindowPos(self.host, None, r.left, r.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            _ = self.controller.SetBounds(RECT { left: 0, top: 0, right: w, bottom: h });
        }
        if self.hole.get().is_some() || self.cover.get() > 0 { self.cut() }
    }

    pub fn hole(&self, hole: Option<Hole>) {
        if self.hole.replace(hole) != hole { self.cut() }
    }
    /// Lässt rechts einen Streifen für die Oberfläche frei, ohne die Seite schmaler zu machen.
    pub fn cover(&self, w: i32) {
        if self.cover.replace(w) != w { self.cut() }
    }
    fn cut(&self) {
        unsafe {
            let (hole, cover) = (self.hole.get(), self.cover.get());
            if hole.is_none() && cover == 0 { _ = SetWindowRgn(self.host, None, true); return }
            let c = window::client(self.host);
            let all = CreateRectRgn(0, 0, (c.right - cover).max(0), c.bottom);
            if let Some(o) = hole {
                let right = c.right - o.right;
                let out = CreateRoundRectRgn(right - o.w, o.top, right + 1, o.top + o.h + 1, 2 * o.round, 2 * o.round);
                _ = CombineRgn(Some(all), Some(all), Some(out), RGN_DIFF);
                _ = DeleteObject(out.into());
            }
            // Danach gehört die Region Windows.
            if SetWindowRgn(self.host, Some(all), true) == 0 { _ = DeleteObject(all.into()) }
        }
    }

    /// Rückt nur den Rahmen, die Seite darin rechnet noch nicht neu. Danach gehört `bounds` gerufen.
    pub fn slide(&self, r: RECT) {
        self.at.set(None);
        unsafe { _ = SetWindowPos(self.host, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE) };
        if self.hole.get().is_some() || self.cover.get() > 0 { self.cut() }
    }

    /// Ein Punkt der Seite auf dem Bildschirm. WebView2 nennt ihn in Pixeln ohne die Vergrößerung von Windows.
    pub fn on_screen(&self, at: POINT) -> POINT {
        let mut scale = 1.0;
        if let Ok(c) = self.controller.cast::<ICoreWebView2Controller3>() { unsafe { _ = c.RasterizationScale(&mut scale) } }
        let px = |v: i32| (f64::from(v) * scale).round() as i32;
        window::to_screen(self.host, POINT { x: px(at.x), y: px(at.y) })
    }
    pub fn parent(&self) -> HWND { unsafe { GetParent(self.host) }.unwrap_or_default() }
    /// Fläche in den Maßen, die sie jetzt hat, von dieser Ecke aus.
    pub fn place_in(&self, left: i32, top: i32) -> RECT {
        let c = window::client(self.host);
        RECT { left, top, right: left + c.right, bottom: top + c.bottom }
    }
    /// Zieht mitsamt der laufenden Seite in ein anderes Fenster um.
    pub fn move_to(&self, parent: HWND, on_top: bool) {
        self.hole(None);
        unsafe {
            if self.parent() != parent { _ = SetParent(self.host, Some(parent)); }
            _ = SetWindowPos(self.host, Some(if on_top { HWND_TOP } else { HWND_BOTTOM }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            _ = self.controller.NotifyParentWindowPositionChanged();
        }
    }

    pub fn show(&self, on: bool) {
        if self.shown.replace(Some(on)) == Some(on) { return }
        unsafe {
            _ = self.controller.SetIsVisible(on);
            _ = ShowWindow(self.host, if on { SW_SHOWNA } else { SW_HIDE });
        }
    }

    /// Die Seite hält sich für gezeigt, ihr Fenster bleibt verborgen. Das nächste `show` gilt danach auf jeden Fall.
    pub fn pretend(&self, on: bool) {
        self.shown.set(None);
        unsafe { _ = self.controller.SetIsVisible(on) };
    }

    /// Meldet die sichtbare Seite noch einmal als gezeigt. Erweiterungen halten den zuletzt gezeigten Tab für den aktiven.
    pub fn again(&self) {
        if self.shown.get() == Some(true) { unsafe { _ = self.controller.SetIsVisible(false); _ = self.controller.SetIsVisible(true); } }
    }
    pub fn raise(&self) {
        unsafe { _ = SetWindowPos(self.host, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    }
    /// Direkt unter diese andere View, damit sie noch zu sehen bleibt.
    pub fn below(&self, other: &View) {
        unsafe { _ = SetWindowPos(self.host, Some(other.host), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    }

    /// Meldet sich, sobald die View wieder ein Bild gezeichnet hat, bei `first` das erste mit Inhalt.
    /// Ohne Gewähr: Wechselt die Seite dabei, kommt nie etwas oder gleich `false`.
    pub fn painted(&self, first: bool, done: impl FnOnce(&mut Browser, bool) + 'static) {
        const NEXT: &str = "new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(1))))";
        const FIRST: &str = "new Promise((r) => new PerformanceObserver((l, o) => { o.disconnect(); requestAnimationFrame(() => r(1)) }).observe({ type: 'paint', buffered: true }))";
        self.promise(if first { FIRST } else { NEXT }, done);
    }

    /// Wie `eval`, wartet aber auf das Versprechen, das `js` ergibt. `false`, wenn es scheitert.
    pub fn promise(&self, js: &str, done: impl FnOnce(&mut Browser, bool) + 'static) {
        let params = serde_json::json!({"expression": js, "awaitPromise": true, "returnByValue": true});
        let (method, params) = (wide("Runtime.evaluate"), wide(&params.to_string()));
        let mut done = Some(done);
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, json| {
            let ok = hr.is_ok() && !json.contains("exceptionDetails");
            if let Some(done) = done.take() { ui_thread::later(move |b| done(b, ok)) }
            Ok(())
        }));
        unsafe { _ = self.web.CallDevToolsProtocolMethod(PCWSTR(method.as_ptr()), PCWSTR(params.as_ptr()), &handler) };
    }

    pub fn focus(&self) {
        unsafe { _ = self.controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
    }

    pub fn navigate(&self, url: &str) { self.starts(url); }
    /// `false`: Mit dieser Adresse fängt WebView2 gar nicht erst an.
    pub fn starts(&self, url: &str) -> bool {
        let url = wide(url);
        unsafe { self.web.Navigate(PCWSTR(url.as_ptr())) }.is_ok()
    }

    pub fn send(&self, json: &str) {
        let json = wide(json);
        unsafe { _ = self.web.PostWebMessageAsJson(PCWSTR(json.as_ptr())) };
    }

    /// Führt JS in der Seite aus. Ergebnis kommt als JSON-Text zurück.
    pub fn eval(&self, js: &str, done: impl FnOnce(&mut Browser, String) + 'static) {
        let js = wide(js);
        let mut done = Some(done);
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |hr, json| {
            if let Some(done) = done.take() {
                let json = if hr.is_ok() { json } else { "null".into() };
                ui_thread::later(move |b| done(b, json));
            }
            Ok(())
        }));
        unsafe { _ = self.web.ExecuteScript(PCWSTR(js.as_ptr()), &handler) };
    }

    /// Macht aus der View eine vertrauenswürdige Fläche: liefert `ui/` aus, nimmt Befehle an
    /// und lässt keine Navigation nach draußen zu.
    pub fn make_ui(&self, env: &ICoreWebView2Environment, page: &str, from_overlay: bool) -> Result<()> {
        unsafe {
            let s = self.web.Settings()?;
            s.SetAreDefaultContextMenusEnabled(false)?;
            s.SetIsStatusBarEnabled(false)?;
            s.SetIsZoomControlEnabled(false)?;
            s.SetAreDevToolsEnabled(cfg!(debug_assertions))?;
            if let Ok(s) = s.cast::<ICoreWebView2Settings3>() {
                s.SetAreBrowserAcceleratorKeysEnabled(false)?;
            }
            if let Ok(s) = s.cast::<ICoreWebView2Settings9>() {
                s.SetIsNonClientRegionSupportEnabled(true)?;
            }
            let mut token = 0;
            let filter = wide(&format!("{}*", assets::ORIGIN));
            self.web.AddWebResourceRequestedFilter(PCWSTR(filter.as_ptr()), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
            let env = env.clone();
            self.web.add_WebResourceRequested(
                &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let request = args.Request()?;
                    let uri = text(|p| request.Uri(p));
                    if icons::serve(&uri, &args, &env)? { return Ok(()) }
                    let (body, status, head) = match assets::load(&uri) {
                        Some((bytes, mime)) => (bytes, 200, format!(
                            "Content-Type: {mime}\r\nCache-Control: no-store\r\nContent-Security-Policy: default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; connect-src 'self'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'"
                        )),
                        None => (Default::default(), 404, String::new()),
                    };
                    let stream = SHCreateMemStream(Some(&body));
                    let head = wide(&head);
                    let response = env.CreateWebResourceResponse(
                        stream.as_ref(), status, windows::core::w!("OK"), PCWSTR(head.as_ptr()),
                    )?;
                    args.SetResponse(&response)
                })),
                &mut token,
            )?;
            self.web.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(|_, args| {
                    let Some(args) = args else { return Ok(()) };
                    if !text(|p| args.Uri(p)).starts_with(assets::ORIGIN) {
                        args.SetCancel(true)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            self.web.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                    if let Some(args) = args { args.SetHandled(true)?; }
                    Ok(())
                })),
                &mut token,
            )?;
            self.web.add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    if text(|p| args.Source(p)).starts_with(assets::ORIGIN) {
                        let json = text(|p| args.WebMessageAsJson(p));
                        let files = crate::open_file::dropped(&args);
                        ui_thread::later(move |b| if files.is_empty() { crate::ipc::receive(b, &json, from_overlay) } else { crate::open_file::open_dropped(b, &files) });
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        }
        self.navigate(&format!("{}{page}", assets::ORIGIN));
        Ok(())
    }
}
