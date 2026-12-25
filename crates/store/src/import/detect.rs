//! Welche Browser gibt es hier? Bekannte Ordner, bei Windows angemeldete Programme und alles,
//! was wie ein Chromium-Profil aussieht. Es wird nur geschaut, nichts verändert.
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

use super::{ImportDirs, Installed, Kind, Profile, Source, chromium, firefox, zephium};

struct Known {
    id: &'static str,
    name: &'static str,
    kind: Kind,
    /// Datenordner unter `%LOCALAPPDATA%`, `%APPDATA%` oder dem Schreibtisch.
    data: Base,
    /// Programm unter `%LOCALAPPDATA%`, `%LOCALAPPDATA%\Programs` oder `%ProgramFiles%`.
    exe: &'static str,
}
enum Base {
    Local(&'static str),
    Roaming(&'static str),
    Desktop(&'static str),
}
use Base::{Desktop, Local, Roaming};

const fn known(id: &'static str, name: &'static str, kind: Kind, data: Base, exe: &'static str) -> Known {
    Known { id, name, kind, data, exe }
}
use Kind::{Chromium, Firefox, Tor, Zephium};
const KNOWN: [Known; 29] = [
    known("chrome", "Google Chrome", Chromium, Local("Google/Chrome/User Data"), "Google/Chrome/Application/chrome.exe"),
    known("chrome-beta", "Google Chrome Beta", Chromium, Local("Google/Chrome Beta/User Data"), "Google/Chrome Beta/Application/chrome.exe"),
    known("chrome-dev", "Google Chrome Dev", Chromium, Local("Google/Chrome Dev/User Data"), "Google/Chrome Dev/Application/chrome.exe"),
    known("chrome-canary", "Google Chrome Canary", Chromium, Local("Google/Chrome SxS/User Data"), "Google/Chrome SxS/Application/chrome.exe"),
    known("edge", "Microsoft Edge", Chromium, Local("Microsoft/Edge/User Data"), "Microsoft/Edge/Application/msedge.exe"),
    known("edge-beta", "Microsoft Edge Beta", Chromium, Local("Microsoft/Edge Beta/User Data"), "Microsoft/Edge Beta/Application/msedge.exe"),
    known("edge-dev", "Microsoft Edge Dev", Chromium, Local("Microsoft/Edge Dev/User Data"), "Microsoft/Edge Dev/Application/msedge.exe"),
    known("edge-canary", "Microsoft Edge Canary", Chromium, Local("Microsoft/Edge SxS/User Data"), "Microsoft/Edge SxS/Application/msedge.exe"),
    known("brave", "Brave", Chromium, Local("BraveSoftware/Brave-Browser/User Data"), "BraveSoftware/Brave-Browser/Application/brave.exe"),
    known("vivaldi", "Vivaldi", Chromium, Local("Vivaldi/User Data"), "Vivaldi/Application/vivaldi.exe"),
    known("opera", "Opera", Chromium, Roaming("Opera Software/Opera Stable"), "Opera/opera.exe"),
    known("operagx", "Opera GX", Chromium, Roaming("Opera Software/Opera GX Stable"), "Opera GX/opera.exe"),
    known("opera-air", "Opera Air", Chromium, Roaming("Opera Software/Opera Air Stable"), "Opera Air/opera.exe"),
    known("opera-beta", "Opera Beta", Chromium, Roaming("Opera Software/Opera Next"), "Opera beta/opera.exe"),
    known("opera-dev", "Opera Developer", Chromium, Roaming("Opera Software/Opera Developer"), "Opera developer/opera.exe"),
    known("arc", "Arc", Chromium, Local("Arc/User Data"), "Arc/Arc.exe"),
    known("dia", "Dia", Chromium, Local("Dia/User Data"), "Dia/Dia.exe"),
    known("comet", "Comet", Chromium, Local("Perplexity/Comet/User Data"), "Perplexity/Comet/Application/comet.exe"),
    known("yandex", "Yandex Browser", Chromium, Local("Yandex/YandexBrowser/User Data"), "Yandex/YandexBrowser/Application/browser.exe"),
    known("chromium", "Chromium", Chromium, Local("Chromium/User Data"), "Chromium/Application/chrome.exe"),
    known("thorium", "Thorium", Chromium, Local("Thorium/User Data"), "Thorium/Application/thorium.exe"),
    known("zephium", "Zephium", Zephium, Roaming("app.zephium"), "Zephium/zephium-desktop.exe"),
    known("firefox", "Firefox", Firefox, Roaming("Mozilla/Firefox"), "Mozilla Firefox/firefox.exe"),
    known("librewolf", "LibreWolf", Firefox, Roaming("librewolf"), "LibreWolf/librewolf.exe"),
    known("waterfox", "Waterfox", Firefox, Roaming("Waterfox"), "Waterfox/waterfox.exe"),
    known("floorp", "Floorp", Firefox, Roaming("Floorp"), "Ablaze Floorp/floorp.exe"),
    known("zen", "Zen", Firefox, Roaming("zen"), "Zen Browser/zen.exe"),
    known("seamonkey", "SeaMonkey", Firefox, Roaming("Mozilla/SeaMonkey"), "SeaMonkey/seamonkey.exe"),
    known("tor", "Tor Browser", Tor, Desktop("Tor Browser/Browser/TorBrowser/Data/Browser"), "Tor Browser/Browser/firefox.exe"),
];

/// Kleinbuchstaben und `/`, damit sich Pfade als Text vergleichen lassen.
fn plain(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

/// Gehört dieses Programm zu einem bekannten Browser?
fn recognize(exe: &Path) -> Option<&'static Known> {
    let exe = plain(exe);
    let (dir, file) = exe.rsplit_once('/')?;
    let folder = dir.rsplit('/').next().unwrap_or_default();
    KNOWN.iter().find(|k| exe.ends_with(&format!("/{}", k.exe.to_lowercase()))).or_else(|| {
        // Eigener Installationsort: Der Dateiname reicht, wenn ihn nur einer benutzt. Unter `firefox.exe`
        // laufen auch Firefox Nightly und die Developer Edition, sie teilen sich den Datenordner.
        KNOWN.iter().find(|k| match k.exe.rsplit('/').next().unwrap_or_default() {
            "chrome.exe" | "msedge.exe" | "opera.exe" | "browser.exe" => false,
            "firefox.exe" => k.id == "firefox" && file == "firefox.exe" && folder.contains("firefox"),
            name => name.eq_ignore_ascii_case(file),
        })
    })
}

fn modified(path: &Path) -> SystemTime {
    path.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
}

fn profiles(kind: Kind, root: &Path) -> Vec<Profile> {
    // Ohne Basisordner nicht relativ zum Arbeitsverzeichnis suchen.
    if !root.is_absolute() || !root.is_dir() {
        return Vec::new();
    }
    let id = |path: &Path| path.strip_prefix(root).unwrap_or(path).to_string_lossy().into_owned();
    let mut all: Vec<Profile> = match kind {
        Kind::Chromium => {
            let state = chromium::read_json(&root.join("Local State")).unwrap_or_default();
            let last = state["profile"]["last_used"].as_str().unwrap_or("Default");
            // Ältere Opera-Versionen legen ihr Profil direkt in den Ordner, alle anderen eine Ebene tiefer.
            let inside = std::fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path());
            std::iter::once(root.to_owned())
                .chain(inside)
                .filter(|p| chromium::has_data(p) && !p.ends_with("System Profile") && !p.ends_with("Guest Profile"))
                .map(|path| {
                    let id = id(&path);
                    let name = state["profile"]["info_cache"][&id]["name"].as_str().unwrap_or_default().to_owned();
                    Profile { main: id == last, used: modified(&path.join("History")), search: chromium::search(&path), id, name, path }
                })
                .collect()
        }
        Kind::Firefox | Kind::Tor => firefox::profiles(root)
            .into_iter()
            .map(|(path, name, main)| Profile {
                id: id(&path),
                name,
                main,
                used: modified(&path.join("places.sqlite")),
                search: firefox::search(&path).filter(|_| kind != Kind::Tor),
                path,
            })
            .collect(),
        Kind::Zephium => zephium::profiles(root)
            .into_iter()
            .map(|(path, id, name)| Profile { used: modified(&path), id, name, path, main: false, search: None })
            .collect(),
    };
    all.sort_by(|a, b| b.main.cmp(&a.main).then(b.used.cmp(&a.used)));
    // Genau eines ist vorausgewählt: das Standardprofil, sonst das zuletzt benutzte.
    for (i, p) in all.iter_mut().enumerate() {
        p.main = i == 0;
        if p.name.is_empty() {
            p.name = if p.id.is_empty() { "Standard".into() } else { p.id.clone() };
        }
    }
    // Zwei gleiche Namen wären nicht zu unterscheiden.
    let names: Vec<String> = all.iter().map(|p| p.name.clone()).collect();
    for p in &mut all {
        if names.iter().filter(|n| **n == p.name).count() > 1 && p.name != p.id && !p.id.is_empty() {
            p.name = format!("{} ({})", p.name, p.id);
        }
    }
    all
}

fn subfolders(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path())
}

/// Unbekannte Browser mit Chromium-Aufbau: `<Hersteller>\<Name>\User Data` oder `<Name>\User Data`.
/// Viele Programme bringen eine Chromium-Ansicht mit, Lesezeichen legen aber nur Browser an.
fn unknown(dirs: &ImportDirs) -> Vec<PathBuf> {
    let mut all = Vec::new();
    let mut look = |dir: &Path| {
        let root = dir.join("User Data");
        if root.join("Local State").is_file() && subfolders(&root).any(|p| chromium::has_bookmarks(&p)) {
            all.push(root);
        }
    };
    for a in subfolders(&dirs.local) {
        // Temp hat schnell hunderttausende Ordner, Packages kommt eigens.
        if a.ends_with("Temp") || a.ends_with("Packages") {
            continue;
        }
        look(&a);
        subfolders(&a).take(500).for_each(|b| look(&b));
    }
    all
}

/// Programme aus dem Microsoft Store und Arc haben ihre Daten in einem eigenen Paketordner.
fn packaged(dirs: &ImportDirs) -> Vec<(&'static Known, PathBuf)> {
    let mut all = Vec::new();
    for package in subfolders(&dirs.local.join("Packages")) {
        let name = package.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let maker = name.split('_').next().unwrap_or_default();
        // Nur Hersteller, deren Browser es so gibt; in anderen Paketen wird nicht gestöbert.
        if !["TheBrowserCompany.", "Mozilla.", "Opera"].iter().any(|m| maker.starts_with(m)) && !maker.contains("Browser") {
            continue;
        }
        for k in &KNOWN {
            let root = match k.data {
                Local(p) => package.join("LocalCache/Local").join(p),
                Roaming(p) => package.join("LocalCache/Roaming").join(p),
                Desktop(_) => continue,
            };
            if root.is_dir() {
                all.push((k, root));
            }
        }
    }
    all
}

/// Mögliche Datenordner eines unbekannten, bei Windows angemeldeten Programms.
fn candidates(dirs: &ImportDirs, exe: &Path) -> Vec<(Kind, PathBuf)> {
    let Some(dir) = exe.parent() else { return Vec::new() };
    let home = if dir.ends_with("Application") { dir.parent().unwrap_or(dir) } else { dir };
    let name = home.file_name().unwrap_or_default();
    let maker = home.parent().and_then(Path::file_name).unwrap_or_default();
    let stem = exe.file_stem().unwrap_or_default();
    if name.is_empty() || stem.is_empty() {
        return Vec::new();
    }
    vec![
        (Chromium, home.join("User Data")),
        (Chromium, dirs.local.join(maker).join(name).join("User Data")),
        (Chromium, dirs.local.join(name).join("User Data")),
        (Chromium, dirs.local.join(stem).join("User Data")),
        (Firefox, dirs.roaming.join(name)),
        (Firefox, dirs.roaming.join(maker).join(name)),
        (Firefox, dirs.roaming.join(stem)),
    ]
}

/// Alle Browser dieses PCs: der Standardbrowser zuerst, dann nach letzter Benutzung, Leere am Ende.
pub fn sources(dirs: &ImportDirs, installed: &[Installed]) -> Vec<Source> {
    let mut all: Vec<Source> = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();
    let find_exe = |tail: &Path| {
        let bases = [dirs.local.clone(), dirs.local.join("Programs")];
        bases.iter().chain(&dirs.programs).filter(|b| b.is_absolute()).map(|b| b.join(tail)).find(|p| p.is_file())
    };
    let icon = |exe: Option<PathBuf>| exe.map(|p| format!("{},0", p.display())).unwrap_or_default();

    let direct = KNOWN.iter().map(|k| {
        let root = match k.data {
            Local(p) => dirs.local.join(p),
            Roaming(p) => dirs.roaming.join(p),
            Desktop(p) => dirs.desktop.join(p),
        };
        (k, root)
    });
    for (k, root) in direct.chain(packaged(dirs)) {
        let profiles = profiles(k.kind, &root);
        if !profiles.is_empty() && !all.iter().any(|s| s.id == k.id) {
            all.push(Source { id: k.id.into(), name: k.name.into(), icon: icon(find_exe(Path::new(k.exe))), default: false, kind: k.kind, profiles });
        }
        roots.push(root);
    }

    for app in installed {
        if let Some(k) = recognize(&app.exe) {
            let at = all.iter().position(|s| s.id == k.id);
            let mut extra = Vec::new();
            if at.is_none() && k.kind == Kind::Tor {
                // Tor liegt dort, wohin es entpackt wurde.
                extra = profiles(k.kind, &app.exe.with_file_name("TorBrowser").join("Data/Browser"));
            }
            match at.and_then(|i| all.get_mut(i)) {
                Some(s) => {
                    s.default |= app.default;
                    s.icon = app.icon.clone();
                }
                None => all.push(Source { id: k.id.into(), name: k.name.into(), icon: app.icon.clone(), default: app.default, kind: k.kind, profiles: extra }),
            }
            continue;
        }
        let id = format!("app:{}", plain(&app.exe));
        if let Some(s) = all.iter_mut().find(|s| s.id == id) {
            s.default |= app.default;
            continue;
        }
        let mut source = Source { id, name: app.name.clone(), icon: app.icon.clone(), default: app.default, kind: Chromium, profiles: Vec::new() };
        for (kind, root) in candidates(dirs, &app.exe) {
            let profiles = if roots.contains(&root) { Vec::new() } else { profiles(kind, &root) };
            if !profiles.is_empty() {
                (source.kind, source.profiles) = (kind, profiles);
                roots.push(root);
                break;
            }
        }
        all.push(source);
    }

    for root in unknown(dirs) {
        if roots.contains(&root) {
            continue;
        }
        let home = root.parent().unwrap_or(&root);
        let name = home.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // Von Automatisierungswerkzeugen, nicht von Menschen benutzt.
        if name.contains("for Testing") {
            continue;
        }
        let exe = std::fs::read_dir(home.join("Application")).into_iter().flatten().flatten().map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "exe") && !plain(p).contains("proxy"));
        let profiles = profiles(Chromium, &root);
        if !profiles.is_empty() {
            all.push(Source { id: format!("data:{}", plain(&root)), name, icon: icon(exe), default: false, kind: Chromium, profiles });
        }
    }

    let used = |s: &Source| s.profiles.iter().map(|p| p.used).max();
    all.sort_by_key(|s| std::cmp::Reverse((s.default, used(s))));
    all
}
