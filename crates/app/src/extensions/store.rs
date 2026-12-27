//! Chrome Web Store und Edge Add-ons: Adresse erkennen, Paket holen, nach neuen Fassungen fragen.
use std::{io::Read, sync::LazyLock, time::Duration};

use super::crx::{Res, valid_id};

const MAX: u64 = 128 << 20;

/// Kennung aus der Adresse einer Detailseite: `(chrome | edge, kennung)`.
pub fn parse(url: &str) -> Option<(&'static str, String)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split(['?', '#']).next()?.split_once('/')?;
    let source = match host { "chromewebstore.google.com" => "chrome", "microsoftedge.microsoft.com" => "edge", _ => return None };
    let mut parts = path.split('/').skip_while(|p| *p != "detail").skip(1);
    parts.find(|p| valid_id(p)).map(|id| (source, id.into()))
}

pub fn is_store(url: &str) -> bool { ["https://chromewebstore.google.com/", "https://microsoftedge.microsoft.com/addons/"].iter().any(|s| url.starts_with(s)) }

fn service(source: &str) -> &'static str {
    if source == "edge" { "https://edge.microsoft.com/extensionwebstorebase/v1/crx" } else { "https://clients2.google.com/service/update2/crx" }
}

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(180)))
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .build()
        .into()
});

fn get(url: &str) -> Res<Vec<u8>> {
    let mut answer = AGENT.get(url).call().map_err(|e| if matches!(e, ureq::Error::StatusCode(_)) { "missing" } else { "net" })?;
    let mut data = vec![];
    answer.body_mut().as_reader().take(MAX + 1).read_to_end(&mut data).map_err(|_| "net")?;
    if data.len() as u64 > MAX { return Err("size") }
    // Unbekannte Kennungen beantwortet der Dienst mit 204 ohne Inhalt.
    if data.is_empty() { Err("missing") } else { Ok(data) }
}

/// `engine` ist die Version der WebView2-Laufzeit. Der Dienst gibt nur aus, was dazu passt.
pub fn package(source: &str, id: &str, engine: &str) -> Res<Vec<u8>> {
    get(&format!("{}?response=redirect&prodversion={engine}&acceptformat=crx3&x=id%3D{id}%26installsource%3Dondemand%26uc", service(source)))
}

/// Fragt, von welchen Erweiterungen es eine neuere Fassung gibt.
pub fn newer(source: &str, all: &[(String, String)], engine: &str) -> Res<Vec<String>> {
    let mut found = vec![];
    for some in all.chunks(20) {
        let list: String = some.iter().map(|(id, version)| format!("&x=id%3D{id}%26v%3D{version}%26uc")).collect();
        let answer = get(&format!("{}?response=updatecheck&prodversion={engine}&acceptformat=crx3{list}", service(source)))?;
        let answer = String::from_utf8_lossy(&answer);
        found.extend(some.iter().filter(|(id, version)| offered(&answer, id).is_some_and(|v| later(&v, version))).map(|e| e.0.clone()));
    }
    Ok(found)
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
    Some(rest.split('"').next()?.into())
}
/// Version, die der Dienst für diese Kennung nennt.
fn offered(xml: &str, id: &str) -> Option<String> {
    let app = xml.split("<app ").skip(1).find(|a| attribute(&format!(" {a}"), "appid").as_deref() == Some(id))?;
    attribute(app.split("<updatecheck").nth(1)?.split('>').next()?, "version")
}
pub fn later(new: &str, old: &str) -> bool {
    let parts = |v: &str| { let mut p: Vec<u64> = v.split('.').map(|n| n.parse().unwrap_or(0)).collect(); p.resize(4, 0); p };
    parts(new) > parts(old)
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "eiaeiblijfjekdanodkjadfinkhbfgcd";

    #[test]
    fn store_addresses() {
        assert_eq!(parse(&format!("https://chromewebstore.google.com/detail/nordpass/{ID}?hl=de")), Some(("chrome", ID.into())));
        assert_eq!(parse(&format!("https://chromewebstore.google.com/detail/{ID}/reviews")), Some(("chrome", ID.into())));
        assert_eq!(parse(&format!("https://microsoftedge.microsoft.com/addons/detail/x/{ID}")), Some(("edge", ID.into())));
        assert_eq!(parse("https://chromewebstore.google.com/category/extensions"), None);
        assert!(is_store("https://chromewebstore.google.com/category/extensions") && !is_store("https://chromewebstore.google.com.evil.at/"));
        assert_eq!(parse(&format!("https://chromewebstore.google.com.evil.at/detail/x/{ID}")), None);
        assert_eq!(parse(&format!("http://chromewebstore.google.com/detail/x/{ID}")), None);
    }

    #[test]
    fn update_answers() {
        let xml = format!("<?xml version='1.0'?><gupdate protocol=\"2.0\"><daystart elapsed_seconds=\"1\"/><app appid=\"{ID}\" status=\"ok\"><updatecheck codebase=\"https://x/y.crx\" status=\"ok\" version=\"7.15.0\"/></app><app appid=\"b\" status=\"ok\"><updatecheck status=\"noupdate\"/></app></gupdate>");
        assert_eq!(offered(&xml, ID).as_deref(), Some("7.15.0"));
        assert_eq!(offered(&xml, "b"), None);
        assert!(later("7.15.0", "7.14.99") && later("1.10", "1.9.9.9") && !later("1.0", "1.0.0.0") && !later("", "1"));
    }
}
