# Kettu × Smooth U Bridge Protocol (v1)

This document defines the exact wire protocol and internal Rust contracts connecting the Kettu companion plugin (`kettu-plugin/`) and Smooth U (`crates/core`, `crates/platform`, `crates/shell`).

## Architecture (Plan B + Plan A Fallback)

1. **Primary (Plan B — companion plugin `smooth-u-bridge`)**
   - Kettu Tier 2 plugin running in QuickJS sandbox with `background: { start: true }`.
   - Permissions (minimal, no filesystem access, no `sessions.content`, no `sessions.control`):
     - `sessions.summary` (normal): session title, project, agent, model, origin/parentId, state, doing, activity kind, plan progress, background counts, lastTurn outcome.
     - `usage.read` (normal): cached `usage.limits.list()` subscription limits (zero provider requests) + turn usage on `session.turnEnded`.
     - `background` (caution): keep listener alive while Kettu runs.
     - `network.listen` (high): loopback-only `127.0.0.1` HTTP server with Kettu's persistent 32-char secret path prefix.
     - `requests.answer` (high): optional remote `allow_once` / `deny` for pending permission requests received via declared channel `smooth-u` (`channel.notice` with `kind === "permission"`). User enables the permission notice toggle on the plugin page.
   - Smooth U connects using the persistent loopback URL pasted into **Settings → Alerts → Kettu → Bridge address** (`alerts.kettu_url`).
   - Strict security invariant: Smooth U MUST only accept `http://127.0.0.1:<port>/...` or `http://localhost:<port>/...` (no non-loopback hosts, no userinfo, no redirects, no logging of the secret path prefix).

2. **Automatic Fallback (Plan A — `island-snapshot.json`)**
   - When `alerts.kettu_url` is empty, unreachable, or returns an error, Smooth U automatically falls back to reading Kettu's built-in cross-platform snapshot:
     - `%APPDATA%\Kettu\state\island-snapshot.json` (packaged)
     - `%APPDATA%\Kettu Dev\state\island-snapshot.json` (dev fallback if packaged missing or newer)
   - Clicking a session/notification opens a read-only `kettu://` deep link (`kettu://session/<sessionId>` or `kettu://session/<hostId>/<sessionId>`).

## HTTP Endpoints (relative to listener secret `url`)

All endpoints sit under Kettu's listener base URL `http://127.0.0.1:<port>/<secret>`.

- `GET /state`
  - Optional query `?since=<rev>` or header `If-None-Match: "<rev>"`: returns `304 Not Modified` (empty body) when `rev` has not changed.
  - Otherwise returns `200 OK`, `Content-Type: application/json`, `ETag: "<rev>"`, body = `BridgeState` JSON below.
- `GET /events`
  - Optional Server-Sent Events (`Content-Type: text/event-stream`, `more: true`). Sends `event: state\ndata: <BridgeState JSON>\n\n` immediately on connect and on every state revision change.
- `POST /answer`
  - Request JSON: `{ "request": "<requestId>", "decision": "allow_once" | "deny" }`
  - Plugin checks `<requestId>` is in currently tracked pending `channel.notice` requests; removes it once answered; calls `kettu.call("requests.answer", { request, decision, from: "Smooth U" })`.
  - Success: `200 OK` `{ "ok": true, "request": "<id>", "decision": "allow_once" | "deny" }`.
  - Error: `400` invalid payload, `404` unknown/stale request, `409` already answered / missing permission, `500` host error. Body: `{ "ok": false, "error": "<short message>" }`.
- `GET /health`
  - Returns `200 OK` `{ "ok": true, "version": 1, "rev": <number>, "canAnswer": <boolean> }`.

## `BridgeState` JSON (v1)

```json
{
  "version": 1,
  "rev": 12,
  "updatedAt": 1798598400000,
  "hostId": "opaque-host-id",
  "pluginVersion": "0.1.0",
  "canAnswer": true,
  "sessions": [
    {
      "id": "sess_abc",
      "hostId": null,
      "title": "Fix taskbar layout",
      "project": "Smooth-U",
      "parentId": null,
      "origin": "user",
      "agent": "claude-code",
      "model": "claude-opus-4",
      "state": "running",
      "doing": "editing",
      "attention": "none",
      "waiting": 0,
      "activity": { "kind": "edit", "startedAt": 1798598395000 },
      "plan": { "done": 2, "total": 5 },
      "background": { "subagents": 1, "commands": 0, "monitors": 0, "workflows": 0, "scheduled": 0, "other": 0, "reportsBack": true },
      "lastTurn": { "outcome": "end_turn", "endedAt": 1798598300000 },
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
      "paths": [],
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
        "planTier": "5x",
        "accountKind": "account",
        "status": "ok",
        "updatedAt": 1798598380000,
        "windows": [
          {
            "window": "five_hour",
            "label": "Session",
            "usedPercent": 24.5,
            "remainingPercent": 75.5,
            "resetsAt": 1798605600000,
            "windowMinutes": 300,
            "state": "ok",
            "models": null
          }
        ]
      }
    ]
  }
}
```

### Mapping Notes
- **Session status → Smooth U `Row`**:
  - `state == "awaiting_permission"` or `attention == "permission"` or `waiting > 0` → `request: "permission"` (or `"user_input"` if snapshot `waitingKind == "question"`).
  - `state == "auth_required"` → `status: "running"`, `request: "auth_refresh"` (displays as Working, not false Approval).
  - `state == "running"` or `"starting"` → `status: "running"`.
  - `state == "failed"` or `attention == "error"` or `lastTurn.outcome == "error"` → `status: "failed"`.
  - `state == "ready"` with `lastTurn` (and not active background subagents/reportsBack) → `status: "completed"`.
  - `background` JSON string encodes awaited/subagent tasks matching `smooth_core::agents::phase` rules (`[{"kind":"subagent"}]` when `background.subagents > 0 || background.workflows > 0 || background.reportsBack`).
  - `run` is `lastTurn.endedAt` as string (or `updatedAt` when missing) so `news()` detects fresh completions.
  - `parent` is `parentId` (empty when null) so subagent bubbling works natively in Smooth U.
- **Usage limits → Smooth U `usage::Plan`**:
  - Deduplication `id`: map `harnessId` `"claude"` / `"claude-code"` → `"claude"` (when single account for that harness) or `"claude:{shortKey}"` if multiple; `"codex"` → `"codex"` (or `"codex:{shortKey}"`); otherwise `"kettu:{accountKey}"`.
  - `maker`: `"claude"`/`"claude-code"` → `"Claude"`, `"codex"` → `"Codex"`, `"opencode"` → `"OpenCode"`, else `agentName` (or capitalized `harnessId`).
  - `windowMinutes`: infer when omitted from window name (`five_hour`/`5h`/`session` → 300, `seven_day`/`7d`/`weekly` → 10080, `daily` → 1440, `monthly` → 43200).
  - `resetsAt` / `updatedAt`: Kettu uses milliseconds; convert to Unix seconds (`ms / 1000`).
  - `models`: if non-empty array and `label` is empty/generic, use joined model hint; drop generic labels (`""`, `"Session"`, `"Weekly"`, `"Monthly"`, `"Overall"`) so `Plan::main()` treats them as whole-plan limits.
- **Deep links (`kettu://`)**:
  - Session (local): `kettu://session/<url_encoded_session_id>`
  - Session (remote): `kettu://session/<url_encoded_host_id>/<url_encoded_session_id>`
  - Request (local): `kettu://request/<url_encoded_request_id>`
  - Note: never encode raw `\` or `/`, never append query params other than optional `host`.

## Internal Rust Contract (Shared Between `core`, `platform`, `shell`)

### `smooth_core::kettu`
- `pub struct PendingRequest { pub id: String, pub title: String, pub kind: String, pub tool: String, pub command: String, pub paths: Vec<String>, pub received_at: i64 }`
- `pub struct SessionLink { pub session_id: String, pub host_id: Option<String> }`
- `pub struct BridgeReading { pub rev: u64, pub can_answer: bool, pub rows: Vec<Row>, pub links: Vec<(String, SessionLink)>, pub requests: Vec<PendingRequest>, pub limits: Vec<Plan>, pub online: bool }`
- `pub fn parse_bridge(json: &str) -> Option<BridgeReading>`
- `pub fn parse_snapshot(json: &str) -> Option<BridgeReading>` (Plan A `island-snapshot.json` fallback; `online` reflects whether any host has `online: true`)
- `pub fn is_loopback_url(url: &str) -> bool` (strict: `http://127.0.0.1:<port>/...` or `http://localhost:<port>/...`, port 1..=65535, no userinfo `@`, no whitespace/control chars)
- `pub fn redact_url(url: &str) -> String` (returns `http://127.0.0.1:<port>/…` without leaking the 32-char secret path)
- `pub fn session_link(session_id: &str, host_id: Option<&str>) -> String`
- `pub fn request_link(request_id: &str, host_id: Option<&str>) -> String`
- `pub use crate::kettu::parse_limits as limits_from_bridge;` (or `smooth_core::usage::kettu(json: &str) -> Vec<Plan>`)

### `smooth_core::agents`
- `Maker::Kettu` added to `Maker` enum, `Maker::ALL: [Maker; 4]`, `Maker::apps() -> &["Kettu"]`.

### `smooth_core::config`
- `Alerts`: add `pub kettu: Agents` (default `Agents::Off`) and `pub kettu_url: String` (default `""`). Update `Alerts::of(Maker::Kettu)`.
- `Ai`: add `pub kettu: bool` (default `true`).

### `smooth_platform::web`
- `pub fn loopback_get(url: &str, etag: Option<&str>) -> Result<LoopbackReply, String>`
- `pub fn loopback_post(url: &str, body: &str) -> Result<LoopbackReply, String>`
- `pub struct LoopbackReply { pub status: u32, pub body: String, pub etag: Option<String> }`
- Enforces `smooth_core::kettu::is_loopback_url(url)`, disables redirects, 1500 ms timeouts, 1 MiB body limit.

### `smooth_platform::kettu`
- `pub fn snapshot_path() -> Option<PathBuf>` (prefers `%APPDATA%\Kettu\state\island-snapshot.json`, falls back to `%APPDATA%\Kettu Dev\state\island-snapshot.json`)
- `pub fn snapshot_stamp() -> Option<(u64, SystemTime)>`
- `pub fn installed() -> bool` (`snapshot_path().is_some()`)
- `pub enum Source { Bridge, Snapshot }`
- `pub struct Reading { pub source: Source, pub data: smooth_core::kettu::BridgeReading }`
- `pub fn read(bridge_url: &str, prev_rev: Option<u64>) -> Result<Option<Reading>, String>` (`Ok(None)` means 304 Not Modified on bridge; falls back to snapshot if `bridge_url` is empty or fails)
- `pub fn read_limits(bridge_url: &str) -> Option<Vec<smooth_core::usage::Plan>>`
- `pub fn answer(bridge_url: &str, request_id: &str, allow: bool) -> Result<(), String>` (POST `<url>/answer`, maps `allow` to `"allow_once"` / `"deny"`)
- `pub fn link(session_id: &str, host_id: Option<&str>) -> String`

### License
- `D:\Smooth-U\kettu-plugin\` is **MIT**-licensed (clean-room implementation using MIT `@kettuai/plugin-api`, zero code copied from Kettu's AGPL-3.0 `src/`).
- `D:\Smooth-U\crates\*` remains **GPL-3.0-only**.
