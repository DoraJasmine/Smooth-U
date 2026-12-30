//! Kettu companion plugin bridge (`BridgeState` v1) and `island-snapshot.json` fallback parsing.
use crate::agents::Row;
use crate::date::DAY;
use crate::i18n::capital;
use crate::search::encode;
use crate::usage::{Plan, Window};
use serde_json::Value;
use std::collections::HashMap;

pub use self::parse_limits as limits_from_bridge;

/// A pending permission request forwarded by the Kettu bridge plugin.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PendingRequest {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub tool: String,
    pub command: String,
    pub paths: Vec<String>,
    pub received_at: i64,
}

/// Identifiers needed to open a Kettu session via `kettu://`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionLink {
    pub session_id: String,
    pub host_id: Option<String>,
}

/// Parsed state from either the live companion plugin or the `island-snapshot.json` fallback.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BridgeReading {
    pub rev: u64,
    pub can_answer: bool,
    pub rows: Vec<Row>,
    pub links: Vec<(String, SessionLink)>,
    pub requests: Vec<PendingRequest>,
    pub limits: Vec<Plan>,
    pub online: bool,
}

/// Accepts only `http://127.0.0.1:<port>/...` or `http://localhost:<port>/...` with port `1..=65535`,
/// no userinfo (`@`), and no whitespace or control characters.
pub fn is_loopback_url(url: &str) -> bool {
    if url.is_empty() || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let Some((authority, _path)) = rest.split_once('/') else {
        return false;
    };
    if authority.contains(['@', '\\', '?', '#']) {
        return false;
    }
    let Some((host, port_str)) = authority.split_once(':') else {
        return false;
    };
    if port_str.is_empty() || !port_str.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if !(host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost")) {
        return false;
    }
    port_str.parse::<u16>().is_ok_and(|port| port > 0)
}

/// Strips the secret path prefix so UI and logs never leak it (`http://127.0.0.1:<port>/…`).
pub fn redact_url(url: &str) -> String {
    let url = url.trim();
    if url.is_empty() {
        return String::new();
    }
    if is_loopback_url(url) {
        if let Some((authority, _)) = url["http://".len()..].split_once('/') {
            return format!("http://{authority}/…");
        }
    }
    "…".into()
}

/// Builds a read-only `kettu://session/...` deep link.
pub fn session_link(session_id: &str, host_id: Option<&str>) -> String {
    let id = encode(session_id);
    match host_id.filter(|h| !h.is_empty()) {
        Some(host) => format!("kettu://session/{}/{id}", encode(host)),
        None => format!("kettu://session/{id}"),
    }
}

/// Builds a read-only `kettu://request/...` deep link.
pub fn request_link(request_id: &str, host_id: Option<&str>) -> String {
    let id = encode(request_id);
    match host_id.filter(|h| !h.is_empty()) {
        Some(host) => format!("kettu://request/{}/{id}", encode(host)),
        None => format!("kettu://request/{id}"),
    }
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn opt_str(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from)
}

fn stamp_str(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn fallback_title(project: &str, activity: &str, model: &str) -> String {
    match (project.is_empty(), activity.is_empty(), model.is_empty()) {
        (false, false, _) => format!("{project} · {activity}"),
        (false, true, _) => project.into(),
        (true, false, _) => activity.into(),
        (true, true, false) => model.into(),
        (true, true, true) => "Kettu".into(),
    }
}

fn background_json(bg: Option<&Value>) -> String {
    let Some(bg) = bg else {
        return String::new();
    };
    let active = |k: &str| bg.get(k).and_then(Value::as_u64).unwrap_or(0) > 0;
    let reports_back = bg.get("reportsBack").and_then(Value::as_bool) == Some(true);
    if active("subagents") || active("workflows") || reports_back {
        r#"[{"kind":"subagent"}]"#.into()
    } else {
        String::new()
    }
}

/// Parses a `BridgeState` v1 payload from the Kettu companion plugin.
pub fn parse_bridge(json: &str) -> Option<BridgeReading> {
    let v: Value = serde_json::from_str(json).ok()?;
    if v.get("version")?.as_u64() != Some(1) {
        return None;
    }
    let rev = v.get("rev").and_then(Value::as_u64).unwrap_or(0);
    let can_answer = v.get("canAnswer").and_then(Value::as_bool).unwrap_or(false);

    let mut rows = Vec::new();
    let mut links = Vec::new();
    for s in v.get("sessions").and_then(Value::as_array).into_iter().flatten() {
        let id = str_of(s, "id");
        if id.is_empty() {
            continue;
        }
        let host_id = opt_str(s, "hostId");
        let project = str_of(s, "project");
        let doing = str_of(s, "doing");
        let activity_kind = s.get("activity").and_then(|a| a.get("kind").and_then(Value::as_str).or_else(|| a.as_str())).unwrap_or_default();
        let activity = if !doing.is_empty() { doing } else { activity_kind };
        let model = str_of(s, "model");
        let raw_title = str_of(s, "title").trim();
        let title = if raw_title.is_empty() { fallback_title(project, activity, model) } else { raw_title.into() };
        let parent = str_of(s, "parentId").into();

        let state = str_of(s, "state");
        let attention = str_of(s, "attention");
        let waiting = s.get("waiting").and_then(Value::as_u64).unwrap_or(0);
        let waiting_kind = str_of(s, "waitingKind");
        let last_turn = s.get("lastTurn").filter(|t| t.is_object());
        let outcome = last_turn.map(|t| str_of(t, "outcome")).unwrap_or_default();
        let run = last_turn.and_then(|t| t.get("endedAt")).filter(|t| !t.is_null()).map(|t| stamp_str(Some(t))).unwrap_or_else(|| stamp_str(s.get("updatedAt")));
        let background = background_json(s.get("background"));

        let (status, request) = if state == "awaiting_permission" || attention == "permission" || attention == "question" || waiting > 0 {
            let kind = if attention == "question" || waiting_kind == "question" { "user_input" } else { "permission" };
            ("waiting", kind)
        } else if state == "auth_required" {
            ("running", "auth_refresh")
        } else if matches!(state, "running" | "starting") {
            ("running", "")
        } else if state == "failed" || attention == "error" || outcome == "error" {
            ("failed", "")
        } else if state == "ready" && last_turn.is_some() {
            ("completed", "")
        } else if !background.is_empty() {
            ("running", "")
        } else {
            ("", "")
        };

        let queued = s.get("queued").and_then(Value::as_bool).unwrap_or(false);
        rows.push(Row { id: id.into(), title, project: project.into(), parent, run, status: status.into(), queued, request: request.into(), background });
        links.push((id.into(), SessionLink { session_id: id.into(), host_id }));
    }

    let mut requests = Vec::new();
    for r in v.get("requests").and_then(Value::as_array).into_iter().flatten() {
        let id = str_of(r, "id");
        if id.is_empty() {
            continue;
        }
        let paths = r.get("paths").and_then(Value::as_array).into_iter().flatten().filter_map(|p| p.as_str().map(String::from)).collect();
        requests.push(PendingRequest {
            id: id.into(),
            title: str_of(r, "title").into(),
            kind: str_of(r, "kind").into(),
            tool: str_of(r, "tool").into(),
            command: str_of(r, "command").into(),
            paths,
            received_at: r.get("receivedAt").and_then(Value::as_i64).unwrap_or(0),
        });
    }

    let limits = parse_limits_value(v.get("limits"));
    Some(BridgeReading { rev, can_answer, rows, links, requests, limits, online: true })
}

/// Parses Kettu's built-in `island-snapshot.json` v1 fallback.
pub fn parse_snapshot(json: &str) -> Option<BridgeReading> {
    let v: Value = serde_json::from_str(json).ok()?;
    if v.get("version")?.as_u64() != Some(1) {
        return None;
    }
    let online = v.get("hosts").and_then(Value::as_array).is_some_and(|hosts| hosts.iter().any(|h| h.get("online").and_then(Value::as_bool) == Some(true)));
    let rev = v.get("updatedAt").and_then(Value::as_u64).unwrap_or(0);

    let mut rows = Vec::new();
    let mut links = Vec::new();
    for s in v.get("activeSessions").and_then(Value::as_array).into_iter().flatten() {
        let id = str_of(s, "sessionId");
        if id.is_empty() {
            continue;
        }
        let host_id = opt_str(s, "hostId");
        let project = str_of(s, "project");
        let activity = s.get("activity").and_then(|a| a.as_str().or_else(|| a.get("kind").and_then(Value::as_str))).unwrap_or_default();
        let model = str_of(s, "model");
        let title = fallback_title(project, activity, model);
        let run = stamp_str(s.get("startedAt"));

        let raw_status = str_of(s, "status");
        let waiting = s.get("waitingForUser").and_then(Value::as_bool) == Some(true) || raw_status == "waiting";
        let waiting_kind = str_of(s, "waitingKind");
        let (status, request) = if waiting {
            let kind = if waiting_kind == "question" { "user_input" } else { "permission" };
            ("waiting", kind)
        } else if raw_status == "sign_in" {
            ("running", "auth_refresh")
        } else if matches!(raw_status, "running" | "starting") {
            ("running", "")
        } else {
            (raw_status, "")
        };

        rows.push(Row { id: id.into(), title, project: project.into(), run, status: status.into(), request: request.into(), ..Default::default() });
        links.push((id.into(), SessionLink { session_id: id.into(), host_id }));
    }

    Some(BridgeReading { rev, can_answer: false, rows, links, requests: Vec::new(), limits: Vec::new(), online })
}

fn finite_num(v: Option<&Value>) -> Option<f64> {
    v.and_then(|x| x.as_f64().or_else(|| x.as_str()?.parse().ok())).filter(|n| n.is_finite())
}

fn ms_to_secs(v: Option<&Value>) -> i64 {
    let Some(n) = finite_num(v).filter(|n| *n > 0.0) else {
        return 0;
    };
    (n / 1000.0).clamp(0.0, 1e11) as i64
}

fn infer_window_secs(name: &str) -> i64 {
    match name.to_ascii_lowercase().as_str() {
        "five_hour" | "fivehour" | "5h" | "session" => 5 * 3600,
        "seven_day" | "sevenday" | "7d" | "weekly" => 7 * DAY,
        "daily" | "day" | "1d" => DAY,
        "monthly" | "month" | "30d" => 30 * DAY,
        _ => 0,
    }
}

fn short_key(key: &str) -> String {
    key.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(8).collect()
}

fn canonical_harness(raw: &str) -> &str {
    match raw {
        "claude" | "claude-code" => "claude",
        "codex" => "codex",
        other => other,
    }
}

/// Parses usage limits from either a full `BridgeState` v1 JSON or a standalone `limits` JSON object.
pub fn parse_limits(json: &str) -> Vec<Plan> {
    let Ok(v) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    if let Some(limits) = v.get("limits") {
        if v.get("version").is_some_and(|ver| ver.as_u64() != Some(1)) {
            return Vec::new();
        }
        return parse_limits_value(Some(limits));
    }
    parse_limits_value(Some(&v))
}

fn is_generic_window(window: &str) -> bool {
    matches!(
        window.to_ascii_lowercase().as_str(),
        "five_hour"
            | "fivehour"
            | "5h"
            | "5_hour"
            | "5-hour"
            | "session"
            | "seven_day"
            | "sevenday"
            | "7d"
            | "7_day"
            | "7-day"
            | "weekly"
            | "week"
            | "daily"
            | "day"
            | "1d"
            | "24h"
            | "monthly"
            | "month"
            | "30d"
            | "overall"
    )
}

fn is_generic_label(label: &str) -> bool {
    let low = label.trim().to_ascii_lowercase();
    matches!(
        low.as_str(),
        "" | "session"
            | "weekly"
            | "monthly"
            | "overall"
            | "daily"
            | "5-hour"
            | "5 hour"
            | "5h"
            | "five_hour"
            | "7-day"
            | "7 day"
            | "7d"
            | "seven_day"
            | "24-hour"
            | "24 hour"
            | "24h"
            | "30-day"
            | "30 day"
            | "30d"
            | "5 小时"
            | "5小时"
            | "7 天"
            | "7天"
            | "24 小时"
            | "24小时"
            | "30 天"
            | "30天"
            | "会话"
            | "每周"
            | "每月"
            | "每日"
            | "总计"
            | "本周"
            | "本月"
    )
}

fn parse_limits_value(v: Option<&Value>) -> Vec<Plan> {
    let Some(v) = v else {
        return Vec::new();
    };
    let Some(accounts) = v.get("accounts").and_then(Value::as_array) else {
        return Vec::new();
    };
    let top_seen = ms_to_secs(v.get("updatedAt"));

    let mut counts: HashMap<&str, usize> = HashMap::new();
    for a in accounts {
        let has_windows = a.get("windows").and_then(Value::as_array).is_some_and(|w| !w.is_empty());
        if !has_windows {
            continue;
        }
        let raw_harness = if !str_of(a, "harnessId").is_empty() { str_of(a, "harnessId") } else { str_of(a, "agentId") };
        *counts.entry(canonical_harness(raw_harness)).or_default() += 1;
    }

    let mut out = Vec::new();
    for a in accounts {
        let raw_windows = a.get("windows").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        let mut windows = Vec::new();
        for w in raw_windows {
            let used_opt = finite_num(w.get("usedPercent")).or_else(|| finite_num(w.get("remainingPercent")).map(|rem| 100.0 - rem));
            let Some(used_f64) = used_opt else {
                continue;
            };
            let used = used_f64.clamp(0.0, 100.0) as f32;
            if !used.is_finite() {
                continue;
            }
            let length = finite_num(w.get("windowMinutes")).filter(|m| *m > 0.0).map(|m| (m * 60.0).clamp(0.0, 1e11) as i64).unwrap_or_else(|| infer_window_secs(str_of(w, "window")));
            let resets_at = ms_to_secs(w.get("resetsAt"));

            let raw_window = str_of(w, "window").trim();
            let raw_label = str_of(w, "label").trim();
            let models: Vec<&str> = w.get("models").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).filter(|m| !m.is_empty()).collect();
            let generic = (models.is_empty() && is_generic_window(raw_window)) || is_generic_label(raw_label);
            let label = if !generic {
                raw_label.into()
            } else if !models.is_empty() {
                models.join(", ")
            } else {
                String::new()
            };
            windows.push(Window { label, used, resets_at, length, worth: None });
        }
        if windows.is_empty() {
            continue;
        }
        windows.sort_by(|x, y| (!x.label.is_empty(), x.length, &x.label).cmp(&(!y.label.is_empty(), y.length, &y.label)));

        let raw_harness = if !str_of(a, "harnessId").is_empty() { str_of(a, "harnessId") } else { str_of(a, "agentId") };
        let harness = raw_harness.to_ascii_lowercase();
        let canon = canonical_harness(harness.as_str());
        let account_key = str_of(a, "accountKey");
        let short = short_key(account_key);

        let id = match canon {
            "claude" | "codex" => {
                if counts.get(canon).copied().unwrap_or(0) <= 1 || short.is_empty() {
                    canon.into()
                } else {
                    format!("{canon}:{short}")
                }
            }
            _ if !account_key.is_empty() => format!("kettu:{account_key}"),
            _ if !harness.is_empty() => format!("kettu:{harness}"),
            _ => continue,
        };

        let maker = match canon {
            "claude" => "Claude".into(),
            "codex" => "Codex".into(),
            "opencode" => "OpenCode".into(),
            _ => {
                let agent_name = str_of(a, "agentName");
                if !agent_name.is_empty() {
                    agent_name.into()
                } else {
                    capital(&harness)
                }
            }
        };
        let plan_label = str_of(a, "planLabel");
        let name = if !plan_label.is_empty() { plan_label.into() } else { maker.clone() };
        let seen = {
            let own = ms_to_secs(a.get("updatedAt"));
            if own > 0 {
                own
            } else {
                top_seen
            }
        };

        out.push(Plan { id, name, maker, windows, balance: None, seen, spare: 0 });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{agents, news, Maker, Phase};
    use crate::config::Number;
    use crate::usage::{self, merge};

    const BRIDGE: &str = r#"{
        "version": 1,
        "rev": 12,
        "updatedAt": 1798598400000,
        "hostId": "host-1",
        "canAnswer": true,
        "sessions": [
            {
                "id": "sess_parent",
                "hostId": null,
                "title": "Fix taskbar layout",
                "project": "Smooth-U",
                "parentId": null,
                "agent": "claude-code",
                "model": "claude-opus-4",
                "state": "running",
                "doing": "editing",
                "attention": "none",
                "waiting": 0,
                "background": { "subagents": 1, "commands": 0, "monitors": 0, "workflows": 0, "scheduled": 0, "other": 0, "reportsBack": true },
                "lastTurn": { "outcome": "end_turn", "endedAt": 1798598300000 },
                "updatedAt": 1798598399000
            },
            {
                "id": "sess_child",
                "hostId": "remote-1",
                "title": "Run tests",
                "project": "Smooth-U",
                "parentId": "sess_parent",
                "state": "awaiting_permission",
                "attention": "permission",
                "waiting": 1,
                "updatedAt": 1798598399000
            },
            {
                "id": "sess_auth",
                "title": "Sign in",
                "state": "auth_required",
                "updatedAt": 1798598399000
            }
        ],
        "requests": [
            {
                "id": "req_123",
                "title": "Run shell command",
                "kind": "execute",
                "tool": "Bash",
                "command": "cargo test",
                "paths": ["crates/core"],
                "receivedAt": 1798598399000
            }
        ],
        "limits": {
            "updatedAt": 1798598380000,
            "accounts": [
                {
                    "accountKey": "abc123",
                    "agentId": "claude-code",
                    "harnessId": "claude-code",
                    "agentName": "Claude Code",
                    "planLabel": "Claude Max",
                    "updatedAt": 1798598380000,
                    "windows": [
                        { "window": "five_hour", "label": "Session", "usedPercent": 24.5, "remainingPercent": 75.5, "resetsAt": 1798605600000, "windowMinutes": 300 },
                        { "window": "seven_day", "label": "Weekly", "usedPercent": 50.0, "resetsAt": 1798800000000 }
                    ]
                }
            ]
        }
    }"#;

    #[test]
    fn parses_bridge_and_bubbles_subagent_approval() {
        let reading = parse_bridge(BRIDGE).unwrap();
        assert_eq!((reading.rev, reading.can_answer, reading.online), (12, true, true));
        assert_eq!(reading.rows.len(), 3);
        assert_eq!(reading.links.len(), 3);
        assert_eq!(reading.links[1], ("sess_child".into(), SessionLink { session_id: "sess_child".into(), host_id: Some("remote-1".into()) }));
        assert_eq!(reading.requests.len(), 1);
        assert_eq!(reading.requests[0].id, "req_123");
        assert_eq!(reading.requests[0].paths, ["crates/core"]);
        assert_eq!(reading.requests[0].received_at, 1798598399000);

        let list = agents(&reading.rows, Maker::Kettu);
        assert_eq!(list.len(), 2, "child session should not appear as top-level agent");
        assert_eq!(list[0].id, "sess_parent");
        assert_eq!(list[0].phase, Phase::Approval, "waiting subagent bubbles approval to parent");
        assert_eq!(list[1].id, "sess_auth");
        assert_eq!(list[1].phase, Phase::Working, "auth_required stays Working, not Approval");

        assert!(parse_bridge(r#"{"version":2}"#).is_none());
        assert!(parse_bridge("not json").is_none());
    }

    #[test]
    fn detects_completed_and_failed_transitions() {
        let running = parse_bridge(
            r#"{"version":1,"rev":1,"sessions":[
                {"id":"a","title":"Build","state":"running","updatedAt":1000},
                {"id":"b","title":"Check","state":"running","updatedAt":1000}
            ]}"#,
        )
        .unwrap();
        let finished = parse_bridge(
            r#"{"version":1,"rev":2,"sessions":[
                {"id":"a","title":"Build","state":"ready","lastTurn":{"outcome":"end_turn","endedAt":2000}},
                {"id":"b","title":"Check","state":"ready","lastTurn":{"outcome":"error","endedAt":3000}}
            ]}"#,
        )
        .unwrap();
        let was = agents(&running.rows, Maker::Kettu);
        let now = agents(&finished.rows, Maker::Kettu);
        let events: Vec<_> = news(&was, &now).into_iter().map(|a| (a.id.as_str(), a.phase)).collect();
        assert_eq!(events, [("a", Phase::Done), ("b", Phase::Failed)]);

        // Active background subagent keeps a ready session Working.
        let busy = parse_bridge(
            r#"{"version":1,"rev":3,"sessions":[
                {"id":"a","title":"Build","state":"ready","background":{"subagents":1,"reportsBack":true},"lastTurn":{"outcome":"end_turn","endedAt":4000}}
            ]}"#,
        )
        .unwrap();
        assert_eq!(agents(&busy.rows, Maker::Kettu)[0].phase, Phase::Working);
    }

    #[test]
    fn parses_snapshot_fallback() {
        let snap = r#"{
            "version": 1,
            "updatedAt": 1798598400000,
            "hosts": [{ "id": "h1", "online": true }, { "id": "h2", "online": false }],
            "activeSessions": [
                { "hostId": "h1", "sessionId": "s1", "project": "Smooth-U", "activity": "editing", "model": "opus", "status": "running" },
                { "hostId": "h1", "sessionId": "s2", "project": "Smooth-U", "status": "waiting", "waitingForUser": true, "waitingKind": "question" },
                { "sessionId": "s3", "model": "gpt-5", "status": "sign_in" },
                { "sessionId": "s4", "status": "starting" }
            ]
        }"#;
        let r = parse_snapshot(snap).unwrap();
        assert!(r.online);
        assert!(!r.can_answer);
        assert_eq!(r.rows.len(), 4);
        let list = agents(&r.rows, Maker::Kettu);
        assert_eq!(list[0].title, "Smooth-U · editing");
        assert_eq!(list[0].phase, Phase::Working);
        assert_eq!(list[1].title, "Smooth-U");
        assert_eq!(list[1].phase, Phase::Question);
        assert_eq!(list[2].title, "gpt-5");
        assert_eq!(list[2].phase, Phase::Working);
        assert_eq!(list[3].title, "Kettu");
        assert_eq!(list[3].phase, Phase::Working);
        assert_eq!(r.links[0].1, SessionLink { session_id: "s1".into(), host_id: Some("h1".into()) });

        let offline = parse_snapshot(r#"{"version":1,"hosts":[{"id":"h1","online":false}],"activeSessions":[]}"#).unwrap();
        assert!(!offline.online);
        assert!(parse_snapshot(r#"{"version":99}"#).is_none());
    }

    #[test]
    fn validates_loopback_urls_strictly() {
        for ok in ["http://127.0.0.1:43210/secret", "http://localhost:8080/a/b", "http://LOCALHOST:1/", "http://127.0.0.1:65535/0123456789abcdef"] {
            assert!(is_loopback_url(ok), "{ok}");
        }
        for bad in [
            "",
            "https://127.0.0.1:8080/secret",
            "http://127.0.0.1:0/secret",
            "http://127.0.0.1:65536/secret",
            "http://127.0.0.1:/secret",
            "http://127.0.0.1/secret",
            "http://127.0.0.1:+80/secret",
            "http://127.0.0.1.evil.com:8080/secret",
            "http://localhost.evil.com:8080/secret",
            "http://evil.com:8080/secret",
            "http://0.0.0.0:8080/secret",
            "http://127.0.0.2:8080/secret",
            "http://user@127.0.0.1:8080/secret",
            "http://127.0.0.1@evil.com:8080/secret",
            "http://127.0.0.1:8080\\@evil.com/x",
            "http://127.0.0.1:8080?next=evil",
            "http://127.0.0.1:8080",
            "http://127.0.0.1:8080/secret\nX-Injected: 1",
            " http://127.0.0.1:8080/secret",
            "http://127.0.0.1:8080/my secret",
        ] {
            assert!(!is_loopback_url(bad), "{bad}");
        }
    }

    #[test]
    fn redacts_secret_paths_and_builds_deep_links() {
        assert_eq!(redact_url("http://127.0.0.1:43210/supersecretvalue"), "http://127.0.0.1:43210/…");
        assert_eq!(redact_url("http://localhost:9000/abc/state"), "http://localhost:9000/…");
        assert_eq!(redact_url("https://evil.com/secret"), "…");
        assert_eq!(redact_url(""), "");

        assert_eq!(session_link("sess_1", None), "kettu://session/sess_1");
        assert_eq!(session_link("a/b", Some("host 1")), "kettu://session/host%201/a%2Fb");
        assert_eq!(session_link("sess_1", Some("")), "kettu://session/sess_1");
        assert_eq!(request_link("req_1", None), "kettu://request/req_1");
        assert_eq!(request_link("r\\1", Some("h/1")), "kettu://request/h%2F1/r%5C1");
    }

    #[test]
    fn parses_limits_and_deduplicates_with_usage_merge() {
        let from_bridge = usage::kettu(BRIDGE);
        assert_eq!(from_bridge.len(), 1);
        assert_eq!((from_bridge[0].id.as_str(), from_bridge[0].maker.as_str(), from_bridge[0].name.as_str(), from_bridge[0].seen), ("claude", "Claude", "Claude Max", 1798598380));
        assert_eq!(from_bridge[0].windows.len(), 2);
        assert_eq!((from_bridge[0].windows[0].label.as_str(), from_bridge[0].windows[0].length, from_bridge[0].windows[0].resets_at), ("", 5 * 3600, 1798605600));
        assert_eq!((from_bridge[0].windows[1].label.as_str(), from_bridge[0].windows[1].length), ("", 7 * DAY));

        let older_claude = usage::claude(r#"{"rate_limits":{"five_hour":{"used_percentage":10,"resets_at":1798605600}}}"#, 1798598000).unwrap();
        let merged = merge([vec![older_claude], from_bridge].concat());
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].main(Number::Session, 1798598400).unwrap().used, 24.5);

        let multi = parse_limits(
            r#"{
                "updatedAt": 1700000000000,
                "accounts": [
                    { "accountKey": "acct-one-xyz", "harnessId": "claude-code", "windows": [{ "window": "5h", "usedPercent": 20 }] },
                    { "accountKey": "acct-two-xyz", "harnessId": "claude", "windows": [{ "window": "daily", "remainingPercent": 40, "models": ["opus"] }] },
                    { "accountKey": "c1", "harnessId": "codex", "windows": [{ "window": "weekly", "usedPercent": 15 }] },
                    { "accountKey": "g1", "harnessId": "gemini", "agentName": "Gemini", "windows": [{ "window": "monthly", "usedPercent": "NaN" }, { "window": "monthly", "usedPercent": 33 }] }
                ]
            }"#,
        );
        let ids: Vec<_> = multi.iter().map(|p| (p.id.as_str(), p.maker.as_str())).collect();
        assert_eq!(ids, [("claude:acct-one", "Claude"), ("claude:acct-two", "Claude"), ("codex", "Codex"), ("kettu:g1", "Gemini")]);
        assert_eq!((multi[1].windows[0].used, multi[1].windows[0].label.as_str(), multi[1].windows[0].length), (60.0, "opus", DAY));
        assert_eq!((multi[3].windows.len(), multi[3].windows[0].used, multi[3].windows[0].length), (1, 33.0, 30 * DAY));
        assert!(parse_limits("nope").is_empty());
    }

    #[test]
    fn treats_duration_labels_as_whole_plan_limits() {
        let plans = parse_limits(
            r#"{
                "updatedAt": 1798598380000,
                "accounts": [{
                    "accountKey": "acct1",
                    "harnessId": "claude-code",
                    "windows": [
                        { "window": "five_hour", "label": "5-hour", "usedPercent": 22.0, "resetsAt": 1798605600000, "windowMinutes": 300 },
                        { "window": "seven_day", "label": "Weekly", "usedPercent": 55.0, "resetsAt": 1798800000000, "windowMinutes": 10080 },
                        { "window": "daily", "label": "24-hour", "usedPercent": 10.0, "windowMinutes": 1440 },
                        { "window": "seven_day", "label": "7-day", "usedPercent": 30.0, "windowMinutes": 10080 },
                        { "window": "monthly", "label": "30-day", "usedPercent": 40.0, "windowMinutes": 43200 },
                        { "window": "custom", "label": "Opus", "usedPercent": 99.0, "windowMinutes": 10080 }
                    ]
                }]
            }"#,
        );
        assert_eq!(plans.len(), 1);
        let labels: Vec<_> = plans[0].windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, ["", "", "", "", "", "Opus"]);

        let two = parse_limits(
            r#"{
                "updatedAt": 1798598380000,
                "accounts": [{
                    "accountKey": "acct2",
                    "harnessId": "claude-code",
                    "windows": [
                        { "window": "five_hour", "label": "5-hour", "usedPercent": 22.0, "resetsAt": 1798605600000, "windowMinutes": 300 },
                        { "window": "seven_day", "label": "Weekly", "usedPercent": 55.0, "resetsAt": 1798800000000, "windowMinutes": 10080 }
                    ]
                }]
            }"#,
        );
        let shown = two[0].shown(&crate::config::Ai { both: true, ..Default::default() }, 1798598400);
        assert_eq!(shown.iter().map(|w| (w.label.as_str(), w.used, w.length)).collect::<Vec<_>>(), [("", 22.0, 5 * 3600), ("", 55.0, 7 * DAY)]);
        assert!(is_generic_label("5H") && is_generic_label("7D") && is_generic_label("five_hour") && is_generic_label("seven_day") && !is_generic_label("Opus"));
    }

    #[test]
    fn normalizes_localized_whole_plan_labels_by_window_id() {
        let plans = parse_limits(
            r#"{
                "updatedAt": 1798603000000,
                "accounts": [
                    {
                        "accountKey": "cx1",
                        "harnessId": "codex",
                        "agentName": "Codex",
                        "planLabel": "ChatGPT Plus",
                        "windows": [
                            { "window": "five_hour", "label": "5 小时", "usedPercent": 0, "windowMinutes": 300 },
                            { "window": "seven_day", "label": "每周", "usedPercent": 33, "windowMinutes": 10080 },
                            { "window": "five_hour", "label": "自定义中文窗口", "usedPercent": 12, "windowMinutes": 300 }
                        ]
                    },
                    {
                        "accountKey": "ag1",
                        "harnessId": "antigravity",
                        "agentName": "Google Antigravity",
                        "windows": [
                            { "window": "five_hour_gemini_models", "label": "5-hour · Gemini Models", "usedPercent": 25, "windowMinutes": 300, "models": ["gemini-pro"] }
                        ]
                    }
                ]
            }"#,
        );
        assert_eq!(plans.len(), 2);
        let codex_labels: Vec<_> = plans[0].windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(codex_labels, ["", "", ""]);
        assert_eq!(plans[1].windows[0].label, "5-hour · Gemini Models");
        assert!(is_generic_label("5 小时") && is_generic_label("每周") && is_generic_window("five_hour") && !is_generic_window("five_hour_gemini_models"));
    }
}
