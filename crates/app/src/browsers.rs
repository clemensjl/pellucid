//! Welche Browser bei Windows angemeldet sind, und ihre Symbole. Liest nur.
use base64::Engine;
use std::path::PathBuf;
use pellucid_store::Installed;
use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        Graphics::Imaging::*,
        System::{Com::*, Registry::*},
        UI::{Shell::*, WindowsAndMessaging::{DestroyIcon, HICON}},
    },
    core::{PCWSTR, PWSTR},
};

use crate::{brand, page::default_app, wide};

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) { unsafe { _ = RegCloseKey(self.0) } }
}
impl Key {
    fn open(root: HKEY, path: &str, view: REG_SAM_FLAGS) -> Option<Key> {
        let (path, mut key) = (wide(path), HKEY::default());
        (unsafe { RegOpenKeyExW(root, PCWSTR(path.as_ptr()), None, KEY_READ | view, &mut key) } == ERROR_SUCCESS).then_some(Key(key))
    }
    /// Leerer `value`: der Standardwert. `None`, wenn es ihn nicht gibt oder er leer ist.
    fn text(&self, path: &str, value: &str) -> Option<String> {
        let (path, value) = (wide(path), wide(value));
        let mut buffer = [0u16; 1024];
        let mut size = size_of_val(&buffer) as u32;
        let result = unsafe { RegGetValueW(self.0, PCWSTR(path.as_ptr()), PCWSTR(value.as_ptr()), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, None, Some(buffer.as_mut_ptr() as _), Some(&mut size)) };
        if result != ERROR_SUCCESS { return None }
        let text = buffer.split(|c| *c == 0).next().map(String::from_utf16_lossy)?;
        (!text.is_empty()).then_some(text)
    }
    fn children(&self) -> Vec<String> {
        (0..200).map_while(|i| {
            let mut name = [0u16; 256];
            let mut n = name.len() as u32;
            let result = unsafe { RegEnumKeyExW(self.0, i, Some(PWSTR(name.as_mut_ptr())), &mut n, None, None, None, None) };
            (result == ERROR_SUCCESS).then(|| String::from_utf16_lossy(name.get(..n as usize).unwrap_or_default()))
        }).collect()
    }
}

/// `"C:\…\x.exe" --flag` oder `C:\…\x.exe`.
pub fn exe_of(command: &str) -> Option<PathBuf> {
    let path = match command.trim().strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => command.get(..command.to_ascii_lowercase().find(".exe")? + 4)?.trim(),
    };
    (!path.is_empty()).then(|| path.into())
}

pub fn installed() -> Vec<Installed> {
    const CLIENTS: &str = "Software\\Clients\\StartMenuInternet";
    let default = default_app::current();
    let own = std::env::current_exe().unwrap_or_default();
    let mut all: Vec<Installed> = Vec::new();
    let mut add = |app: Installed| {
        // Den Internet Explorer gibt es nur noch als Eintrag. Pellucid steht selbst auch hier.
        let file = app.exe.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        if file == "iexplore.exe" || app.exe == own || app.name == brand::NAME { return }
        match all.iter_mut().find(|a| a.exe.as_os_str().eq_ignore_ascii_case(&app.exe)) {
            Some(known) => known.default |= app.default,
            None => all.push(app),
        }
    };
    for (root, view) in [(HKEY_CURRENT_USER, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY)] {
        let Some(clients) = Key::open(root, CLIENTS, view) else { continue };
        for id in clients.children() {
            let Some(exe) = clients.text(&format!("{id}\\shell\\open\\command"), "").and_then(|c| exe_of(&c)) else { continue };
            // Steht dort ein Verweis wie `@datei,-12`, ist der Standardwert der lesbare Name.
            let name = [(format!("{id}\\Capabilities"), "ApplicationName"), (id.clone(), "")].iter()
                .find_map(|(path, value)| clients.text(path, value).filter(|n| !n.starts_with('@')));
            let prog = clients.text(&format!("{id}\\Capabilities\\URLAssociations"), "https");
            add(Installed {
                name: name.unwrap_or(id.clone()),
                icon: clients.text(&format!("{id}\\DefaultIcon"), "").unwrap_or_else(|| format!("{},0", exe.display())),
                default: prog.is_some() && prog == default,
                exe,
            });
        }
    }
    // Edge meldet sich nicht überall als Startmenü-Browser an. Ist so einer Standard, führt seine Verknüpfung hin.
    if let Some(prog) = default && let Some(class) = Key::open(HKEY_CLASSES_ROOT, &prog, REG_SAM_FLAGS(0)) && let Some(exe) = class.text("shell\\open\\command", "").and_then(|c| exe_of(&c)) {
        let name = class.text("Application", "ApplicationName").filter(|n| !n.starts_with('@'));
        let name = name.unwrap_or_else(|| exe.file_stem().unwrap_or_default().to_string_lossy().into_owned());
        add(Installed { name, icon: format!("{},0", exe.display()), exe, default: true });
    }
    all
}

/// Symbol als PNG in einer `data:`-Adresse. `spec` wie in der Registrierung: `pfad,nummer`.
/// Der Thread braucht COM.
pub fn icon(spec: &str) -> Option<String> {
    let (path, index) = spec.rsplit_once(',').and_then(|(p, i)| Some((p, i.trim().parse().ok()?))).unwrap_or((spec, 0));
    let path = path.trim().trim_matches('"');
    if path.is_empty() { return None }
    let path = wide(path);
    let mut icon = HICON::default();
    unsafe {
        // 64 Pixel: scharf bis 200 % Skalierung. S_FALSE heißt: Datei ohne Symbol.
        _ = SHDefExtractIconW(PCWSTR(path.as_ptr()), index, 0, Some(&mut icon), None, 64);
        if icon.is_invalid() { return None }
        let bytes = png(icon);
        _ = DestroyIcon(icon);
        Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes.ok()?)))
    }
}

unsafe fn png(icon: HICON) -> windows::core::Result<Vec<u8>> {
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let picture = factory.CreateBitmapFromHICON(icon)?;
        let stream = SHCreateMemStream(None).ok_or_else(windows::core::Error::empty)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::empty)?;
        frame.Initialize(None)?;
        frame.WriteSource(&picture, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut size = 0;
        stream.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut bytes = vec![0; size as usize];
        let mut read = 0;
        stream.Read(bytes.as_mut_ptr() as _, bytes.len() as u32, Some(&mut read)).ok()?;
        bytes.truncate(read as usize);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands() {
        for (command, exe) in [("\"C:\\A B\\x.exe\" -- \"%1\"", "C:\\A B\\x.exe"), ("C:\\A B\\X.EXE -osint", "C:\\A B\\X.EXE")] {
            assert_eq!(exe_of(command).unwrap(), PathBuf::from(exe));
        }
        assert_eq!(exe_of("rundll32"), None);
    }

    /// Nur Namen und Größen: `cargo test -p pellucid -- --ignored --nocapture here`
    #[test]
    #[ignore = "echter PC"]
    fn here() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        for app in installed() {
            println!("{} | Standard {} | Symbol {:?}", app.name, app.default, icon(&app.icon).map(|i| i.len()));
        }
    }
}
