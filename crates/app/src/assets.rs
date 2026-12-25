//! Oberfläche aus der exe ausliefern. Die Adresse ist absichtlich eine IP: Für einen Namen fragt
//! Chromium erst das DNS, das kostete beim Start gemessene 2 Sekunden. 0.0.0.0/8 ist reserviert.
use std::borrow::Cow;

include!(concat!(env!("OUT_DIR"), "/ui_files.rs"));

pub const ORIGIN: &str = "https://0.0.0.1/";

pub fn load(uri: &str) -> Option<(Cow<'static, [u8]>, &'static str)> {
    let path = uri.strip_prefix(ORIGIN)?.split(['?', '#']).next()?;
    let mime = match path.rsplit('.').next()? {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    };
    // Beim Entwickeln direkt vom Datenträger, dann reicht Neuladen statt Neubauen.
    #[cfg(debug_assertions)]
    if let Ok(dir) = std::env::var("PELLUCID_UI_DIR")
        && !path.contains("..")
        && let Ok(bytes) = std::fs::read(std::path::Path::new(&dir).join(path))
    {
        return Some((Cow::Owned(bytes), mime));
    }
    let i = FILES.binary_search_by(|(name, _)| (*name).cmp(path)).ok();
    let i = i.or_else(|| FILES.iter().position(|(name, _)| *name == path))?;
    Some((Cow::Borrowed(FILES[i].1), mime))
}
