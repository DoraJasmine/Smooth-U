//! Kettu sessions and usage limits: live loopback bridge plugin, falling back to `island-snapshot.json`.
use smooth_core::kettu::{is_loopback_url, parse_bridge, parse_snapshot, redact_url, session_link, BridgeReading};
use smooth_core::usage::Plan;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

/// Where a Kettu reading came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Bridge,
    Snapshot,
}

/// A parsed reading together with the source it came from.
#[derive(Clone, Debug)]
pub struct Reading {
    pub source: Source,
    pub data: BridgeReading,
}

/// Path to Kettu's cross-platform snapshot, preferring the newer file when both packaged and dev exist (packaged on ties).
pub fn snapshot_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA").filter(|v| !v.is_empty()).map(PathBuf::from)?;
    pick_snapshot(&appdata.join(r"Kettu\state\island-snapshot.json"), &appdata.join(r"Kettu Dev\state\island-snapshot.json"))
}

fn pick_snapshot(packaged: &Path, dev: &Path) -> Option<PathBuf> {
    let mtime = |p: &Path| {
        let m = File::open(p).ok()?.metadata().ok()?;
        m.is_file().then(|| m.modified().ok()).flatten()
    };
    match (mtime(packaged), mtime(dev)) {
        (Some(a), Some(b)) => Some(if b > a { dev } else { packaged }.to_path_buf()),
        (Some(_), None) => Some(packaged.to_path_buf()),
        (None, Some(_)) => Some(dev.to_path_buf()),
        (None, None) => None,
    }
}

/// Changes whenever Kettu rewrites `island-snapshot.json`.
pub fn snapshot_stamp() -> Option<(u64, SystemTime)> {
    let m = File::open(snapshot_path()?).ok()?.metadata().ok()?;
    Some((m.len(), m.modified().ok()?))
}

/// Whether Kettu's snapshot file exists on this computer.
pub fn installed() -> bool {
    snapshot_path().is_some()
}

/// Join a bridge base URL and an endpoint suffix (such as `"state?since=5"` or `"answer"`) with a single slash.
pub(crate) fn join_endpoint(base: &str, suffix: &str) -> String {
    let base = base.trim();
    let base = base.split('#').next().unwrap_or(base);
    let path = base.split_once('?').map_or(base, |(p, _)| p).trim_end_matches('/');
    let suffix = suffix.trim_start_matches('/');
    format!("{path}/{suffix}")
}

fn read_snapshot() -> Option<Reading> {
    let text = crate::util::read(snapshot_path()?)?;
    Some(Reading { source: Source::Snapshot, data: parse_snapshot(&text)? })
}

/// Read Kettu state from the loopback bridge when configured, falling back to `island-snapshot.json`.
/// `Ok(None)` means the bridge answered `304 Not Modified` (when `prev_rev` matched).
pub fn read(bridge_url: &str, prev_rev: Option<u64>) -> Result<Option<Reading>, String> {
    let base = bridge_url.trim();
    if base.is_empty() {
        return Ok(read_snapshot());
    }
    if !is_loopback_url(base) {
        return read_snapshot().map(Some).ok_or_else(|| format!("invalid Kettu bridge address ({})", redact_url(base)));
    }
    let suffix = match prev_rev {
        Some(r) => format!("state?since={r}"),
        None => "state".to_string(),
    };
    let url = join_endpoint(base, &suffix);
    let etag = prev_rev.map(|r| r.to_string());
    let err = match crate::web::loopback_get(&url, etag.as_deref()) {
        Ok(reply) if reply.status == 304 => return Ok(None),
        Ok(reply) if reply.status == 200 => {
            if let Some(data) = parse_bridge(&reply.body) {
                return Ok(Some(Reading { source: Source::Bridge, data }));
            }
            format!("invalid Kettu bridge response ({})", redact_url(&url))
        }
        Ok(reply) => format!("Kettu bridge HTTP {} ({})", reply.status, redact_url(&url)),
        Err(e) => e,
    };
    read_snapshot().map(Some).ok_or(err)
}

struct CachedLimits {
    url: String,
    at: Instant,
    plans: Vec<Plan>,
}

const LIMITS_TTL: Duration = Duration::from_secs(10);

/// Read usage limits from the loopback bridge (cached briefly per URL). Returns `None` when unconfigured or unreachable.
pub fn read_limits(bridge_url: &str) -> Option<Vec<Plan>> {
    static CACHE: Mutex<Option<CachedLimits>> = Mutex::new(None);
    let base = bridge_url.trim();
    if base.is_empty() || !is_loopback_url(base) {
        return None;
    }
    if let Ok(guard) = CACHE.lock() {
        if let Some(c) = guard.as_ref().filter(|c| c.url == base && c.at.elapsed() < LIMITS_TTL) {
            return Some(c.plans.clone());
        }
    }
    let url = join_endpoint(base, "state");
    let reply = crate::web::loopback_get(&url, None).ok()?;
    if reply.status != 200 {
        return None;
    }
    let plans = parse_bridge(&reply.body)?.limits;
    if let Ok(mut guard) = CACHE.lock() {
        *guard = Some(CachedLimits { url: base.to_string(), at: Instant::now(), plans: plans.clone() });
    }
    Some(plans)
}

/// Send an approval decision (`allow_once` or `deny`) to the Kettu bridge plugin.
pub fn answer(bridge_url: &str, request_id: &str, allow: bool) -> Result<(), String> {
    let base = bridge_url.trim();
    if !is_loopback_url(base) {
        return Err(format!("invalid Kettu bridge address ({})", redact_url(base)));
    }
    let request_id = request_id.trim();
    if request_id.is_empty() {
        return Err("empty request id".into());
    }
    let url = join_endpoint(base, "answer");
    let body = serde_json::json!({
        "request": request_id,
        "decision": if allow { "allow_once" } else { "deny" },
    })
    .to_string();
    let reply = crate::web::loopback_post(&url, &body)?;
    if (200..300).contains(&reply.status) {
        return Ok(());
    }
    let reason = serde_json::from_str::<serde_json::Value>(&reply.body)
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_owned))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("HTTP {}", reply.status));
    Err(reason)
}

/// Build a `kettu://` deep link for a session.
pub fn link(session_id: &str, host_id: Option<&str>) -> String {
    session_link(session_id, host_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    fn temp_dir(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("smooth-kettu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn serve_once(response: String) -> (String, std::thread::JoinHandle<String>) {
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
        (format!("http://127.0.0.1:{}/secret123456789012345678901234", addr.port()), handle)
    }

    #[test]
    fn join_endpoint_handles_slashes_and_queries() {
        assert_eq!(join_endpoint("http://127.0.0.1:8080/sec", "state"), "http://127.0.0.1:8080/sec/state");
        assert_eq!(join_endpoint("http://127.0.0.1:8080/sec/", "/state"), "http://127.0.0.1:8080/sec/state");
        assert_eq!(join_endpoint("http://127.0.0.1:8080/sec///", "///answer"), "http://127.0.0.1:8080/sec/answer");
        assert_eq!(join_endpoint("http://127.0.0.1:8080/sec", "state?since=7"), "http://127.0.0.1:8080/sec/state?since=7");
        assert_eq!(join_endpoint("http://127.0.0.1:8080/sec?ignored=1#frag", "state?since=2"), "http://127.0.0.1:8080/sec/state?since=2");
    }

    #[test]
    fn snapshot_selection_prefers_newer_or_packaged() {
        let dir = temp_dir("snap");
        let packaged = dir.join("packaged.json");
        let dev = dir.join("dev.json");
        assert_eq!(pick_snapshot(&packaged, &dev), None);

        std::fs::write(&dev, "{}").unwrap();
        assert_eq!(pick_snapshot(&packaged, &dev), Some(dev.clone()));

        std::thread::sleep(Duration::from_millis(50));
        std::fs::write(&packaged, "{}").unwrap();
        assert_eq!(pick_snapshot(&packaged, &dev), Some(packaged.clone()));

        std::thread::sleep(Duration::from_millis(50));
        std::fs::write(&dev, "{}").unwrap();
        assert_eq!(pick_snapshot(&packaged, &dev), Some(dev.clone()));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_supports_200_and_304_etag() {
        let json = r#"{"version":1,"rev":5,"updatedAt":1798598400000,"canAnswer":true,"sessions":[],"requests":[]}"#;
        let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nETag: \"5\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}", json.len());
        let (base, handle) = serve_once(resp);
        let reading = read(&base, None).unwrap().unwrap();
        assert_eq!(reading.source, Source::Bridge);
        assert_eq!(reading.data.rev, 5);
        assert!(reading.data.can_answer);
        let req = handle.join().unwrap();
        assert!(req.starts_with("GET /secret123456789012345678901234/state "), "{req}");

        let resp304 = "HTTP/1.1 304 Not Modified\r\nETag: \"5\"\r\nConnection: close\r\n\r\n".to_string();
        let (base, handle) = serve_once(resp304);
        assert!(read(&base, Some(5)).unwrap().is_none());
        let req = handle.join().unwrap();
        assert!(req.starts_with("GET /secret123456789012345678901234/state?since=5 "), "{req}");
        assert!(req.to_ascii_lowercase().contains("if-none-match: \"5\""), "{req}");
    }

    #[test]
    fn answer_posts_json_and_extracts_error() {
        let ok_body = r#"{"ok":true,"request":"req_1","decision":"allow_once"}"#;
        let ok_resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ok_body}", ok_body.len());
        let (base, handle) = serve_once(ok_resp);
        answer(&base, "req_1", true).unwrap();
        let req = handle.join().unwrap();
        assert!(req.starts_with("POST /secret123456789012345678901234/answer "), "{req}");
        assert!(req.contains(r#""request":"req_1""#) && req.contains(r#""decision":"allow_once""#), "{req}");

        let err_body = r#"{"ok":false,"error":"already answered"}"#;
        let err_resp = format!("HTTP/1.1 409 Conflict\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{err_body}", err_body.len());
        let (base, handle) = serve_once(err_resp);
        let err = answer(&base, "req_1", false).unwrap_err();
        assert_eq!(err, "already answered");
        assert!(!err.contains("secret123456789012345678901234"));
        let req = handle.join().unwrap();
        assert!(req.contains(r#""decision":"deny""#), "{req}");
    }

    #[test]
    fn answer_rejects_redirect_and_non_loopback_without_secret_leak() {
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
        let err = answer(&base, "req_1", true).unwrap_err();
        let _ = handle.join();
        let _ = guard.join();
        assert_eq!(hits.load(Ordering::SeqCst), 0);
        assert!(err.contains("302"), "{err}");
        assert!(!err.contains("secret123456789012345678901234"), "{err}");

        let bad_err = answer("https://evil.example.com/topsecret123", "req_1", true).unwrap_err();
        assert!(!bad_err.contains("topsecret123"), "{bad_err}");
    }
}
