# Multi-Activity Companion Pills Design

**Date:** 2026-12-31
**Status:** Proposed (awaiting user approval)

## Intent & Problem

Smooth U previously split persistent live activities (`Timer`, `Media`, `Next`, `Agents`) out of the main `Island::Pill` into a single runtime-only companion glass island (`Island::Activity`). Because all four persistent activities share that single slot under a strict priority stack (`Timer > Media > Next > Agents`), concurrent activities hide each other — most noticeably, playing music hides active AI agents (`2 个智能体工作中`) until playback stops.

The user wants each active task category to spawn its own independent companion glass capsule alongside the main pill ("每多一个任务，就多一个胶囊"), so playing music, running AI agents, timing a focus session, and seeing an upcoming calendar reminder can coexist visibly and independently.

## Goals

- Replace the single `Island::Activity` companion slot with **four typed runtime-only companion islands** — one per persistent activity category:
  1. **Timer** (`Island::ActivityTimer`)
  2. **Media** (`Island::ActivityMedia`)
  3. **Next event** (`Island::ActivityNext`)
  4. **Agents** (`Island::ActivityAgents`)
- Keep the main pill (`Island::Pill`) strictly for resting content (greeting / date / weather / custom text / dot) and transient notices (`Volume`, `Light`, `Keyboard`, `Hint`, `Shot`, `Toast`, `Code`).
- Give every active companion capsule its own independent glass surface, spring enter/exit motion, hover state, click action, and upright-bar expansion.
- Keep all four companion islands purely runtime-derived: never persisted in `config.toml`, never shown in Settings' bar-component chips, and non-draggable.

## Non-Goals & Anti-Goals

- **No per-session agent splitting**: multiple simultaneous agent sessions stay aggregated in the single `Island::ActivityAgents` capsule (e.g., `2 个智能体工作中`), preventing the bar from flooding with 5+ capsules.
- **No manual per-activity ordering or Settings toggles**: users configure music/agents/timers/reminders through their existing Settings pages; companion capsules appear and disappear automatically.
- **Anti-goal**: companion capsules must never push `Island::Apps` off a narrow screen or break single-row layout when lyrics mode and multiple tasks are active at once.

## Approaches Considered

### Approach A (Chosen): Four Typed Runtime-Only `Island` Variants
Replace `Island::Activity` with four flat unit variants on `Island` (`ActivityTimer`, `ActivityMedia`, `ActivityNext`, `ActivityAgents`) paired with `Island::ACTIVITIES` and `Island::is_activity(self)`.

- **Why unit variants instead of `Island::Activity(ActivityKind)`**: `Island` derives `Serialize`/`Deserialize` with `#[serde(rename_all = "kebab-case")]` and is used as a key in `BTreeMap<Island, u8>` (`bar.positions`), where TOML map keys require unit-enum string serialization.
- **Trade-offs**: Reuses the entire existing `Overlay` / `Surface` / `layout::islands` / `AppsAnchor` pipeline with independent glass surfaces, spring animations, hover hit-testing, and panel anchors. Scope is cleanly bounded to ~8 existing files.

### Approach B (Rejected): Multi-Segment Single `Island::Activity`
Keep one `Island::Activity` surface and draw multiple active tasks side by side inside a single wide pill.

- **Why rejected**: Visually produces one long merged pill rather than independent capsules per task; couples lyrics width, music hover transport keys, and individual task enter/exit animations together.

## Detailed Design

### 1. Data Model (`crates/core/src/config.rs`)

Replace `Island::Activity` with four runtime-only unit variants:

```rust
ActivityTimer,
ActivityMedia,
ActivityNext,
ActivityAgents,
```

Add helpers on `Island`:

- `pub const ACTIVITIES: &'static [Island] = &[Island::ActivityTimer, Island::ActivityMedia, Island::ActivityNext, Island::ActivityAgents];`
- `pub fn is_activity(self) -> bool`
- `pub fn activity_index(self) -> Option<usize>` (returns `Some(0..4)` for the four variants, `None` otherwise — used to index per-activity upright news/timers).

Config invariants (identical to the previous `Island::Activity` guards):

- Excluded from `Island::ALL`, `Island::fixed()`, and `Island::meter()`.
- `Bar::put` and `Bar::move_to` return early when `i.is_activity()`.
- `Bar::repair` strips any `i.is_activity()` from `left`, `order`, `right`, `positions`, and `screens.*.without`. (Legacy unknown `"activity"` tokens in hand-edited TOML continue to be ignored by `known()`.)

### 2. Per-Activity State & Upright-Bar Lifecycle (`crates/shell/src/state.rs`, `crates/shell/src/app.rs`)

Replace single `State::activity() -> Option<Pill>` with per-island queries:

- `State::activity_of(&self, island: Island) -> Option<Pill>`:
  - `Island::ActivityTimer` → `self.timer.is_some().then_some(Pill::Timer)`
  - `Island::ActivityMedia` → `Some(Pill::Media)` when `self.music().is_some()` AND any of:
    - `self.song_until.is_some_and(|t| t > now)`
    - `t.playing`
    - `self.keys.is_some_and(|k| k.hold && k.island == Island::ActivityMedia)`
    - `self.gives_way().is_none_or(|t| t > now)`
  - `Island::ActivityNext` → `self.next_event().map(|(start, title)| Pill::Next(start, title.into()))`
  - `Island::ActivityAgents` → `(!self.busy_agents().is_empty()).then_some(Pill::Agents)`
  - any other `Island` → `None`
- `State::active_activities(&self) -> impl Iterator<Item = Island>`: yields active islands from `Island::ACTIVITIES` in canonical order (`ActivityTimer`, `ActivityMedia`, `ActivityNext`, `ActivityAgents`).

**Per-island hover & upright expansion:**

- Extend `Keys` with `pub island: Island` so hovering a capsule on an upright bar expands **only** that capsule (`k.island == island`), and music transport keys on a horizontal bar only apply when `k.island == Island::ActivityMedia`.
- Replace single `st.told_until: Option<Instant>` and `app.told: Option<String>` with 4-element arrays indexed by `island.activity_index()`:
  - `State.told_until: [Option<Instant>; 4]`
  - `App.told: [Option<String>; 4]`
  - `State::activity_news(&self, island: Island) -> Option<String>` computes the per-island news key (same key formulas as before, scoped to one island).
  - `State::activity_lies(&self, island: Island, monitor: isize) -> bool` checks `self.told_until[idx]`, `self.song_until` (only for `ActivityMedia`), and `self.keys` matching `(monitor, island)`.
  - `App::tell()` diffs all 4 slots independently so starting an agent while music is playing only expands `ActivityAgents` on an upright bar for `TOLD` (3.5s) without disturbing `ActivityMedia`.
  - `App::schedule_pill_tick` (the `ends` array for `Tick::Pill`) includes all 4 `st.told_until` entries alongside `st.song_until`.

**Song transition smoothing (`State::between_songs`):**

- Because `ActivityMedia` no longer shares a slot with `ActivityNext` or `ActivityAgents`, pausing between songs no longer swaps `Media` out for another activity.
- `between_songs` only delays `None` track reports (so `ActivityMedia` doesn't flicker away for 350ms between consecutive tracks when Windows briefly clears the SMTC session), and no longer needs to check `next_event()` or `busy_agents()`.

**Music bounce & visibility checks (`crates/shell/src/app.rs`):**

- `App::track()` calls `s.land(Island::ActivityMedia, self.motion)` on `song_news`.
- `App::sees_music()` checks `s.side.shows(Island::ActivityMedia) && self.st.activity_of(Island::ActivityMedia).is_some()`.
- `App::over_music()` matches any `Slot::Bar(i)` with `i.is_activity()`:
  - On upright bars: returns `(s.m.id, i, bar::activity_width(&self.st, &self.gfx.shared, s.ctx, i))` whenever `self.st.activity_of(i).is_some()`.
  - On horizontal bars: returns `(s.m.id, Island::ActivityMedia, f.rect.w)` only when `i == Island::ActivityMedia && self.st.cfg.pill.keys && self.st.activity_of(Island::ActivityMedia).is_some()`.
  - `App::media_keys()` compares both monitor and island (`o.0 == k.monitor && o.1 == k.island`) so moving directly from one upright activity capsule to another clears the old expansion and arms `Tick::Keys` for the newly hovered capsule.

### 3. Bar Layout, Ordering & Overflow (`crates/shell/src/layout.rs`)

- **Insertion & order relative to `Island::Pill`**:
  - Collect `active: Vec<Island>` from `st.active_activities()` (`[Timer, Media, Next, Agents]` filtered to active).
  - If `Pill` is in `order` at `pos`:
    - When `pill_zone != Zone::Right`: splice `active` starting at `pos + 1` → `[Pill, Timer, Media, Next, Agents]`.
    - When `pill_zone == Zone::Right`: splice `active` reversed starting at `pos` → `[Agents, Next, Media, Timer, Pill]` so `Timer` is always closest to `Pill` and distance from `Pill` stays strictly `Timer < Media < Next < Agents` on both sides.
  - If `Pill` is absent from `order` (defensive fallback): append `active`.
- **Zone & custom position**: every `i.is_activity()` inherits `pill_zone` and `bar.position(Island::Pill)`.
- **Height**: every `i.is_activity()` uses `bar::PILL_H`.
- **Tight-space shrinking**:
  - `rank = |i: Island| (!(i.is_activity() || matches!(i, Island::Tray | Island::Desktops | Island::ShowDesktop)), from_pill(i))`
  - Ordinary telemetry/utility widgets still drop first (furthest from `Pill`). If horizontal space is still insufficient for `Apps` (e.g., wide lyrics + multiple capsules), activity capsules drop furthest-from-`Pill` first (`Agents` → `Next` → `Media` → `Timer`) without sacrificing `Apps` or `Pill`.
- **Upright bars**:
  - Each active `i.is_activity()` gets its own vertical slot height via `bar::activity_slot(st, sh, i)` when folded, and lays out horizontally over the edge via `lay_activity(st, sh, *ctx, i, &mut out)` when `st.activity_lies(i, ctx.monitor)` is true.
- **`AppsAnchor::place`**: skips `home(*kind)` anchoring for every `kind.is_activity()` (same as `Island::Activity` before) so expanding/widening lyrics or new capsules never snap back to stale positions.

### 4. Overlay, Panel Anchoring, Input & Rendering (`overlay.rs`, `input.rs`, `views/bar.rs`, `views/mod.rs`)

- **Panel anchoring**:
  - `overlay::panel_owner(What::Player)` → `Some(Island::ActivityMedia)`.
  - `overlay::grows_from` falls back to `Island::Pill` if `o == Island::ActivityMedia && st.activity_of(Island::ActivityMedia).is_none()`.
  - `overlay::Overlay::refresh` `owner` check allows `o.is_activity() && st.activity_of(*o).is_some()`.
  - `app::panel_anchor_island(st, What::Player)` → `Island::ActivityMedia` when `st.activity_of(Island::ActivityMedia).is_some()`, else `Island::Pill`.
- **Overlay upright edge hit-testing & overlap avoidance**:
  - `overlay::arrange` checks `x.0.is_activity() && st.activity_lies(x.0, ctx.monitor)` across all active activity islands.
  - `overlay::edge_hit_rect` handles any `i.is_activity()` using `bar::activity_slot(st, sh, i)`.
- **Input (`crates/shell/src/input.rs`)**:
  - Drag guard: `!i.is_activity()` (cannot drag runtime companion capsules).
  - Context menu / click handling: `i.is_activity()` treated alongside `Island::Pill` and `Island::Status`.
- **Views (`crates/shell/src/views/bar.rs`, `crates/shell/src/views/mod.rs`)**:
  - `Flow::new`, `island`, `whole`, `activity_slot`, `activity_width` accept the specific `Island` and query `st.activity_of(i)`.
  - `views::key` keys each `What::Island(i)` where `i.is_activity()` by its own content + hover/lyrics/lies state (`ActivityMedia` carries song title + `"keys"` / `"words"`, `ActivityAgents` carries count + first agent id/waits, `ActivityTimer`/`ActivityNext` carry their `Pill` state; all append `" lies"` when `st.activity_lies(i, monitor)`).
  - Note: in `views/bar.rs::Pill::Media`, guard `st.keys` with `k.island == Island::ActivityMedia` so hovering another activity never shows music transport buttons.

## Calls Made (For User Review)

- **Right-zone mirroring**: When `Island::Pill` is placed in the right zone, companion capsules mirror inward (`[Agents] [Next] [Media] [Timer] [Pill]`) so `Timer` is always adjacent to `Pill` and overflow drops in the same order (`Agents` first) regardless of zone.
- **Per-capsule upright bar expansion**: Each activity capsule tracks its own `told_until` and hover expansion independently, so starting an agent while listening to music on a vertical bar expands only the agent capsule.
- **Backward compatibility**: Old configs containing `"activity"` (if any hand-edited file existed) continue to parse cleanly and ignore unknown variants; no `config.toml` schema migration is needed.

## Verification Plan

- Unit tests in `smooth-core`: all 4 `Island::ACTIVITIES` excluded from `Island::ALL`/`fixed()`/`meter()`, blocked in `Bar::put`/`move_to`, stripped in `Bar::repair`.
- Unit tests in `smooth-shell`:
  - `state.rs`: concurrent `Timer + Media + Next + Agents` all active simultaneously; `activity_lies` per-island isolation; `between_songs` behavior.
  - `layout.rs`: ordering in Left/Middle (`[Pill, Timer, Media, Next, Agents]`) and Right (`[Agents, Next, Media, Timer, Pill]`); tight-space drop order preserving `Apps`; upright per-island slot + lie-down.
  - `overlay.rs`: `grows_from` and `edge_hit_rect` for each activity island.
  - `views/bar.rs` & `views/mod.rs`: independent click actions, animation keys, and music lyrics/keys scoping to `ActivityMedia`.
  - `app.rs`: `panel_anchor_island`, `sees_music`, `over_music` per-island routing.
- Full test suite: `cargo test -p smooth-core --lib -- --test-threads=1` and `cargo test -p smooth-shell`, followed by `cargo build --profile fast` and relaunching Smooth U.
