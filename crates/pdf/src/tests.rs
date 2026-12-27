use crate::{host::{Message, Worker}, library, worker};
use serde_json::{Value, json};
use std::{path::PathBuf, sync::mpsc::{Receiver, channel}, time::Duration};
use windows::Win32::{Foundation::{HANDLE, INVALID_HANDLE_VALUE}, System::Memory::*};

/// Im Test spielt eine kleine exe den Browser: `examples/pdf-worker.rs`.
fn exe() -> PathBuf {
    // Gegen die echte exe prüfen: `PELLUCID_PDF_EXE=...\\pellucid.exe`.
    if let Some(exe) = std::env::var_os("PELLUCID_PDF_EXE") { return exe.into() }
    let me = std::env::current_exe().unwrap();
    me.ancestors().map(|p| p.join("examples").join("pdf-worker.exe")).find(|p| p.exists()).expect("erst `cargo build -p pellucid-pdf --examples`")
}
fn dir() -> PathBuf { std::env::temp_dir().join("pellucid-pdf-test") }

struct Doc { w: Worker, rx: Receiver<Message>, pixels: *const u8, id: i64 }
impl Doc {
    fn open(pdf: &[u8]) -> Doc {
        let (tx, rx) = channel();
        let w = Worker::spawn(&exe(), &library::ready(&dir()).unwrap(), move |m| _ = tx.send(m)).unwrap();
        let mut s = crate::stream::Stream::new().unwrap();
        assert!(s.push(pdf));
        s.finish(true);
        let section = unsafe { CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, 32 << 20, None) }.unwrap();
        let pixels = unsafe { MapViewOfFile(section, FILE_MAP_READ, 0, 0, 0).Value } as *const u8;
        w.send(&json!({"cmd": "start", "stream": w.give_memory(s.handle(), false), "stream2": w.give_memory(s.handle(), false), "pixels": w.give_memory(section, true), "room": 32 << 20}));
        Doc { w, rx, pixels, id: 0 }
    }
    fn until(&self, f: impl Fn(&Value) -> bool) -> Value {
        loop {
            let v = match self.rx.recv_timeout(Duration::from_secs(20)).expect("keine Antwort") {
                Message::Page(t) => serde_json::from_str(&t).unwrap(),
                Message::Host(v) => v,
                Message::Gone => json!({"gone": true}),
            };
            if f(&v) { return v }
            assert!(v["gone"].is_null(), "Prozess ist weg");
        }
    }
    fn event(&self, name: &str) -> Value { self.until(|v| v["ev"] == name) }
    fn ask(&mut self, mut v: Value) -> Value {
        self.id += 1;
        let id = self.id;
        v["id"] = json!(id);
        self.w.send(&v);
        self.until(|v| v["id"] == id)["ok"].clone()
    }
    fn apply(&mut self, op: Value) -> Value { let r = self.ask(json!({"cmd": "apply", "op": op})); assert_eq!(r["ok"], true, "{r}"); r }
    fn save(&mut self) -> Vec<u8> {
        let path = dir().join(format!("out-{}-{}.pdf", self.w.pid(), self.id));
        let file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(&path).unwrap();
        self.w.send(&json!({"cmd": "save", "id": "s", "handle": self.w.give_file(&file)}));
        assert_eq!(self.until(|v| v["id"] == "s")["ok"]["good"], true);
        drop(file);
        let data = std::fs::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        data
    }
    fn tile(&self, page: i32) -> [u64; 3] {
        static KEY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1000);
        let k = KEY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.w.send(&json!({"cmd": "want", "tiles": [{"k": k, "p": page, "full": [300, 400], "at": [0, 0], "size": [300, 400], "o": 0}]}));
        assert_eq!(self.event("tile")["ok"], true);
        let p = unsafe { std::slice::from_raw_parts(self.pixels, 300 * 400 * 4) };
        let mut sum = [0; 3];
        for c in p.as_chunks::<4>().0 { for i in 0..3 { sum[i] += 255 - c[i] as u64 } }
        sum
    }
}

/// Kleines PDF mit `texts` als Seiten, von Hand gebaut. Auf der ersten Seite steht ein Textfeld und ein Kästchen.
pub fn sample(texts: &[&str]) -> Vec<u8> {
    let n = texts.len();
    let kids: String = (0..n).map(|i| format!("{} 0 R ", 10 + i * 2)).collect();
    let mut objects = vec![
        (1, "<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R 5 0 R]/DR<</Font<</F1 3 0 R>>>>/DA(/F1 12 Tf 0 g)>>/OpenAction<</S/JavaScript/JS(app.alert\\(1\\))>>>>".to_owned()),
        (2, format!("<</Type/Pages/Count {n}/Kids[{kids}]>>")),
        (3, "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into()),
        (4, "<</Type/Annot/Subtype/Widget/FT/Tx/T(name)/Rect[50 50 250 70]/F 4/P 10 0 R/DA(/F1 12 Tf 0 g)>>".into()),
        (5, "<</Type/Annot/Subtype/Widget/FT/Btn/T(ja)/Rect[50 20 70 40]/F 4/P 10 0 R/AS/Off/AP<</N<</Ja 6 0 R/Off 7 0 R>>>>>>".into()),
        (6, "<</Type/XObject/Subtype/Form/BBox[0 0 20 20]/Length 23>>stream\n1 0 0 rg 0 0 20 20 re f\nendstream".into()),
        (7, "<</Type/XObject/Subtype/Form/BBox[0 0 20 20]/Length 0>>stream\n\nendstream".into()),
        (8, "<</Type/Annot/Subtype/Link/Rect[0 380 100 400]/A<</S/URI/URI(javascript:alert\\(1\\))>>>>".into()),
        (9, "<</Type/Annot/Subtype/Link/Rect[100 380 200 400]/A<</S/URI/URI(https://example.com/a)>>>>".into()),
    ];
    for (i, t) in texts.iter().enumerate() {
        let annots = if i == 0 { "/Annots[4 0 R 5 0 R 8 0 R 9 0 R]" } else { "" };
        objects.push((10 + i * 2, format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 400]/Resources<</Font<</F1 3 0 R>>>>/Contents {} 0 R{annots}>>", 11 + i * 2)));
        let s = format!("BT /F1 20 Tf 40 300 Td ({t}) Tj ET");
        objects.push((11 + i * 2, format!("<</Length {}>>stream\n{s}\nendstream", s.len())));
    }
    let (mut out, mut at) = (b"%PDF-1.7\n".to_vec(), vec![]);
    for (nr, body) in &objects { at.push(out.len()); out.extend(format!("{nr} 0 obj\n{body}\nendobj\n").bytes()) }
    let start = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for a in at { out.extend(format!("{a:010} 00000 n \n").bytes()) }
    out.extend(format!("trailer<</Size {}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n", objects.len() + 1).bytes());
    out
}

#[test]
fn reads_draws_and_finds() {
    let mut d = Doc::open(&sample(&["Hallo Welt", "Zweite Seite", "Welt am Ende"]));
    let open = d.event("open");
    assert_eq!((open["count"].as_i64(), open["sizes"][1][0].as_f64()), (Some(3), Some(300.0)));
    assert!(d.tile(0)[0] > 1000);
    let t = d.ask(json!({"cmd": "text", "page": 0}));
    assert_eq!(t["runs"][0]["s"], "Hallo Welt");
    // Skripte und Programme kommen als Ziel nie durch.
    let urls: Vec<_> = t["links"].as_array().unwrap().iter().map(|l| l["url"].as_str().unwrap()).collect();
    assert_eq!(urls, ["https://example.com/a"]);
    d.w.send(&json!({"cmd": "find", "nr": 1, "text": "wELT"}));
    let f = d.event("found");
    assert_eq!((f["total"].as_i64(), f["done"].as_bool()), (Some(2), Some(true)));
    let hit = d.ask(json!({"cmd": "hits", "page": 2, "text": "welt"}))[0][0].clone();
    assert!((hit[0].as_f64().unwrap() - 40.0).abs() < 3.0 && hit[1].as_f64().unwrap() < 100.0, "{hit}");
}

#[test]
fn edits_survive_saving() {
    let mut d = Doc::open(&sample(&["Eins", "Zwei", "Drei"]));
    d.event("open");
    let clean = d.tile(0);
    d.apply(json!({"do": "highlight", "page": 0, "rects": [[40, 80, 60, 25]], "color": [255, 220, 80]}));
    d.apply(json!({"do": "ink", "page": 0, "strokes": [[20, 200, 100, 220, 200, 200]], "color": [20, 60, 200], "width": 3}));
    d.apply(json!({"do": "note", "page": 0, "x": 200, "y": 100, "text": "Bitte prüfen"}));
    d.apply(json!({"do": "field", "page": 0, "index": 0, "text": "Weiß"}));
    d.apply(json!({"do": "field", "page": 0, "index": 1, "on": true}));
    d.apply(json!({"do": "move", "page": 2, "to": 0}));
    d.apply(json!({"do": "delete", "pages": [2]}));
    d.apply(json!({"do": "turn", "page": 0, "by": 1}));
    assert!(d.tile(1)[2] > clean[2] + 50_000);
    let saved = d.save();
    let mut e = Doc::open(&saved);
    let open = e.event("open");
    assert_eq!((open["count"].as_i64(), open["sizes"][0][0].as_f64()), (Some(2), Some(400.0)));
    let t = e.ask(json!({"cmd": "text", "page": 1}));
    assert_eq!(t["runs"][0]["s"], "Eins");
    let marks = t["marks"].as_array().unwrap();
    let find = |k: &str| marks.iter().find(|m| m["kind"] == k).unwrap_or_else(|| panic!("{k} fehlt: {marks:?}"));
    assert_eq!((find("text")["text"].as_str(), find("check")["on"].as_bool(), find("note")["text"].as_str()), (Some("Weiß"), Some(true), Some("Bitte prüfen")));
    assert!(find("highlight")["b"][0].as_f64().is_some_and(|x| (x - 40.0).abs() < 1.0) && find("ink")["n"].is_number());
    assert!(e.tile(1)[2] > clean[2] + 50_000);
    // Rückgängig bis zum Anfang.
    assert_eq!(d.ask(json!({"cmd": "rebuild", "ops": []}))["count"], 3);
    assert_eq!(d.tile(0), clean);
}

#[test]
fn turned_view_keeps_text_and_marks_in_place() {
    let mut d = Doc::open(&sample(&["Hallo"]));
    d.event("open");
    assert_eq!(d.ask(json!({"cmd": "turn", "turn": 1}))["sizes"][0], json!([400.0, 300.0]));
    let t = d.ask(json!({"cmd": "text", "page": 0}));
    let (b, a) = (t["runs"][0]["b"].clone(), t["runs"][0]["a"].as_i64());
    assert_eq!(a, Some(1));
    // Ein Vierteldreh im Uhrzeigersinn: Was oben links stand, steht oben rechts.
    assert!(b[0].as_f64().unwrap() > 250.0 && b[1].as_f64().unwrap() < 60.0 && b[3].as_f64() > b[2].as_f64(), "{b}");
    d.apply(json!({"turn": 1, "do": "highlight", "page": 0, "rects": [b], "color": [255, 220, 80]}));
    let m = d.ask(json!({"cmd": "text", "page": 0}))["marks"].as_array().unwrap().iter().find(|m| m["kind"] == "highlight").unwrap()["b"].clone();
    for i in 0..4 { assert!((m[i].as_f64().unwrap() - b[i].as_f64().unwrap()).abs() < 1.0, "{m} {b}") }
}

#[test]
fn broken_files_end_in_a_message() {
    let good = sample(&["Hallo"]);
    for bad in [&b"%PDF-1.7\nnichts"[..], &[], &good[..good.len() / 3], &vec![0u8; 100_000][..]] {
        let d = Doc::open(bad);
        let v = d.until(|v| v["ev"] == "failed" || v["ev"] == "open");
        assert!(v["ev"] == "failed" || bad.len() > 100, "{v}");
    }
    // Nach einem Absturz lebt dieser Prozess weiter und erfährt davon.
    let d = Doc::open(&good);
    d.event("open");
    d.w.kill();
    d.until(|v| v["gone"] == true);
}

#[test]
fn the_sandbox_holds() {
    let w = Worker::spawn(&exe(), &PathBuf::from("probe"), |_| ()).unwrap();
    let mut code = 0;
    unsafe {
        let p = windows::Win32::System::Threading::OpenProcess(windows::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION | windows::Win32::System::Threading::PROCESS_SYNCHRONIZE, false, w.pid()).unwrap();
        windows::Win32::System::Threading::WaitForSingleObject(p, 20_000);
        windows::Win32::System::Threading::GetExitCodeProcess(p, &mut code).unwrap();
        _ = windows::Win32::Foundation::CloseHandle(p);
    }
    // Siehe `examples/pdf-worker.rs`: jedes Bit ist etwas, das gelungen ist und nicht gelingen darf.
    assert_eq!(code, 100, "{:b}", code.wrapping_sub(100));
    _ = (worker::SWITCH, HANDLE::default());
}

#[test]
fn many_start_at_once() {
    let dll = library::ready(&dir()).unwrap();
    let all: Vec<_> = (0..6).map(|_| { let dll = dll.clone(); std::thread::spawn(move || Worker::spawn(&exe(), &dll, |_| {}).map(drop)) }).collect();
    for one in all { one.join().unwrap().unwrap(); }
}
/// Nach dem Zurücknehmen hat der Prozess kein Handle mehr, obwohl er noch läuft.
#[test]
fn an_output_comes_back() {
    use std::os::windows::fs::OpenOptionsExt;
    let w = Worker::spawn(&exe(), &library::ready(&dir()).unwrap(), |_| {}).unwrap();
    let path = std::env::temp_dir().join(format!("pellucid-out-{}.tmp", std::process::id()));
    let alone = || std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).is_ok();
    let file = std::fs::File::create(&path).unwrap();
    let theirs = w.give_output(&file);
    drop(file);
    assert!(theirs != 0 && !alone());
    w.take_back(theirs);
    assert!(alone());
    drop(w);
    std::fs::remove_file(&path).unwrap();
}
/// Jeder Prozess hat seinen eigenen Container, sonst dürfte einer den anderen lesen. Beendete geben ihren wieder her.
#[test]
fn no_two_share_a_container() {
    let dll = library::ready(&dir()).unwrap();
    let start = || Worker::spawn(&exe(), &dll, |_| {}).unwrap();
    let all: Vec<_> = (0..3).map(|_| start()).collect();
    let rooms: std::collections::HashSet<_> = all.iter().map(Worker::room).collect();
    assert_eq!(rooms.len(), 3);
}
/// Ist ein Bild fertig und die Meldung noch unterwegs, steht es noch einmal auf der nächsten Wunschliste. Der Prozess darf
/// es dann nicht wieder zeichnen: Die Anzeige kopiert gerade aus demselben Speicher und bekäme eine halb leere Seite.
#[test]
fn a_finished_tile_stays_untouched() {
    let d = Doc::open(&sample(&["Eins", "Zwei"]));
    d.event("open");
    let tile = |k: u64, p: i32, o: usize| json!({"k": k, "p": p, "full": [300, 400], "at": [0, 0], "size": [300, 400], "o": o});
    d.w.send(&json!({"cmd": "want", "tiles": [tile(1, 0, 0)]}));
    assert_eq!(d.event("tile")["k"], 1);
    d.w.send(&json!({"cmd": "want", "tiles": [tile(1, 0, 0), tile(2, 1, 480_000)]}));
    assert_eq!(d.event("tile")["k"], 2, "Bild 1 wurde noch einmal gezeichnet");
}
/// Text und Linien laufen über die Kachelgrenzen, mitten durch die Buchstaben.
#[test]
fn tiles_match_the_whole_page() {
    let lines = vec!["Zeile mit Text"; 40].join(") Tj 0 -7 Td (");
    let pdf = sample(&[&lines, &lines]);
    for scale in [1.7, 2.0, 3.0, 4.0, 5.33] { for page in 0..2 { assert_eq!(compare_tiles(&pdf, page, scale), 0, "Seite {page}, {scale}") } }
}
/// Zeichnet eine Seite am Stück und in Kacheln, jeweils als erstes Bild eines frischen Dokuments, und vergleicht jeden Bildpunkt.
fn compare_tiles(pdf: &[u8], page: i32, scale: f64) -> usize {
    let d = Doc::open(pdf);
    let open = d.event("open");
    let size = |i: usize| (open["sizes"][page as usize][i].as_f64().unwrap() * scale).round() as i32;
    let (w, h) = (size(0), size(1));
    let draw = |d: &Doc, k: u64, y: i32, high: i32| {
        d.w.send(&json!({"cmd": "want", "tiles": [{"k": k, "p": page, "full": [w, h], "at": [0, y], "size": [w, high], "o": 0}]}));
        assert_eq!(d.event("tile")["ok"], true);
        unsafe { std::slice::from_raw_parts(d.pixels as *const [u8; 4], (w * high) as usize) }.to_vec()
    };
    let parts: Vec<_> = (0..).map(|r| r * 640).take_while(|y| *y < h).flat_map(|y| draw(&d, 1 + y as u64, y, 640.min(h - y))).collect();
    let e = Doc::open(pdf);
    e.event("open");
    let whole = draw(&e, 1, 0, h);
    assert!(whole.iter().any(|p| p[0] < 100) && parts.len() == whole.len());
    // Rundung an der Grenze darf einen Bildpunkt eine Spur heller machen, fehlen darf nichts.
    parts.iter().zip(&whole).filter(|(a, b)| (0..3).any(|i| a[i].abs_diff(b[i]) > 8)).count()
}
/// Verschieben und vergrößern trifft dieselbe Anmerkung, auch gedreht und nach dem Speichern.
#[test]
fn marks_move_and_grow() {
    let mut d = Doc::open(&sample(&["Hallo"]));
    d.event("open");
    d.apply(json!({"do": "ink", "page": 0, "strokes": [[100, 200, 140, 220]], "color": [20, 60, 200], "width": 1, "sign": true}));
    d.apply(json!({"do": "note", "page": 0, "x": 200, "y": 100, "text": "Hier"}));
    let mark = |d: &mut Doc, kind: &str| {
        let m = d.ask(json!({"cmd": "text", "page": 0}))["marks"].as_array().unwrap().iter().find(|m| m["kind"] == kind).unwrap_or_else(|| panic!("{kind} fehlt")).clone();
        (m["n"].clone(), [0, 1, 2, 3].map(|i| m["b"][i].as_f64().unwrap()))
    };
    let near = |a: [f64; 4], b: [f64; 4]| assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.6), "{a:?} statt {b:?}");
    let before = d.tile(0);
    let (n, b) = mark(&mut d, "sign");
    near(b, [99.0, 199.0, 42.0, 22.0]);
    d.apply(json!({"do": "shift", "page": 0, "index": n, "at": [b[0], b[1]], "by": [-50, 60], "k": 2}));
    let (m, b) = mark(&mut d, "sign");
    assert_eq!(m, n);
    near(b, [49.0, 259.0, 84.0, 44.0]);
    assert!(d.tile(0)[0] > before[0], "gezeichnet wird noch das alte Bild");
    let (n, b) = mark(&mut d, "note");
    d.apply(json!({"do": "shift", "page": 0, "index": n, "at": [b[0], b[1]], "by": [10, 20], "k": 1}));
    near(mark(&mut d, "note").1, [b[0] + 10.0, b[1] + 20.0, b[2], b[3]]);
    d.ask(json!({"cmd": "turn", "turn": 1}));
    let (n, b) = mark(&mut d, "sign");
    d.apply(json!({"turn": 1, "do": "shift", "page": 0, "index": n, "at": [b[0], b[1]], "by": [30, 5], "k": 0.5}));
    let after = mark(&mut d, "sign").1;
    near(after, [b[0] + 30.0, b[1] + 5.0, b[2] / 2.0, b[3] / 2.0]);
    let saved = d.save();
    let mut e = Doc::open(&saved);
    e.event("open");
    e.ask(json!({"cmd": "turn", "turn": 1}));
    near(mark(&mut e, "sign").1, after);
}

/// Ein leeres Unterschriftsfeld ist noch keine Signatur. Gleich lange Ersetzungen lassen das Verzeichnis der Datei stimmen.
#[test]
fn an_empty_signature_field_is_not_signed() {
    let swap = |pdf: Vec<u8>, a: &[u8], b: &[u8]| {
        assert_eq!(a.len(), b.len());
        let at = pdf.windows(a.len()).position(|w| w == a).unwrap();
        [&pdf[..at], b, &pdf[at + a.len()..]].concat()
    };
    let empty = swap(sample(&["Vertrag"]), b"/FT/Tx/T(name)", b"/FT/Sig/T(ame)");
    let signed = swap(empty.clone(), b"/P 10 0 R/DA(/F1 12 Tf 0 g)>>", b"/P 10 0 R/V<</Contents<A>>>>>");
    assert_eq!(Doc::open(&empty).event("open")["signed"], false);
    assert_eq!(Doc::open(&signed).event("open")["signed"], true);
}
