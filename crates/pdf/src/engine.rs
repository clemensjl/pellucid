//! Ein geöffnetes Dokument: zeichnen, Text, Verweise, Formulare, Änderungen.
//! Alle Maße nach außen in Punkten der gedrehten Seite, Ursprung links oben.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet, VecDeque}, ptr::null_mut};

use crate::ffi::*;

pub enum Data { Whole(Vec<u8>), Stream(crate::stream::Stream), File(crate::worker::Blocks) }
impl Data {
    fn len(&self) -> usize { match self { Data::Whole(v) => v.len(), Data::Stream(s) => s.len(), Data::File(f) => f.len } }
    fn whole(&self) -> usize { if let Data::Stream(s) = self { s.whole() } else { self.len() } }
    fn read(&mut self, at: usize, out: &mut [u8]) -> bool {
        let Some(end) = at.checked_add(out.len()) else { return false };
        let from = match self { Data::Whole(v) => v.as_slice(), Data::Stream(s) => s.bytes(), Data::File(f) => return f.read(at, out) };
        let Some(part) = from.get(at..end) else { return false };
        out.copy_from_slice(part);
        true
    }
}
unsafe extern "C" fn read_block(param: Ptr, at: u32, out: *mut u8, len: u32) -> i32 {
    unsafe { (*(param as *mut Data)).read(at as usize, std::slice::from_raw_parts_mut(out, len as usize)) as i32 }
}
unsafe extern "C" fn has_block(this: *mut FileAvail, at: usize, len: usize) -> i32 {
    unsafe { (at.saturating_add(len) <= (*((*this).param as *mut Data)).len()) as i32 }
}
unsafe extern "C" fn no_hint(_: *mut Hints, _: usize, _: usize) {}

#[derive(Clone, Deserialize, Serialize, Debug)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Op {
    Highlight { page: i32, rects: Vec<[f32; 4]>, color: [u32; 3] },
    Note { page: i32, x: f32, y: f32, text: String },
    Ink { page: i32, strokes: Vec<Vec<f32>>, color: [u32; 3], width: f32, #[serde(default)] sign: bool },
    /// Verschiebt eine Zeichnung oder Notiz um `by` und vergrößert eine Zeichnung `k`-fach, von der Ecke `at` aus.
    Shift { page: i32, index: i32, at: [f32; 2], by: [f32; 2], k: f32 },
    /// Entfernt eine Anmerkung.
    Erase { page: i32, index: i32 },
    /// Neuer Text einer Notiz.
    Reword { page: i32, index: i32, text: String },
    Field { page: i32, index: i32, #[serde(default)] text: Option<String>, #[serde(default)] on: Option<bool>, #[serde(default)] option: Option<i32> },
    Turn { page: i32, by: i32 },
    Move { page: i32, to: i32 },
    Delete { pages: Vec<i32> },
    Append { file: u32 },
}

/// Eine Änderung und wie die Ansicht gedreht war, als sie gemacht wurde. Danach richten sich ihre Maße.
#[derive(Clone, Deserialize, Serialize, Debug)]
pub struct Step { #[serde(default)] pub turn: i32, #[serde(flatten)] pub op: Op }

struct Page { nr: i32, page: Ptr, text: Ptr }
/// Text einer Seite für die Suche: gefaltete Zeichen und zu jedem die Nummer bei PDFium.
struct Words { chars: Vec<char>, at: Vec<i32> }

pub struct Engine {
    pub f: &'static Pdfium,
    data: Box<Data>,
    access: Box<FileAccess>,
    avail: Option<(Ptr, Box<FileAvail>)>,
    pub doc: Ptr,
    form: Ptr,
    form_info: Box<[u64; 64]>,
    pages: VecDeque<Page>,
    pub count: i32,
    pub turn: i32,
    words: HashMap<i32, Words>,
    /// Dokumente zum Anhängen, vom Browser geschickt.
    extra: HashMap<u32, Vec<u8>>,
    pub password: Vec<u8>,
}

pub enum Opened { Yes, Waiting, Password, Broken }

/// So heißt eine Unterschrift in der Datei, damit sie auch später noch als solche zu erkennen ist.
const SIGNATURE: &str = "Signature";
fn is_sign(name: &[u16]) -> bool { name.iter().take_while(|c| **c != 0).copied().eq(SIGNATURE.encode_utf16()) }
/// Rahmen und Strich einer Zeichnung. `SetBorder` wirft auch das alte Bild weg, PDFium zeichnet dann ein neues.
unsafe fn frame(f: &Pdfium, a: Ptr, mut r: RectF, width: f32) {
    let edge = width.clamp(0.2, 40.0);
    (r.left, r.bottom, r.right, r.top) = (r.left - edge, r.bottom - edge, r.right + edge, r.top + edge);
    unsafe {
        (f.FPDFAnnot_SetRect)(a, &mut r);
        (f.FPDFAnnot_SetBorder)(a, 0.0, 0.0, edge);
    }
}

const SCALE: i32 = 32;
fn utf16(get: impl Fn(*mut u16, u32) -> u32) -> String {
    let bytes = get(null_mut(), 0).min(4 << 20);
    if bytes < 2 { return String::new() }
    let mut buffer = vec![0u16; bytes as usize / 2 + 1];
    let n = get(buffer.as_mut_ptr(), bytes).min(bytes) as usize / 2;
    buffer.truncate(n);
    String::from_utf16_lossy(&buffer).trim_end_matches('\0').to_owned()
}
/// Höchstens so viel Text je Notiz oder Feld, und zusammen je Seite `ALL_TEXT`. Mehr liest niemand, es hielte nur die Anzeige auf.
const ONE_TEXT: usize = 20_000;
const ALL_TEXT: usize = 1 << 20;
/// Kürzt und sagt, ob etwas fehlt. Ist der Platz verbraucht, wird gar nicht erst gelesen.
fn clip(get: impl Fn(*mut u16, u32) -> u32, left: &mut usize) -> (String, bool) {
    if *left == 0 { return (String::new(), true) }
    let s = utf16(get);
    let most = ONE_TEXT.min(*left);
    let cut = s.char_indices().nth(most).map(|(at, _)| at);
    let s = match cut { Some(at) => s.get(..at).unwrap_or_default().to_owned(), None => s };
    *left = left.saturating_sub(s.len());
    (s, cut.is_some())
}
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
fn fold(c: char) -> char { c.to_lowercase().next().unwrap_or(c) }
fn plain(c: char) -> Option<char> {
    match c {
        '\u{0}' | '\r' | '\u{ad}' | '\u{2}' | '\u{fffe}' | '\u{ffff}' => None,
        c if c.is_whitespace() => Some(' '),
        '\u{2018}' | '\u{2019}' => Some('\''),
        '\u{201c}' | '\u{201d}' | '\u{201e}' => Some('"'),
        '\u{2010}'..='\u{2014}' => Some('-'),
        c => Some(fold(c)),
    }
}
/// Nur dorthin darf ein PDF führen.
pub fn safe_link(url: &str) -> bool {
    let l = url.trim().to_ascii_lowercase();
    ["http://", "https://", "mailto:"].iter().any(|s| l.starts_with(s)) && !url.chars().any(char::is_control)
}

impl Engine {
    pub fn new(f: &'static Pdfium, data: Data) -> Box<Engine> {
        let mut data = Box::new(data);
        let access = Box::new(FileAccess { len: 0, read: read_block, param: &mut *data as *mut Data as Ptr });
        Box::new(Engine { f, data, access, avail: None, doc: null_mut(), form: null_mut(), form_info: Box::new([0; 64]), pages: VecDeque::new(), count: 0, turn: 0, words: HashMap::new(), extra: HashMap::new(), password: vec![0] })
    }
    fn access(&mut self) -> Ptr { self.access.len = self.data.whole() as u32; &mut *self.access as *mut FileAccess as Ptr }

    /// Öffnet das ganze Dokument neu, alle Änderungen sind danach weg.
    pub fn open(&mut self) -> Opened {
        self.close();
        let access = self.access();
        self.doc = unsafe { (self.f.FPDF_LoadCustomDocument)(access, self.password.as_ptr() as _) };
        self.opened()
    }
    /// Versucht es schon mit dem, was da ist. Geht nur bei Dateien, die dafür gebaut sind.
    pub fn open_early(&mut self) -> Opened {
        unsafe {
            if self.data.len() < 2048 { return Opened::Waiting }
            let access = self.access();
            if self.avail.is_none() {
                let mut check = Box::new(FileAvail { version: 1, has: has_block, param: &mut *self.data as *mut Data as Ptr });
                let avail = (self.f.FPDFAvail_Create)(&mut *check as *mut FileAvail as Ptr, access);
                self.avail = Some((avail, check));
            }
            let Some((avail, _)) = &self.avail else { return Opened::Waiting };
            if (self.f.FPDFAvail_IsLinearized)(*avail) != 1 { return Opened::Waiting }
            let mut hints = Hints { version: 1, add: no_hint };
            if (self.f.FPDFAvail_IsDocAvail)(*avail, &mut hints as *mut Hints as Ptr) != 1 { return Opened::Waiting }
            self.doc = (self.f.FPDFAvail_GetDocument)(*avail, self.password.as_ptr() as _);
            self.opened()
        }
    }
    pub fn page_there(&mut self, page: i32) -> bool {
        let access = self.access();
        _ = access;
        let Some((avail, _)) = &self.avail else { return true };
        let mut hints = Hints { version: 1, add: no_hint };
        unsafe { (self.f.FPDFAvail_IsPageAvail)(*avail, page, &mut hints as *mut Hints as Ptr) == 1 }
    }
    pub fn early(&self) -> bool { self.avail.is_some() }

    fn opened(&mut self) -> Opened {
        unsafe {
            if self.doc.is_null() { return if (self.f.FPDF_GetLastError)() == 4 { Opened::Password } else { Opened::Broken } }
            self.count = (self.f.FPDF_GetPageCount)(self.doc);
            if self.count <= 0 { return Opened::Broken }
            // Ohne Rückrufe: Version 1 verlangt nur Funktionen, die ein Dokument ohne Skripte nie braucht.
            *self.form_info = [0; 64];
            let info = &mut self.form_info;
            info[0] = 1;
            info[2] = nothing as *const () as u64; // FFI_Invalidate
            info[3] = nothing as *const () as u64; // FFI_OutputSelectedRect
            info[4] = nothing as *const () as u64; // FFI_SetCursor
            info[5] = zero as *const () as u64; // FFI_SetTimer
            info[6] = nothing as *const () as u64; // FFI_KillTimer
            info[7] = local_time as *const () as u64;
            info[8] = nothing as *const () as u64; // FFI_OnChange
            info[9] = null_page as *const () as u64; // FFI_GetPage
            info[10] = null_page as *const () as u64; // FFI_GetCurrentPage
            info[11] = zero as *const () as u64; // FFI_GetRotation
            info[12] = nothing as *const () as u64; // FFI_ExecuteNamedAction
            self.form = (self.f.FPDFDOC_InitFormFillEnvironment)(self.doc, info.as_mut_ptr() as Ptr);
            if !self.form.is_null() { (self.f.FPDF_SetFormFieldHighlightAlpha)(self.form, 0) }
            Opened::Yes
        }
    }
    fn forget_pages(&mut self) {
        while let Some(p) = self.pages.pop_back() { self.close_page(p) }
    }
    fn close_page(&self, p: Page) {
        unsafe {
            if !p.text.is_null() { (self.f.FPDFText_ClosePage)(p.text) }
            if !self.form.is_null() { (self.f.FORM_OnBeforeClosePage)(p.page, self.form) }
            (self.f.FPDF_ClosePage)(p.page);
        }
    }
    pub fn close(&mut self) {
        self.forget_pages();
        self.words.clear();
        unsafe {
            if !self.form.is_null() { (self.f.FPDFDOC_ExitFormFillEnvironment)(self.form); self.form = null_mut() }
            if !self.doc.is_null() { (self.f.FPDF_CloseDocument)(self.doc); self.doc = null_mut() }
            if let Some((avail, _)) = self.avail.take() { (self.f.FPDFAvail_Destroy)(avail) }
        }
    }

    pub fn size(&self, page: i32) -> [f32; 2] {
        let mut s = SizeF::default();
        let ok = unsafe { (self.f.FPDF_GetPageSizeByIndexF)(self.doc, page, &mut s) } != 0;
        let good = |v: f32| v.is_finite() && v >= 1.0;
        let (w, h) = if ok && good(s.w) && good(s.h) { (s.w.min(20000.0), s.h.min(20000.0)) } else { (595.0, 842.0) };
        if self.turn % 2 == 1 { [h, w] } else { [w, h] }
    }
    pub fn sizes(&self) -> Vec<[f32; 2]> { (0..self.count).map(|i| self.size(i)).collect() }

    pub fn page(&mut self, nr: i32) -> Ptr {
        if nr < 0 || nr >= self.count { return null_mut() }
        if let Some(i) = self.pages.iter().position(|p| p.nr == nr) {
            if let Some(p) = self.pages.remove(i) { self.pages.push_front(p) }
        } else {
            unsafe {
                let page = (self.f.FPDF_LoadPage)(self.doc, nr);
                if page.is_null() { return page }
                if !self.form.is_null() { (self.f.FORM_OnAfterLoadPage)(page, self.form) }
                self.pages.push_front(Page { nr, page, text: null_mut() });
            }
            while self.pages.len() > 8 { if let Some(p) = self.pages.pop_back() { self.close_page(p) } }
        }
        self.pages.front().map_or(null_mut(), |p| p.page)
    }
    fn text_page(&mut self, nr: i32) -> Ptr {
        let page = self.page(nr);
        if page.is_null() { return page }
        let f = self.f;
        let Some(p) = self.pages.front_mut() else { return null_mut() };
        if p.text.is_null() { p.text = unsafe { (f.FPDFText_LoadPage)(page) } }
        p.text
    }

    // ---- Zeichnen

    /// Zeichnet einen Ausschnitt. `go` sagt, ob das Bild noch gebraucht wird. `false`: abgebrochen oder kaputt.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, nr: i32, full: [i32; 2], at: [i32; 2], size: [i32; 2], out: *mut u8, pause: *mut Pause) -> bool {
        let page = self.page(nr);
        if page.is_null() { return false }
        let f = self.f;
        unsafe {
            // 4 = BGRA. Mit umgedrehter Reihenfolge kommt RGBA heraus, was eine Zeichenfläche im Browser erwartet.
            let map = (f.FPDFBitmap_CreateEx)(size[0], size[1], 4, out as Ptr, size[0] * 4);
            if map.is_null() { return false }
            (f.FPDFBitmap_FillRect)(map, 0, 0, size[0], size[1], 0xFFFF_FFFF);
            let flags = 0x01 | 0x10 | 0x200;
            let mut state = (f.FPDF_RenderPageBitmap_Start)(map, page, -at[0], -at[1], full[0], full[1], self.turn, flags, pause as Ptr);
            // 1: angehalten, weil das Bild niemand mehr braucht.
            let good = state != 1;
            if good && !self.form.is_null() { (f.FPDF_FFLDraw)(self.form, map, page, -at[0], -at[1], full[0], full[1], self.turn, flags) }
            state = 0;
            _ = state;
            (f.FPDF_RenderPage_Close)(page);
            (f.FPDFBitmap_Destroy)(map);
            good
        }
    }

    // ---- Umrechnen

    fn out(&self, page: Ptr, nr: i32, x: f64, y: f64) -> [f32; 2] {
        let [w, h] = self.size(nr);
        let (mut a, mut b) = (0, 0);
        unsafe { (self.f.FPDF_PageToDevice)(page, 0, 0, (w * SCALE as f32) as i32, (h * SCALE as f32) as i32, self.turn, x, y, &mut a, &mut b) };
        [a as f32 / SCALE as f32, b as f32 / SCALE as f32]
    }
    #[allow(clippy::wrong_self_convention)]
    fn into_page(&self, page: Ptr, nr: i32, x: f32, y: f32) -> [f32; 2] {
        let [w, h] = self.size(nr);
        let (mut a, mut b) = (0.0, 0.0);
        unsafe { (self.f.FPDF_DeviceToPage)(page, 0, 0, (w * SCALE as f32) as i32, (h * SCALE as f32) as i32, self.turn, (x * SCALE as f32) as i32, (y * SCALE as f32) as i32, &mut a, &mut b) };
        [a as f32, b as f32]
    }
    /// Rechteck als x, y, Breite, Höhe.
    fn rect(&self, page: Ptr, nr: i32, l: f64, t: f64, r: f64, b: f64) -> [f32; 4] {
        let ([a, c], [d, e]) = (self.out(page, nr, l, t), self.out(page, nr, r, b));
        [a.min(d), c.min(e), (a - d).abs(), (c - e).abs()]
    }
    fn boxed(&self, page: Ptr, nr: i32, r: &RectF) -> [f32; 4] { self.rect(page, nr, r.left as f64, r.top as f64, r.right as f64, r.bottom as f64) }

    // ---- Text

    /// Textstücke zum Auswählen und Vorlesen. `i` ist die Nummer des ersten Zeichens, danach zählt jedes Zeichen eins weiter.
    pub fn text(&mut self, nr: i32) -> Value {
        let text = self.text_page(nr);
        if text.is_null() { return json!([]) }
        let page = self.page(nr);
        let f = self.f;
        let mut runs: Vec<Value> = vec![];
        let mut now: Option<(i32, String, [f32; 4], i32)> = None;
        let round = |v: f32| (v * 100.0).round() / 100.0;
        let mut flush = |run: Option<(i32, String, [f32; 4], i32)>, line: bool| {
            if let Some((i, s, [x, y, w, h], a)) = run && !s.trim().is_empty() {
                runs.push(json!({"i": i, "s": s, "b": [round(x), round(y), round(w), round(h)], "a": a, "n": line}));
            }
        };
        unsafe {
            let n = (f.FPDFText_CountChars)(text).min(200_000);
            for i in 0..n {
                let c = char::from_u32((f.FPDFText_GetUnicode)(text, i)).unwrap_or('\u{fffd}');
                if c == '\n' || c == '\r' { flush(now.take(), true); continue }
                let mut r = RectF::default();
                if (f.FPDFText_GetLooseCharBox)(text, i, &mut r) == 0 { r = RectF::default() }
                let b = self.boxed(page, nr, &r);
                let turned = ((f.FPDFText_GetCharAngle)(text, i) as f64 / std::f64::consts::FRAC_PI_2).round() as i32;
                let angle = ((turned + self.turn + (f.FPDFPage_GetRotation)(page)) % 4 + 4) % 4;
                let empty = b[2] <= 0.0 || b[3] <= 0.0;
                let shown = if c == '\u{2}' { '-' } else if c.is_control() { ' ' } else { c };
                let fits = now.as_ref().is_some_and(|(_, _, o, a)| {
                    if empty { return true }
                    let (along, across, high) = if a % 2 == 0 { (b[0] - (o[0] + o[2]), b[1] + b[3] / 2.0 - (o[1] + o[3] / 2.0), o[3]) } else { (0.0, b[0] + b[2] / 2.0 - (o[0] + o[2] / 2.0), o[2]) };
                    *a == angle && across.abs() < high * 0.4 && along.abs() < high * 1.5
                });
                if !fits { flush(now.take(), false) }
                match &mut now {
                    Some((_, s, o, _)) => {
                        s.push(shown);
                        if !empty {
                            let (r, d) = ((o[0] + o[2]).max(b[0] + b[2]), (o[1] + o[3]).max(b[1] + b[3]));
                            (o[0], o[1]) = (o[0].min(b[0]), o[1].min(b[1]));
                            (o[2], o[3]) = (r - o[0], d - o[1]);
                        }
                    }
                    None if !empty => now = Some((i, shown.to_string(), b, angle)),
                    None => {}
                }
            }
        }
        flush(now, true);
        json!(runs)
    }
    /// Flächen der Zeichen `from` bis `from + count`, je Zeile eine.
    pub fn rects(&mut self, nr: i32, from: i32, count: i32) -> Vec<[f32; 4]> {
        let text = self.text_page(nr);
        if text.is_null() || count <= 0 { return vec![] }
        let page = self.page(nr);
        unsafe {
            let n = (self.f.FPDFText_CountRects)(text, from, count).min(4000);
            (0..n).filter_map(|i| {
                let (mut l, mut t, mut r, mut b) = (0.0, 0.0, 0.0, 0.0);
                ((self.f.FPDFText_GetRect)(text, i, &mut l, &mut t, &mut r, &mut b) != 0).then(|| self.rect(page, nr, l, t, r, b))
            }).collect()
        }
    }
    /// Reiner Text der Seite, wie er im Dokument steht.
    pub fn plain(&mut self, nr: i32) -> String {
        let text = self.text_page(nr);
        if text.is_null() { return String::new() }
        unsafe {
            let n = (self.f.FPDFText_CountChars)(text).min(200_000);
            (0..n).filter_map(|i| char::from_u32((self.f.FPDFText_GetUnicode)(text, i))).filter(|c| !matches!(c, '\r' | '\u{0}' | '\u{2}' | '\u{fffe}')).collect()
        }
    }
    fn words(&mut self, nr: i32) -> &Words {
        if !self.words.contains_key(&nr) {
            let mut w = Words { chars: vec![], at: vec![] };
            let text = self.text_page(nr);
            if !text.is_null() {
                let n = unsafe { (self.f.FPDFText_CountChars)(text) }.min(200_000);
                for i in 0..n {
                    let Some(c) = char::from_u32(unsafe { (self.f.FPDFText_GetUnicode)(text, i) }).and_then(plain) else { continue };
                    if c == ' ' && w.chars.last() == Some(&' ') { continue }
                    w.chars.push(c);
                    w.at.push(i);
                }
            }
            self.words.insert(nr, w);
        }
        &self.words[&nr]
    }
    /// Treffer auf einer Seite als Anfang und Länge in Zeichen.
    pub fn find(&mut self, nr: i32, what: &str) -> Vec<[i32; 2]> {
        let mut term: Vec<char> = vec![];
        for c in what.trim_start().chars().filter_map(plain) { if c != ' ' || term.last() != Some(&' ') { term.push(c) } }
        if term.is_empty() { return vec![] }
        let w = self.words(nr);
        let (mut found, mut i) = (vec![], 0);
        while let Some(part) = w.chars.get(i..i + term.len()) {
            if part == term.as_slice() {
                if let (Some(a), Some(b)) = (w.at.get(i), w.at.get(i + term.len() - 1)) { found.push([*a, b - a + 1]) }
                i += term.len();
            } else { i += 1 }
        }
        found
    }

    // ---- Verweise, Anmerkungen, Felder

    fn place(&self, dest: Ptr) -> Option<Value> {
        if dest.is_null() { return None }
        unsafe {
            let page = (self.f.FPDFDest_GetDestPageIndex)(self.doc, dest);
            if page < 0 || page >= self.count { return None }
            let (mut hx, mut hy, mut hz, mut x, mut y, mut z) = (0, 0, 0, 0.0, 0.0, 0.0);
            (self.f.FPDFDest_GetLocationInPage)(dest, &mut hx, &mut hy, &mut hz, &mut x, &mut y, &mut z);
            Some(json!({"page": page, "y": if hy != 0 && y.is_finite() { json!(y) } else { Value::Null }}))
        }
    }
    fn uri(&self, action: Ptr) -> Option<String> {
        unsafe {
            if action.is_null() || (self.f.FPDFAction_GetType)(action) != 3 { return None }
            let n = (self.f.FPDFAction_GetURIPath)(self.doc, action, null_mut(), 0).min(16384);
            let mut buffer = vec![0u8; n as usize];
            (self.f.FPDFAction_GetURIPath)(self.doc, action, buffer.as_mut_ptr() as Ptr, n);
            let url = String::from_utf8_lossy(&buffer).trim_end_matches('\0').trim().to_owned();
            let url = if url.to_ascii_lowercase().starts_with("www.") { format!("https://{url}") } else { url };
            safe_link(&url).then_some(url)
        }
    }
    /// `y` aus einem Ziel steht in Seitenmaß. Hier wird daraus der Abstand von oben.
    fn settle(&mut self, mut target: Value) -> Value {
        let (Some(nr), Some(y)) = (target["page"].as_i64().map(|p| p as i32), target["y"].as_f64()) else { return target };
        let page = self.page(nr);
        if !page.is_null() && self.turn == 0 { target["y"] = json!(self.out(page, nr, 0.0, y)[1].max(0.0)) } else { target["y"] = Value::Null }
        target
    }
    pub fn target(&mut self, nr: i32, y: f64) -> Value { self.settle(json!({"page": nr, "y": y})) }

    pub fn links(&mut self, nr: i32) -> Value {
        let page = self.page(nr);
        if page.is_null() { return json!([]) }
        let f = self.f;
        let mut out = vec![];
        unsafe {
            let (mut at, mut link) = (0, null_mut());
            while out.len() < 2000 && (f.FPDFLink_Enumerate)(page, &mut at, &mut link) != 0 {
                let mut r = RectF::default();
                if (f.FPDFLink_GetAnnotRect)(link, &mut r) == 0 { continue }
                let b = self.boxed(page, nr, &r);
                let action = (f.FPDFLink_GetAction)(link);
                let mut dest = (f.FPDFLink_GetDest)(self.doc, link);
                if dest.is_null() && !action.is_null() && (f.FPDFAction_GetType)(action) == 1 { dest = (f.FPDFAction_GetDest)(self.doc, action) }
                if let Some(to) = self.place(dest) { out.push(json!({"b": b, "to": to})) }
                else if let Some(url) = self.uri(action) { out.push(json!({"b": b, "url": url})) }
            }
            // Adressen, die nur als Text dastehen.
            let text = self.text_page(nr);
            if !text.is_null() {
                let list = (f.FPDFLink_LoadWebLinks)(text);
                for i in 0..(f.FPDFLink_CountWebLinks)(list).min(1000) {
                    let n = (f.FPDFLink_GetURL)(list, i, null_mut(), 0).clamp(0, 8192);
                    let mut buffer = vec![0u16; n as usize];
                    (f.FPDFLink_GetURL)(list, i, buffer.as_mut_ptr(), n);
                    let url = String::from_utf16_lossy(&buffer).trim_end_matches('\0').to_owned();
                    if !safe_link(&url) { continue }
                    for k in 0..(f.FPDFLink_CountRects)(list, i).min(20) {
                        let (mut l, mut t, mut r, mut b) = (0.0, 0.0, 0.0, 0.0);
                        if (f.FPDFLink_GetRect)(list, i, k, &mut l, &mut t, &mut r, &mut b) != 0 { out.push(json!({"b": self.rect(page, nr, l, t, r, b), "url": url})) }
                    }
                }
                (f.FPDFLink_CloseWebLinks)(list);
            }
        }
        json!(out)
    }
    /// Felder zum Ausfüllen und Anmerkungen, die man anfassen kann.
    pub fn marks(&mut self, nr: i32) -> Value {
        let page = self.page(nr);
        if page.is_null() { return json!([]) }
        let (f, form) = (self.f, self.form);
        let (mut out, mut left) = (vec![], ALL_TEXT);
        unsafe {
            for i in 0..(f.FPDFPage_GetAnnotCount)(page).min(5000) {
                let a = (f.FPDFPage_GetAnnot)(page, i);
                if a.is_null() { continue }
                let kind = (f.FPDFAnnot_GetSubtype)(a);
                let hidden = (f.FPDFAnnot_GetFlags)(a) & 0b10_0010 != 0;
                let mut r = RectF::default();
                if !hidden && matches!(kind, 1 | 9 | 15 | 20) && (f.FPDFAnnot_GetRect)(a, &mut r) != 0 {
                    let b = self.boxed(page, nr, &r);
                    if kind != 20 {
                        let (text, cut) = clip(|p, n| (f.FPDFAnnot_GetStringValue)(a, c"Contents".as_ptr() as _, p, n), &mut left);
                        let mut name = [0u16; 16];
                        if kind == 15 { (f.FPDFAnnot_GetStringValue)(a, c"Subj".as_ptr() as _, name.as_mut_ptr(), 32); }
                        out.push(json!({"n": i, "b": b, "kind": match kind { 1 => "note", 9 => "highlight", _ if is_sign(&name) => "sign", _ => "ink" }, "text": text, "cut": cut}));
                    } else if !form.is_null() {
                        let (kind, flags) = ((f.FPDFAnnot_GetFormFieldType)(form, a), (f.FPDFAnnot_GetFormFieldFlags)(form, a).max(0));
                        // Hier unterschreibt man. Ausfüllen lässt es sich nicht, aber es gibt das Maß vor.
                        if kind == 7 { out.push(json!({"n": i, "b": b, "kind": "place"})) }
                        let what = match kind { 2 => "check", 3 => "radio", 4 => "choice", 5 => "list", 6 => "text", _ => "" };
                        if !what.is_empty() {
                            let label = utf16(|p, n| (f.FPDFAnnot_GetFormFieldAlternateName)(form, a, p, n));
                            let label = if label.is_empty() { utf16(|p, n| (f.FPDFAnnot_GetFormFieldName)(form, a, p, n)) } else { label };
                            let label: String = label.chars().take(300).collect();
                            let options: Vec<_> = (0..(f.FPDFAnnot_GetOptionCount)(form, a).clamp(0, 2000)).map(|k| clip(|p, n| (f.FPDFAnnot_GetOptionLabel)(form, a, k, p, n), &mut left).0).collect();
                            let (text, cut) = clip(|p, n| (f.FPDFAnnot_GetFormFieldValue)(form, a, p, n), &mut left);
                            let chosen = (0..options.len() as i32).find(|k| (f.FPDFAnnot_IsOptionSelected)(form, a, *k) != 0);
                            out.push(json!({"n": i, "b": b, "kind": what, "label": label, "text": text,
                                "on": (f.FPDFAnnot_IsChecked)(form, a) != 0, "options": options, "chosen": chosen,
                                "locked": cut || flags & 1 != 0, "lines": kind == 6 && flags & (1 << 12) != 0, "secret": kind == 6 && flags & (1 << 13) != 0}));
                        }
                    }
                }
                (f.FPDFPage_CloseAnnot)(a);
            }
        }
        json!(out)
    }
    pub fn outline(&self) -> Value {
        fn walk(e: &Engine, parent: Ptr, depth: u32, seen: &mut HashSet<usize>) -> Vec<Value> {
            let mut list = vec![];
            unsafe {
                let mut b = (e.f.FPDFBookmark_GetFirstChild)(e.doc, parent);
                // Ein kaputtes Verzeichnis kann im Kreis führen.
                while !b.is_null() && seen.len() < 20_000 && seen.insert(b as usize) {
                    let title = utf16(|p, n| (e.f.FPDFBookmark_GetTitle)(b, p as Ptr, n));
                    let action = (e.f.FPDFBookmark_GetAction)(b);
                    let mut dest = (e.f.FPDFBookmark_GetDest)(e.doc, b);
                    if dest.is_null() && !action.is_null() && (e.f.FPDFAction_GetType)(action) == 1 { dest = (e.f.FPDFAction_GetDest)(e.doc, action) }
                    list.push(json!({"t": title.trim(), "to": e.place(dest), "in": if depth < 12 { walk(e, b, depth + 1, seen) } else { vec![] }}));
                    b = (e.f.FPDFBookmark_GetNextSibling)(e.doc, b);
                }
            }
            list
        }
        json!(walk(self, null_mut(), 0, &mut HashSet::new()))
    }
    pub fn title(&self) -> String { utf16(|p, n| unsafe { (self.f.FPDF_GetMetaText)(self.doc, c"Title".as_ptr() as _, p as Ptr, n) }).trim().chars().take(300).collect() }
    /// PDFium zählt auch leere Unterschriftsfelder mit. Signiert ist erst, was einen Inhalt hat.
    pub fn signed(&self) -> bool {
        let f = &self.f;
        unsafe { (0..(f.FPDF_GetSignatureCount)(self.doc)).any(|i| { let s = (f.FPDF_GetSignatureObject)(self.doc, i); !s.is_null() && (f.FPDFSignatureObj_GetContents)(s, std::ptr::null_mut(), 0) > 0 }) }
    }
    pub fn form_kind(&self) -> i32 { unsafe { (self.f.FPDF_GetFormType)(self.doc) } }

    // ---- Ändern

    pub fn keep(&mut self, file: u32, data: Vec<u8>) { self.extra.insert(file, data); }

    fn annotate(&mut self, nr: i32, kind: i32, set: impl FnOnce(&Engine, Ptr, Ptr) -> bool) -> bool {
        let page = self.page(nr);
        if page.is_null() { return false }
        unsafe {
            let a = (self.f.FPDFPage_CreateAnnot)(page, kind);
            if a.is_null() { return false }
            (self.f.FPDFAnnot_SetFlags)(a, 1 << 2); // wird mitgedruckt
            let good = set(self, page, a);
            (self.f.FPDFPage_CloseAnnot)(a);
            if !good { (self.f.FPDFPage_RemoveAnnot)(page, (self.f.FPDFPage_GetAnnotCount)(page) - 1); }
            good
        }
    }
    fn with_annot(&mut self, nr: i32, index: i32, job: impl FnOnce(&Engine, Ptr, Ptr) -> bool) -> bool {
        let page = self.page(nr);
        if page.is_null() { return false }
        unsafe {
            let a = (self.f.FPDFPage_GetAnnot)(page, index);
            if a.is_null() { return false }
            let good = job(self, page, a);
            (self.f.FPDFPage_CloseAnnot)(a);
            good
        }
    }

    pub fn step(&mut self, step: &Step) -> bool {
        let now = std::mem::replace(&mut self.turn, step.turn.rem_euclid(4));
        let good = self.apply(&step.op);
        self.turn = now;
        good
    }
    pub fn apply(&mut self, op: &Op) -> bool {
        let f = self.f;
        unsafe {
            match op {
                Op::Highlight { page: nr, rects, color } => {
                    let nr = *nr;
                    self.annotate(nr, 9, |e, page, a| {
                        let mut whole: Option<RectF> = None;
                        for r in rects {
                            let p = |x: f32, y: f32| { let [x, y] = e.into_page(page, nr, x, y); PointF { x, y } };
                            let [x, y, w, h] = *r;
                            let mut q = Quad([p(x, y), p(x + w, y), p(x, y + h), p(x + w, y + h)]);
                            for c in &q.0 { grow(&mut whole, c) }
                            (f.FPDFAnnot_AppendAttachmentPoints)(a, &mut q);
                        }
                        let Some(mut whole) = whole else { return false };
                        (f.FPDFAnnot_SetRect)(a, &mut whole);
                        (f.FPDFAnnot_SetColor)(a, 0, color[0], color[1], color[2], 255) != 0
                    })
                }
                Op::Note { page: nr, x, y, text } => {
                    let nr = *nr;
                    self.annotate(nr, 1, |e, page, a| {
                        let mut r = None;
                        for (x, y) in [(*x, *y), (x + 20.0, y + 20.0)] { let [x, y] = e.into_page(page, nr, x, y); grow(&mut r, &PointF { x, y }) }
                        let mut r = r.unwrap_or_default();
                        (f.FPDFAnnot_SetRect)(a, &mut r);
                        (f.FPDFAnnot_SetColor)(a, 0, 255, 209, 71, 255);
                        (f.FPDFAnnot_SetStringValue)(a, c"Name".as_ptr() as _, wide("Comment").as_ptr());
                        (f.FPDFAnnot_SetStringValue)(a, c"Contents".as_ptr() as _, wide(text).as_ptr()) != 0
                    })
                }
                Op::Ink { page: nr, strokes, color, width, sign } => {
                    let nr = *nr;
                    self.annotate(nr, 15, |e, page, a| {
                        let mut whole = None;
                        for s in strokes {
                            let mut points: Vec<PointF> = s.as_chunks::<2>().0.iter().map(|p| { let [x, y] = e.into_page(page, nr, p[0], p[1]); PointF { x, y } }).collect();
                            if points.len() == 1 { points.push(PointF { x: points[0].x + 0.1, y: points[0].y }) }
                            for p in &points { grow(&mut whole, p) }
                            if points.len() > 1 { (f.FPDFAnnot_AddInkStroke)(a, points.as_mut_ptr(), points.len()); }
                        }
                        let Some(r) = whole else { return false };
                        frame(f, a, r, *width);
                        if *sign { (f.FPDFAnnot_SetStringValue)(a, c"Subj".as_ptr() as _, wide(SIGNATURE).as_ptr()); }
                        (f.FPDFAnnot_SetColor)(a, 0, color[0], color[1], color[2], 255) != 0
                    })
                }
                Op::Shift { page: nr, index, at, by, k } => {
                    let nr = *nr;
                    self.with_annot(nr, *index, |e, page, a| {
                        // Gerechnet wird in Maßen der Seite, gegeben sind Maße der gedrehten Ansicht.
                        let (o, to) = (e.into_page(page, nr, at[0], at[1]), e.into_page(page, nr, at[0] + by[0], at[1] + by[1]));
                        match (f.FPDFAnnot_GetSubtype)(a) {
                            1 => {
                                let mut r = RectF::default();
                                if (f.FPDFAnnot_GetRect)(a, &mut r) == 0 { return false }
                                let (x, y) = (to[0] - o[0], to[1] - o[1]);
                                (r.left, r.right, r.top, r.bottom) = (r.left + x, r.right + x, r.top + y, r.bottom + y);
                                (f.FPDFAnnot_SetRect)(a, &mut r) != 0
                            }
                            15 => {
                                let k = k.clamp(0.02, 50.0);
                                let strokes: Vec<Vec<PointF>> = (0..(f.FPDFAnnot_GetInkListCount)(a)).map(|i| {
                                    let n = (f.FPDFAnnot_GetInkListPath)(a, i, null_mut(), 0);
                                    let mut points = vec![PointF::default(); n as usize];
                                    (f.FPDFAnnot_GetInkListPath)(a, i, points.as_mut_ptr(), n);
                                    points.iter().map(|p| PointF { x: to[0] + (p.x - o[0]) * k, y: to[1] + (p.y - o[1]) * k }).collect()
                                }).collect();
                                let mut whole = None;
                                for p in strokes.iter().flatten() { grow(&mut whole, p) }
                                // Ohne Linienzug ist nur ein fertiges Bild da, das bliebe stehen.
                                let Some(r) = whole else { return false };
                                let (mut x, mut y, mut width) = (0.0, 0.0, 1.0);
                                (f.FPDFAnnot_GetBorder)(a, &mut x, &mut y, &mut width);
                                let mut name = [0u16; 16];
                                (f.FPDFAnnot_GetStringValue)(a, c"Subj".as_ptr() as _, name.as_mut_ptr(), 32);
                                // Eine Unterschrift wächst samt Strich, eine Zeichnung behält ihren.
                                if is_sign(&name) { width *= k }
                                if (f.FPDFAnnot_RemoveInkList)(a) == 0 { return false }
                                for mut s in strokes { if s.len() > 1 { (f.FPDFAnnot_AddInkStroke)(a, s.as_mut_ptr(), s.len()); } }
                                frame(f, a, r, width);
                                true
                            }
                            _ => false,
                        }
                    })
                }
                Op::Erase { page, index } => { let page = self.page(*page); !page.is_null() && (f.FPDFPage_RemoveAnnot)(page, *index) != 0 }
                Op::Reword { page, index, text } => self.with_annot(*page, *index, |_, _, a| (f.FPDFAnnot_SetStringValue)(a, c"Contents".as_ptr() as _, wide(text).as_ptr()) != 0),
                Op::Field { page, index, text, on, option } => {
                    let form = self.form;
                    if form.is_null() { return false }
                    self.with_annot(*page, *index, |_, page, a| {
                        if let Some(on) = on {
                            if ((f.FPDFAnnot_IsChecked)(form, a) != 0) == *on { return true }
                            let mut r = RectF::default();
                            (f.FPDFAnnot_GetRect)(a, &mut r);
                            let (x, y) = ((r.left + r.right) as f64 / 2.0, (r.top + r.bottom) as f64 / 2.0);
                            (f.FORM_OnMouseMove)(form, page, 0, x, y);
                            (f.FORM_OnLButtonDown)(form, page, 0, x, y);
                            (f.FORM_OnLButtonUp)(form, page, 0, x, y);
                            (f.FORM_ForceToKillFocus)(form);
                            return true;
                        }
                        if (f.FORM_SetFocusedAnnot)(form, a) == 0 { return false }
                        let good = if let Some(i) = option { (f.FORM_SetIndexSelected)(form, page, *i, 1) != 0 } else if let Some(text) = text {
                            (f.FORM_SelectAllText)(form, page);
                            (f.FORM_ReplaceSelection)(form, page, wide(text).as_ptr());
                            true
                        } else { false };
                        (f.FORM_ForceToKillFocus)(form);
                        good
                    })
                }
                Op::Turn { page, by } => {
                    let p = self.page(*page);
                    if p.is_null() { return false }
                    (f.FPDFPage_SetRotation)(p, ((f.FPDFPage_GetRotation)(p) + by).rem_euclid(4));
                    self.changed_pages();
                    true
                }
                Op::Move { page, to } => {
                    if *page < 0 || *page >= self.count || *to < 0 || *to >= self.count { return false }
                    self.changed_pages();
                    (f.FPDF_MovePages)(self.doc, &mut { *page }, 1, *to) != 0
                }
                Op::Delete { pages } => {
                    let mut list: Vec<i32> = pages.iter().copied().filter(|p| (0..self.count).contains(p)).collect();
                    list.sort_unstable();
                    list.dedup();
                    // Ein PDF ohne Seiten gibt es nicht.
                    if list.is_empty() || list.len() as i32 >= self.count { return false }
                    self.changed_pages();
                    for p in list.iter().rev() { (f.FPDFPage_Delete)(self.doc, *p) }
                    self.count = (f.FPDF_GetPageCount)(self.doc);
                    true
                }
                Op::Append { file } => {
                    let Some(data) = self.extra.get(file).cloned() else { return false };
                    let mut other = Engine::new(f, Data::Whole(data));
                    if !matches!(other.open(), Opened::Yes) { return false }
                    self.changed_pages();
                    let mut all: Vec<i32> = (0..other.count).collect();
                    let good = (f.FPDF_ImportPagesByIndex)(self.doc, other.doc, all.as_mut_ptr(), all.len() as u32, self.count) != 0;
                    self.count = (f.FPDF_GetPageCount)(self.doc);
                    good
                }
            }
        }
    }
    fn changed_pages(&mut self) {
        self.forget_pages();
        self.words.clear();
    }

    /// Schreibt das Dokument mit allen Änderungen.
    pub fn save(&mut self, write: unsafe extern "C" fn(*mut FileWrite, *const u8, u32) -> i32, param: Ptr) -> bool {
        let mut out = FileWrite { version: 1, write, param };
        // 2: ganz neu schreiben statt anhängen. Gelöschte Seiten sind dann wirklich weg.
        unsafe { (self.f.FPDF_SaveAsCopy)(self.doc, &mut out as *mut FileWrite as Ptr, 2) != 0 }
    }
}
impl Drop for Engine { fn drop(&mut self) { self.close() } }

fn grow(r: &mut Option<RectF>, p: &PointF) {
    let r = r.get_or_insert(RectF { left: p.x, top: p.y, right: p.x, bottom: p.y });
    (r.left, r.right, r.bottom, r.top) = (r.left.min(p.x), r.right.max(p.x), r.bottom.min(p.y), r.top.max(p.y));
}
unsafe extern "C" fn nothing() {}
unsafe extern "C" fn zero() -> i32 { 0 }
unsafe extern "C" fn null_page() -> Ptr { null_mut() }
/// `FPDF_SYSTEMTIME`, 16 Byte, der Aufrufer reicht den Platz dafür herein.
unsafe extern "C" fn local_time(out: *mut [u16; 8]) -> *mut [u16; 8] { unsafe { *out = [2026, 1, 0, 1, 0, 0, 0, 0] }; out }
