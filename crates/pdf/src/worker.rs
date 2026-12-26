//! Der abgesicherte Prozess: ein Dokument, ein Zeichner. Er bekommt fertige Handles und kann selbst nichts öffnen.
//! Geht er unter, ist nur dieses eine PDF betroffen.
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    ffi::c_void,
    io::{Read, Write},
    os::windows::io::{FromRawHandle, RawHandle},
    sync::{Arc, Condvar, Mutex, atomic::{AtomicBool, Ordering}},
    time::Duration,
};
use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{ReadFile, WriteFile},
    System::{IO::OVERLAPPED, Memory::{FILE_MAP_WRITE, MapViewOfFile}},
};

use crate::{engine::{Data, Engine, Opened, Step}, ffi::{FileWrite, Pause, Pdfium, Ptr}, stream::{State, Stream}};

pub const SWITCH: &str = "--pdf-worker";
/// Bis hierher wird die Datei ganz gelesen, größere stückweise.
const WHOLE: u64 = 4 << 20;
const BLOCK: usize = 1 << 18;

/// Große Datei, von der nur das Nötige gelesen wird.
pub struct Blocks { file: HANDLE, pub len: usize, cache: VecDeque<(usize, Vec<u8>)> }
impl Blocks {
    fn get(file: HANDLE, at: usize, out: &mut [u8]) -> usize {
        let mut o = OVERLAPPED::default();
        (o.Anonymous.Anonymous.Offset, o.Anonymous.Anonymous.OffsetHigh) = (at as u32, (at as u64 >> 32) as u32);
        let mut n = 0;
        if unsafe { ReadFile(file, Some(out), Some(&mut n), Some(&mut o)) }.is_ok() { n as usize } else { 0 }
    }
    pub fn read(&mut self, mut at: usize, mut out: &mut [u8]) -> bool {
        if at.checked_add(out.len()).is_none_or(|end| end > self.len) { return false }
        while !out.is_empty() {
            let nr = at / BLOCK;
            if !self.cache.iter().any(|c| c.0 == nr) {
                let mut block = vec![0; BLOCK.min(self.len - nr * BLOCK)];
                if Self::get(self.file, nr * BLOCK, &mut block) != block.len() { return false }
                self.cache.push_front((nr, block));
                self.cache.truncate(64);
            }
            let Some((_, block)) = self.cache.iter().find(|c| c.0 == nr) else { return false };
            let from = at - nr * BLOCK;
            let n = out.len().min(block.len() - from);
            out[..n].copy_from_slice(&block[from..from + n]);
            (at, out) = (at + n, &mut out[n..]);
        }
        true
    }
}

#[derive(Deserialize, Clone, Debug)]
struct Tile { k: u64, p: i32, full: [i32; 2], at: [i32; 2], size: [i32; 2], o: usize }
impl Tile {
    fn fits(&self, room: usize) -> bool {
        let [w, h] = self.size;
        (1..=8192).contains(&w) && (1..=8192).contains(&h) && self.full.iter().all(|v| (1..=400_000).contains(v))
            && self.o.is_multiple_of(4) && self.o.checked_add(w as usize * h as usize * 4).is_some_and(|end| end <= room)
    }
}

#[derive(Default)]
struct Inbox {
    orders: VecDeque<Value>,
    tiles: VecDeque<Tile>,
    drawing: Option<u64>,
    /// Zuletzt gemeldete Bilder. Die Meldung ist vielleicht noch unterwegs, dann stehen sie wieder auf der Wunschliste.
    /// Noch einmal zeichnen darf man sie nicht: Die Anzeige kopiert gerade aus demselben Speicher.
    done: VecDeque<u64>,
    gone: bool,
}
impl Inbox {
    fn finished(&mut self, k: u64) { self.done.push_front(k); self.done.truncate(256); }
}
#[derive(Default)]
struct Shared { inbox: Mutex<Inbox>, bell: Condvar, stale: AtomicBool }

struct Out(Mutex<std::fs::File>);
impl Out {
    fn send(&self, kind: u8, v: &Value) {
        let mut text = v.to_string();
        // Zu viel für eine Antwort: dann lieber keine, sonst endete die Verbindung.
        if text.len() >= ANSWER { if v["id"].is_null() { return } text = json!({"id": v["id"], "err": "big"}).to_string() }
        let mut frame = Vec::with_capacity(text.len() + 5);
        frame.extend_from_slice(&(text.len() as u32 + 1).to_le_bytes());
        frame.push(kind);
        frame.extend_from_slice(text.as_bytes());
        if self.0.lock().is_ok_and(|mut f| f.write_all(&frame).is_err()) { std::process::exit(0) }
    }
    fn page(&self, v: Value) { self.send(b'J', &v) }
    fn host(&self, v: Value) { self.send(b'H', &v) }
}

/// So viel nimmt der Browser auf einmal an. Mehr hielte sein Fenster spürbar auf.
pub(crate) const ANSWER: usize = 16 << 20;
/// Aufträge kommen vom Browser und dürfen größer sein, etwa viele Zeichnungen auf einmal.
const ORDER: usize = 256 << 20;
pub(crate) fn frame(pipe: &mut impl Read, most: usize) -> Option<Vec<u8>> {
    let mut len = [0; 4];
    pipe.read_exact(&mut len).ok()?;
    let len = u32::from_le_bytes(len) as usize;
    if len > most { return None }
    let mut data = vec![0; len];
    pipe.read_exact(&mut data).ok()?;
    Some(data)
}

unsafe extern "C" fn paused(p: *mut Pause) -> i32 { unsafe { (*((*p).param as *const AtomicBool)).load(Ordering::Relaxed) as i32 } }

/// Einstieg aus `main`: `pellucid.exe --pdf-worker <lesen> <schreiben> <dll>`.
pub fn run(args: &[String]) {
    let handle = |i: usize| args.get(i).and_then(|a| a.parse::<usize>().ok()).unwrap_or(0) as RawHandle;
    let (mut input, output) = unsafe { (std::fs::File::from_raw_handle(handle(0)), std::fs::File::from_raw_handle(handle(1))) };
    let out = Arc::new(Out(Mutex::new(output)));
    let shared = Arc::new(Shared::default());
    let (s, o) = (shared.clone(), out.clone());
    // Liest nebenbei, damit ein neuer Wunsch ein Bild anhalten kann, das niemand mehr braucht.
    std::thread::spawn(move || {
        while let Some(data) = frame(&mut input, ORDER) {
            let Ok(mut v) = serde_json::from_slice::<Value>(&data) else { continue };
            let Ok(mut inbox) = s.inbox.lock() else { return };
            if v["cmd"] == "want" {
                let mut wanted: VecDeque<Tile> = serde_json::from_value(v["tiles"].take()).unwrap_or_default();
                wanted.retain(|t| !inbox.done.contains(&t.k));
                let now = inbox.drawing;
                let old = std::mem::replace(&mut inbox.tiles, wanted);
                if now.is_some() && !inbox.tiles.iter().any(|t| Some(t.k) == now) { s.stale.store(true, Ordering::Relaxed) }
                inbox.tiles.retain(|t| Some(t.k) != now);
                let dropped: Vec<u64> = old.iter().filter(|t| !inbox.tiles.iter().any(|n| n.k == t.k)).map(|t| t.k).collect();
                for k in &dropped { inbox.finished(*k) }
                drop(inbox);
                if !dropped.is_empty() { o.page(json!({"ev": "drop", "k": dropped})) }
            } else { inbox.orders.push_back(v) }
            s.bell.notify_one();
        }
        if let Ok(mut i) = s.inbox.lock() { i.gone = true }
        s.bell.notify_one();
        std::process::exit(0);
    });
    let Some(f) = args.get(2).and_then(|dll| Pdfium::load(dll)) else { return out.host(json!({"failed": "library"})) };
    let config = crate::ffi::Config { version: 2, fonts: std::ptr::null_mut(), isolate: std::ptr::null_mut(), slot: 0 };
    unsafe { (f.FPDF_InitLibraryWithConfig)(&config as *const _ as Ptr) };
    Worker { f, out, shared, engine: None, stream: None, pixels: std::ptr::null_mut(), room: 0, ready: false, asking: false, tried: usize::MAX, told: 0, ops: vec![], search: None }.run();
}

struct Search { nr: u64, text: String, next: i32, total: usize }

struct Worker {
    f: &'static Pdfium,
    out: Arc<Out>,
    shared: Arc<Shared>,
    engine: Option<Box<Engine>>,
    /// Läuft noch ein, dieselben Daten wie im Dokument.
    stream: Option<Stream>,
    pixels: *mut u8,
    room: usize,
    ready: bool,
    /// Wartet auf ein Passwort.
    asking: bool,
    tried: usize,
    told: usize,
    ops: Vec<Step>,
    search: Option<Search>,
}

enum Next { Order(Value), Tile(Tile), Idle }

impl Worker {
    fn run(&mut self) {
        loop {
            match self.next() {
                Some(Next::Order(v)) => self.order(v),
                Some(Next::Tile(t)) => self.draw(t),
                Some(Next::Idle) => {
                    self.arriving();
                    self.search_on();
                }
                None => return,
            }
        }
    }
    fn next(&mut self) -> Option<Next> {
        let shared = self.shared.clone();
        let mut inbox = shared.inbox.lock().ok()?;
        loop {
            if inbox.gone { return None }
            if let Some(v) = inbox.orders.pop_front() { return Some(Next::Order(v)) }
            if self.ready && let Some(i) = inbox.tiles.iter().position(|t| self.engine.as_mut().is_some_and(|e| !e.early() || e.page_there(t.p))) {
                let t = inbox.tiles.remove(i)?;
                inbox.drawing = Some(t.k);
                shared.stale.store(false, Ordering::Relaxed);
                return Some(Next::Tile(t));
            }
            let coming = self.stream.is_some() && !self.asking;
            if self.ready && self.search.is_some() { return Some(Next::Idle) }
            if coming {
                let (guard, late) = shared.bell.wait_timeout(inbox, Duration::from_millis(12)).ok()?;
                inbox = guard;
                if late.timed_out() { return Some(Next::Idle) }
            } else { inbox = shared.bell.wait(inbox).ok()? }
        }
    }

    // ---- Öffnen

    fn start(&mut self, v: &Value) {
        let handle = |k: &str| HANDLE(v[k].as_u64().unwrap_or(0) as usize as *mut c_void);
        self.room = v["room"].as_u64().unwrap_or(0) as usize;
        if self.room > 0 { self.pixels = unsafe { MapViewOfFile(handle("pixels"), FILE_MAP_WRITE, 0, 0, self.room).Value } as *mut u8 }
        if self.pixels.is_null() { self.room = 0 }
        self.ops = serde_json::from_value(v["ops"].clone()).unwrap_or_default();
        let data = if v["stream"].is_u64() {
            self.stream = Stream::open(handle("stream"));
            Stream::open(handle("stream2")).map(Data::Stream)
        } else {
            let (file, len) = (handle("file"), v["len"].as_u64().unwrap_or(0));
            if len <= WHOLE {
                let mut all = vec![0; len as usize];
                (Blocks::get(file, 0, &mut all) == all.len()).then_some(Data::Whole(all))
            } else { Some(Data::File(Blocks { file, len: len as usize, cache: VecDeque::new() })) }
        };
        let Some(data) = data else { return self.fail("read") };
        let mut engine = Engine::new(self.f, data);
        engine.turn = v["turn"].as_i64().unwrap_or(0).rem_euclid(4) as i32;
        if let Some(p) = v["password"].as_str() { engine.password = p.bytes().filter(|b| *b != 0).chain([0]).collect() }
        for x in v["extra"].as_array().into_iter().flatten() { keep(&mut engine, x) }
        self.engine = Some(engine);
        if self.stream.is_some() { self.arriving() } else { self.open() }
    }
    fn fail(&mut self, why: &str) {
        (self.ready, self.stream) = (false, None);
        self.out.host(json!({"failed": why}));
        self.out.page(json!({"ev": "failed", "why": why}));
    }
    /// Das ganze Dokument ist da.
    fn open(&mut self) {
        let Some(e) = &mut self.engine else { return };
        let result = e.open();
        self.opened(result);
    }
    fn opened(&mut self, result: Opened) {
        let Some(e) = &mut self.engine else { return };
        match result {
            Opened::Yes => {
                let known = e.password.len() > 1;
                self.asking = false;
                if known { self.out.host(json!({"unlocked": String::from_utf8_lossy(&e.password[..e.password.len() - 1])})) }
                if !e.early() { for op in &self.ops { e.step(op); } }
                let first = e.size(0);
                // Viele Seiten nachzumessen dauert. Das erste Bild soll darauf nicht warten.
                let few = if e.early() { 1 } else { e.count.min(24) };
                let sizes: Vec<_> = (0..few).map(|i| e.size(i)).collect();
                self.out.page(json!({"ev": "open", "count": e.count, "sizes": sizes, "rest": first, "title": e.title(), "signed": e.signatures() > 0, "form": e.form_kind(), "early": e.early()}));
                self.ready = true;
                if !e.early() && few < e.count && let Ok(mut i) = self.shared.inbox.lock() { i.orders.push_back(json!({"cmd": "sizes"})) }
            }
            Opened::Password => {
                let again = e.password.len() > 1;
                (self.asking, self.ready) = (true, false);
                self.out.page(json!({"ev": "password", "again": again}));
            }
            Opened::Waiting => {}
            Opened::Broken => self.fail("broken"),
        }
    }
    /// Kommt noch etwas an? Meldet den Fortschritt und öffnet, sobald es geht.
    fn arriving(&mut self) {
        let Some(s) = &self.stream else { return };
        let (state, len) = (s.state(), s.len());
        match state {
            State::Failed => { if self.ready { self.stream = None; self.out.page(json!({"ev": "cut"})) } else { self.fail("net") } }
            State::Done => {
                self.stream = None;
                self.open();
            }
            State::Loading => {
                if len / (1 << 18) != self.told { self.told = len / (1 << 18); self.out.page(json!({"ev": "loading", "have": len})) }
                if !self.ready && len != self.tried && let Some(e) = &mut self.engine {
                    self.tried = len;
                    let result = e.open_early();
                    if !matches!(result, Opened::Broken) { self.opened(result) }
                }
            }
        }
    }

    // ---- Arbeiten

    fn draw(&mut self, t: Tile) {
        let good = t.fits(self.room) && self.engine.as_mut().is_some_and(|e| {
            let mut pause = Pause { version: 1, now: paused, param: &self.shared.stale as *const _ as Ptr };
            e.draw(t.p, t.full, t.at, t.size, unsafe { self.pixels.add(t.o) }, &mut pause)
        });
        let stale = self.shared.inbox.lock().is_ok_and(|mut i| { i.drawing = None; i.finished(t.k); self.shared.stale.swap(false, Ordering::Relaxed) });
        // Angehalten oder nicht: Erst jetzt darf der Platz neu vergeben werden.
        if stale { self.out.page(json!({"ev": "drop", "k": [t.k]})) } else { self.out.page(json!({"ev": "tile", "k": t.k, "ok": good})) }
    }

    fn search_on(&mut self) {
        let (Some(s), Some(e), true) = (&mut self.search, &mut self.engine, self.ready) else { return };
        let begin = std::time::Instant::now();
        let mut found = vec![];
        while s.next < e.count && begin.elapsed() < Duration::from_millis(10) {
            if !e.early() || e.page_there(s.next) {
                let hits = e.find(s.next, &s.text);
                s.total += hits.len();
                if !hits.is_empty() { found.push(json!([s.next, hits.len()])) }
            }
            s.next += 1;
        }
        let done = s.next >= e.count || s.total > 100_000;
        self.out.page(json!({"ev": "found", "nr": s.nr, "pages": found, "total": s.total, "done": done}));
        if done { self.search = None }
    }

    fn order(&mut self, v: Value) {
        let (cmd, id, page) = (v["cmd"].as_str().unwrap_or_default(), v["id"].clone(), v["page"].as_i64().unwrap_or(-1) as i32);
        match cmd {
            "start" => return self.start(&v),
            "password" => {
                if let (Some(e), Some(p)) = (&mut self.engine, v["text"].as_str()) { e.password = p.bytes().filter(|b| *b != 0).chain([0]).collect() }
                self.asking = false;
                return if self.stream.is_some() { self.tried = usize::MAX; self.arriving() } else { self.open() };
            }
            "file" => { if let Some(e) = &mut self.engine { keep(e, &v) } return }
            _ => {}
        }
        let Some(e) = self.engine.as_mut().filter(|_| self.ready) else {
            if cmd == "plain" || cmd == "save" { self.out.host(json!({"id": id, "err": "closed"})) }
            return if id.is_null() { } else { self.out.page(json!({"id": id, "err": "closed"})) };
        };
        let there = page < 0 || !e.early() || e.page_there(page);
        let answer = match cmd {
            // Antwortet erst, wenn das Bild davor fertig ist.
            "ping" => json!(true),
            "sizes" => return self.out.page(json!({"ev": "sizes", "sizes": e.sizes()})),
            "turn" => {
                e.turn = v["turn"].as_i64().unwrap_or(0).rem_euclid(4) as i32;
                json!({"sizes": e.sizes()})
            }
            "text" if there => json!({"runs": e.text(page), "links": e.links(page), "marks": e.marks(page)}),
            "text" => json!({"runs": [], "links": [], "marks": [], "later": true}),
            "rects" => json!(e.rects(page, v["from"].as_i64().unwrap_or(0) as i32, v["count"].as_i64().unwrap_or(0) as i32)),
            "hits" => {
                let hits = e.find(page, v["text"].as_str().unwrap_or_default());
                json!(hits.into_iter().take(2000).map(|[a, n]| e.rects(page, a, n)).collect::<Vec<_>>())
            }
            "target" => e.target(page, v["y"].as_f64().unwrap_or(0.0)),
            "outline" => e.outline(),
            "find" => {
                let text = v["text"].as_str().unwrap_or_default().chars().take(400).collect::<String>();
                self.search = (!text.trim().is_empty()).then(|| Search { nr: v["nr"].as_u64().unwrap_or(0), text, next: 0, total: 0 });
                return;
            }
            // Nur was der Browser verlangt, geht an ihn: Text für die KI und zum Kopieren.
            "plain" => {
                let limit = v["limit"].as_u64().unwrap_or(0) as usize;
                let (mut text, mut nr) = (String::new(), v["from"].as_i64().unwrap_or(0) as i32);
                while nr < e.count && text.len() < limit {
                    if nr > 0 && v["marked"] == true { text.push_str(&format!("\n\n[{}]\n", nr + 1)) }
                    if !e.early() || e.page_there(nr) { text.push_str(&e.plain(nr)); text.push('\n') }
                    nr += 1;
                }
                let v = json!({"id": id, "ok": {"text": text, "next": nr, "count": e.count}});
                return if v["id"].is_string() { self.out.host(v) } else { self.out.page(v) };
            }
            "apply" => {
                let op = serde_json::from_value::<Step>(v["op"].clone()).ok();
                let good = !e.early() && op.as_ref().is_some_and(|op| e.step(op));
                if good && let Some(op) = op { self.ops.push(op) }
                json!({"ok": good, "count": e.count, "sizes": if v["sizes"] == true { json!(e.sizes()) } else { Value::Null }})
            }
            // Rückgängig: von vorn öffnen und alles bis auf das Zurückgenommene noch einmal.
            "rebuild" => {
                self.ops = serde_json::from_value(v["ops"].clone()).unwrap_or_default();
                let good = matches!(e.open(), Opened::Yes);
                if good { for op in &self.ops { e.step(op); } }
                json!({"ok": good, "count": e.count, "sizes": e.sizes()})
            }
            "save" => {
                let mut sink = Sink { file: HANDLE(v["handle"].as_u64().unwrap_or(0) as usize as *mut c_void), at: 0, good: true, rest: Vec::with_capacity(1 << 20) };
                let good = e.save(write_block, &mut sink as *mut Sink as Ptr) && sink.flush() && sink.good;
                return self.out.host(json!({"id": id, "ok": {"good": good, "len": sink.at}}));
            }
            _ => return,
        };
        if !id.is_null() { self.out.page(json!({"id": id, "ok": answer})) }
    }
}

fn keep(e: &mut Engine, v: &Value) {
    let Some(s) = Stream::open(HANDLE(v["handle"].as_u64().unwrap_or(0) as usize as *mut c_void)) else { return };
    e.keep(v["file"].as_u64().unwrap_or(0) as u32, s.bytes().to_vec());
}

struct Sink { file: HANDLE, at: u64, good: bool, rest: Vec<u8> }
impl Sink {
    fn flush(&mut self) -> bool {
        let mut part = self.rest.as_slice();
        while !part.is_empty() {
            let mut o = OVERLAPPED::default();
            (o.Anonymous.Anonymous.Offset, o.Anonymous.Anonymous.OffsetHigh) = (self.at as u32, (self.at >> 32) as u32);
            let mut n = 0;
            if unsafe { WriteFile(self.file, Some(part), Some(&mut n), Some(&mut o)) }.is_err() || n == 0 { self.good = false; return false }
            self.at += n as u64;
            part = &part[(n as usize).min(part.len())..];
        }
        self.rest.clear();
        true
    }
}
unsafe extern "C" fn write_block(this: *mut FileWrite, data: *const u8, len: u32) -> i32 {
    unsafe {
        let sink = &mut *((*this).param as *mut Sink);
        sink.rest.extend_from_slice(std::slice::from_raw_parts(data, len as usize));
        (sink.rest.len() < 1 << 20 || sink.flush()) as i32
    }
}
