use super::*;
use crate::tests::{Dir, open};
use serde_json::json;

fn dirs(dir: &Dir) -> ImportDirs {
    let at = |name: &str| {
        let path = dir.0.join(name);
        std::fs::create_dir_all(&path).unwrap();
        path
    };
    ImportDirs { local: at("local"), roaming: at("roaming"), desktop: at("desktop"), programs: vec![at("programme")] }
}
fn put(path: PathBuf, data: impl AsRef<[u8]>) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, data).unwrap();
}
fn app(name: &str, exe: PathBuf, default: bool) -> Installed {
    Installed { name: name.into(), icon: format!("{},4", exe.display()), exe, default }
}
fn marks(url: &str) -> String {
    json!({"roots": {"bookmark_bar": {"name": "Leiste", "children": [{"type": "url", "name": "Seite", "url": url}]}}}).to_string()
}
fn history_db(path: PathBuf, rows: usize) -> Connection {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut db = Connection::open(path).unwrap();
    db.execute_batch("CREATE TABLE urls(url TEXT, title TEXT, visit_count INTEGER, last_visit_time INTEGER, hidden INTEGER)").unwrap();
    let tx = db.transaction().unwrap();
    for i in 0..rows {
        tx.execute("INSERT INTO urls VALUES(?1,'Titel',2,?2,0)", params![format!("https://s{}.example/{i}", i % 900), 13_350_000_000_000_000_i64 + i as i64 * 1_000_000]).unwrap();
    }
    tx.commit().unwrap();
    db
}
const ALL: Want = Want { bookmarks: true, history: true, search: true };

/// Ein Lauf wie aus der Oberfläche, mit allen Profilen.
fn import(store: &crate::Store, source: &Source, want: Want) -> Step<Value> {
    let ids: Vec<String> = source.profiles.iter().map(|p| p.id.clone()).collect();
    let cancel = AtomicBool::new(false);
    store.import(source, &ids, want, &mut Job::new(&cancel, &mut |_| {})).map(|o| o.json())
}

#[test]
fn chromium_and_firefox() {
    let dir = Dir::new("import");
    let dirs = dirs(&dir);
    let chrome = dirs.local.join("Google/Chrome/User Data");
    let bar = json!({"roots": {"sync_transaction_version": "3", "bookmark_bar": {"name": "Leiste", "children": [
        {"type": "url", "name": "ORF", "url": "https://orf.at/", "date_added": "13300000000000000"},
        {"type": "folder", "name": "Schule", "children": [
            {"type": "url", "name": "Fahrplan", "url": "https://bahn.example/"},
            {"type": "url", "name": "Intern", "url": "chrome://settings"}]}]},
        "trash": {"name": "Papierkorb", "children": [{"type": "url", "name": "Weg", "url": "https://weg.example/"}]},
        "custom_root": {"unsorted": {"name": "Unsortiert", "children": [{"type": "url", "name": "Oper", "url": "https://oper.example/"}]}}}});
    put(chrome.join("Default/Bookmarks"), bar.to_string());
    put(chrome.join("Default/AccountBookmarks"), marks("https://konto.example/"));
    put(chrome.join("Default/Secure Preferences"), json!({"default_search_provider_data": {"template_url_data": {"url": "https://duckduckgo.com/?q={searchTerms}"}}}).to_string());
    put(chrome.join("Local State"), json!({"profile": {"last_used": "Profile 1", "info_cache": {"Default": {"name": "Privat"}, "Profile 1": {"name": "Arbeit"}}}}).to_string());
    // Der "Browser" hält die Datenbank exklusiv offen.
    let held = history_db(chrome.join("Profile 1/History"), 1);
    held.execute_batch(
        "INSERT INTO urls VALUES('https://versteckt.example/','x',1,13350000000000000,1);
         INSERT INTO urls VALUES('https://kaputt.example/',CAST(x'ff41' AS TEXT),NULL,13350000000000000,0);
         PRAGMA locking_mode=EXCLUSIVE; BEGIN EXCLUSIVE; COMMIT;",
    )
    .unwrap();

    let ff = dirs.roaming.join("Mozilla/Firefox");
    put(ff.join("profiles.ini"), "[Install1]\nDefault=Profiles/abc.default\n\n[Profile1]\nName=alt\nIsRelative=1\nPath=Profiles/leer.alt\nDefault=1\n\n[Profile0]\nName=default-release\nIsRelative=1\nPath=Profiles/abc.default\nStoreID=g1\n");
    let profile = ff.join("Profiles/abc.default");
    std::fs::create_dir_all(&profile).unwrap();
    std::fs::create_dir_all(ff.join("Profile Groups")).unwrap();
    Connection::open(ff.join("Profile Groups/g1.sqlite")).unwrap()
        .execute_batch("CREATE TABLE Profiles(id INTEGER, path TEXT, name TEXT); INSERT INTO Profiles VALUES(1,'Profiles\\abc.default','Muster')").unwrap();
    let places = Connection::open(profile.join("places.sqlite")).unwrap();
    places
        .execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE moz_places(id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, last_visit_date INTEGER, hidden INTEGER DEFAULT 0);
             CREATE TABLE moz_bookmarks(id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER, parent INTEGER, position INTEGER, title TEXT, dateAdded INTEGER, guid TEXT);
             INSERT INTO moz_places VALUES(1,'https://fuchs.example/','Fuchs',3,1700000000000000,0);
             INSERT INTO moz_places VALUES(2,'https://schlagwort.example/','',0,NULL,0);
             INSERT INTO moz_bookmarks VALUES(1,2,NULL,0,0,'',0,'root________');
             INSERT INTO moz_bookmarks VALUES(2,2,NULL,1,0,'toolbar',0,'toolbar_____');
             INSERT INTO moz_bookmarks VALUES(3,2,NULL,2,0,'Tiere',0,'aaa');
             INSERT INTO moz_bookmarks VALUES(4,1,1,3,0,'Fuchs',1700000000000000,'bbb');
             INSERT INTO moz_bookmarks VALUES(5,2,NULL,1,0,'tags',0,'tags________');
             INSERT INTO moz_bookmarks VALUES(6,2,NULL,5,0,'rot',0,'ccc');
             INSERT INTO moz_bookmarks VALUES(7,1,2,6,0,NULL,0,'ddd');",
        )
        .unwrap();

    let found = sources(&dirs, &[app("Firefox", dirs.programs[0].join("Firefox Nightly/firefox.exe"), true)]);
    let list: Vec<Value> = found.iter().map(Source::json).collect();
    assert_eq!(list.len(), 2, "{list:?}");
    assert_eq!((&list[0]["id"], &list[0]["default"], &list[1]["id"]), (&json!("firefox"), &json!(true), &json!("chrome")));
    assert_eq!(list[0]["profiles"], json!([{"id": "Profiles/abc.default", "name": "Muster", "main": true, "search": null}]));
    assert_eq!(list[1]["profiles"], json!([{"id": "Profile 1", "name": "Arbeit", "main": true, "search": null}, {"id": "Default", "name": "Privat", "main": false, "search": "duckduckgo"}]));

    let store = open(&dir);
    for new in [(4, 2), (0, 0)] {
        let done = import(&store, &found[1], ALL).unwrap();
        assert_eq!((&done["bookmarks"], &done["history"]), (&json!(4), &json!(2)));
        assert_eq!((&done["new_bookmarks"], &done["new_history"]), (&json!(new.0), &json!(new.1)), "zweimal verdoppelt nichts");
        assert_eq!((&done["search"], &done["missing"]), (&json!("duckduckgo"), &json!([])));
    }
    let done = import(&store, &found[0], Want { history: false, ..ALL }).unwrap();
    assert_eq!((&done["bookmarks"], &done["history"]), (&json!(1), &json!(0)));
    import(&store, &found[0], ALL).unwrap();
    let marks = store.command("bookmark.list", &json!({})).unwrap();
    let list: Vec<_> = marks.as_array().unwrap().iter().map(|m| (m["folder"].as_str().unwrap(), m["title"].as_str().unwrap())).collect();
    assert_eq!(list, [("", "Seite"), ("", "ORF"), ("Schule", "Fahrplan"), ("Tiere", "Fuchs"), ("Unsortiert", "Oper")]);
    let history = store.command("history.list", &json!({})).unwrap();
    assert_eq!(history.as_array().unwrap().len(), 3);
    assert_eq!(history[2]["time"], 1_700_000_000_000_i64);
    assert_eq!(store.suggest("fuch", 8)[0].fill, "fuchs.example");

    // Ein unlesbarer Teil wird gemeldet, der Rest trotzdem übernommen.
    drop(held);
    put(chrome.join("Profile 1/History"), "keine Datenbank");
    let partly = import(&store, &found[1], ALL).unwrap();
    assert_eq!((&partly["bookmarks"], &partly["missing"]), (&json!(4), &json!([{"what": "history", "why": "damaged"}])));
    // Nur Verlauf gewählt: Das leere Profil liest sich sauber, das kaputte wird gemeldet.
    let only = import(&store, &found[1], Want { history: true, ..Want::default() }).unwrap();
    assert_eq!((&only["history"], &only["missing"]), (&json!(0), &json!([{"what": "history", "why": "damaged"}])));
    // Andere Tests desselben Laufs haben ihre Kopien vielleicht gerade noch offen.
    let left = || std::fs::read_dir(std::env::temp_dir()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&format!("pellucid-import-{}-", std::process::id()))).count();
    let begin = std::time::Instant::now();
    while left() > 0 && begin.elapsed().as_secs() < 10 { std::thread::sleep(std::time::Duration::from_millis(50)) }
    assert_eq!(left(), 0, "Kopien bleiben nicht liegen");
}

#[test]
fn finds_all_kinds() {
    let dir = Dir::new("finden");
    let dirs = dirs(&dir);
    let mark = |root: PathBuf| put(root.join("Bookmarks"), marks("https://a.example/"));
    mark(dirs.roaming.join("Opera Software/Opera GX Stable")); // alte Ablage ohne Unterordner
    mark(dirs.local.join("Packages/TheBrowserCompany.Arc_x/LocalCache/Local/Arc/User Data/Default"));
    mark(dirs.local.join("Firma/Neuling/User Data/Default"));
    put(dirs.local.join("Firma/Neuling/User Data/Local State"), "{}");
    put(dirs.local.join("Firma/Neuling/Application/neuling.exe"), "");
    mark(dirs.local.join("Angemeldet/User Data/Default"));
    // Eine eingebettete Ansicht ohne Lesezeichen ist kein Browser.
    put(dirs.local.join("CEF/User Data/Default/History"), "");
    put(dirs.local.join("CEF/User Data/Local State"), "{}");
    put(dirs.desktop.join("Tor Browser/Browser/TorBrowser/Data/Browser/profile.default/places.sqlite"), "");
    put(dirs.local.join("Microsoft/Edge/User Data/Default/EncryptedBookmarks2"), "x");
    put(dirs.programs[0].join("Microsoft/Edge/Application/msedge.exe"), "");
    let found = sources(&dirs, &[
        app("Mein Browser", dirs.programs[0].join("Angemeldet/Application/x.exe"), false),
        app("Leerer", dirs.programs[0].join("Leerer/leer.exe"), false),
        app("LibreWolf", dirs.programs[0].join("LibreWolf/librewolf.exe"), false),
    ]);
    let mut names: Vec<_> = found.iter().map(|s| (s.name.as_str(), s.profiles.len())).collect();
    names.sort_unstable();
    assert_eq!(names, [("Arc", 1), ("Leerer", 0), ("LibreWolf", 0), ("Mein Browser", 1), ("Microsoft Edge", 1), ("Neuling", 1), ("Opera GX", 1), ("Tor Browser", 1)]);
    let one = |name: &str| found.iter().find(|s| s.name == name).unwrap();
    assert!(one("Microsoft Edge").icon.ends_with("msedge.exe,0"));
    assert!(one("Neuling").icon.ends_with("neuling.exe,0"));
    assert_eq!(one("Tor Browser").json()["what"], json!(["bookmarks"]));
    assert_eq!(one("Leerer").json()["what"], json!([]));
    let store = open(&dir);
    assert_eq!(import(&store, one("Opera GX"), ALL).unwrap()["bookmarks"], 1);
    assert_eq!(import(&store, one("Microsoft Edge"), ALL).unwrap()["missing"], json!([{"what": "bookmarks", "why": "encrypted"}]));
    assert_eq!(import(&store, one("Leerer"), ALL).err(), Some("gone"));
}

#[test]
fn arc_and_zephium() {
    let json = json!({"sidebar": {"containers": [{"global": {}}, {
        "spaces": ["s", {"title": "Arbeit", "containerIDs": ["unpinned", "u", "pinned", "p"]}],
        "items": ["p", {"id": "p", "childrenIds": ["t", "f"]}, "t", {"id": "t", "title": null, "data": {"tab": {"savedURL": "https://a.example/", "savedTitle": "A"}}},
            "f", {"id": "f", "title": "Ordner", "childrenIds": ["i", "f"], "data": {"list": {}}}, "i", {"id": "i", "title": "Eigener", "data": {"tab": {"savedURL": "https://b.example/"}}},
            {"id": "u", "childrenIds": ["o"]}, {"id": "o", "data": {"tab": {"savedURL": "https://offen.example/"}}}]}]}});
    let mut found = Found::default();
    arc::bookmarks(&json, &mut found);
    let list: Vec<_> = found.bookmarks.iter().map(|b| (b.folder.as_str(), b.title.as_str())).collect();
    assert_eq!(list, [("Arbeit", "A"), ("Arbeit/Ordner", "Eigener")]);

    let dir = Dir::new("zephium");
    let dirs = dirs(&dir);
    let root = dirs.roaming.join("app.zephium");
    std::fs::create_dir_all(&root).unwrap();
    Connection::open(root.join("meta.sqlite")).unwrap().execute_batch("CREATE TABLE profiles(id TEXT, name TEXT); INSERT INTO profiles VALUES('01A','Privat')").unwrap();
    Connection::open(root.join("profile-01A.sqlite")).unwrap().execute_batch(
        "CREATE TABLE history(id INTEGER PRIMARY KEY, url TEXT, title TEXT, visited_at INTEGER);
         INSERT INTO history(url,title,visited_at) VALUES('https://a.example/','A',1700000000),('https://a.example/','A',1700000005);
         CREATE TABLE bookmarks(id INTEGER PRIMARY KEY, parent_id INTEGER, position INTEGER, title TEXT, url TEXT, added_at INTEGER);
         INSERT INTO bookmarks VALUES(1,NULL,0,'Ordner',NULL,0),(2,1,0,'B','https://b.example/',1700000000000);").unwrap();
    let found = sources(&dirs, &[]);
    assert_eq!(found[0].json()["profiles"][0]["name"], "Privat");
    let store = open(&dir);
    let done = import(&store, &found[0], ALL).unwrap();
    assert_eq!((&done["bookmarks"], &done["history"]), (&json!(1), &json!(1)));
    assert_eq!(store.command("history.list", &json!({})).unwrap()[0]["time"], 1_700_000_005_000_i64);
    assert_eq!(store.command("bookmark.list", &json!({})).unwrap()[0]["folder"], "Ordner");
}

#[test]
fn bookmark_files() {
    let parse = |text: &[u8]| {
        let mut found = Found::default();
        html::parse(text, &mut found).map(|_| found.bookmarks.into_iter().map(|b| (b.folder, b.title, b.url, b.added)).collect::<Vec<_>>())
    };
    let row = |f: &str, t: &str, u: &str, a| (f.to_string(), t.to_string(), u.to_string(), a);
    let file = "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<!-- <A HREF=\"https://kommentar.example/\">x</A> -->\n<TITLE>Bookmarks</TITLE>\n<H1>Menü</H1>\n<DL><p>
        <DT><H3 ADD_DATE=\"1\" PERSONAL_TOOLBAR_FOLDER=\"true\">Lesezeichenleiste</H3>\n<DL><p>
          <DT><A HREF=\"https://a.example/?x=1&amp;y=2\" ADD_DATE=\"1700000000\" ICON=\"data:image/png;base64,AA==\">Käse &amp; Brot &#8211; &lt;b&gt;</A>
          <DT><H3 FOLDED>Schule</H3><DL><p><DT><A HREF='https://b.example/a>b'>B</A></DL><p>
        </DL><p>
        <DT><H3>Rest</H3>\n<DL><p><DT><A HREF=\"javascript:alert(1)\">Skript</A><DT><A HREF=\"https://c.example/\">C<DT><A HREF=\"https://a.example/?x=1&amp;y=2\">Doppelt</A></DL><p></DL>";
    assert_eq!(parse(file.as_bytes()).unwrap(), [
        row("", "Käse & Brot – <b>", "https://a.example/?x=1&y=2", 1_700_000_000_000),
        row("Schule", "B", "https://b.example/a>b", 0),
        row("Rest", "C", "https://c.example/", 0),
    ]);
    // Internet Explorer und alte Dateien: kleingeschrieben, Latin-1, UTF-16.
    let small = "<dl><dt><a href=\"https://a.example/\">K\u{e4}se</a></dl>";
    let latin: Vec<u8> = small.chars().map(|c| c as u8).collect();
    let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain(small.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    for bytes in [latin, wide] {
        assert_eq!(parse(&bytes).unwrap(), [row("", "Käse", "https://a.example/", 0)]);
    }
    assert_eq!(parse(b"PK\x03\x04rest"), Err("zip"));
    assert_eq!(parse(b"{\"json\": true}"), Err("format"));
    assert_eq!(parse(b"<!DOCTYPE NETSCAPE-Bookmark-file-1><DL><p></DL>"), Err("empty"));
    // Abgeschnitten an jeder Stelle: nie ein Absturz.
    for i in 0..file.len() {
        _ = parse(file.as_bytes().get(..i).unwrap());
    }
}

#[test]
fn firefox_search_file() {
    // Ein Block mit Rückverweis: "abcabcabcabc" + Schluss.
    let packed = [&b"mozLz40\0"[..], &[17, 0, 0, 0], &[0x35], b"abc", &[3, 0], &[0x50], b"12345"].concat();
    assert_eq!(firefox::unpack(&packed).unwrap(), b"abcabcabcabc12345");
    for i in 0..packed.len() {
        assert_eq!(firefox::unpack(&packed[..i]), None);
    }
    let dir = Dir::new("suche");
    let write = |json: Value| {
        // Nur Zeichen, ohne Rückverweise.
        let text = json.to_string();
        let mut out = [&b"mozLz40\0"[..], &(text.len() as u32).to_le_bytes(), &[0xf0]].concat();
        let mut n = text.len() - 15;
        while n >= 255 {
            out.push(255);
            n -= 255;
        }
        out.push(n as u8);
        out.extend_from_slice(text.as_bytes());
        put(dir.0.join("search.json.mozlz4"), out);
        firefox::search(&dir.0)
    };
    assert_eq!(write(json!({"metaData": {"defaultEngineId": "ddg@search.mozilla.orgdefault"}})), Some("duckduckgo"));
    assert_eq!(write(json!({"engines": [{"id": "1-2", "_name": "Ecosia"}], "metaData": {"defaultEngineId": "1-2"}})), Some("ecosia"));
    assert_eq!(write(json!({"metaData": {"defaultEngineId": "", "x": "google"}})), None);
}

#[test]
fn large_history_and_cancel() {
    let dir = Dir::new("gross");
    let dirs = dirs(&dir);
    drop(history_db(dirs.local.join("Vivaldi/User Data/Default/History"), 120_000));
    let source = &sources(&dirs, &[])[0];
    let store = open(&dir);
    let ids = ["Default".to_string()];
    // Abbruch beim Schreiben: Es bleibt nichts zurück.
    let cancel = AtomicBool::new(false);
    let mut tell = |p: Progress| {
        if p.share > READ + 0.1 {
            cancel.store(true, Ordering::Relaxed);
        }
    };
    let result = store.import(source, &ids, ALL, &mut Job::new(&cancel, &mut tell));
    assert_eq!(result.err(), Some("cancelled"));
    assert_eq!(store.command("history.list", &json!({})).unwrap(), json!([]));

    let mut shares = Vec::new();
    let cancel = AtomicBool::new(false);
    let mut tell = |p: Progress| shares.push(p.share);
    let started = Instant::now();
    let done = store.import(source, &ids, ALL, &mut Job::new(&cancel, &mut tell)).unwrap();
    println!("100.000 Einträge in {:?}, {} Meldungen", started.elapsed(), shares.len());
    assert_eq!((done.history, done.new_history, done.capped), (HISTORY_CAP, HISTORY_CAP, true));
    assert!(shares.is_sorted());
    let first = store.command("history.list", &json!({"limit": 1})).unwrap();
    assert_eq!(first[0]["url"], format!("https://s{}.example/119999", 119_999 % 900));
}

/// Sucht auf diesem PC und gibt nur Namen und Anzahlen aus: `cargo test -p pellucid-store -- --ignored --nocapture here`
#[test]
#[ignore = "echter PC"]
fn here() {
    let started = Instant::now();
    let found = sources(&ImportDirs::system(), &[]);
    println!("Suche: {:?}", started.elapsed());
    for s in &found {
        println!("{}: {} Profile, Symbol {}, Suche {:?}", s.name, s.profiles.len(), !s.icon.is_empty(), s.profiles.iter().find_map(|p| p.search));
        let dir = Dir::new(&s.id.replace([':', '/', '\\'], "_"));
        let store = open(&dir);
        for want in [ALL, ALL] {
            let started = Instant::now();
            match import(&store, s, want) {
                Ok(done) => println!("  {:?}: {done}", started.elapsed()),
                Err(why) => println!("  Fehler: {why}"),
            }
        }
    }
}
