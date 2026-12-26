//! Holt den Rest einer Datei. WinHTTP statt `ureq`: Es nimmt denselben Proxy wie der Browser (auch PAC und WPAD) und kennt
//! eine Frist für Stillstand, nicht nur für die ganze Übertragung.
use std::ffi::c_void;
use windows::{
    Win32::Networking::WinHttp::*,
    core::{PCWSTR, PWSTR, Result, w},
};

use crate::wide;

struct Handle(*mut c_void);
impl Drop for Handle { fn drop(&mut self) { unsafe { _ = WinHttpCloseHandle(self.0) } } }
fn handle(h: *mut c_void) -> Result<Handle> { if h.is_null() { Err(windows::core::Error::from_thread()) } else { Ok(Handle(h)) } }

/// So lange darf nichts ankommen, dann gilt die Verbindung als tot. Höchstens so lange überlebt der Thread auch seinen Tab.
const STILL: i32 = 20_000;

pub struct Answer { request: Handle, _connection: Handle, _session: Handle }

/// Stellt die Anfrage. Folgt keiner Weiterleitung, meldet sich nirgends an und merkt sich keine Cookies.
pub fn get(url: &str, agent: &str, headers: &[(&str, &str)]) -> Result<Answer> {
    let bad = || windows::core::Error::from(windows::Win32::Foundation::E_INVALIDARG);
    if headers.iter().any(|(_, v)| v.contains(['\r', '\n', '\0'])) { return Err(bad()) }
    let (url, agent) = (wide(url.split('#').next().unwrap_or_default()), wide(agent));
    unsafe {
        let mut parts = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, dwExtraInfoLength: u32::MAX, ..Default::default() };
        WinHttpCrackUrl(url.get(..url.len() - 1).unwrap_or_default(), 0, &mut parts)?;
        let piece = |p: PWSTR, n: u32| if p.is_null() { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(p.0, n as usize)) };
        let host = wide(&piece(parts.lpszHostName, parts.dwHostNameLength));
        let path = wide(&format!("{}{}", piece(parts.lpszUrlPath, parts.dwUrlPathLength), piece(parts.lpszExtraInfo, parts.dwExtraInfoLength)));
        let session = handle(WinHttpOpen(PCWSTR(agent.as_ptr()), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, STILL, STILL)?;
        let connection = handle(WinHttpConnect(session.0, PCWSTR(host.as_ptr()), parts.nPort, 0))?;
        let safe = if parts.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let request = handle(WinHttpOpenRequest(connection.0, w!("GET"), PCWSTR(path.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), safe | WINHTTP_FLAG_ESCAPE_DISABLE))?;
        let off = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
        WinHttpSetOption(Some(request.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&off.to_ne_bytes()))?;
        for (name, value) in headers {
            let line: Vec<u16> = format!("{name}: {value}").encode_utf16().collect();
            WinHttpAddRequestHeaders(request.0, &line, WINHTTP_ADDREQ_FLAG_ADD)?;
        }
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        Ok(Answer { request, _connection: connection, _session: session })
    }
}
impl Answer {
    pub fn status(&self) -> u32 { self.text(WINHTTP_QUERY_STATUS_CODE, None).parse().unwrap_or(0) }
    pub fn header(&self, name: &str) -> String { self.text(WINHTTP_QUERY_CUSTOM, Some(name)) }
    fn text(&self, what: u32, name: Option<&str>) -> String {
        let name = name.map(wide);
        let mut text = vec![0u16; 4096];
        let mut bytes = text.len() as u32 * 2;
        let name = name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
        if unsafe { WinHttpQueryHeaders(self.request.0, what, name, Some(text.as_mut_ptr() as _), &mut bytes, std::ptr::null_mut()) }.is_err() { return String::new() }
        String::from_utf16_lossy(text.get(..bytes as usize / 2).unwrap_or_default())
    }
    /// Was gerade da ist. `Some(0)`: zu Ende (ob vollständig, sagt nur die Länge), `None`: abgerissen oder zu lange still.
    pub fn read(&self, into: &mut [u8]) -> Option<usize> {
        unsafe {
            let (mut there, mut n) = (0, 0);
            WinHttpQueryDataAvailable(self.request.0, &mut there).ok()?;
            if there == 0 { return Some(0) }
            WinHttpReadData(self.request.0, into.as_mut_ptr() as _, there.min(into.len() as u32), &mut n).ok()?;
            Some(n as usize)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    #[test]
    fn reads_a_piece_and_notices_a_broken_one() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = server.local_addr().unwrap();
        let asked = std::thread::spawn(move || {
            let mut all = vec![];
            for whole in [true, false] {
                let (mut c, _) = server.accept().unwrap();
                let mut b = [0; 4096];
                let n = c.read(&mut b).unwrap();
                all.push(String::from_utf8_lossy(&b[..n]).into_owned());
                c.write_all(b"HTTP/1.1 206 x\r\nContent-Range: bytes 2-6/7\r\nETag: \"a\"\r\nSet-Cookie: a=b\r\nContent-Length: 5\r\n\r\nab").unwrap();
                if whole { c.write_all(b"cde").unwrap() }
            }
            all
        });
        let url = format!("http://{at}/a%20b?c=%2F#d");
        for whole in [true, false] {
            let a = get(&url, "Probe", &[("Range", "bytes=2-"), ("Cookie", "x=y")]).unwrap();
            assert_eq!((a.status(), a.header("content-range"), a.header("etag"), a.header("fehlt")), (206, "bytes 2-6/7".into(), "\"a\"".into(), String::new()));
            let (mut got, mut b) = (Vec::<u8>::new(), [0; 3]);
            let end = loop { match a.read(&mut b) { Some(0) => break true, Some(n) => got.extend(&b[..n]), None => break false } };
            // Reißt es ab, meldet WinHTTP manchmal nur das Ende. Die Länge verrät es.
            assert!(if whole { got == b"abcde" && end } else { got == b"ab" }, "{got:?} {end}");
        }
        let first = asked.join().unwrap().remove(0);
        assert!(first.starts_with("GET /a%20b?c=%2F HTTP/1.1") && first.contains("Range: bytes=2-") && first.contains("Cookie: x=y") && first.contains("User-Agent: Probe"), "{first}");
        assert!(get(&url, "x", &[("Cookie", "a\r\nb: c")]).is_err());
    }
}
