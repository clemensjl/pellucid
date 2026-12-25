//! PLATZHALTER. Wird beim Zusammenführen durch das Paket `anbieter` ersetzt, Schnittstelle siehe `docs/pakete.md`.
//! In Debug-Builds spielt `compatible` mit `base_url = "script:<datei.json>"` ein Drehbuch ab.
use crate::{Error, Provider, Result};
use serde::Serialize;
use std::sync::Arc;

#[derive(Serialize)]
pub struct Info { pub id: &'static str, pub name: &'static str, pub needs: &'static str, pub state: &'static str, pub detail: String }

pub fn list(_base_url: &str) -> Vec<Info> { vec![] }

pub fn open(id: &str, base_url: &str) -> Result<Arc<dyn Provider>> {
    #[cfg(debug_assertions)]
    if let Some(file) = base_url.strip_prefix("script:") {
        return Ok(Arc::new(crate::script::Script::load(file)?));
    }
    _ = base_url;
    Err(Error::new("missing", format!("Anbieter {id} ist noch nicht eingebaut")))
}

pub fn set_key(_id: &str, _key: &str) -> Result<()> { Err(Error::new("missing", "Schlüsselspeicher ist noch nicht eingebaut")) }
