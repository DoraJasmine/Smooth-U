# Companion Activity Pill & Kettu Disconnect Fix Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Split all persistent pill states (`Timer`, `Media`, `Next`, `Agents`) into an automatic companion glass island (`Island::Activity`) beside `Island::Pill`, and fix Kettu's stuck-working bug on disconnect, offline snapshot fallback, and missed session-end events.

**Architecture:** Introduce a runtime-only `Island::Activity` variant excluded from `Island::ALL` and stripped in `Bar::repair()` so existing `config.toml` layouts work out of the box without settings UI changes. Separate `State::activity()` from `State::pill()` / `State::pill_rest()`, inject `Island::Activity` inward of `Island::Pill` in `layout::islands()`, route persistent rendering/keys/media-hover/volume-scroll to `Island::Activity`, and clear stale Kettu agents on bridge errors / offline snapshots alongside a 10s active-session watchdog in `kettu-plugin`.

**Tech Stack:** Rust (`smooth-core`, `smooth-shell`, Cargo test), JavaScript QuickJS plugin (`kettu-plugin`, `node --test`).

**Spec:** `docs/superpowers/specs/2026-12-30-companion-activity-pill-and-kettu-fix-design.md`

## Global Constraints

- No multi-monitor taskbar changes.
- Keep `crates/shell/src/views/settings.rs` untouched except for the 2 minimal exhaustive `match Island` arms (another agent is concurrently refactoring Settings). Do not add new config keys or modify locale files.
- `Island::Activity` must never appear in `Island::ALL` or persist into `config.toml`.
- `kettu-plugin/sh.kettu/main.js` runs in Kettu's QuickJS sandbox: no `setInterval`, no `fetch`, no `Buffer`, no Node/DOM globals; all `kettu.on(...)` handlers registered synchronously at top level; never log/display secret URLs.
- Do not commit or revert files modified by the concurrent agent (`git add` only files touched by each task, or defer commit until user confirmation).

## Review Focus

- **`lock_apps = true` with `left = ["pill"], order = ["apps"]`**: `Island::Activity` appearing/disappearing beside `Pill` must not jump `Apps` horizontally when free room exists (pinned in Task 3).
- **`pill.at_rest = AtRest::Nothing` while activity is live**: `Island::Pill` stays hidden at rest, while `Island::Activity` still renders in `Pill`'s zone (pinned in Task 3).
- **Clicking `Island::Pill` during active agents/media**: `whole(st, Island::Pill, monitor)` must still return `Act::Toggle(What::Home)`, never hijacked by `Agents` or `Media` (pinned in Task 4).
- **Offline snapshot fallback (`online: false` with stale `activeSessions`)**: `App::kettu` must clear `Maker::Kettu` agents on both `Err(_)` and `Ok(Some(reading))` with `!reading.data.online` (pinned in Task 5).
- **Transient overlay concurrent with persistent activity**: showing `Volume`/`Toast` on `Island::Pill` must leave `State::activity()` and `Island::Activity` intact (pinned in Task 2).

---

### Task 1: Runtime-Only `Island::Activity` Variant & Config Hygiene

**Files:**
- Modify: `crates/core/src/config.rs` (`enum Island`, `Bar::repair`, `Bar::put`, `Bar::move_to`, `Bar::zone`, tests)
- Modify: `crates/shell/src/views/settings.rs` (2 exhaustive `match Island` arms only)

**Interfaces:**
- Produces: `smooth_core::config::Island::Activity` (runtime-only variant, omitted from `Island::ALL`, stripped from config rows/positions/per-screen lists in `Bar::repair()`, rejected by `Bar::put` / `Bar::move_to`).

- [ ] **Step 1: Write the failing tests in `crates/core/src/config.rs`**

Add unit test `activity_island_is_runtime_only_and_stripped_on_repair`:
- Assert `!Island::ALL.contains(&Island::Activity)` and `!Island::Activity.fixed()` and `!Island::Activity.meter()`.
- Construct a `Bar` with `Island::Activity` manually placed in `left`, `order`, `right`, `positions`, and `screens["s"].without`, call `repair()`, and assert `Island::Activity` is absent from all of them.
- Call `bar.put(Island::Activity, Some(Zone::Left))` and `bar.move_to(Island::Activity, Zone::Middle, None)` and assert `bar.zone(Island::Activity) == None`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p smooth-core activity_island_is_runtime_only_and_stripped_on_repair`
Expected: FAIL (compile error: no variant `Island::Activity`).

- [ ] **Step 3: Implement `Island::Activity` and config guards**

- In `crates/core/src/config.rs`:
  - Add `Activity` to `pub enum Island`, NOT in `Island::ALL`.
  - In `Bar::repair()`: strip `Island::Activity` from `left`, `order`, `right`, `positions`, and each `screens` entry's `without`.
  - In `Bar::put()` and `Bar::move_to()`: early-return if `i == Island::Activity`.
- In `crates/shell/src/views/settings.rs` (read lines around `island_icon` and `island_name` fresh first in case the other agent shifted line numbers):
  - Add `Island::Activity => g::BOLT` and `Island::Activity => tr("Pill")` to the two exhaustive `match Island` blocks.

- [ ] **Step 4: Run tests to verify `smooth-core` passes and `smooth-shell` checks**

Run: `cargo test -p smooth-core activity_island_is_runtime_only_and_stripped_on_repair`
Expected: PASS.

---

### Task 2: Separate `State::activity()` from Main Pill Resting State

**Files:**
- Modify: `crates/shell/src/state.rs` (`activity`, `pill_rest`, `pill_below`, `pill_news`, `pill_lies`, `activity_lies`, `between_songs`, tests)

**Interfaces:**
- Consumes: `Pill`, `State::busy_agents`, `State::music`, `State::next_event`, `State::gives_way`.
- Produces:
  - `pub fn activity(&self) -> Option<Pill>`
  - `pub fn activity_lies(&self, monitor: isize) -> bool`
  - `pub fn pill_rest(&self) -> Pill` (always returns `Pill::Idle`)
  - `pub fn pill_below(&self, monitor: isize) -> Pill` (transient `Shot | Toast | Code` or `Pill::Idle`)
  - `pub fn pill_news(&self) -> Option<String>` (tracks `self.activity()`)

- [ ] **Step 1: Write failing tests in `crates/shell/src/state.rs`**

Add unit tests:
- `persistent_states_live_in_activity_while_main_pill_stays_idle`:
  - With a working Kettu agent (`alerts.kettu = Agents::All`), assert `st.activity() == Some(Pill::Agents)`, `st.pill_rest() == Pill::Idle`, and `st.pill(0) == Pill::Idle`.
  - Add an active `Volume` overlay (`volume_until = Some(now + 2s)`): assert `st.pill(0) == Pill::Volume` AND `st.activity() == Some(Pill::Agents)` (Review Focus #5).
  - Verify priority in `st.activity()`: `Timer` > playing `Media` > `Next` > `Agents` > paused `Media` (before `gives_way`) > `None`.
- Update existing `pill_lies` / `pill_away` tests in `crates/shell/src/state.rs` so upright persistent announcement assertions check `st.activity_lies(...)` and `st.pill_news()`, while `st.pill_away(0)` stays `true` for `AtRest::Nothing` even when `st.activity()` is `Some(Pill::Media)` (main pill hides independently of companion activity).

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p smooth-shell persistent_states_live_in_activity`
Expected: FAIL (`no method named activity`).

- [ ] **Step 3: Implement state separation in `crates/shell/src/state.rs`**

- Add `pub fn activity(&self) -> Option<Pill>` returning `Some(Pill::Timer)` / `Some(Pill::Media)` (when playing, `keys.hold`, or `song_until > now`) / `Some(Pill::Next(..))` / `Some(Pill::Agents)` / `Some(Pill::Media)` (paused before `gives_way`) / `None`.
- Make `pill_rest(&self) -> Pill` return `Pill::Idle`.
- Remove the `song_until` `Pill::Media` branch from `pill_below(&self, monitor)` so `pill_below` returns only `Shot`, `Toast`, `Code`, or `Pill::Idle`.
- Update `pill_news(&self)` to match `self.activity()`.
- Update `pill_lies(&self, monitor)`: `what != Pill::Idle && self.cfg.bar.edge.upright() && self.no_place.get() != Some(monitor)`.
- Add `pub fn activity_lies(&self, monitor: isize) -> bool`: `self.cfg.bar.edge.upright() && self.activity().is_some() && (news || self.keys.is_some_and(|k| k.monitor == monitor)) && self.no_place.get() != Some(monitor)`.

- [ ] **Step 4: Run `state` unit tests**

Run: `cargo test -p smooth-shell state::tests`
Expected: PASS.

---

### Task 3: Layout Placement, `lock_apps` Stability, Upright Bar & Overlay Panel Ownership

**Files:**
- Modify: `crates/shell/src/layout.rs` (`islands`, `lay_pill`, `tells_beside`, tests)
- Modify: `crates/shell/src/overlay.rs` (`panel_owner`, `grows_from`, `arrange`, `refresh` slide/pop-in for `Island::Activity`, tests)

**Interfaces:**
- Consumes: `Island::Activity`, `State::activity()`, `State::activity_lies(monitor)`, `views::bar::size`, `views::bar::activity_slot` (stubbed or wired with Task 4).
- Produces:
  - `layout::islands()` emitting `(Island::Activity, Rect)` beside `Island::Pill` whenever `st.activity().is_some()`.
  - `overlay::panel_owner(&What::Player)` returning `Some(Island::Activity)` when `st.activity() == Some(Pill::Media)`.

- [ ] **Step 1: Write failing tests in `crates/shell/src/layout.rs` and `crates/shell/src/overlay.rs`**

In `crates/shell/src/layout.rs`:
- `companion_activity_appears_inward_of_pill_and_hides_when_idle`:
  - Idle (`st.activity().is_none()`): `Island::Activity` is absent.
  - With `Pill` in `Zone::Left` (`left = [Pill], order = [Apps], right = [Status]`): when a working agent is active, `Island::Activity` appears immediately to the right of `Island::Pill` (`act.x >= pill.right()`).
  - With `Pill` in `Zone::Middle`: `Island::Activity` appears immediately to the right of `Island::Pill`.
  - With `Pill` in `Zone::Right`: `Island::Activity` appears immediately to the left of `Island::Pill` (`act.right() <= pill.x`).
  - With `pill.at_rest = AtRest::Nothing`: `Island::Pill` is absent while `Island::Activity` is present in `Pill`'s zone (Review Focus #2).
- `locked_apps_stay_anchored_when_activity_appears`:
  - With `lock_apps = true`, `left = [Pill]`, `order = [Apps]`, `right = [Status]` on a 1920px screen: record `Apps` rect while idle, add a working agent, re-run `AppsAnchor::place`, assert `Apps` rect `x` and `w` did not shift (Review Focus #1).
- In `crates/shell/src/overlay.rs`:
  - Test `panel_owner(&What::Player)` resolves to `Some(Island::Activity)` when `st.activity() == Some(Pill::Media)` and `What::Home` resolves to `Some(Island::Pill)`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p smooth-shell companion_activity_appears_inward_of_pill`
Expected: FAIL.

- [ ] **Step 3: Implement layout injection & overlay ownership**

- In `crates/shell/src/layout.rs`:
  - In `islands()`: when `st.activity().is_some()`, determine `pill_zone = bar.zone(Island::Pill).unwrap_or(Zone::Middle)`. Insert `Island::Activity` into `items` immediately after `Island::Pill` when `pill_zone != Zone::Right`, or immediately before `Island::Pill` when `pill_zone == Zone::Right` (or into `pill_zone` directly if `Island::Pill` is hidden via `pill_away`).
  - Map `zone(Island::Activity)` to `Some(pill_zone)` and `bar.position(Island::Activity)` to `bar.position(Island::Pill)` when `!bar.positions.is_empty()`.
  - In tight-bar eviction `rank`: rank `Island::Activity` alongside clickable islands (dropped after passive meters, never evicting `Pill` or `Apps`).
  - Set `Island::Activity` resting height to `bar::PILL_H` (matching `Island::Pill`).
  - In `lay_pill()`: also handle `Island::Activity` when `edge.upright() && st.activity_lies(ctx.monitor)` so upright companion pills expand cleanly.
- In `crates/shell/src/overlay.rs`:
  - Update `panel_owner(w)` (or pass `st` via `grows_from` / `panel_owner`) so `What::Player` grows from `Island::Activity` when `st.activity() == Some(Pill::Media)`, while `What::Home` / `Start` / `Code` / `Clips` / `Shot` / `Update` stay on `Island::Pill`.
  - In `arrange()`: also check `Island::Activity` when `st.activity_lies(ctx.monitor)` for upright overlap avoidance.
  - In `refresh()`: let `Island::Activity` pop in/out smoothly like other dynamic islands.

- [ ] **Step 4: Run layout & overlay tests (paired with Task 4 bar sizing if needed to compile)**

Run: `cargo test -p smooth-shell layout::tests` and `cargo test -p smooth-shell overlay::tests`
Expected: PASS.

---

### Task 4: Companion Pill Rendering, Keying, Topics, Hover Keys & Input Handling

**Files:**
- Modify: `crates/shell/src/views/bar.rs` (`Flow::new`, `size`, `activity_slot`, `activity_width`, `whole`, `detail`, `draw`, `island`, tests)
- Modify: `crates/shell/src/views/mod.rs` (`topics`, `key`, `radius`)
- Modify: `crates/shell/src/app.rs` (`sees_music`, `over_music`)
- Modify: `crates/shell/src/input.rs` (`can_drag`, `wheel`, `drag_island`)

**Interfaces:**
- Consumes: `State::activity()`, `State::activity_lies(monitor)`, `Island::Activity`.
- Produces:
  - `views::bar::activity_slot(st, sh) -> f32` and `views::bar::activity_width(st, sh, ctx) -> f32`
  - Full drawing, clicking, hover media keys, volume scroll, and cross-fade keying for `What::Island(Island::Activity)`.

- [ ] **Step 1: Write failing tests in `crates/shell/src/views/bar.rs` and `crates/shell/src/views/mod.rs`**

In `crates/shell/src/views/bar.rs`:
- `main_pill_opens_home_while_activity_opens_agent_or_player`:
  - With a working Kettu agent (`id = "sess_1"`): assert `whole(&st, Island::Pill, 0)` has `Act::Toggle(What::Home)` (Review Focus #3) and `whole(&st, Island::Activity, 0)` has `Act::Agent("sess_1".into())`.
  - With a playing track and `cfg.pill.player = true`: assert `whole(&st, Island::Pill, 0)` still has `Act::Toggle(What::Home)` and `whole(&st, Island::Activity, 0)` has `Act::Toggle(What::Player)`.
  - Assert `size(&st, &sh, ctx, Island::Activity)` has height `PILL_H` and non-zero width when active.
- In `crates/shell/src/views/mod.rs`:
  - Assert `topics(&What::Island(Island::Activity))` includes `PILL | MEDIA | TIMER | AGENDA | APPS | ICONS | CLOCK`.
  - Assert `key(&st, &What::Island(Island::Activity), 0)` changes when switching from `Agents` to `Media` or changing track title.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p smooth-shell main_pill_opens_home_while_activity_opens_agent`
Expected: FAIL.

- [ ] **Step 3: Implement rendering, keying, topics, media hover & input**

- In `crates/shell/src/views/bar.rs`:
  - `Flow::new`: `Island::Activity` uses `down = st.cfg.bar.edge.upright() && !st.activity_lies(ctx.monitor)` and height `PILL_H`.
  - Add `activity_slot(st, sh)` (measures `brief` for `st.activity()`) and `activity_width(st, sh, ctx)` (measures `says` for `st.activity()`).
  - `island()`: dispatch `Island::Activity` to `brief(f, st, a)` when `f.down`, else `says(f, st, ctx, a, 0.0)` for `let Some(a) = st.activity()`.
  - `whole()`: handle `Island::Activity` with `Agents`/`Media`/`Timer`/`Next` actions; keep `Island::Pill` for `Toast`/`Hint`/`Shot`/`Code`/`_ => Home`.
  - `detail()`: handle `Island::Activity` cleanly.
- In `crates/shell/src/views/mod.rs`:
  - `topics()`: add `What::Island(I::Activity) => PILL | MEDIA | TIMER | AGENDA | APPS | ICONS | CLOCK`.
  - `key()`: add `What::Island(I::Activity)` keying on `st.activity()` (including track title, `keys`/lyrics state, and `activity_lies`), and simplify `What::Island(I::Pill)` to key on `st.pill(monitor)` + `pill_lies`.
  - `radius()`: give `What::Island(I::Activity)` the same pill radius as `Island::Pill` (check `views/mod.rs::radius`).
- In `crates/shell/src/app.rs`:
  - Update `sees_music()` to check `s.side.shows(Island::Activity) && self.st.activity() == Some(Pill::Media)`.
  - Update `over_music()` to check `Slot::Bar(Island::Activity)` and `self.st.activity()`, using `bar::activity_width` on upright bars.
- In `crates/shell/src/input.rs`:
  - In `can_drag()`: return `false` for `Island::Activity`.
  - In `wheel()`: include `Island::Activity` in `matches!(island, Some(Island::Pill | Island::Activity | Island::Status))` for volume scrolling.

- [ ] **Step 4: Run all Rust tests across `smooth-core` and `smooth-shell`**

Run: `cargo test -p smooth-core -p smooth-shell`
Expected: All existing and new tests PASS.

---

### Task 5: Kettu Disconnect / Offline Snapshot Clearing & Plugin Active-Session Watchdog

**Files:**
- Modify: `crates/shell/src/app.rs` (`App::kettu`, add unit test helper/tests)
- Modify: `kettu-plugin/sh.kettu/main.js` (`SESSION_EVENTS`, `ACTIVE_POLL_MS` watchdog)
- Modify: `kettu-plugin/test.mjs` (tests for session stop/close events & active watchdog)

**Interfaces:**
- Consumes: `smooth_platform::kettu::Reading` (`data.online`), `App::agents(Maker::Kettu, None)`.
- Produces: Immediate clearing of `Maker::Kettu` agents on `Err(_)` and `!reading.data.online`; 10s self-canceling `setTimeout` active-session watchdog in `kettu-plugin/sh.kettu/main.js`.

- [ ] **Step 1: Write failing tests in `crates/shell/src/app.rs` and `kettu-plugin/test.mjs`**

- In `crates/shell/src/app.rs` (unit test `kettu_clears_working_agents_on_disconnect_and_offline_snapshot`):
  - Feed a `Bridge` reading with 1 running session → assert `busy_agents()` has 1 `Maker::Kettu` agent.
  - Feed `Err("connection refused".into())` → assert `busy_agents()` is empty, `kettu_source == None`, `kettu_requests` is empty.
  - Feed a `Bridge` reading with 1 running session again, then feed a `Snapshot` reading with `online: false` and 1 stale running session → assert `busy_agents()` is empty (Review Focus #4).
- In `kettu-plugin/test.mjs`:
  - Test `session.stopped` / `session.closed` triggers a refresh and drops the finished session from `running`.
  - Test active-session watchdog: while a session is active, a `10_000` ms timer is scheduled (and NOT leaked on repeated commits); once sessions become idle, the active-session timer is cleared.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p smooth-shell kettu_clears_working_agents` and `node --test` (in `kettu-plugin/`)
Expected: FAIL.

- [ ] **Step 3: Implement Kettu disconnect/offline clearing and plugin watchdog**

- In `crates/shell/src/app.rs` (`fn kettu`):
  - Extract a small helper (or handle inline) on `Err(_)` to clear `kettu_rev`, `kettu_source`, `kettu_can_answer`, `kettu_links`, `kettu_requests`, `kettu_answered`, `kettu_toasted`, set `dirty |= topic::VIEW`, and call `self.agents(Maker::Kettu, None)`.
  - On `Ok(Some(reading))` when `!reading.data.online`: clear `kettu_links`, `kettu_requests`, `kettu_answered`, `kettu_toasted`, and call `self.agents_inner(Maker::Kettu, Some(vec![]), false)` (preserving `kettu_source = Some(source)` so Settings still knows snapshot fallback is active).
- In `kettu-plugin/sh.kettu/main.js`:
  - Add `'session.closed'`, `'session.stopped'`, `'session.deleted'`, `'session.stateChanged'` to `SESSION_EVENTS`.
  - Add `const ACTIVE_POLL_MS = 10_000` and a single `activePollTimer` managed via `syncActivePoll()` (using `setTimeout`, never `setInterval`): if `cachedSessions.some(isActiveSession)` schedule a 10s `runRefresh()` if not already armed; otherwise `clearTimeout(activePollTimer)`. Call `syncActivePoll()` at the end of `runRefresh()`.

- [ ] **Step 4: Run full verification suite**

Run:
- `cargo test -p smooth-core -p smooth-shell`
- `node --test` (in `D:\Smooth-U\kettu-plugin`)
Expected: All tests PASS with 0 failures.
