//! Ein PDF, das gerade erst ankommt: ein Speicherbereich, den der Browser füllt und der PDF-Prozess liest.
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
    System::Memory::*,
};

/// Mehr nimmt PDFium über diese Schnittstelle nicht an.
pub const MOST: usize = i32::MAX as usize - 65536;
/// Vor den Daten steht der Kopf in einer eigenen Seite.
const HEAD: usize = 4096;
const STEP: usize = 1 << 20;

#[repr(C)]
struct Head { have: AtomicU64, state: AtomicU32, total: AtomicU64 }

pub struct Stream { handle: HANDLE, view: *mut u8, committed: usize }
unsafe impl Send for Stream {}
unsafe impl Sync for Stream {}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State { Loading, Done, Failed }

impl Stream {
    pub fn new() -> windows::core::Result<Stream> {
        unsafe {
            let size = (HEAD + MOST) as u64;
            let handle = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE | SEC_RESERVE, (size >> 32) as u32, size as u32, None)?;
            let view = MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, 0).Value as *mut u8;
            let mut s = Stream { handle, view, committed: 0 };
            if view.is_null() || !s.commit(HEAD) { return Err(windows::core::Error::from_thread()) }
            Ok(s)
        }
    }
    /// Im PDF-Prozess: nur lesend.
    pub fn open(handle: HANDLE) -> Option<Stream> {
        let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, 0).Value } as *mut u8;
        (!view.is_null()).then_some(Stream { handle, view, committed: 0 })
    }
    pub fn handle(&self) -> HANDLE { self.handle }
    fn head(&self) -> &Head { unsafe { &*(self.view as *const Head) } }
    fn commit(&mut self, end: usize) -> bool {
        if end <= self.committed { return true }
        let end = end.div_ceil(STEP) * STEP;
        let end = end.min(HEAD + MOST);
        let good = unsafe { !VirtualAlloc(Some(self.view as _), end, MEM_COMMIT, PAGE_READWRITE).is_null() };
        if good { self.committed = end }
        good
    }
    /// Hängt an. `false`: zu groß oder kein Speicher.
    pub fn push(&mut self, data: &[u8]) -> bool {
        let have = self.len();
        if have + data.len() > MOST || !self.commit(HEAD + have + data.len()) { return false }
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), self.view.add(HEAD + have), data.len()) };
        self.head().have.store((have + data.len()) as u64, Ordering::Release);
        true
    }
    pub fn finish(&self, good: bool) { self.head().state.store(if good { 1 } else { 2 }, Ordering::Release) }
    /// Endgültige Größe, sobald bekannt. Ohne sie erkennt PDFium keine Datei, die man schon beim Laden zeigen kann.
    pub fn expect(&self, total: usize) { self.head().total.store(total as u64, Ordering::Release) }
    pub fn whole(&self) -> usize {
        let total = self.head().total.load(Ordering::Acquire) as usize;
        if self.state() == State::Loading && total <= MOST { total.max(self.len()) } else { self.len() }
    }
    pub fn len(&self) -> usize { (self.head().have.load(Ordering::Acquire) as usize).min(MOST) }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    pub fn state(&self) -> State {
        match self.head().state.load(Ordering::Acquire) { 0 => State::Loading, 1 => State::Done, _ => State::Failed }
    }
    pub fn bytes(&self) -> &[u8] { unsafe { std::slice::from_raw_parts(self.view.add(HEAD), self.len()) } }
}
impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            if !self.view.is_null() { _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.view as _ }) }
            _ = CloseHandle(self.handle);
        }
    }
}
