//! Zwei Seiten nebeneinander. Ein Paar hängt an seinen Tabs, zu sehen ist das des aktiven Tabs, sofern das Fenster breit genug ist.
//! Den Rahmen (Teiler, Zeichen für die aktive Seite) malt die Oberfläche, siehe `ui/bar/split.js`. Dort stehen dieselben Maße.
use serde_json::{Value, json};
use std::{cell::Cell, time::{Duration, Instant}};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::ClientToScreen,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

use crate::{ai_bridge, browser::Browser, groups, ipc::Reply, mini, ui_thread, window};

/// Teiler, schmalste Seite und Rand über den Seiten, in CSS-Pixeln.
const GAP: f64 = 10.0;
const NARROW: f64 = 320.0;
const EDGE: f64 = 3.0;
/// So oft rechnen die Seiten beim Ziehen neu, der Rahmen folgt der Maus dazwischen allein. Bei jeder Bewegung neu zu rechnen ließ
/// lange Seiten auf einem ausgelasteten Rechner bis zu einer Sekunde stehen.
const PACE: Duration = Duration::from_millis(33);
/// Haben beide Seiten die letzte Breite schon gezeichnet, geht es schneller weiter. Leichte Seiten folgen so merklich dichter.
const QUICK: Duration = Duration::from_millis(15);
const HALF: f64 = 0.5;

pub struct Pair { pub left: u32, pub right: u32, share: f64 }
impl Pair {
    fn has(&self, tab: u32) -> bool { self.left == tab || self.right == tab }
    fn other(&self, tab: u32) -> u32 { if self.left == tab { self.right } else { self.left } }
}

#[derive(Default)]
pub struct Split {
    pub list: Vec<Pair>,
    /// Tabs, deren Seiten zuletzt zu sehen waren.
    pub shown: Vec<u32>,
    handle: Option<Handle>,
    /// Beim Ziehen eines Tabs an den Rand: Auf dieser Seite ist schon Platz gemacht, rechts oder links.
    preview: Option<bool>,
}

/// Breite der linken und Anfang der rechten Seite. `None`: zu schmal für zwei.
fn cut(width: i32, scale: f64, share: f64) -> Option<(i32, i32)> {
    let (gap, narrow) = ((GAP * scale).round() as i32, (NARROW * scale).round() as i32);
    let room = width - gap;
    if room < 2 * narrow { return None }
    let left = ((room as f64 * share).round() as i32).clamp(narrow, room - narrow);
    Some((left, left + gap))
}
/// Haben zwei Seiten nebeneinander Platz?
pub fn fits(b: &Browser) -> bool {
    let area = b.page_area();
    cut(area.right - area.left, window::scale(b.hwnd), HALF).is_some()
}
fn sane(share: f64) -> f64 { if share.is_finite() { share.clamp(0.05, 0.95) } else { HALF } }

impl Browser {
    pub fn pair(&self, tab: u32) -> Option<&Pair> { self.split.list.iter().find(|p| p.has(tab)) }
    pub fn partner(&self, tab: u32) -> Option<u32> { self.pair(tab).map(|p| p.other(tab)) }
    /// Tabs, deren Seiten im Hauptfenster zu sehen sind: der aktive und, wenn Platz ist, der daneben.
    pub fn visible_tabs(&self) -> Vec<u32> {
        let mut all = vec![self.active];
        let area = self.page_area();
        // Minimiert hat das Fenster keine Breite, die etwas aussagt.
        let room = self.minimized() || cut(area.right - area.left, window::scale(self.hwnd), HALF).is_some();
        if !self.page_full() && self.split.preview.is_none() && room { all.extend(self.partner(self.active)) }
        all
    }
    pub fn visible(&self, tab: u32) -> bool { tab == self.active || self.partner(tab) == Some(self.active) && self.visible_tabs().contains(&tab) }
    /// Platz dieser Seite in der Fensterfläche.
    pub fn area_of(&self, tab: u32) -> RECT {
        let (all, s) = (self.page_area(), window::scale(self.hwnd));
        if self.page_full() { return all }
        let (right, share) = match (self.split.preview.filter(|_| tab == self.active), self.pair(tab)) {
            (Some(free_right), _) => (!free_right, HALF),
            (_, Some(p)) => (p.right == tab, p.share),
            _ => return all,
        };
        let Some((left, start)) = cut(all.right - all.left, s, share) else { return all };
        let top = all.top + (EDGE * s).round() as i32;
        if right { RECT { left: all.left + start, top, ..all } } else { RECT { top, right: all.left + left, ..all } }
    }
    fn gap(&self) -> Option<RECT> {
        let [_, _] = self.visible_tabs()[..] else { return None };
        let all = self.page_area();
        let (left, right) = cut(all.right - all.left, window::scale(self.hwnd), self.pair(self.active)?.share)?;
        Some(RECT { left: all.left + left, right: all.left + right, ..all })
    }
    /// Legt den Griff über den Teiler. Gehört zu `arrange`.
    pub fn place_handle(&self) { if let Some(h) = &self.split.handle { h.place(self.gap().filter(|_| !self.minimized())) } }
    pub fn pairs_json(&self) -> Value { json!(self.split.list.iter().map(|p| json!({"left": p.left, "right": p.right, "share": p.share})).collect::<Vec<_>>()) }
}

/// Nach jeder Änderung an Breite oder Vollbild: Was keinen Platz mehr hat, geht still aus dem Bild. Ein Mini-Player geht davon nicht auf.
pub fn refresh(b: &mut Browser) {
    // Unter einem Spiel bleibt alles liegen, bis der Turbo endet.
    if b.minimized() || b.turbo.covered() { return }
    let now = b.visible_tabs();
    let old = std::mem::replace(&mut b.split.shown, now.clone());
    for tab in old.into_iter().filter(|t| !now.contains(t)) {
        if mini::holds(b, tab) { continue }
        if let Some(v) = b.tab(tab).and_then(|t| t.view.as_ref()) { v.show(false) }
        ai_bridge::switched(b, tab);
    }
    if let [_, beside] = now[..] { b.wake(beside) }
    if b.split.handle.is_none() && now.len() == 2 { b.split.handle = Handle::create(b.hwnd) }
}

/// Paare ohne ihren zweiten Tab lösen sich auf. `order`: Reihenfolge der Leiste, in der ein Paar beisammensteht.
pub fn tidy(b: &mut Browser, order: &mut Vec<u32>) {
    let mut list = std::mem::take(&mut b.split.list);
    list.retain(|p| b.tab(p.left).is_some() && b.tab(p.right).is_some());
    for p in &list {
        // Ein angehefteter Tab bleibt, wo er ist, auch wenn der andere weiter hinten steht.
        if [p.left, p.right].iter().any(|t| b.tab(*t).is_some_and(|t| t.pinned)) { continue }
        order.retain(|t| *t != p.right);
        if let Some(i) = order.iter().position(|t| *t == p.left) { order.insert(i + 1, p.right) }
    }
    b.split.list = list;
}
/// Diese Tabs samt denen, die daneben hängen. Angeheftete gehen eigene Wege.
pub fn whole(b: &Browser, tabs: &[u32]) -> Vec<u32> {
    let mut all = vec![];
    for id in tabs {
        let free = |t: &u32| b.tab(*t).is_some_and(|t| !t.pinned);
        let both = b.pair(*id).filter(|p| free(&p.left) && free(&p.right)).map_or(vec![*id], |p| vec![p.left, p.right]);
        for t in both { if !all.contains(&t) { all.push(t) } }
    }
    all
}

/// Hält in aufgehobenen Tabs fest, wer neben wem steht. `ids` sind ihre Kennungen in derselben Reihenfolge.
pub fn mark(b: &Browser, ids: &[u32], tabs: &mut [Value]) {
    for (id, tab) in ids.iter().zip(tabs) {
        if let Some(p) = b.pair(*id).filter(|p| p.left == *id) && let Some(at) = ids.iter().position(|t| *t == p.right) {
            tab["beside"] = json!({"tab": at, "share": p.share});
        }
    }
}
pub fn restore(b: &mut Browser, ids: &[u32], tabs: &[Value]) {
    for (left, tab) in ids.iter().zip(tabs) {
        let right = tab["beside"]["tab"].as_u64().and_then(|i| ids.get(i as usize));
        if let Some(right) = right.filter(|r| *r != left && b.pair(**r).is_none() && b.pair(*left).is_none()) {
            b.split.list.push(Pair { left: *left, right: *right, share: sane(tab["beside"]["share"].as_f64().unwrap_or(HALF)) });
        }
    }
}

/// Löst das Paar dieses Tabs. War es zu sehen, bleibt der aktive Tab allein stehen.
fn part(b: &mut Browser, tab: u32) {
    let Some(i) = b.split.list.iter().position(|p| p.has(tab)) else { return };
    let gone = b.split.list.remove(i);
    if !gone.has(b.active) { return }
    let other = gone.other(b.active);
    if b.split.shown.contains(&other) {
        b.split.shown.retain(|t| *t != other);
        mini::left(b, other);
        ai_bridge::switched(b, other);
    }
}

fn open(b: &mut Browser, tab: u32, beside: u32, right: bool) {
    b.split.preview = None;
    if tab == beside || b.tab(tab).is_none() { return show(b) }
    let Some((group, pinned)) = b.tab(beside).map(|t| (t.group, t.pinned)) else { return show(b) };
    part(b, tab);
    part(b, beside);
    let (l, r) = if right { (beside, tab) } else { (tab, beside) };
    b.split.list.push(Pair { left: l, right: r, share: HALF });
    if b.active != beside && b.active != tab { b.select(beside) }
    // Er zieht dorthin, wo der andere steht.
    if let Some(t) = b.tab_mut(tab).filter(|t| !t.pinned && !pinned) {
        t.group = group;
        if let Some(at) = b.tabs.iter().filter(|t| t.id != tab).position(|t| t.id == beside) { groups::shift(b, &[tab], at + usize::from(right)) }
    }
    b.select(tab);
}
/// Beendet die Probe beim Ziehen. Wahr, wenn eine lief.
pub fn drop_preview(b: &mut Browser) -> bool { b.split.preview.take().is_some() }
fn show(b: &mut Browser) {
    refresh(b);
    b.arrange();
    b.changed();
}

/// Eine Seite hat die Tastatur bekommen, meist durch einen Klick hinein: Ab jetzt gelten Adressleiste und Kürzel für sie.
pub fn focused(b: &mut Browser, tab: u32) {
    if b.active != tab && b.visible(tab) && window::is_active(b.hwnd) { b.activate(tab) }
    crate::page::dialogs::show(b, tab);
}

/// Erweiterungen halten den zuletzt gezeigten Tab für den aktiven. Stehen zwei da, gilt für sie jetzt der, in dem man gerade ist.
pub fn front(b: &Browser) {
    if b.visible_tabs().len() < 2 { return }
    if let Some(v) = b.tab(b.active).and_then(|t| t.view.as_ref()) { v.again() }
}

fn set_share(b: &mut Browser, share: f64) {
    let active = b.active;
    if let Some(p) = b.split.list.iter_mut().find(|p| p.has(active)) { p.share = sane(share) }
}
fn tell(b: &Browser, dragging: bool) { if let Some(p) = b.pair(b.active) { b.emit("split.share", json!({"left": p.left, "share": p.share, "dragging": dragging})) } }

pub fn command(b: &mut Browser, cmd: &str, args: &Value, reply: Reply) {
    let id = |k: &str| args[k].as_u64().map_or(b.active, |v| v as u32);
    let (tab, beside, right) = (id("tab"), id("beside"), args["side"] != "left");
    match cmd {
        "split.open" => open(b, tab, beside, right),
        // Klick in eine interne Seite: Die Tastatur ist schon, wo sie hingehört.
        "split.focus" => if b.active != tab && b.visible(tab) { b.activate(tab) },
        "split.close" => { part(b, tab); show(b) }
        "split.swap" => {
            if let Some(p) = b.split.list.iter_mut().find(|p| p.has(tab)) { *p = Pair { left: p.right, right: p.left, share: 1.0 - p.share } }
            groups::tidy(b);
            show(b);
        }
        "split.share" => { set_share(b, args["share"].as_f64().unwrap_or(HALF)); b.arrange(); b.changed() }
        // Zeigt `beside` auf der einen Hälfte und lässt die andere frei. Ohne `side` ist die Probe vorbei, dann ist `beside` wieder allein vorn.
        "split.preview" => {
            let side = args["side"].as_str().map(|s| s == "right");
            // Der gezogene Tab kann inzwischen zu sein. Die Probe endet trotzdem.
            if b.tab(beside).is_none() { if drop_preview(b) { show(b) } return reply.ok() }
            b.split.preview = side;
            if b.active != beside { b.activate(beside) } else { show(b) }
        }
        _ => return reply.send(Err(format!("{cmd} gibt es nicht"))),
    }
    reply.ok();
}

// ---- Teiler. Ein unsichtbares Fenster nimmt die Maus auf dem Fenster-Thread an, so folgen die Seiten ohne Umweg über die Oberfläche.

pub const HANDLE: PCWSTR = w!("PellucidDivider");
struct Handle { hwnd: HWND, at: Cell<Option<RECT>> }
impl Drop for Handle { fn drop(&mut self) { unsafe { _ = DestroyWindow(self.hwnd) } } }
impl Handle {
    fn create(parent: HWND) -> Option<Handle> {
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP, HANDLE, w!(""), WS_CHILD,
                0, 0, 0, 0, Some(parent), None, Some(GetModuleHandleW(None).ok()?.into()), None,
            ).ok()?;
            _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            Some(Handle { hwnd, at: Cell::new(None) })
        }
    }
    fn place(&self, at: Option<RECT>) {
        if self.at.replace(at) == at { return }
        unsafe {
            match at {
                Some(r) => _ = SetWindowPos(self.hwnd, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW),
                None => _ = ShowWindow(self.hwnd, SW_HIDE),
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Drag { from: i32, share: f64, room: f64 }
thread_local! {
    static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
    /// Neueste Stelle der Maus. Kommt das Fenster nicht nach, zählen die davor nicht mehr.
    static MOUSE: Cell<Option<i32>> = const { Cell::new(None) };
    /// Wann die Seiten beim Ziehen zuletzt neu gerechnet haben.
    static SIZED: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Laufende Nummer der letzten Breite beim Ziehen, und wie viele Seiten sie noch nicht gezeichnet haben.
    static BEHIND: Cell<(u32, usize)> = const { Cell::new((0, 0)) };
    static LAST_DOWN: Cell<i32> = const { Cell::new(i32::MIN / 2) };
}
fn screen_x(hwnd: HWND, lp: LPARAM) -> i32 { let mut p = POINT { x: i32::from(lp.0 as i16), y: 0 }; unsafe { _ = ClientToScreen(hwnd, &mut p) }; p.x }

fn grab(b: &mut Browser, from: i32) {
    let area = b.page_area();
    let s = window::scale(b.hwnd);
    let Some(p) = b.pair(b.active) else { return };
    let room = f64::from(area.right - area.left) - (GAP * s).round();
    // Vom Bild ausgehen: Der gemerkte Anteil kann jenseits der schmalsten Seite liegen.
    let Some((left, _)) = cut(area.right - area.left, s, p.share) else { return };
    DRAG.set(Some(Drag { from, share: f64::from(left) / room, room }));
    tell(b, true);
}
fn follow(b: &mut Browser) {
    let (Some(x), Some(d)) = (MOUSE.take(), DRAG.get()) else { return };
    set_share(b, d.share + f64::from(x - d.from) / d.room);
    tell(b, true);
    let pace = if BEHIND.get().1 == 0 { QUICK } else { PACE };
    if SIZED.get().is_none_or(|t| t.elapsed() >= pace) { return settle(b) }
    for id in b.visible_tabs() {
        let Some(view) = b.tab(id).filter(|t| !t.veiled).and_then(|t| t.view.as_ref()) else { continue };
        if view.parent() == b.hwnd { view.slide(b.area_of(id)) }
    }
    b.place_handle();
    // Bleibt die Maus jetzt stehen, bekommen die Seiten trotzdem ihre Größe.
    if let Some(h) = &b.split.handle { unsafe { SetTimer(Some(h.hwnd), 1, PACE.as_millis() as u32, None) }; }
}
fn settle(b: &mut Browser) {
    b.arrange();
    SIZED.set(Some(Instant::now()));
    if DRAG.get().is_none() { return }
    let views: Vec<_> = b.visible_tabs().into_iter().filter_map(|t| b.tab(t)?.view.as_ref()).collect();
    let turn = BEHIND.get().0.wrapping_add(1);
    BEHIND.set((turn, views.len()));
    for v in views {
        v.painted(false, move |_, _| { let (now, open) = BEHIND.get(); if now == turn { BEHIND.set((now, open.saturating_sub(1))) } });
    }
}
fn let_go(b: &mut Browser, share: Option<f64>) {
    if DRAG.take().is_none() && share.is_none() { return }
    MOUSE.set(None);
    if let Some(share) = share { set_share(b, share) }
    settle(b);
    tell(b, false);
    b.changed();
    b.focus(false);
}

pub unsafe extern "system" fn handle_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_SETCURSOR => { _ = LoadCursorW(None, IDC_SIZEWE).map(|c| SetCursor(Some(c))); return LRESULT(1) }
            WM_LBUTTONDOWN => {
                let now = GetMessageTime();
                let twice = now.wrapping_sub(LAST_DOWN.replace(now)) as u32 <= GetDoubleClickTime();
                if twice {
                    LAST_DOWN.set(i32::MIN / 2);
                    ui_thread::later(|b| let_go(b, Some(HALF)));
                } else {
                    let x = screen_x(hwnd, lp);
                    SetCapture(hwnd);
                    // Damit Esc hier ankommt.
                    _ = SetFocus(Some(hwnd));
                    ui_thread::later(move |b| grab(b, x));
                }
            }
            WM_MOUSEMOVE if GetCapture() == hwnd => if MOUSE.replace(Some(screen_x(hwnd, lp))).is_none() { ui_thread::later(follow) },
            WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize => {
                if let Some(d) = DRAG.get() { ui_thread::later(move |b| let_go(b, Some(d.share))) }
                _ = ReleaseCapture();
            }
            WM_TIMER => { _ = KillTimer(Some(hwnd), 1); ui_thread::later(settle) }
            WM_LBUTTONUP => _ = ReleaseCapture(),
            WM_CAPTURECHANGED => ui_thread::later(|b| { follow(b); let_go(b, None) }),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_sides_keep_their_minimum() {
        assert_eq!(cut(1010, 1.0, 0.5), Some((500, 510)));
        assert_eq!(cut(1010, 1.0, 0.05), Some((320, 330)));
        assert_eq!(cut(1010, 1.0, 0.95), Some((680, 690)));
        assert_eq!(cut(649, 1.0, 0.5), None);
        assert_eq!(cut(650, 1.0, 0.9), Some((320, 330)));
        assert_eq!(cut(1299, 2.0, 0.5), None);
        assert_eq!(cut(0, 1.0, 0.5), None);
        assert_eq!((sane(f64::NAN), sane(-3.0), sane(0.4)), (0.5, 0.05, 0.4));
    }
}
