//! Befehle `import.*`: Browser finden, übernehmen, abbrechen, Datei wählen.
use pellucid_store::{ImportDirs, Job, Outcome, Progress, Source, Store, Want, import_sources};
use serde_json::{Value, json};
use std::{path::PathBuf, sync::{Arc, Mutex, PoisonError, atomic::{AtomicBool, Ordering}}, time::{Duration, Instant}};
use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::*,
        UI::Shell::{Common::COMDLG_FILTERSPEC, *},
    },
    core::PCWSTR,
};

use crate::{background, browser::Browser, browsers, ipc::Reply, ui_thread, wide};

/// Es läuft immer nur eine Übernahme. Der Schalter darin bricht sie ab.
static RUNNING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

fn running() -> std::sync::MutexGuard<'static, Option<Arc<AtomicBool>>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Läuft gerade eine Übernahme?
pub fn busy() -> bool { running().is_some() }
pub fn cancel() { if let Some(cancel) = &*running() { cancel.store(true, Ordering::Relaxed) } }
/// Wartet nach `cancel`, bis die Datenbank wieder frei ist.
pub fn wait_end(limit: Duration) {
    let begin = Instant::now();
    while busy() && begin.elapsed() < limit { std::thread::sleep(Duration::from_millis(50)) }
}

fn sources() -> Vec<Source> { import_sources(&ImportDirs::system(), &browsers::installed()) }

pub fn command(b: &mut Browser, cmd: &str, args: &Value, reply: Reply) {
    let store = b.store.clone();
    let text = |k: &str| args[k].as_str().unwrap_or_default().to_owned();
    let list = |k: &str| -> Vec<String> { args[k].as_array().into_iter().flatten().filter_map(Value::as_str).map(Into::into).collect() };
    match cmd {
        "import.sources" => background(move || {
            // Für die Symbole.
            let ready = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            let list: Vec<Value> = sources().iter().map(|s| {
                let mut all = s.json();
                all["icon"] = json!(browsers::icon(&s.icon).unwrap_or_default());
                all
            }).collect();
            if ready { unsafe { CoUninitialize() } }
            reply.send(Ok(json!(list)));
        }),
        "import.run" => {
            let (id, profiles, what) = (text("id"), list("profiles"), list("what"));
            let has = |k: &str| what.iter().any(|w| w == k);
            let want = Want { bookmarks: has("bookmarks"), history: has("history"), search: has("search") };
            start(store, id.clone(), reply, move |store, job| {
                let all = sources();
                let source = all.iter().find(|s| s.id() == id).ok_or("gone")?;
                store.import(source, &profiles, want, job)
            });
        }
        "import.file" => {
            let (title, kind, owner) = (text("title"), text("kind"), b.hwnd.0 as isize);
            background(move || match pick_file(owner, &title, &kind) {
                Some(path) => start(store, "file".into(), reply, move |store, job| store.import_file(&path, job)),
                None => reply.send(Err("cancelled".into())),
            });
        }
        "import.cancel" => {
            cancel();
            reply.ok();
        }
        _ => reply.send(Err(format!("Unbekannter Befehl: {cmd}"))),
    }
}

fn start(store: Arc<Store>, id: String, reply: Reply, work: impl FnOnce(&Store, &mut Job) -> Result<Outcome, &'static str> + Send + 'static) {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut now = running();
        if now.is_some() { return reply.send(Err("running".into())) }
        *now = Some(cancel.clone());
    }
    background(move || {
        let mut tell = |p: Progress| {
            let data = json!({"id": id, "share": p.share, "bookmarks": p.bookmarks, "history": p.history});
            ui_thread::remote(move |b| b.emit("import.progress", data));
        };
        let result = work(&store, &mut Job::new(&cancel, &mut tell));
        *running() = None;
        if let Ok(Outcome { search: Some(engine), .. }) = &result {
            let set = store.set("search", json!(engine));
            ui_thread::remote(move |b| if let Ok(all) = set { b.settings_changed(all) });
        }
        reply.send(result.map(|o| o.json()).map_err(Into::into));
    });
}

/// Dateiauswahl von Windows, auf einem eigenen Thread, damit das Fenster weiterläuft.
fn pick_file(owner: isize, title: &str, kind: &str) -> Option<PathBuf> {
    unsafe {
        let ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let pick = || -> windows::core::Result<PathBuf> {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let (title, kind, html, any) = (wide(title), wide(kind), wide("*.html;*.htm"), wide("*.*"));
            dialog.SetTitle(PCWSTR(title.as_ptr()))?;
            let filter = |name: &[u16], spec: &[u16]| COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) };
            dialog.SetFileTypes(&[filter(&kind, &html), filter(&any, &any)])?;
            dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_DONTADDTORECENT)?;
            dialog.Show(Some(HWND(owner as _)))?;
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_hstring().to_os_string();
            CoTaskMemFree(Some(name.0 as _));
            Ok(path.into())
        };
        let path = pick().ok();
        if ready { CoUninitialize() }
        path
    }
}
