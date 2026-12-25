//! Rechtsklick-Menü der Webseite: das von WebView2, ohne Edge-Eigenheiten, ergänzt um unsere Einträge.
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{BOOL, Interface, PCWSTR, Result};

use crate::{browser::{Browser, search_url}, mini, ui_thread, view::text, wide};

/// Nur was hier steht, bleibt. So taucht auch nichts auf, was Edge später dazuerfindet.
const KEEP: &[&str] = &[
    "back", "forward", "reload", "saveAs", "print", "inspectElement",
    "undo", "redo", "cut", "copy", "paste", "pasteAndMatchStyle", "selectAll",
    "copyLinkLocation", "saveLinkAs", "copyImage", "copyImageLocation", "saveImageAs",
    "copyVideoFrame", "saveMediaAs", "copyMediaLocation", "saveVideoFrameAs", "loop", "showAllControls",
    // Vorschläge der Rechtschreibprüfung. Ihr Text kommt erst, wenn das Menü schon offen ist.
    "spellcheck",
    // Einträge von Erweiterungen
    "extension",
];

pub fn watch(tab: u32, web: &ICoreWebView2) -> Result<()> {
    let mut token = 0;
    unsafe {
        web.cast::<ICoreWebView2_11>()?.add_ContextMenuRequested(&ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let deferral = args.GetDeferral()?;
            ui_thread::later(move |b| {
                if let Err(e) = build(b, tab, &args) { eprintln!("Menü: {e}") }
                _ = deferral.Complete();
            });
            Ok(())
        })), &mut token)
    }
}

fn build(b: &Browser, tab: u32, args: &ICoreWebView2ContextMenuRequestedEventArgs) -> Result<()> {
    let german = b.german();
    let say = |de: &str, en: &str| if german { de.to_owned() } else { en.to_owned() };
    unsafe {
        let (items, target) = (args.MenuItems()?, args.ContextMenuTarget()?);
        let flag = |get: &dyn Fn(*mut BOOL) -> Result<()>| { let mut v = BOOL(0); get(&mut v).is_ok() && v.as_bool() };
        let mut kind = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE;
        target.Kind(&mut kind)?;
        let link = if flag(&|v| target.HasLinkUri(v)) { text(|p| target.LinkUri(p)) } else { String::new() };
        let source = if flag(&|v| target.HasSourceUri(v)) { text(|p| target.SourceUri(p)) } else { String::new() };
        let selected = if flag(&|v| target.HasSelection(v)) { text(|p| target.SelectionText(p)) } else { String::new() };
        let editable = flag(&|v| target.IsEditable(v));

        let mut n = 0;
        items.Count(&mut n)?;
        for i in (0..n).rev() {
            let item = items.GetValueAtIndex(i)?;
            let mut what = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND;
            item.Kind(&mut what)?;
            let name = text(|p| item.Name(p));
            let keep = what == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR || KEEP.contains(&name.as_str());
            if !keep { items.RemoveValueAtIndex(i)? }
        }

        let env: ICoreWebView2Environment9 = b.env.as_ref().ok_or_else(windows::core::Error::empty)?.cast()?;
        let entry = |at: u32, label: String, job: Box<dyn Fn(&mut Browser)>| -> Result<()> {
            let label = wide(&label);
            let item = env.CreateContextMenuItem(PCWSTR(label.as_ptr()), None, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND)?;
            let job = std::rc::Rc::new(job);
            let mut token = 0;
            item.add_CustomItemSelected(&CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                let job = job.clone();
                ui_thread::later(move |b| job(b));
                Ok(())
            })), &mut token)?;
            items.InsertValueAtIndex(at, &item)
        };
        let separator = |at: u32| -> Result<()> {
            items.InsertValueAtIndex(at, &env.CreateContextMenuItem(PCWSTR::null(), None, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR)?)
        };

        let mut at = 0;
        if web_address(&link) {
            entry(at, say("Link in neuem Tab öffnen", "Open link in new tab"), Box::new(move |b| { b.open(&link, Some(tab), true); }))?;
            at += 1;
        }
        if kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE && web_address(&source) {
            entry(at, say("Bild in neuem Tab öffnen", "Open image in new tab"), Box::new(move |b| { b.open(&source, Some(tab), true); }))?;
            at += 1;
        }
        if kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO {
            entry(at, say("Im Mini-Player ansehen", "Watch in mini player"), Box::new(move |b| mini::open(b, tab)))?;
            at += 1;
        }
        let words = selected.split_whitespace().collect::<Vec<_>>().join(" ");
        if !words.is_empty() && !editable {
            let mut short: String = words.chars().take(28).collect();
            if short.len() < words.len() { short.push('…') }
            // Ein einzelnes & würde Windows als Tastenkürzel lesen.
            let short = short.replace('&', "&&");
            let url = search_url(&words.chars().take(500).collect::<String>(), b.settings["search"].as_str().unwrap_or(""));
            entry(at, say(&format!("Nach „{short}“ suchen"), &format!("Search for “{short}”")), Box::new(move |b| { b.open(&url, Some(tab), false); }))?;
            at += 1;
        }
        if at > 0 { separator(at)? }

        items.Count(&mut n)?;
        if kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE && at == 0 && !editable && b.tab(tab).is_some() {
            // Direkt vor „Untersuchen“.
            entry(n.saturating_sub(1), say("Seitenquelltext anzeigen", "View page source"), Box::new(move |b| super::view_source(b, tab)))?;
        }
        tidy(&items)
    }
}

/// Doppelte Trennlinien und solche am Rand entfernen.
fn tidy(items: &ICoreWebView2ContextMenuItemCollection) -> Result<()> {
    let mut n = 0;
    unsafe {
        items.Count(&mut n)?;
        let mut below_is_line = true;
        for i in (0..n).rev() {
            let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND;
            items.GetValueAtIndex(i)?.Kind(&mut kind)?;
            let line = kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR;
            if line && below_is_line { items.RemoveValueAtIndex(i)?; n -= 1 } else { below_is_line = line }
        }
        if n > 0 && below_is_line { items.RemoveValueAtIndex(0)? }
    }
    Ok(())
}

/// Webseiten dürfen über diesen Weg weder Skripte noch lokale Dateien oder interne Seiten öffnen.
fn web_address(url: &str) -> bool {
    ["https://", "http://", "blob:"].iter().any(|s| url.starts_with(s))
}
