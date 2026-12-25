use super::*;

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pellucid-schild-{name}-{}", std::process::id()));
    _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn conditions_follow_nesting() {
    let text = "a\n!#if env_firefox\nb\n!#if env_chromium\nc\n!#endif\n!#else\nd\n!#endif\n!#if !cap_html_filtering && env_chromium\ne\n!#endif\nf";
    assert_eq!(lists::conditions(text), "a\nd\ne\nf\n");
}

#[test]
fn hosts() {
    assert_eq!(host("https://user:x@www.Orf.at:8080/a?b=https://c.at"), "orf.at");
    assert_eq!(host("pellucid:start"), "");
    assert!(covers("orf.at", "sport.orf.at") && !covers("orf.at", "dorf.at"));
}

/// Der ganze Weg mit den echten Listen: übersetzen, blocken, Ausnahmen, kaputte Dateien.
#[test]
fn real_lists() {
    let dir = dir("echt");
    let shield = Shield::open(&dir);
    let ad = "https://securepubads.g.doubleclick.net/tag/js/gpt.js";
    assert!(!shield.block(ad, "https://www.derstandard.at/", Kind::Script), "ohne Listen geht alles durch");
    shield.load();
    assert!(shield.block(ad, "https://www.derstandard.at/", Kind::Script));
    assert!(!shield.block(ad, "https://www.derstandard.at/", Kind::Document), "Hauptdokumente nie");
    assert!(!shield.block("https://upload.wikimedia.org/a.png", "https://de.wikipedia.org/", Kind::Image));
    assert!(matches!(shield.check("https://www.google-analytics.com/analytics.js", "https://example.com/", Kind::Script), Verdict::Replace { .. }));
    let log = "https://play.google.com/log?format=json&hasfast=true&authuser=0";
    assert!(shield.block(log, "https://www.google.com/", Kind::Xhr));
    assert!(!shield.block(log, "https://consent.google.com/c/o", Kind::Xhr), "sonst lässt sich die Zustimmung nicht abwählen");
    let yt = shield.document_script("https://www.youtube.com/", false).unwrap().1;
    assert!(yt.contains("function safeSelf"), "Scriptlets fehlen");

    shield.set_site("www.derstandard.at", false);
    shield.save_sites();
    assert!(!shield.block(ad, "https://www.derstandard.at/", Kind::Script));
    drop(shield);

    // Kaputte Dateien: Start klappt trotzdem, die Ausnahme bleibt.
    for file in fs::read_dir(dir.join("shield")).unwrap().flatten() {
        if file.file_name() != "sites.json" { fs::write(file.path(), b"kaputt").unwrap() }
    }
    fs::write(dir.join("shield/state.json"), b"{\"checked\":99999999999999,\"lists\":{\"easylist\":\"x\"}}").unwrap();
    fs::write(dir.join("shield/easylist.txt.gz"), b"kaputt").unwrap();
    let shield = Shield::open(&dir);
    shield.load();
    assert!(!shield.active_for("https://derstandard.at/x") && shield.block(ad, "https://orf.at/", Kind::Script));
    drop(shield);
    _ = fs::remove_dir_all(dir);
}

/// Messwerte: cargo test --release -p pellucid-shield messen -- --ignored --nocapture
/// Anfragen aus `PELLUCID_REQUESTS` (Zeilen `art<TAB>dokument<TAB>adresse`).
#[test]
#[ignore]
fn messen() {
    use std::time::Instant;
    let dir = dir("messen");
    for start in ["kalt", "warm", "warm"] {
        let shield = Shield::open(&dir);
        let t = Instant::now();
        shield.load();
        println!("{start}: {:?}", t.elapsed());
    }
    for f in fs::read_dir(dir.join("shield")).unwrap().flatten() { println!("{:?} {}", f.file_name(), f.metadata().unwrap().len()) }
    let shield = Shield::open(&dir);
    shield.load();
    for page in ["https://de.wikipedia.org/", "https://www.youtube.com/", "https://www.derstandard.at/", "https://www.spiegel.de/", "https://www.google.com/search?q=a", "https://github.com/"] {
        let t = Instant::now();
        let script = shield.document_script(page, false);
        let c = shield.cosmetics(page);
        println!("{page}: {:?}, {} Bytes (CSS {}, Scriptlets {}, Regeln {})", t.elapsed() / 2, script.map_or(0, |s| s.1.len()), c.css.len(), c.script.len(), c.rules.len());
    }
    if let Some(file) = std::env::var_os("PELLUCID_REQUESTS") {
        let text = fs::read_to_string(file).unwrap();
        // Mit Pausen, weil der Fenster-Thread zwischen den Anfragen anderes tut und die Zwischenspeicher dann kalt sind.
        for (round, pause) in [(1, 0), (2, 0), (3, 2)] {
            let mut times: Vec<_> = text.lines().filter_map(|l| {
                let mut p = l.split('\t');
                let kind = match p.next()? { "script" => Kind::Script, "image" => Kind::Image, "xhr" => Kind::Xhr, "frame" => Kind::Frame, "ping" => Kind::Ping, "style" => Kind::Stylesheet, _ => Kind::Other };
                let (page, url) = (p.next()?, p.next()?);
                if pause > 0 { std::thread::sleep(Duration::from_millis(pause)) }
                let t = Instant::now();
                let hit = shield.block(url, page, kind);
                Some((t.elapsed(), hit))
            }).collect();
            let hits = times.iter().filter(|t| t.1).count();
            let sum: Duration = times.iter().map(|t| t.0).sum();
            times.sort();
            let n = times.len();
            println!("Runde {round}: {n} Anfragen, {hits} geblockt, Mittel {:?}, Median {:?}, 99 % {:?}, längste {:?}", sum / n as u32, times[n / 2].0, times[n * 99 / 100].0, times[n - 1].0);
        }
    }
    drop(shield);
    _ = fs::remove_dir_all(dir);
}
