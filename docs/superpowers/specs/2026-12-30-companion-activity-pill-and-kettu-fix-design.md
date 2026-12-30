# Companion Activity Pill & Kettu Disconnect Fix Design

**Date:** 2026-12-30
**Status:** Draft (awaiting user approval)

## Intent & Why

In Smooth U today, persistent live states — running/waiting AI agents (`Pill::Agents`), playing media (`Pill::Media`), active timers (`Pill::Timer`), and upcoming calendar events (`Pill::Next`) — overwrite the resting state of the main pill (`Island::Pill`). As a result:

1. Users lose the resting greeting/date/weather pill ("下午好, Jasmine") and direct click-to-Home access whenever an agent is running or media is playing.
2. When Kettu disconnects, restarts, or drops an end-of-session event, stale `Phase::Working` Kettu sessions remain stuck in `State.agents`, permanently hijacking the pill.

This change separates persistent activity into an automatic companion glass pill beside the main pill, and fixes Kettu's stale-session/disconnect handling.

## Scope

### Goals
- Keep `Island::Pill` dedicated to resting content (`Pill::Idle`: greeting/date/weather/custom words/dot) plus transient overlays (`Volume`, `Light`, `Keyboard`, `Hint`, `Shot`, `Toast`, `Code`). Clicking `Island::Pill` at rest always opens `What::Home`.
- Move all persistent pill states (`Pill::Timer`, `Pill::Media`, `Pill::Next`, `Pill::Agents`) into an automatic companion island (`Island::Activity`) that appears beside `Island::Pill` only while a persistent activity exists, and disappears cleanly when idle.
- Fix Kettu stuck-working bugs on disconnect (`Err(_)`), offline snapshot (`!data.online`), and missed session-end events in `kettu-plugin`.
- Stay clear of ongoing settings-page refactor work (`settings.rs` touched only for 2 exhaustive `match Island` arms; no new config fields, no locale churn).

### Non-Goals
- No multi-monitor taskbar changes (explicitly deferred by user).
- No manual drag-reordering or settings UI toggle for `Island::Activity`.
- No floating corner card for persistent activities.

### Anti-Goals
- Must not break `hide = "always"` auto-hide (persistent activity must not permanently force the bar open).
- Must not disturb `lock_apps = true` anchoring or break existing `config.toml` files.
- Must not leak `Island::Activity` into saved `config.toml` files or Settings island pickers.

## Approaches Considered

1. **Automatic companion island beside `Island::Pill` (`Island::Activity`, runtime-only) — Chosen**
   - Injects a runtime-only `Island::Activity` right beside `Island::Pill` when `st.activity().is_some()`.
   - Works out of the box with all existing `config.toml` layouts, reuses Smooth U's existing glass/carrier/animation/hover/hit-test pipeline, and avoids conflicting with concurrent `settings.rs` work.
   - Tradeoff: Position is tied to `Island::Pill` rather than independently draggable in Settings.
2. **Configurable first-class `Island` in Settings & `config.toml` — Rejected**
   - Would allow independent placement, but requires config migration, settings UI changes (high conflict risk with the concurrent settings refactor), and manual opt-in for existing users.
3. **Floating corner card (`What::Note` style) — Rejected**
   - Would stay visible even while the bar is auto-hidden, but permanently occupies desktop viewport space and requires corner/fullscreen management.

## Detailed Design

### 1. State Split (`crates/shell/src/state.rs`)
- Add `State::activity(&self) -> Option<Pill>` preserving existing priority order:
  1. `Pill::Timer` (`self.timer.is_some()`)
  2. `Pill::Media` (`self.music().is_some_and(|t| t.playing || self.keys.is_some_and(|k| k.hold) || self.song_until.is_some_and(|u| u > now))`)
  3. `Pill::Next(start, title)` (`self.next_event()`)
  4. `Pill::Agents` (`!self.busy_agents().is_empty()`)
  5. `Pill::Media` (paused music before `gives_way()` expires)
  6. `None`
- `State::pill_rest(&self)` always returns `Pill::Idle`.
- `State::pill_below(&self, monitor)` keeps transient items (`Shot`, `Toast`, `Code`) and falls back to `Pill::Idle` (no longer `Pill::Media` or `Pill::Agents`/`Timer`/`Next`).
- Add `State::activity_lies(&self, monitor)` for upright bars (`edge.upright()`), mirroring `pill_lies`: lies down when `st.activity().is_some()` and (`told_until > now` or `song_until > now` or `keys.monitor == monitor`) and `no_place != Some(monitor)`.
- `State::pill_news(&self)` tracks `self.activity()` changes so upright bars still announce new timer/agent/event/track starts.

### 2. Runtime-Only `Island::Activity` (`crates/core/src/config.rs`, `crates/shell/src/layout.rs`, `crates/shell/src/overlay.rs`)
- Add `Island::Activity` to `enum Island`, **omitted** from `Island::ALL`.
- Strip `Island::Activity` in `Bar::repair()` from `left`, `order`, `right`, `positions`, and `screens.*.without` so it can never be persisted in config.
- In `layout::islands()`:
  - When `st.activity().is_some()`, insert `Island::Activity` in `Island::Pill`'s zone (`Zone::Left` / `Zone::Middle` → right after `Pill`; `Zone::Right` → right before `Pill`, expanding inward toward the bar center).
  - If `Island::Pill` is hidden via `pill_away()` (`at_rest == AtRest::Nothing`), `Island::Activity` still appears in `Pill`'s zone while active.
  - On tight bars, `Island::Activity` is non-fixed (protects `Pill` and `Apps`), ranked above passive system meters so live activity stays visible longer than meters.
- In `overlay.rs`:
  - `panel_owner(&What::Player)` returns `Some(Island::Activity)` when `st.activity() == Some(Pill::Media)` (otherwise `Island::Pill`).
  - `What::Home`, `What::Start`, `What::Code`, `What::Clips`, `What::Shot`, `What::Update` remain owned by `Island::Pill`.
  - Upright bar `lay_pill` applies to both `Island::Pill` (when `pill_lies`) and `Island::Activity` (when `activity_lies`).
  - `Side::Pill` continues peeking only `Island::Pill` for transient news; `Island::Activity` follows `Side::Here` with the rest of the bar.

### 3. Rendering & Interaction (`crates/shell/src/views/bar.rs`, `views/mod.rs`, `app.rs`, `input.rs`, `views/settings.rs`)
- `views/bar.rs`:
  - `Island::Activity` renders `st.activity()` using existing `says()` (horizontal) and `brief()` (upright) with `PILL_H` height and pill corner radius.
  - `whole(st, Island::Activity, monitor)` preserves exact click actions (`Agents` → open session, `Media` → toggle `Player`/`Home`, `Timer`/`Next` → toggle `Home`).
  - `whole(st, Island::Pill, monitor)` when `Pill::Idle` always returns `Act::Toggle(What::Home)`.
- `views/mod.rs`:
  - `topics(&What::Island(Island::Activity))` covers `PILL | MEDIA | TIMER | AGENDA | APPS | ICONS | CLOCK`.
  - `key(st, &What::Island(Island::Activity), monitor)` keys on `st.activity()` (including track title, media keys/lyrics, upright lies state, agent count/phase) for smooth cross-fades.
- `app.rs` & `input.rs`:
  - `sees_music()` and `over_music()` check `Island::Activity` so media progress bar, lyrics, and hover media keys work on the companion pill.
  - Mouse wheel over `Island::Activity` supports `Scrolling::Volume` just like `Island::Pill`.
  - `Island::Activity` is excluded from drag-reordering (`input.rs`).
- `views/settings.rs`:
  - Add 2 minimal exhaustive match arms for `Island::Activity` (icon + name fallback).

### 4. Kettu Stuck-Working Bug Fix (`crates/shell/src/app.rs`, `kettu-plugin/sh.kettu/main.js`)
- **`crates/shell/src/app.rs` (`App::kettu`)**:
  - On `Err(_)`: clear `kettu_rev`, `kettu_source`, `kettu_can_answer`, `kettu_links`, `kettu_requests`, `kettu_answered`, `kettu_toasted`, and call `self.agents(Maker::Kettu, None)` so stale working/waiting agents are removed immediately.
  - On `Ok(Some(reading))` when `!reading.data.online`: clear Kettu links/requests and call `self.agents_inner(Maker::Kettu, Some(vec![]), false)` so offline `island-snapshot.json` files cannot keep phantom working sessions alive.
- **`kettu-plugin/sh.kettu/main.js`**:
  - Add defensive listeners in `SESSION_EVENTS` for session end/lifecycle changes (`session.closed`, `session.stopped`, `session.deleted`, `session.stateChanged`) while preserving QuickJS top-level synchronous registration.
  - Add a gentle `setTimeout`-based active-session watchdog (`ACTIVE_POLL_MS = 10_000`) that runs **only** while `cachedSessions.some(isActiveSession)` is true and cancels itself once idle, preventing 60-second stalls if a host drops a turn-end event.

## Verification Plan
- Rust unit tests (`cargo test -p smooth-core -p smooth-shell`):
  - `State::activity()` / `State::pill()` / `State::pill_rest()` separation & priority.
  - `layout::islands()` companion placement in `Left`, `Middle`, `Right`, `AtRest::Nothing`, upright bar, and `lock_apps = true`.
  - `Bar::repair()` stripping `Island::Activity`.
  - `App::kettu()` clearing `Maker::Kettu` agents on `Err(_)` and on `!reading.data.online`.
- Plugin tests (`node --test` in `kettu-plugin/`):
  - Active-session watchdog refreshes within 10s when active and stops when idle.
  - Session stop/close events trigger refresh.
