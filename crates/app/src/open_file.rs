//! „Datei öffnen“ (Strg+O) und Dateien, die jemand auf die Leiste oder ein PDF zieht.
use std::path::{Path, PathBuf};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::{
    Win32::{Foundation::HWND, System::Com::*, UI::Shell::{Common::COMDLG_FILTERSPEC, *}},
    core::{Interface, PCWSTR, Result, w},
};

use crate::{background, browser::{Browser, resolve}, ui_thread, view::text, wide};

/// Fragt nach einer Datei. `tab`: Dort hinein, sonst entscheidet `show`.
pub fn ask(b: &mut Browser, tab: Option<u32>) {
    let (owner, german) = (b.hwnd.0 as isize, b.german());
    background(move || if let Some(path) = dialog(owner, german) {
        ui_thread::remote(move |b| match tab.filter(|t| b.tab(*t).is_some()) {
            Some(tab) => b.go(tab, &address(&path)),
            None => show(b, &path),
        });
    });
}
fn address(path: &Path) -> String { resolve(&path.to_string_lossy(), "") }
/// Im leeren Tab bleibt sie dort, sonst kommt sie daneben.
fn show(b: &mut Browser, path: &Path) {
    let (tab, url) = (b.active, address(path));
    if b.tab(tab).is_some_and(|t| t.url == "pellucid:start") { b.go(tab, &url) } else { b.open(&url, Some(tab), false); }
}

fn dialog(owner: isize, german: bool) -> Option<PathBuf> {
    let pick = || -> Result<PathBuf> {
        unsafe {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let words = if german { ["Datei öffnen", "PDFs, Webseiten, Bilder und Texte", "Alle Dateien"] } else { ["Open file", "PDFs, web pages, images, and text", "All files"] }.map(wide);
            dialog.SetTitle(PCWSTR(words[0].as_ptr()))?;
            dialog.SetFileTypes(&[
                COMDLG_FILTERSPEC { pszName: PCWSTR(words[1].as_ptr()), pszSpec: w!("*.pdf;*.html;*.htm;*.mhtml;*.svg;*.png;*.jpg;*.jpeg;*.gif;*.webp;*.avif;*.bmp;*.txt;*.json;*.xml") },
                COMDLG_FILTERSPEC { pszName: PCWSTR(words[2].as_ptr()), pszSpec: w!("*.*") },
            ])?;
            dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST)?;
            dialog.Show(Some(HWND(owner as _)))?;
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_hstring().to_os_string();
            CoTaskMemFree(Some(name.0 as _));
            Ok(path.into())
        }
    };
    unsafe {
        let ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let path = pick().ok();
        if ready { CoUninitialize() }
        path
    }
}

/// Die Dateien, die an einer Nachricht der eigenen Oberfläche hängen. Den Pfad kennt nur WebView2, die Seite sieht ihn nie.
pub fn dropped(args: &ICoreWebView2WebMessageReceivedEventArgs) -> Vec<PathBuf> {
    let read = || -> Result<Vec<PathBuf>> {
        unsafe {
            let all = args.cast::<ICoreWebView2WebMessageReceivedEventArgs2>()?.AdditionalObjects()?;
            let mut n = 0;
            all.Count(&mut n)?;
            Ok((0..n.min(20)).filter_map(|i| all.GetValueAtIndex(i).ok()?.cast::<ICoreWebView2File>().ok()).map(|f| PathBuf::from(text(|p| f.Path(p)))).filter(|p| p.is_absolute()).collect())
        }
    };
    read().unwrap_or_default()
}
pub fn open_dropped(b: &mut Browser, files: &[PathBuf]) { for path in files { show(b, path) } }
