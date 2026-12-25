use super::*;
use rusqlite::Connection;
use std::time::Instant;

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("pellucid-store-test-{}-{name}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        // Die Hintergrund-Threads schließen ihre Dateien erst kurz nach dem Drop des Speichers.
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.0).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
fn open(dir: &Dir) -> Store {
    let store = Store::open(&dir.0).unwrap();
    store.data.db.wait();
    store
}
fn urls(list: &[Suggestion]) -> Vec<&str> {
    list.iter().map(|s| s.url.as_str()).collect()
}

#[test]
fn known_sites_work_without_history() {
    let dir = Dir::new("leer");
    let store = open(&dir);
    let first = &store.suggest("you", 8)[0];
    assert_eq!(
        (first.url.as_str(), first.fill.as_str(), first.kind),
        ("https://youtube.com/", "youtube.com", "site")
    );
    assert_eq!(store.suggest("www.you", 8)[0].fill, "www.youtube.com");
    assert_eq!(
        store.suggest("https://you", 8)[0].fill,
        "https://youtube.com"
    );
    for (typed, host) in [
        ("orf", "orf.at"),
        ("der", "derstandard.at"),
        ("will", "willhaben.at"),
        ("öbb", "oebb.at"),
    ] {
        assert_eq!(
            store.suggest(typed, 8)[0].url,
            format!("https://{host}/"),
            "{typed}"
        );
    }
    let mut hosts: Vec<_> = suggest::KNOWN.iter().map(|s| s.host).collect();
    let n = hosts.len();
    hosts.sort_unstable();
    hosts.dedup();
    assert_eq!(n, hosts.len(), "doppelte Einträge in sites.txt");
    assert!((600..=1000).contains(&n), "{n}");
}

#[test]
fn ranking() {
    let dir = Dir::new("rang");
    let store = open(&dir);
    let now = now_ms();
    store.record("https://example.org/a", "Youngtimer Treffen", now);
    for _ in 0..5 {
        store.record("https://www.youtube.com/watch?v=1", "Video", now);
    }
    store.record(
        "https://youngliving.example/",
        "Alt",
        now - 200 * 86_400_000,
    );
    store.visit("data:text/html,you", "nein");
    store.visit("https://a:b@secret.example/", "");
    store.visit("pellucid:settings", "you");
    store.visit("blob:https://you.example/1", "you");

    let list = store.suggest("you", 8);
    // Startseite des oft besuchten Hosts zuerst, dann dessen Seite, Hostnamen vor Titeln.
    assert_eq!(list[0].url, "https://www.youtube.com/");
    assert_eq!(
        (list[0].fill.as_str(), list[0].title.as_str()),
        ("youtube.com", "YouTube")
    );
    let at = |u: &str| urls(&list).iter().position(|x| *x == u).unwrap();
    assert!(at("https://youngliving.example/") < at("https://example.org/a"));
    assert!(
        !urls(&list).iter().any(|u| u.starts_with("data:")
            || u.starts_with("blob:")
            || u.starts_with("pellucid:"))
    );
    let roots = urls(&list)
        .iter()
        .filter(|u| ["https://youtube.com/", "https://www.youtube.com/"].contains(u))
        .count();
    assert_eq!(roots, 1);

    store
        .command(
            "bookmark.set",
            &json!({"url": "https://youngliving.example/", "title": "Alt", "on": true}),
        )
        .unwrap();
    let list = store.suggest("you", 8);
    let marked = list
        .iter()
        .find(|s| s.url == "https://youngliving.example/")
        .unwrap();
    assert_eq!(marked.kind, "bookmark");
    let all = store.command("history.list", &json!({})).unwrap();
    assert!(all.to_string().contains("https://secret.example/"));
    assert!(!all.to_string().contains("a:b@"));
    let id = all[0]["id"].clone();
    store.command("history.delete", &json!({"id": id})).unwrap();
    store
        .command("history.clear", &json!({"since": now - 86_400_000}))
        .unwrap();
    assert_eq!(
        store
            .command("history.list", &json!({}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    store
        .command("data.clear", &json!({"what": ["history"]}))
        .unwrap();
    assert_eq!(
        store.command("history.list", &json!({})).unwrap(),
        json!([])
    );
}

#[test]
fn settings_session_and_counter_survive() {
    let dir = Dir::new("einstellungen");
    let store = open(&dir);
    assert!(store.set("gibtsnicht", json!(true)).is_err());
    assert!(store.set("theme", json!("rot")).is_err());
    assert!(store.set("sleep_minutes", json!(7)).is_err());
    assert!(store.set("shield", json!("true")).is_err());
    assert!(store.set("ai", json!({"provider": "x"})).is_err());
    assert!(
        store
            .set("ai", json!({"commands": [{"name": "a b", "prompt": "p"}]}))
            .is_err()
    );
    let all = store.set("ai", json!({"provider": "ollama"})).unwrap();
    assert_eq!(all["ai"]["commands"], json!([]));
    store.set("theme", json!("dark")).unwrap();
    store.add_blocked(3);
    store.save_session(&json!({"active": 2}));
    store.add_blocked(1);
    // Ohne Drop wie beim Programmende: der Sitzungsstand ist schon geschrieben.
    let second = Store::open(&dir.0).unwrap();
    assert_eq!(second.settings()["theme"], "dark");
    assert_eq!(second.session()["active"], 2);
    assert_eq!(second.blocked_total(), 3);
    std::thread::sleep(FLUSH_AFTER + Duration::from_millis(500));
    assert_eq!(Store::open(&dir.0).unwrap().blocked_total(), 4);
}

#[test]
fn session_writes_only_changes_and_never_older_ones() {
    let dir = Dir::new("sitzung");
    let store = open(&dir);
    let tabs = |url: &str| json!({"tabs": [{"url": url, "pinned": true}], "active": 0});
    assert!(store.keep_session(tabs("https://a.example/")));
    assert!(!store.keep_session(tabs("https://a.example/")));
    // Ein Auftrag vom Stand davor kommt erst nach dem Beenden dran.
    store.save_session(&tabs("https://b.example/"));
    store.write_session();
    assert_eq!(
        Store::open(&dir.0).unwrap().session(),
        tabs("https://b.example/")
    );
}

#[test]
fn deleted_history_and_bookmarks_come_back() {
    let dir = Dir::new("zurueck");
    let store = open(&dir);
    let list = |cmd: &str| store.command(cmd, &json!({})).unwrap();
    store.record("https://a.example/", "A", 1000);
    store.record("https://a.example/", "A", 2000);
    let entry = list("history.list")[0].clone();
    let gone = store
        .command("history.delete", &json!({"id": entry["id"]}))
        .unwrap();
    assert_eq!(list("history.list"), json!([]));
    assert_eq!((&gone["visits"], &gone["time"]), (&json!(2), &json!(2000)));
    let back = store.command("history.restore", &gone).unwrap();
    assert_eq!(list("history.list")[0]["id"], back["id"]);
    assert_eq!(list("history.list")[0]["time"], 2000);
    assert_eq!(list("history.top")[0]["url"], "https://a.example/");
    // Ein zweites Löschen derselben Nummer ist kein Fehler.
    store.command("history.delete", &back).unwrap();
    assert_eq!(
        store.command("history.delete", &back).unwrap(),
        Value::Null
    );

    for url in ["https://a.example/", "https://b.example/"] {
        store
            .command("bookmark.set", &json!({"url": url, "title": "", "on": true}))
            .unwrap();
        std::thread::sleep(Duration::from_millis(3));
    }
    let before = list("bookmark.list");
    let mut first = before[0].clone();
    for on in [false, true] {
        first["on"] = json!(on);
        store.command("bookmark.set", &first).unwrap();
    }
    assert_eq!(list("bookmark.list")[0]["url"], before[0]["url"]);
}

#[test]
fn broken_files_are_set_aside() {
    let dir = Dir::new("kaputt");
    for name in ["state.db", "data.db"] {
        std::fs::write(dir.0.join(name), vec![0x5a; 8192]).unwrap();
    }
    let store = open(&dir);
    store.set("theme", json!("light")).unwrap();
    store.visit("https://neu.example/", "Neu");
    assert_eq!(
        store
            .command("history.list", &json!({}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let aside = std::fs::read_dir(&dir.0)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains(".kaputt-")
        })
        .count();
    assert!(aside >= 2);
}

#[test]
fn import_chromium_and_firefox() {
    let dir = Dir::new("import");
    let (local, roaming) = (dir.0.join("local"), dir.0.join("roaming"));
    let chrome = local.join("Google/Chrome/User Data");
    std::fs::create_dir_all(chrome.join("Default")).unwrap();
    std::fs::create_dir_all(chrome.join("Profile 1")).unwrap();
    let marks = json!({"roots": {"bookmark_bar": {"name": "Leiste", "children": [
        {"type": "url", "name": "ORF", "url": "https://orf.at/", "date_added": "13300000000000000"},
        {"type": "folder", "name": "Schule", "children": [
            {"type": "url", "name": "HTL", "url": "https://htl.example/"},
            {"type": "url", "name": "Intern", "url": "chrome://settings"}]}]}}});
    std::fs::write(chrome.join("Default/Bookmarks"), marks.to_string()).unwrap();
    // Der "Browser" hält die Datenbank exklusiv offen.
    let held = Connection::open(chrome.join("Profile 1/History")).unwrap();
    held.execute_batch(
        "CREATE TABLE urls(url TEXT, title TEXT, visit_count INTEGER, last_visit_time INTEGER, hidden INTEGER);
         INSERT INTO urls VALUES('https://zweites.example/','Zweites Profil',7,13350000000000000,0);
         INSERT INTO urls VALUES('https://versteckt.example/','x',1,13350000000000000,1);
         PRAGMA locking_mode=EXCLUSIVE; BEGIN EXCLUSIVE; COMMIT;",
    )
    .unwrap();

    let ff = roaming.join("Mozilla/Firefox/Profiles/abc.default");
    std::fs::create_dir_all(&ff).unwrap();
    let places = Connection::open(ff.join("places.sqlite")).unwrap();
    places
        .execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE moz_places(id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, last_visit_date INTEGER, hidden INTEGER DEFAULT 0);
             CREATE TABLE moz_bookmarks(id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER, parent INTEGER, title TEXT, dateAdded INTEGER, guid TEXT);
             INSERT INTO moz_places VALUES(1,'https://fuchs.example/','Fuchs',3,1700000000000000,0);
             INSERT INTO moz_bookmarks VALUES(1,2,NULL,0,'',0,'root________');
             INSERT INTO moz_bookmarks VALUES(2,2,NULL,1,'toolbar',0,'toolbar_____');
             INSERT INTO moz_bookmarks VALUES(3,2,NULL,2,'Tiere',0,'aaa');
             INSERT INTO moz_bookmarks VALUES(4,1,1,3,'Fuchs',1700000000000000,'bbb');",
        )
        .unwrap();

    let store = open(&dir);
    store.set_import_dirs(local, roaming);
    let sources = store.command("import.sources", &json!({})).unwrap();
    assert_eq!(
        sources,
        json!([{"id": "chrome", "name": "Google Chrome"}, {"id": "firefox", "name": "Firefox"}])
    );
    for _ in 0..2 {
        let done = store
            .command("import.run", &json!({"id": "chrome"}))
            .unwrap();
        assert_eq!(done, json!({"bookmarks": 2, "history": 1}));
    }
    let done = store
        .command("import.run", &json!({"id": "firefox"}))
        .unwrap();
    assert_eq!(done, json!({"bookmarks": 1, "history": 1}));
    let marks = store.command("bookmark.list", &json!({})).unwrap();
    let folders: Vec<_> = marks
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["folder"].as_str().unwrap())
        .collect();
    assert_eq!(folders, ["", "Schule", "Tiere"]);
    let history = store.command("history.list", &json!({})).unwrap();
    assert_eq!(history.as_array().unwrap().len(), 2);
    assert_eq!(history[0]["url"], "https://zweites.example/");
    assert_eq!(history[1]["time"], 1_700_000_000_000_i64);
    assert_eq!(store.suggest("zwei", 8)[0].fill, "zweites.example");
    // Ein unlesbarer Teil wird gemeldet, der Rest trotzdem übernommen.
    std::fs::write(chrome.join("Default/History"), "keine Datenbank").unwrap();
    let partly = store
        .command("import.run", &json!({"id": "chrome"}))
        .unwrap_err();
    assert!(
        partly.starts_with("Nur teilweise importiert (2 Lesezeichen, 1 "),
        "{partly}"
    );
}

/// `cargo test -p pellucid-store --release -- --ignored --nocapture`
#[test]
#[ignore = "Messung"]
fn timing() {
    let dir = Dir::new("messung");
    let store = open(&dir);
    {
        let mut db = store.db();
        let tx = db.transaction().unwrap();
        for i in 0..50_000_i64 {
            tx.execute(
                "INSERT INTO history(url,title,visits,last) VALUES(?1,?2,?3,?4)",
                params![
                    format!(
                        "https://www.seite{}.example/artikel/{i}?ref=start",
                        i % 3000
                    ),
                    format!("Artikel Nummer {i} über Dinge und Sachen"),
                    i % 17 + 1,
                    now_ms() - i * 60_000
                ],
            )
            .unwrap();
        }
        tx.commit().unwrap();
        store.reload(&db).unwrap();
    }
    store.save_session(&json!({"tabs": (0..30).map(|i| json!({"url": format!("https://t{i}.example/"), "title": "Ein Tab"})).collect::<Vec<_>>()}));
    drop(store);

    let mut opens = Vec::new();
    for _ in 0..20 {
        let t = Instant::now();
        let store = Store::open(&dir.0).unwrap();
        opens.push(t.elapsed());
        let t = Instant::now();
        store.data.db.wait();
        if opens.len() == 20 {
            println!("Verlauf im Hintergrund geladen nach {:?}", t.elapsed());
            for q in [
                "s",
                "se",
                "seite1",
                "you",
                "artikel",
                "nummer 4999",
                "gibtsnicht",
                "a",
                "/artikel",
            ] {
                let t = Instant::now();
                let mut n = 0;
                for _ in 0..20 {
                    n = store.suggest(q, 8).len();
                }
                println!("suggest {q:?}: {:?} ({n} Treffer)", t.elapsed() / 20);
            }
            let t = Instant::now();
            store.save_session(&store.session());
            println!("save_session: {:?}", t.elapsed());
            let t = Instant::now();
            for _ in 0..1000 {
                store.add_blocked(1);
            }
            println!("add_blocked x1000: {:?}", t.elapsed());
            let t = Instant::now();
            store.set("theme", json!("dark")).unwrap();
            println!("set: {:?}", t.elapsed());
            let t = Instant::now();
            store.visit("https://neu.example/", "Neu");
            println!("visit: {:?}", t.elapsed());
        }
    }
    opens.sort();
    println!("open: Median {:?}, Maximum {:?}", opens[10], opens[19]);
}

#[test]
fn top_sites_counts_per_host() {
    let row = |u: &str, t: &str, n| (u.to_string(), t.to_string(), n);
    let top = crate::top_sites(
        vec![
            row("https://b.at/x", "X", 3),
            row("https://a.at/1", "1", 2),
            row("https://a.at/", "Start", 2),
            row("https://c.at/", "C", 1),
        ],
        8,
    );
    assert_eq!(top, json!([{"url": "https://a.at/", "title": "Start"}, {"url": "https://b.at/", "title": ""}]));
}
