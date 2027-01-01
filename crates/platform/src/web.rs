//! Fetching documents, and new versions of the program.
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::{ERROR_FILE_TOO_LARGE, ERROR_INSUFFICIENT_BUFFER, E_INVALIDARG};
use windows::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);
impl Handle {
    fn new(p: *mut c_void) -> Result<Handle> {
        if p.is_null() {
            Err(Error::from_thread())
        } else {
            Ok(Handle(p))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

const LIMIT: usize = 8 << 20;
const LOOPBACK_LIMIT: usize = 1 << 20;

/// What a loopback HTTP request answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopbackReply {
    pub status: u32,
    pub body: String,
    pub etag: Option<String>,
}

/// HTTP GET to a strict loopback URL (`127.0.0.1` or `localhost`). Never uses a proxy, never follows redirects, and redacts secret paths in errors.
pub fn loopback_get(url: &str, etag: Option<&str>) -> std::result::Result<LoopbackReply, String> {
    let header = etag.map(sanitize_etag).filter(|e| !e.is_empty()).map(|e| format!("If-None-Match: \"{e}\"\r\n"));
    loopback_request(url, w!("GET"), header.as_deref(), None)
}

/// HTTP POST with a JSON body to a strict loopback URL (`127.0.0.1` or `localhost`). Never uses a proxy, never follows redirects, and redacts secret paths in errors.
pub fn loopback_post(url: &str, body: &str) -> std::result::Result<LoopbackReply, String> {
    loopback_request(url, w!("POST"), Some("Content-Type: application/json\r\n"), Some(body.as_bytes()))
}

fn sanitize_etag(e: &str) -> String {
    let e = e.trim();
    let e = e.strip_prefix("W/").unwrap_or(e);
    e.trim_matches('"').chars().filter(|c| !c.is_control() && *c != '"').collect()
}

fn loopback_request(url: &str, method: PCWSTR, headers: Option<&str>, body: Option<&[u8]>) -> std::result::Result<LoopbackReply, String> {
    let redacted = smooth_core::kettu::redact_url(url);
    if !smooth_core::kettu::is_loopback_url(url) {
        return Err(format!("refused non-loopback URL ({redacted})"));
    }
    let fail = |e: Error| format!("loopback request failed: {} ({redacted})", e.message());
    unsafe {
        let wide: Vec<u16> = url.encode_utf16().collect();
        if wide.is_empty() {
            return Err(format!("empty URL ({redacted})"));
        }
        let mut u = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, ..Default::default() };
        WinHttpCrackUrl(&wide, 0, &mut u).map_err(fail)?;
        if u.nScheme != WINHTTP_INTERNET_SCHEME_HTTP || u.nPort == 0 {
            return Err(format!("refused non-loopback URL ({redacted})"));
        }
        let host_slice = std::slice::from_raw_parts(u.lpszHostName.0, u.dwHostNameLength as usize);
        let host_str = String::from_utf16_lossy(host_slice);
        if host_str != "127.0.0.1" && !host_str.eq_ignore_ascii_case("localhost") {
            return Err(format!("refused non-loopback URL ({redacted})"));
        }
        let host = HSTRING::from_wide(host_slice);
        // SAFETY: the host pointer lies inside wide, which outlives this block.
        let after = u.lpszHostName.0.offset_from(wide.as_ptr()) as usize + u.dwHostNameLength as usize;
        let path = HSTRING::from_wide(&request_path(&wide[after..]));
        let agent = HSTRING::from(concat!("Smooth-I/", env!("CARGO_PKG_VERSION"), " (https://github.com/DoraJasmine/Smooth-I)"));
        let s = Handle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_NO_PROXY, None, None, 0)).map_err(fail)?;
        WinHttpSetTimeouts(s.0, 500, 500, 1000, 1500).map_err(fail)?;
        let c = Handle::new(WinHttpConnect(s.0, &host, u.nPort, 0)).map_err(fail)?;
        let r = Handle::new(WinHttpOpenRequest(c.0, method, &path, None, None, std::ptr::null(), WINHTTP_OPEN_REQUEST_FLAGS(0))).map_err(fail)?;
        let disable = WINHTTP_DISABLE_REDIRECTS.to_ne_bytes();
        WinHttpSetOption(Some(r.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&disable)).map_err(fail)?;
        let hdr_wide: Option<Vec<u16>> = headers.map(|h| h.encode_utf16().collect());
        let (ptr, len) = match body {
            Some(b) if !b.is_empty() => (Some(b.as_ptr() as _), b.len() as u32),
            _ => (None, 0),
        };
        WinHttpSendRequest(r.0, hdr_wide.as_deref(), ptr, len, len, 0).map_err(fail)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(fail)?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut()).map_err(fail)?;
        let etag = query_header(r.0, WINHTTP_QUERY_ETAG).map(|v| sanitize_etag(&v)).filter(|v| !v.is_empty());
        let mut out = vec![];
        if code != 204 && code != 304 {
            let mut b = [0u8; 16384];
            loop {
                let mut n = 0;
                WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n).map_err(fail)?;
                if n == 0 {
                    break;
                }
                if out.len() + n as usize > LOOPBACK_LIMIT {
                    return Err(format!("response exceeded {LOOPBACK_LIMIT} bytes ({redacted})"));
                }
                out.extend_from_slice(&b[..n as usize]);
            }
        }
        Ok(LoopbackReply { status: code, body: String::from_utf8_lossy(&out).into_owned(), etag })
    }
}

unsafe fn query_header(r: *mut c_void, info: u32) -> Option<String> {
    let mut bytes = 0u32;
    let err = WinHttpQueryHeaders(r, info, None, None, &mut bytes, std::ptr::null_mut()).err()?;
    if err.code() != ERROR_INSUFFICIENT_BUFFER.to_hresult() || !(2..=4096).contains(&bytes) {
        return None;
    }
    let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
    let mut len = (buf.len() * 2) as u32;
    WinHttpQueryHeaders(r, info, None, Some(buf.as_mut_ptr() as _), &mut len, std::ptr::null_mut()).ok()?;
    let chars = (len as usize) / 2;
    let s = String::from_utf16_lossy(&buf[..chars.min(buf.len())]);
    let s = s.trim_end_matches('\0').trim().to_owned();
    (!s.is_empty()).then_some(s)
}

pub fn get(url: &str) -> Result<String> {
    get_up_to(url, LIMIT)
}
/// The same for what may be longer.
pub fn get_up_to(url: &str, limit: usize) -> Result<String> {
    fetch(url, limit, |_| {}).map(|b| String::from_utf8_lossy(&b).into_owned())
}
/// The server has answered that there is no such thing.
pub fn missing(e: &Error) -> bool {
    e.code() == status(404)
}
/// The server refused the request (for example, GitHub's anonymous API rate limit).
pub fn forbidden(e: &Error) -> bool {
    e.code() == status(403)
}
fn status(code: u32) -> HRESULT {
    HRESULT(0x8019_0000u32 as i32 | code as i32)
}

/// Send an HTTPS HEAD request and return the `Location` header of a redirect without following it.
pub fn head_location(url: &str) -> Result<String> {
    head(url, false, |r, code| {
        if !matches!(code, 301 | 302 | 303 | 307 | 308) {
            return Err(Error::new(status(code), format!("HTTP {code}")));
        }
        unsafe { query_header(r, WINHTTP_QUERY_LOCATION) }.ok_or_else(|| Error::new(status(code), "missing Location"))
    })
}

/// Send an HTTPS HEAD request (following redirects) and return the `Content-Length` header.
pub fn head_length(url: &str) -> Result<u64> {
    head(url, true, |r, code| {
        if code != 200 {
            return Err(Error::new(status(code), format!("HTTP {code}")));
        }
        unsafe { query_header(r, WINHTTP_QUERY_CONTENT_LENGTH) }.and_then(|v| v.parse::<u64>().ok()).ok_or_else(|| Error::new(status(code), "missing Content-Length"))
    })
}

fn head<T>(url: &str, follow_redirects: bool, read: impl FnOnce(*mut c_void, u32) -> Result<T>) -> Result<T> {
    unsafe {
        let wide: Vec<u16> = url.encode_utf16().collect();
        if wide.is_empty() {
            return Err(E_INVALIDARG.into());
        }
        let mut u = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, ..Default::default() };
        WinHttpCrackUrl(&wide, 0, &mut u)?;
        if u.nScheme != WINHTTP_INTERNET_SCHEME_HTTPS {
            return Err(E_INVALIDARG.into());
        }
        let host = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszHostName.0, u.dwHostNameLength as usize));
        // SAFETY: the host pointer lies inside wide, which outlives this block.
        let after = u.lpszHostName.0.offset_from(wide.as_ptr()) as usize + u.dwHostNameLength as usize;
        let path = HSTRING::from_wide(&request_path(&wide[after..]));
        let agent = HSTRING::from(concat!("Smooth-I/", env!("CARGO_PKG_VERSION"), " (https://github.com/DoraJasmine/Smooth-I)"));
        let s = Handle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(s.0, 5000, 5000, 5000, 10000)?;
        let c = Handle::new(WinHttpConnect(s.0, &host, u.nPort, 0))?;
        let r = Handle::new(WinHttpOpenRequest(c.0, w!("HEAD"), &path, None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        if !follow_redirects {
            let disable = WINHTTP_DISABLE_REDIRECTS.to_ne_bytes();
            WinHttpSetOption(Some(r.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&disable))?;
        }
        WinHttpSendRequest(r.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut())?;
        read(r.0, code)
    }
}

/// What is longer than `limit` bytes is an error: a part of it could be taken for the whole. `so_far` hears how many there are.
pub fn fetch(url: &str, limit: usize, mut so_far: impl FnMut(usize)) -> Result<Vec<u8>> {
    unsafe {
        let wide: Vec<u16> = url.encode_utf16().collect();
        // A length of 0 tells WinHTTP to look for a terminating NUL, which wide does not have.
        if wide.is_empty() {
            return Err(E_INVALIDARG.into());
        }
        let mut u = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, ..Default::default() };
        WinHttpCrackUrl(&wide, 0, &mut u)?;
        // Nothing the shell fetches has a reason to travel unencrypted.
        if u.nScheme != WINHTTP_INTERNET_SCHEME_HTTPS {
            return Err(E_INVALIDARG.into());
        }
        let host = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszHostName.0, u.dwHostNameLength as usize));
        // SAFETY: the host pointer lies inside wide, which outlives this block.
        let after = u.lpszHostName.0.offset_from(wide.as_ptr()) as usize + u.dwHostNameLength as usize;
        let path = HSTRING::from_wide(&request_path(&wide[after..]));
        let agent = HSTRING::from(concat!("Smooth-I/", env!("CARGO_PKG_VERSION"), " (https://github.com/DoraJasmine/Smooth-I)"));
        let s = Handle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(s.0, 5000, 5000, 5000, 10000)?;
        // No compression: with it, reading fails on some machines, and the documents are small.
        let c = Handle::new(WinHttpConnect(s.0, &host, u.nPort, 0))?;
        let r = Handle::new(WinHttpOpenRequest(c.0, w!("GET"), &path, None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut())?;
        if code != 200 {
            return Err(Error::new(status(code), format!("HTTP {code}")));
        }
        let mut out = vec![];
        let mut b = [0u8; 16384];
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n)?;
            if n == 0 {
                break;
            }
            if out.len() + n as usize > limit {
                return Err(ERROR_FILE_TOO_LARGE.into());
            }
            out.extend_from_slice(&b[..n as usize]);
            so_far(out.len());
        }
        Ok(out)
    }
}

/// What follows the host in a URL, as the path of a request: `:port` is dropped, a missing path
/// becomes `/` (also before a query), and the `#fragment` is never sent.
fn request_path(rest: &[u16]) -> Vec<u16> {
    let rest = rest.strip_prefix(&[b':' as u16]).map_or(rest, |r| {
        let n = r.iter().take_while(|c| (b'0' as u16..=b'9' as u16).contains(c)).count();
        &r[n..]
    });
    let rest = &rest[..rest.iter().position(|c| *c == b'#' as u16).unwrap_or(rest.len())];
    let mut out = vec![];
    if rest.first() != Some(&(b'/' as u16)) {
        out.push(b'/' as u16);
    }
    out.extend_from_slice(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn path(s: &str) -> String {
        String::from_utf16(&request_path(&s.encode_utf16().collect::<Vec<_>>())).unwrap()
    }
    #[test]
    fn a_missing_path_is_the_root() {
        assert_eq!(path(""), "/");
        assert_eq!(path("?ics=1"), "/?ics=1");
        assert_eq!(path(":8443"), "/");
        assert_eq!(path(":8443?x=1#f"), "/?x=1");
    }
    #[test]
    fn paths_stay_and_fragments_go() {
        assert_eq!(path("/a/b?x=1#frag"), "/a/b?x=1");
        assert_eq!(path(":443/cal.ics#top"), "/cal.ics");
    }
    #[test]
    fn only_https_is_fetched() {
        assert!(fetch("http://example.com/a", 10, |_| {}).is_err());
        assert!(fetch("", 10, |_| {}).is_err());
    }

    fn serve_once(response: String) -> (String, std::thread::JoinHandle<String>) {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::time::Duration;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                match stream.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        let s = String::from_utf8_lossy(&buf);
                        if let Some(hdr_end) = s.find("\r\n\r\n") {
                            let content_len = s[..hdr_end]
                                .lines()
                                .find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.trim().parse::<usize>().ok()))
                                .unwrap_or(0);
                            if buf.len() >= hdr_end + 4 + content_len {
                                break;
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.flush();
            String::from_utf8_lossy(&buf).into_owned()
        });
        (format!("http://127.0.0.1:{}/topsecretpath1234567890abcdef", addr.port()), handle)
    }

    #[test]
    fn loopback_get_handles_200_etag_and_304() {
        let body = r#"{"ok":true}"#;
        let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nETag: \"12\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        let (base, handle) = serve_once(resp);
        let reply = loopback_get(&format!("{base}/state"), None).unwrap();
        assert_eq!(reply.status, 200);
        assert_eq!(reply.body, body);
        assert_eq!(reply.etag.as_deref(), Some("12"));
        let req = handle.join().unwrap();
        assert!(req.starts_with("GET /topsecretpath1234567890abcdef/state "), "{req}");

        let resp304 = "HTTP/1.1 304 Not Modified\r\nETag: \"12\"\r\nConnection: close\r\n\r\n".to_string();
        let (base, handle) = serve_once(resp304);
        let reply = loopback_get(&format!("{base}/state?since=12"), Some("12\"\r\nX-Injected: 1")).unwrap();
        assert_eq!(reply.status, 304);
        assert_eq!(reply.body, "");
        assert_eq!(reply.etag.as_deref(), Some("12"));
        let req = handle.join().unwrap();
        assert!(!req.to_ascii_lowercase().contains("\r\nx-injected"), "{req}");
        assert!(req.to_ascii_lowercase().contains("if-none-match: \"12x-injected: 1\"\r\n"), "{req}");
    }

    #[test]
    fn loopback_post_sends_json_body() {
        let body = r#"{"ok":true}"#;
        let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        let (base, handle) = serve_once(resp);
        let reply = loopback_post(&format!("{base}/answer"), r#"{"request":"r1","decision":"allow_once"}"#).unwrap();
        assert_eq!(reply.status, 200);
        assert_eq!(reply.body, body);
        let req = handle.join().unwrap();
        assert!(req.to_ascii_lowercase().contains("content-type: application/json"), "{req}");
        assert!(req.ends_with(r#"{"request":"r1","decision":"allow_once"}"#), "{req}");
    }

    #[test]
    fn loopback_does_not_follow_redirect_and_redacts_errors() {
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use std::time::Duration;
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        let target_port = target.local_addr().unwrap().port();
        target.set_nonblocking(true).unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_bg = hits.clone();
        let guard = std::thread::spawn(move || {
            for _ in 0..20 {
                if target.accept().is_ok() {
                    hits_bg.fetch_add(1, Ordering::SeqCst);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let redir = format!("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{target_port}/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let (base, handle) = serve_once(redir);
        let reply = loopback_get(&format!("{base}/state"), None).unwrap();
        let _ = handle.join();
        let _ = guard.join();
        assert_eq!(reply.status, 302);
        assert_eq!(hits.load(Ordering::SeqCst), 0);

        let err = loopback_get("https://evil.example.com/secretpath999", None).unwrap_err();
        assert!(!err.contains("secretpath999"), "{err}");

        let dead = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_port = dead.local_addr().unwrap().port();
        drop(dead);
        let err = loopback_get(&format!("http://127.0.0.1:{dead_port}/supersecretabc/state"), None).unwrap_err();
        assert!(!err.contains("supersecretabc"), "{err}");
    }
}
