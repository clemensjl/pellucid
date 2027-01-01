use std::path::PathBuf;
use super::*;
use std::time::Instant;

#[test]
fn reset_preferences_keeps_setup_and_variant() {
    let dir = Dir::new("reset");
    let store = Store::open(&dir.0).unwrap();
    store.set("setup_done", json!(true)).unwrap();
    store.set("variant", json!("ai")).unwrap();
    store.set("theme", json!("dark")).unwrap();
    let next = store.reset_preferences().unwrap();
    assert_eq!(next["theme"], "auto");
    assert_eq!(next["variant"], "ai");
    assert_eq!(next["setup_done"], true);
    assert_eq!(store.settings(), next);
}

pub struct Dir(pub PathBuf);
impl Dir {
    pub fn new(name: &str) -> Self {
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
pub fn open(dir: &Dir) -> Store {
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
    store.command("data.clear", &json!({"what": ["history"], "since": now})).unwrap();
    assert_eq!(store.command("history.list", &json!({})).unwrap().as_array().unwrap().len(), 1);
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
    let extras = store.settings();
    assert_eq!((&extras["preload"], &extras["turbo"], &extras["reader"]), (&json!(true), &json!(false), &json!(false)));
    // Wer nie etwas umgestellt hat, behält gespeicherte Passwörter.
    assert_eq!(extras["save_passwords"], true);
    assert_eq!(store.set("save_passwords", json!(false)).unwrap()["save_passwords"], false);
    assert!(store.set("reader_look", json!({"size": 20, "theme": "sepia", "rate": 1.2})).is_ok());
    assert!(store.set("reader_look", json!({"size": 200})).is_err());
    assert!(store.set("reader_look", json!({"css": "x"})).is_err());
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
    // Aus den Vorschlägen der Adressleiste ist nur die Adresse bekannt.
    store.record("http://b.example/x", "B", 3000);
    store
        .command("history.delete", &json!({"url": "http://b.example/x"}))
        .unwrap();
    assert_eq!(list("history.list").as_array().unwrap().len(), 1);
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

/// Ohne Speicherort gibt es einen Fehler, keinen Start mit Vorgaben, die niemand speichert.
#[test]
fn unwritable_places_are_an_error() {
    let dir = Dir::new("gesperrt");
    drop(open(&dir));
    let file = dir.0.join("state.db");
    let lock = |on: bool| {
        let mut rights = std::fs::metadata(&file).unwrap().permissions();
        rights.set_readonly(on);
        std::fs::set_permissions(&file, rights).unwrap();
    };
    lock(true);
    let read_only = Store::open(&dir.0).is_err();
    lock(false);
    assert!(read_only);
    assert_eq!(Store::open(&dir.0).err(), None);
    // Statt des Ordners liegt dort eine Datei.
    assert!(Store::open(&file).is_err());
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
        for i in 0..100_000_i64 {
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
        for i in 0..5_000_i64 {
            let known = i % 2 == 0;
            let url = if known { format!("https://www.seite{}.example/artikel/{i}?ref=start", i % 3000) } else { format!("https://merken{i}.example/") };
            tx.execute("INSERT INTO bookmarks(url,title,folder,added) VALUES(?1,?2,'',?3)", params![url, format!("Gemerkt {i}: Rezept für Käsespätzle"), i]).unwrap();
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
            for q in ["s", "se", "seite1", "artikel", "nummer 4999", "gibtsnicht", "a", "kaesespaetzle", "käsespezle 41", "artikle numer 777", "sachen über dinge artikel"] {
                let mut all: Vec<_> = (0..40)
                    .map(|_| {
                        let t = Instant::now();
                        store.find(&search::Words::new(q), true, 24, &|| false).unwrap();
                        t.elapsed()
                    })
                    .collect();
                all.sort();
                let n = store.find(&search::Words::new(q), true, 24, &|| false).unwrap().len();
                println!("find {q:?}: Median {:?}, 95 % {:?} ({n} Treffer)", all[20], all[37]);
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

#[test]
fn quick_search() {
    let dir = Dir::new("schnell");
    let store = open(&dir);
    let now = now_ms();
    store.record("https://orf.at/", "news.ORF.at", now);
    store.record("https://wetter.example/muenchen", "Wetter München", now);
    for _ in 0..9 {
        store.record("https://bahn.example/wetter", "Störungen durch Wetter", now);
    }
    let mark = |url: &str, title: &str| store.command("bookmark.set", &json!({"url": url, "title": title, "on": true})).unwrap();
    mark("https://orf.at/", "Nachrichten");
    mark("https://nie.example/", "Käsespätzle");
    let find = |q: &str| store.find(&search::Words::new(q), true, 8, &|| false).unwrap();
    assert_eq!(find("münchen wetter")[0].url, "https://wetter.example/muenchen");
    assert_eq!(find("Wetter").len(), 2);
    // Der eigene Name eines Lesezeichens zählt, auch nach weiteren Besuchen und neuem Seitentitel.
    let named = |hits: Vec<Found>| hits.first().map(|f| (f.title.clone(), f.bookmark));
    assert_eq!(named(find("nachrichten")), Some(("Nachrichten".into(), true)));
    store.visit("https://orf.at/", "news.ORF.at");
    store.set_title("https://orf.at/", "ORF neu");
    assert_eq!(named(find("nachrichten")), Some(("Nachrichten".into(), true)));
    assert_eq!(named(find("orf neu")), Some(("Nachrichten".into(), true)));
    assert_eq!(named(find("kaesespetzle")), Some(("Käsespätzle".into(), true)));
    store.visit("https://nie.example/", "Rezept");
    assert_eq!(named(find("käsespätzle")), Some(("Käsespätzle".into(), true)));
    assert!(store.find(&search::Words::new("wetter"), true, 8, &|| true).is_none());
    // Umlaute finden auch in der Adressleiste.
    assert_eq!(store.suggest("wetter muenchen", 8)[0].url, "https://wetter.example/muenchen");
    assert_eq!(store.title_of("https://orf.at/").as_deref(), Some("Nachrichten"));
}

#[test]
fn download_folder_is_absolute() {
    for (value, good) in [(json!(""), true), (json!("D:\\Laden"), true), (json!("\\\\server\\frei"), true), (json!("..\\hier"), false), (json!(3), false)] {
        assert_eq!(settings::check("download_dir", value.clone()).is_ok(), good, "{value}");
    }
}

#[test]
fn private_store_leaves_only_bookmarks_behind() {
    let dir = Dir::new("privat");
    {
        let home = open(&dir);
        home.set("search", json!("bing")).unwrap();
        home.set("variant", json!("ai")).unwrap();
        home.visit("https://normal.example/", "Normal");
        home.command("bookmark.set", &json!({"url": "https://alt.example/", "title": "Alt", "on": true})).unwrap();
        // Das normale Fenster ist offen, wie im echten Leben.
        let private = Store::open_private(&dir.0).unwrap();
        assert_eq!((&private.settings()["search"], &private.settings()["variant"], &private.settings()["restore"]), (&json!("bing"), &json!("lite"), &json!(false)));
        assert_eq!(private.command("history.list", &json!({})).unwrap(), json!([]));
        assert_eq!(private.command("bookmark.has", &json!({"url": "https://alt.example/"})).unwrap(), json!(true));
        private.set("search", json!("brave")).unwrap();
        private.save_session(&json!({"tabs": [{"url": "https://geheim.example/"}]}));
        let mark = json!({"url": "https://neu.example/", "title": "Neu", "on": true});
        share_bookmark(&dir.0, &mark).unwrap();
        private.command("bookmark.set", &mark).unwrap();
        home.refresh();
        assert_eq!(home.command("bookmark.list", &json!({})).unwrap().as_array().unwrap().len(), 2);
        assert_eq!((home.settings()["search"].clone(), home.session()), (json!("bing"), Value::Null));
        assert_eq!(home.command("history.list", &json!({})).unwrap().as_array().unwrap().len(), 1);
    }
    let all: Vec<u8> = std::fs::read_dir(&dir.0).unwrap().flatten().flat_map(|f| std::fs::read(f.path()).unwrap_or_default()).collect();
    assert!(!all.windows(6).any(|w| w == b"geheim"));
}

/// Nach dem Löschen steht in der Datei nur noch die jetzige Sitzung, auch bei Profilen aus der Zeit davor.
#[test]
fn clearing_history_leaves_no_old_session() {
    let dir = Dir::new("reste");
    let store = open(&dir);
    let page = |name: &str| json!({"tabs": (0..40).map(|i| json!({"url": format!("https://{name}.example/{i}"), "title": format!("Titel {name}")})).collect::<Vec<_>>()});
    // So hinterließ es eine Fassung ohne `secure_delete`.
    lock(&store.state.db).execute_batch("PRAGMA secure_delete=OFF;").unwrap();
    store.save_session(&page("geheim"));
    _ = lock(&store.state.db).query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    store.save_session(&json!({"tabs": [{"url": "https://offen.example/"}]}));
    let has = |word: &str| std::fs::read_dir(&dir.0).unwrap().flatten().any(|f| f.file_name().to_string_lossy().starts_with("state.db") && std::fs::read(f.path()).is_ok_and(|d| d.windows(word.len()).any(|w| w == word.as_bytes())));
    assert!(has("geheim"), "der Test stellt den Fehler nicht mehr nach");
    store.command("data.clear", &json!({"what": ["history"], "since": 0})).unwrap();
    assert!(!has("geheim") && has("offen"));
    assert_eq!(store.session()["tabs"][0]["url"], "https://offen.example/");
}

/// Verlauf und Lesezeichen still im Arbeitsspeicher zu führen, hieße, sie beim Beenden zu verlieren.
#[test]
fn a_locked_history_is_an_error() {
    let dir = Dir::new("verlauf-gesperrt");
    assert_eq!(open(&dir).data_error(), None);
    let other = Connection::open(dir.0.join("data.db")).unwrap();
    other.execute_batch("BEGIN EXCLUSIVE;").unwrap();
    assert!(open(&dir).data_error().is_some_and(|e| e.contains("locked")));
    other.execute_batch("ROLLBACK;").unwrap();
    assert_eq!(open(&dir).data_error(), None);
    let count = std::fs::read_dir(&dir.0).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().contains("kaputt")).count();
    assert_eq!(count, 0, "gesperrt ist nicht kaputt");
}
