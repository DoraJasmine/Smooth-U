# Multi-Activity Companion Pills Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the single `Island::Activity` slot with four independent runtime-only companion islands (`ActivityTimer`, `ActivityMedia`, `ActivityNext`, `ActivityAgents`) so every active persistent task renders its own glass capsule simultaneously.

**Architecture:** `smooth-core` defines the four flat unit variants on `Island` with `Island::ACTIVITIES`, `is_activity()`, and `activity_index()` while keeping them purely runtime-only (never serialized to config or shown in Settings). `smooth-shell` replaces the single `State::activity()` / `told_until` / `Keys` target with per-island queries and 4-slot upright news arrays, splicing active capsules inward of `Island::Pill` in `layout::islands` and giving each capsule independent rendering, hit-testing, hover expansion, and panel anchoring.

**Tech Stack:** Rust (`smooth-core`, `smooth-shell`), DirectComposition / `smooth-compose`, Cargo unit tests.

**Spec:** `docs/superpowers/specs/2026-12-31-multi-activity-pills-design.md`

## Global Constraints

- `Island::ActivityTimer`, `Island::ActivityMedia`, `Island::ActivityNext`, `Island::ActivityAgents` must NEVER be in `Island::ALL`, never persist in `config.toml`, never appear in Settings bar chips, and never be draggable.
- Main `Island::Pill` stays strictly for resting state and transient notices (`Volume`, `Light`, `Keyboard`, `Hint`, `Shot`, `Toast`, `Code`).
- Canonical order outward from `Island::Pill`: `Timer → Media → Next → Agents` (mirrored to `[Agents, Next, Media, Timer, Pill]` when `Pill` is in `Zone::Right`).
- Multiple simultaneous agent sessions remain aggregated in `Island::ActivityAgents`.
- Do NOT touch multi-monitor window filtering behavior.

## Review Focus

1. **Upright-bar hover isolation:** Moving the pointer directly from one upright activity capsule (e.g., `ActivityMedia`) to another (`ActivityAgents`) must clear the old `Keys` expansion and expand only the newly hovered capsule — never expanding two capsules from one `Keys` or showing music transport buttons on `ActivityAgents`.
2. **Per-capsule upright news isolation:** Starting an agent session while music is playing on an upright bar must set `told_until[ActivityAgents]` without setting `told_until[ActivityMedia]`, and `Tick::Pill` must schedule wakeups for all four `told_until` timers so none ever get stuck expanded.
3. **Narrow-screen overflow with wide lyrics + multiple capsules:** When all 4 capsules and lyrics are active on a narrow display, ordinary widgets drop first, then activity capsules drop furthest-from-`Pill` first (`Agents → Next → Media → Timer`), while `Apps` keeps at least its minimum slots and `Pill` never drops.
4. **Right-zone mirroring and custom position inheritance:** When `Pill` is in `Zone::Right`, active capsules splice in reverse order before `Pill` (`[Agents, Next, Media, Timer, Pill]`), and every active capsule inherits `pill_zone` and `bar.position(Island::Pill)`.
5. **Media-only guards:** `What::Player` anchors to `Island::ActivityMedia` (falling back to `Island::Pill` only when `ActivityMedia` is inactive), `sees_music()` checks `ActivityMedia`, `track()` bounces `ActivityMedia`, and `between_songs()` only delays `None` track gaps so pausing music does not flicker or affect `ActivityAgents`/`ActivityNext`.

---

### Task 1: Four Typed Runtime-Only `Island` Variants in `smooth-core`

**Files:**
- Modify: `crates/core/src/config.rs`

**Interfaces:**
- Produces:
  - `Island::{ActivityTimer, ActivityMedia, ActivityNext, ActivityAgents}`
  - `Island::ACTIVITIES: &'static [Island]`
  - `Island::is_activity(self) -> bool`
  - `Island::activity_index(self) -> Option<usize>`
  - `Bar::put`, `Bar::move_to`, `Bar::repair` guarding all `i.is_activity()`

- [ ] **Step 1: Update & expand failing tests in `crates/core/src/config.rs`**

Update the `activity_island_is_runtime_only` test to iterate over all 4 `Island::ACTIVITIES` (`ActivityTimer`, `ActivityMedia`, `ActivityNext`, `ActivityAgents`), asserting each is excluded from `Island::ALL`, `!i.fixed()`, `!i.meter()`, `i.is_activity()`, has distinct `activity_index() == Some(idx)`, is stripped by `Bar::repair()` from `left`/`order`/`right`/`positions`/`screens.*.without`, and is ignored by `Bar::put`/`Bar::move_to`. Also verify `Config::parse` ignores legacy `"activity"` entries cleanly.

- [ ] **Step 2: Run `cargo test -p smooth-core --lib activity_island_is_runtime_only`**

Expected: FAIL (missing `ActivityTimer` / `ACTIVITIES` / `is_activity` / `activity_index`).

- [ ] **Step 3: Implement the four `Island` variants and helpers in `crates/core/src/config.rs`**

Replace `Island::Activity` with `ActivityTimer`, `ActivityMedia`, `ActivityNext`, `ActivityAgents`, add `Island::ACTIVITIES`, `is_activity(self) -> bool`, `activity_index(self) -> Option<usize>`, and update `Bar::put`, `Bar::move_to`, and `Bar::repair` to check `is_activity()`.

- [ ] **Step 4: Run `cargo test -p smooth-core --lib -- --test-threads=1`**

Expected: PASS (all `smooth-core` tests green, 0 failures, 0 warnings).

---

### Task 2: Shell Multi-Activity State, Views, Layout, Overlay, App & Input Wiring

**Files:**
- Modify: `crates/shell/src/state.rs`
- Modify: `crates/shell/src/views/bar.rs`
- Modify: `crates/shell/src/views/mod.rs`
- Modify: `crates/shell/src/layout.rs`
- Modify: `crates/shell/src/overlay.rs`
- Modify: `crates/shell/src/app.rs`
- Modify: `crates/shell/src/input.rs`

**Interfaces:**
- Consumes: `Island::{ActivityTimer, ActivityMedia, ActivityNext, ActivityAgents, ACTIVITIES, is_activity, activity_index}` from Task 1.
- Produces:
  - `Keys { pub monitor: isize, pub island: Island, pub width: f32, pub hold: bool }`
  - `State.told_until: [Option<Instant>; 4]`
  - `State::activity_of(&self, island: Island) -> Option<Pill>`
  - `State::active_activities(&self) -> impl Iterator<Item = Island> + '_`
  - `State::activity_news(&self, island: Island) -> Option<String>`
  - `State::activity_lies(&self, island: Island, monitor: isize) -> bool`
  - `bar::activity_slot(st: &State, sh: &Shared, i: Island) -> f32`
  - `bar::activity_width(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> f32`
  - `App::over_music(&self) -> Option<(isize, Island, f32)>`

- [ ] **Step 1: Update `state.rs` per-island activity state, `Keys.island`, `told_until: [Option<Instant>; 4]`, and `between_songs()`**

Implement `activity_of`, `active_activities`, `activity_news`, `activity_lies(island, monitor)`, and update `between_songs` so only `next.is_none()` delays track removal.

- [ ] **Step 2: Update `views/bar.rs` and `views/mod.rs`**

Update `Flow::new`, `activity_slot`, `activity_width`, `whole`, `island`, `Pill::Media` (`k.island == Island::ActivityMedia`), and `views::key` to handle any `i.is_activity()` using `st.activity_of(i)` and `st.activity_lies(i, monitor)`.

- [ ] **Step 3: Update `layout.rs` and `overlay.rs`**

In `layout.rs`, splice `st.active_activities()` after `Island::Pill` (or reversed before `Island::Pill` when `pill_zone == Zone::Right`), generalize `zone`, `positions`, `PILL_H`, tight-space `rank`, `AppsAnchor::place`, and upright `lay_activity` for all `i.is_activity()`.
In `overlay.rs`, anchor `What::Player` to `Island::ActivityMedia`, generalize `arrange`, `edge_hit_rect`, and `Overlay::refresh` `owner` for `i.is_activity()`.

- [ ] **Step 4: Update `app.rs` and `input.rs`**

In `app.rs`, update `told: [Option<String>; 4]`, `tell()`, `Tick::Pill` `ends` slice, `track()` (`Island::ActivityMedia`), `sees_music()` (`Island::ActivityMedia`), `over_music()` returning `(monitor, island, width)`, `media_keys()` comparing `(monitor, island)`, `Tick::Keys`, and `panel_anchor_island`.
In `input.rs`, replace `i != Island::Activity` with `!i.is_activity()` and `matches!(island, Some(i) if matches!(i, Island::Pill | Island::Status) || i.is_activity())`.

- [ ] **Step 5: Write & update comprehensive unit tests covering all 5 Review Focus cases**

Add/update tests in:
- `crates/shell/src/state.rs`: concurrent `Timer + Media + Next + Agents` active simultaneously; per-island `activity_lies` and `activity_news` isolation; `between_songs` only delaying `None`.
- `crates/shell/src/layout.rs`: Left/Middle order `[Pill, Timer, Media, Next, Agents]`; Right-zone mirrored order `[Agents, Next, Media, Timer, Pill]`; tight-space overflow dropping widgets then furthest activity capsules while keeping `Apps` and `Pill`; upright per-island slot + selective lie-down.
- `crates/shell/src/overlay.rs`: `grows_from(What::Player)` targeting `ActivityMedia` with fallback to `Pill`; `edge_hit_rect` for each activity island.
- `crates/shell/src/views/bar.rs` & `views/mod.rs`: independent click actions, animation keys, and music keys/lyrics scoped to `ActivityMedia`.
- `crates/shell/src/app.rs`: `panel_anchor_island` routing `What::Player` to `ActivityMedia`; `media_keys` switching cleanly between two upright activity islands.

- [ ] **Step 6: Run full workspace tests**

Run:
- `cargo test -p smooth-core --lib -- --test-threads=1`
- `cargo test -p smooth-shell`
Expected: 0 failures, 0 warnings.

- [ ] **Step 7: Commit implementation**

Commit `docs/superpowers/specs/2026-12-31-multi-activity-pills-design.md`, `docs/superpowers/plans/2026-12-31-multi-activity-pills.md`, and all code/test changes cleanly.

---

### Task 3: Fresh Final Code Review, Fixes (if any), Build & Relaunch

- [ ] **Step 1: Dispatch fresh read-only code-reviewer subagent**

Review the full diff against the spec and the 5 Review Focus items.

- [ ] **Step 2: Fix any Critical/Important findings with RED→GREEN tests and re-verify full test suite**

- [ ] **Step 3: Build `fast` profile and relaunch `smooth.exe` detached via `explorer.exe`**

Verify `smooth.exe` is running cleanly.
