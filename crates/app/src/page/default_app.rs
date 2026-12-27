//! Als Standardbrowser anmelden. Schreibt nur unter HKCU und nur auf den ausdrücklichen Befehl hin.
//! Auswählen muss ihn der Mensch danach selbst, das verlangt Windows.
use std::path::PathBuf;
use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::{Com::*, Registry::*},
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::PCWSTR,
};

use crate::{brand, wide};

const FILES: [&str; 5] = [".htm", ".html", ".xhtml", ".shtml", ".svg"];

fn prog_id() -> String { format!("{}HTML", brand::ID) }

/// Die Kennung teilen sich alle Kopien von Pellucid. Erst der Pfad dahinter sagt, ob es diese hier ist.
pub fn is_default() -> bool {
    current().is_some_and(|id| id.eq_ignore_ascii_case(&prog_id()))
        && opens(HKEY_CLASSES_ROOT, &prog_id()).zip(std::env::current_exe().ok()).is_some_and(|(there, here)| crate::update::same(&there, &here))
}

/// Programm, das Windows für diese Kennung startet.
fn opens(root: HKEY, class: &str) -> Option<PathBuf> {
    let key = wide(&format!("{class}\\shell\\open\\command"));
    let (mut buffer, mut size) = ([0u16; 1024], 2048);
    let found = unsafe { RegGetValueW(root, PCWSTR(key.as_ptr()), PCWSTR::null(), RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr() as _), Some(&mut size)) };
    if found != ERROR_SUCCESS { return None }
    crate::browsers::exe_of(&String::from_utf16_lossy(buffer.split(|c| *c == 0).next()?))
}

/// Kennung des Programms, das Windows für https-Adressen nimmt.
pub fn current() -> Option<String> {
    unsafe {
        let ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = (|| {
            let list: IApplicationAssociationRegistration = CoCreateInstance(&ApplicationAssociationRegistration, None, CLSCTX_INPROC_SERVER)?;
            let kind = wide("https");
            let id = list.QueryCurrentDefault(PCWSTR(kind.as_ptr()), AT_URLPROTOCOL, AL_EFFECTIVE)?;
            let name = id.to_string();
            CoTaskMemFree(Some(id.0 as _));
            windows::core::Result::Ok(name)
        })();
        if ready { CoUninitialize() }
        result.ok()?.ok()
    }
}

pub fn register_and_ask() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    register("Software", &exe.to_string_lossy())?;
    let page = wide(&format!("ms-settings:defaultapps?registeredAppUser={}", brand::ID));
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        ShellExecuteW(None, None, PCWSTR(page.as_ptr()), None, None, SW_SHOWNORMAL);
    }
    Ok(())
}

fn client_key(root: &str) -> String { format!("{root}\\Clients\\StartMenuInternet\\{}", brand::ID) }

/// Die exe liegt jetzt woanders: Wer Pellucid schon angemeldet hat, dessen Links gehen weiter an die richtige.
pub fn moved(exe: &std::path::Path) {
    let key = wide(&client_key("Software"));
    let known = unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR::null(), RRF_RT_REG_SZ, None, None, None) } == ERROR_SUCCESS;
    if known { _ = register("Software", &exe.to_string_lossy()) }
}

/// Nimmt alles zurück, was `register` geschrieben hat.
pub fn unregister() {
    forget("Software");
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}
fn forget(root: &str) {
    let id = prog_id();
    let value = |key: String, name: &str| { let (key, name) = (wide(&key), wide(name)); unsafe { _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr())) } };
    for key in [format!("{root}\\Classes\\{id}"), client_key(root)] { let key = wide(&key); unsafe { _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr())) } }
    for file in FILES { value(format!("{root}\\Classes\\{file}\\OpenWithProgids"), &id) }
    value(format!("{root}\\RegisteredApplications"), brand::ID);
}

/// `root` ist `Software`, im Test ein eigener Schlüssel.
fn register(root: &str, exe: &str) -> Result<(), String> {
    let (name, id) = (brand::NAME, prog_id());
    let german = crate::browser::language().starts_with("de");
    let (icon, command) = (format!("{exe},0"), format!("\"{exe}\" \"%1\""));
    let class = format!("{root}\\Classes\\{id}");
    let client = client_key(root);
    let abilities = format!("{client}\\Capabilities");
    let mut values = vec![
        (class.clone(), "", if german { format!("{name}-Dokument") } else { format!("{name} Document") }),
        (class.clone(), "URL Protocol", String::new()),
        (format!("{class}\\DefaultIcon"), "", icon.clone()),
        (format!("{class}\\shell\\open\\command"), "", command),
        (format!("{class}\\Application"), "ApplicationName", name.into()),
        (format!("{class}\\Application"), "ApplicationIcon", icon.clone()),
        (client.clone(), "", name.into()),
        (format!("{client}\\DefaultIcon"), "", icon.clone()),
        (format!("{client}\\shell\\open\\command"), "", format!("\"{exe}\"")),
        (abilities.clone(), "ApplicationName", name.into()),
        (abilities.clone(), "ApplicationDescription", if german { "Schlanker Browser für Windows" } else { "Lightweight browser for Windows" }.into()),
        (abilities.clone(), "ApplicationIcon", icon),
        (format!("{abilities}\\StartMenu"), "StartMenuInternet", brand::ID.into()),
        (format!("{root}\\RegisteredApplications"), brand::ID, format!("Software\\Clients\\StartMenuInternet\\{}\\Capabilities", brand::ID)),
    ];
    for scheme in ["http", "https"] { values.push((format!("{abilities}\\URLAssociations"), scheme, id.clone())) }
    for file in FILES {
        values.push((format!("{abilities}\\FileAssociations"), file, id.clone()));
        // Damit Pellucid auch unter „Öffnen mit“ steht.
        values.push((format!("{root}\\Classes\\{file}\\OpenWithProgids"), &id, String::new()));
    }
    for (key, value, data) in &values {
        let (key, value, data) = (wide(key), wide(value), wide(data));
        let result = unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), REG_SZ.0, Some(data.as_ptr() as _), data.len() as u32 * 2)
        };
        if result != ERROR_SUCCESS { return Err(format!("err.default\n{}", result.0)) }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(key: &str, value: &str) -> String {
        let (key, value) = (wide(key), wide(value));
        let mut buffer = [0u16; 512];
        let mut size = 1024;
        let result = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr() as _), Some(&mut size))
        };
        assert_eq!(result, ERROR_SUCCESS);
        String::from_utf16_lossy(&buffer[..size as usize / 2 - 1])
    }

    #[test]
    fn registers_below_test_key() {
        const ROOT: &str = "Software\\PellucidTest";
        // Räumt auch auf, wenn der Test scheitert.
        struct Clean;
        impl Drop for Clean {
            fn drop(&mut self) { let root = wide(ROOT); unsafe { _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(root.as_ptr())) }; }
        }
        let _clean = Clean;
        register(ROOT, "C:\\Ordner mit Leerzeichen\\pellucid.exe").unwrap();
        let abilities = read(&format!("{ROOT}\\RegisteredApplications"), "Pellucid").replace("Software", ROOT);
        for (group, name) in [("URLAssociations", "http"), ("URLAssociations", "https"), ("FileAssociations", ".html")] {
            let id = read(&format!("{abilities}\\{group}"), name);
            let command = read(&format!("{ROOT}\\Classes\\{id}\\shell\\open\\command"), "");
            assert_eq!(command, "\"C:\\Ordner mit Leerzeichen\\pellucid.exe\" \"%1\"");
        }
        // Eine andere Kopie mit derselben Kennung ist nicht dieses Programm.
        let class = format!("{ROOT}\\Classes\\{}", prog_id());
        let there = opens(HKEY_CURRENT_USER, &class).unwrap();
        let same = |b: &str| crate::update::same(&there, std::path::Path::new(b));
        assert!(same("c:\\ordner mit leerzeichen\\Pellucid.exe") && !same("C:\\Woanders\\pellucid.exe"));
        assert_eq!(opens(HKEY_CURRENT_USER, "Software\\PellucidTest\\Classes\\Fehlt"), None);
        forget(ROOT);
        let gone = |key: &str, value: &str| {
            let (key, value) = (wide(&format!("{ROOT}\\{key}")), wide(value));
            unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), RRF_RT_REG_SZ, None, None, None) != ERROR_SUCCESS }
        };
        assert!(gone("Classes\\PellucidHTML", "") && gone("Clients\\StartMenuInternet\\Pellucid", "") && gone("RegisteredApplications", "Pellucid") && gone("Classes\\.html\\OpenWithProgids", "PellucidHTML"));
        _ = is_default();
    }
}
