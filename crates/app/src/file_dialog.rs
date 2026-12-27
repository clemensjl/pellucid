//! Speichern, Öffnen und Ordnerwahl von Windows. Sie warten auf eine Antwort, darum nie auf dem Fenster-Thread aufrufen.
use std::path::{Path, PathBuf};
use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::*,
        UI::Shell::{Common::COMDLG_FILTERSPEC, *},
    },
    core::{HSTRING, PCWSTR, Result, w},
};

use crate::{private, wide};

pub enum Ask<'a> {
    OpenPdf,
    /// Alles, was ein Tab zeigen kann. Namen der beiden Filter.
    Open([&'a str; 2]),
    /// Vorgeschlagener Name, dazu der Ordner des PDFs, falls es auf diesem PC liegt.
    SavePdf(&'a str, Option<&'a Path>),
    /// Vorgeschlagener Ort samt Namen.
    Save(&'a Path),
    Folder(&'a Path),
}

/// `None`, wenn jemand abbricht.
pub fn ask(owner: isize, title: &str, what: Ask) -> Option<PathBuf> {
    unsafe {
        let ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let path = show(owner, title, what).ok();
        if ready { CoUninitialize() }
        path
    }
}

unsafe fn show(owner: isize, title: &str, what: Ask) -> Result<PathBuf> {
    unsafe {
        let save = matches!(what, Ask::SavePdf(..) | Ask::Save(_));
        let dialog: IFileDialog = CoCreateInstance(if save { &FileSaveDialog } else { &FileOpenDialog }, None, CLSCTX_INPROC_SERVER)?;
        let title = wide(title);
        dialog.SetTitle(PCWSTR(title.as_ptr()))?;
        let mut options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM | if save { FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST } else { FOS_FILEMUSTEXIST };
        if private::on() { options |= FOS_DONTADDTORECENT }
        match what {
            Ask::OpenPdf | Ask::SavePdf(..) => {
                dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("PDF"), pszSpec: w!("*.pdf") }])?;
                dialog.SetDefaultExtension(w!("pdf"))?;
                if let Ask::SavePdf(name, folder) = what {
                    dialog.SetFileName(&HSTRING::from(name))?;
                    start_in(&dialog, folder);
                }
            }
            Ask::Open(names) => {
                let names = names.map(wide);
                dialog.SetFileTypes(&[
                    COMDLG_FILTERSPEC { pszName: PCWSTR(names[0].as_ptr()), pszSpec: w!("*.pdf;*.html;*.htm;*.mhtml;*.svg;*.png;*.jpg;*.jpeg;*.gif;*.webp;*.avif;*.bmp;*.txt;*.json;*.xml") },
                    COMDLG_FILTERSPEC { pszName: PCWSTR(names[1].as_ptr()), pszSpec: w!("*.*") },
                ])?;
            }
            Ask::Save(path) => {
                dialog.SetFileName(&HSTRING::from(path.file_name().unwrap_or_default()))?;
                if let Some(end) = path.extension() { dialog.SetDefaultExtension(&HSTRING::from(end))? }
                start_in(&dialog, path.parent());
            }
            Ask::Folder(now) => {
                options |= FOS_PICKFOLDERS;
                start_in(&dialog, Some(now));
            }
        }
        dialog.SetOptions(options)?;
        dialog.Show(Some(HWND(owner as _)))?;
        let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = name.to_hstring().to_os_string();
        CoTaskMemFree(Some(name.0 as _));
        Ok(path.into())
    }
}

/// Gibt es den Ordner nicht mehr, wählt Windows selbst einen.
fn start_in(dialog: &IFileDialog, folder: Option<&Path>) {
    let Some(folder) = folder else { return };
    unsafe {
        if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(folder), None) { _ = dialog.SetFolder(&item) }
    }
}
