//! Alles, was den Browser-Zustand anfasst, läuft als Auftrag auf dem Fenster-Thread.
//! WebView2-Ereignisse und Fensternachrichten greifen nie direkt zu, sie stellen Aufträge ein.
//! So kann kein Ereignis mitten in eine andere Änderung hineinfunken.
use std::{
    cell::RefCell,
    collections::VecDeque,
    sync::{Mutex, atomic::{AtomicIsize, Ordering}},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer, WM_APP},
};

use crate::browser::Browser;

pub const WM_RUN: u32 = WM_APP + 1;
/// Ein privates Fenster hat Lesezeichen geändert.
pub const WM_BOOKMARKS: u32 = WM_APP + 2;

type Local = Box<dyn FnOnce(&mut Browser)>;
type Remote = Box<dyn FnOnce(&mut Browser) + Send>;

static TARGET: AtomicIsize = AtomicIsize::new(0);
static REMOTE: Mutex<Vec<Remote>> = Mutex::new(Vec::new());
thread_local! {
    static QUEUE: RefCell<VecDeque<Local>> = const { RefCell::new(VecDeque::new()) };
    static TIMERS: RefCell<Vec<(usize, Local)>> = const { RefCell::new(Vec::new()) };
    static BROWSER: RefCell<Option<Browser>> = const { RefCell::new(None) };
}

pub fn set_target(hwnd: HWND) {
    TARGET.store(hwnd.0 as isize, Ordering::Release);
}

fn wake() {
    let target = TARGET.load(Ordering::Acquire);
    if target != 0 {
        unsafe { _ = PostMessageW(Some(HWND(target as _)), WM_RUN, WPARAM(0), LPARAM(0)) };
    }
}

pub fn install(browser: Browser) {
    BROWSER.with_borrow_mut(|b| *b = Some(browser));
    wake();
}

/// Beendet den Browser-Zustand geordnet, bevor das Fenster verschwindet.
pub fn uninstall() {
    drop(BROWSER.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b.take())));
}

/// Vom Fenster-Thread aus.
pub fn later(job: impl FnOnce(&mut Browser) + 'static) {
    QUEUE.with_borrow_mut(|q| q.push_back(Box::new(job)));
    wake();
}

/// Vom Fenster-Thread aus, einmal nach dieser Zeit.
pub fn after(ms: u32, job: impl FnOnce(&mut Browser) + 'static) {
    let id = unsafe { SetTimer(None, 0, ms, Some(fire)) };
    TIMERS.with_borrow_mut(|t| t.push((id, Box::new(job))));
}

unsafe extern "system" fn fire(_: HWND, _: u32, id: usize, _: u32) {
    unsafe { _ = KillTimer(None, id) };
    let job = TIMERS.with_borrow_mut(|t| t.iter().position(|(i, _)| *i == id).map(|i| t.swap_remove(i).1));
    if let Some(job) = job { later(job) }
}

/// Von jedem Thread aus.
pub fn remote(job: impl FnOnce(&mut Browser) + Send + 'static) {
    REMOTE.lock().unwrap().push(Box::new(job));
    wake();
}

/// Arbeitet die Aufträge ab. Läuft gerade schon einer, übernimmt dessen Schleife den Rest.
pub fn drain() {
    BROWSER.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else { return };
        let Some(browser) = guard.as_mut() else { return };
        loop {
            // Eigene Zeile, damit die Sperre vor den Aufträgen fällt: Einer davon kann selbst `remote` rufen.
            let jobs = std::mem::take(&mut *REMOTE.lock().unwrap());
            for job in jobs {
                job(browser);
            }
            let Some(job) = QUEUE.with_borrow_mut(VecDeque::pop_front) else { break };
            job(browser);
        }
    });
}
