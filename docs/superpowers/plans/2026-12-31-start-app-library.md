# Start Menu Curated Home + App Library + Suite Folding Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Redesign Smooth U's Start menu into a steady-height 2-tab launcher (`首页` / `应用库`) with a curated Home (`已固定`, `常用应用`, `最近使用`), an App Library with automatic category cards and inline `分类 / 列表 / 网格` switching, automatic companion-tool suite folding into 4-quadrant glass tiles, in-panel breadcrumb drill-down, and zero-dependency Chinese pinyin `A–Z` indexing.

**Architecture:** `smooth-core` hosts the pure-Rust categorization and suite-folding engine (`library.rs`), pinyin-aware `applist::letter_with` / `rows_with` / `letters_with`, `AppsAs::Library` config variant, and 39-locale UI strings. `smooth-platform` adds a zero-dependency Win32 CP936 + `simplify_chinese` `pinyin_initial(char)` helper cached on `App.initial`. `smooth-shell` wires `StartTab` / `StartDrill` state, `Esc` step-back navigation, steady-height Home + Library + drill-down rendering in `views/start.rs`, and Settings updates.

**Tech Stack:** Rust (`smooth-core`, `smooth-platform`, `smooth-shell`), Win32 `Win32_Globalization` (`WideCharToMultiByte` CP936 + `LCMapStringEx`), DirectComposition UI (`smooth-compose`).

**Spec:** `docs/superpowers/specs/2026-12-31-start-app-library-design.md`

## Global Constraints

- Zero new external Cargo dependencies.
- Global Start search must still search ALL `st.apps` (including folded companion utilities and hidden-from-home apps).
- Existing `Pinned` drag-and-drop reordering, drag-to-folder creation, `StartFolder` popup, and right-click menus stay intact; pin drag must only activate on `StartTab::Home`.
- Existing `config.toml` files with `apps_as = "grid"` or `"list"` parse cleanly without error; default becomes `AppsAs::Library`.
- Must pass `cargo fmt --all --check`, `RUSTFLAGS=-Dwarnings cargo clippy --workspace --all-targets --locked --keep-going`, and `cargo test --workspace --locked`.

## Review Focus

1. **Stale folder metadata on startup or mode switch:** `app.rs` previously only passed `folders = true` to `jobs::apps` when `apps_as == AppsAs::List`. It must load `app.folder` whenever `cfg.search.folders` is enabled so `Library` and `Grid` fold suites immediately on startup and after toggling `search.folders`.
2. **Pin drag bleed & stale `StartDrill` state:** Switching to `Library` or drilling into a category/suite must never allow pin-grid drag-and-drop to fire; closing Start must reset `start_tab = StartTab::Home` and `start_drill = None`; hiding/uninstalling the last app of an open `Suite` or `Category` must fall back cleanly instead of rendering an empty broken screen.
3. **`Esc` step-back precedence:** Pressing `Esc` in Start must follow strict order: active search text → open `StartFolder` → `Suite` (with parent category → `Category`, else → `Library`) → `Category` → `Library` → `Home` → close Start.
4. **Chinese pinyin `A–Z` jump alignment in Library `Grid` and `List`:** `start::letters(st)` must compute scroll offsets from `y = 0.0` (top of Library body) matching the exact rendered rows of folded `Grid` items and `List` rows, so clicking `W` scrolls straight to `微信` / `网易云音乐`.
5. **Same-directory companion folding safety:** Companion absorption must never group unrelated system apps that happen to live in `%SystemRoot%`, `System32`, `SysWOW64`, `Program Files`, or `AppData\Local` root directories.

---

### Task 1: Core Library Engine, Pinyin-Aware `applist`, `AppsAs::Library`, and i18n (`smooth-core`)

**Files:**
- Create: `crates/core/src/library.rs`
- Modify: `crates/core/src/lib.rs`
- Modify: `crates/core/src/config.rs`
- Modify: `crates/core/src/applist.rs`
- Modify: `crates/core/src/lang/*.txt` (all 39 locale files)

**Interfaces:**
- Produces:
  - `smooth_core::config::AppsAs::{Library, Grid, List}` (default `Library`)
  - `smooth_core::applist::{letter_with, rows_with, letters_with}`
  - `smooth_core::library::{AppCategory, AppRef, LibraryItem, CategoryCard, fold_suites, categorize, build_library}`

- [ ] **Step 1: Add failing tests for `AppsAs::Library` in `config.rs` and `letter_with`/`rows_with`/`letters_with` in `applist.rs`**
- [ ] **Step 2: Implement `AppsAs::Library` in `config.rs` and `letter_with`/`rows_with`/`letters_with` in `applist.rs`**
- [ ] **Step 3: Create `crates/core/src/library.rs` with TDD tests covering categorization, folder suite folding, companion absorption (including system-dir exclusion), empty category omission, and usage-priority sorting**
- [ ] **Step 4: Add all new i18n keys across all 39 `crates/core/src/lang/*.txt` files**
- [ ] **Step 5: Run `cargo test -p smooth-core --lib -- --test-threads=1` and verify all pass (0 warnings)**

---

### Task 2: Platform Pinyin Initial Helper & Cached `App.initial` (`smooth-platform`)

**Files:**
- Modify: `crates/platform/src/util.rs`
- Modify: `crates/platform/src/apps.rs`

**Interfaces:**
- Consumes: `util::simplify_chinese`
- Produces:
  - `smooth_platform::util::pinyin_initial(c: char) -> Option<char>`
  - `smooth_platform::apps::App.initial: Option<char>`

- [ ] **Step 1: Add failing test `pinyin_initial_maps_simplified_and_traditional_chinese` in `crates/platform/src/util.rs`**
- [ ] **Step 2: Run test to verify RED**
- [ ] **Step 3: Implement `pinyin_initial` via `simplify_chinese` + `WideCharToMultiByte(936, ...)` + 23-entry GB2312 boundary table, and populate `App.initial` in `crates/platform/src/apps.rs`**
- [ ] **Step 4: Run `cargo test -p smooth-platform --lib` and verify GREEN**

---

### Task 3: Shell Start Navigation, Curated Home, App Library, Drill-Down, and Settings (`smooth-shell`)

**Files:**
- Modify: `crates/shell/src/state.rs`
- Modify: `crates/shell/src/app.rs`
- Modify: `crates/shell/src/acts.rs`
- Modify: `crates/shell/src/input.rs`
- Modify: `crates/shell/src/views/mod.rs`
- Modify: `crates/shell/src/views/start.rs`
- Modify: `crates/shell/src/views/settings.rs`

**Interfaces:**
- Consumes: Task 1 (`library`, `applist::*_with`, `AppsAs::Library`) and Task 2 (`App.initial`, `util::pinyin_initial`)
- Produces:
  - `State::{start_tab: StartTab, start_drill: Option<StartDrill>}`
  - `Act::{StartTab(StartTab), StartView(AppsAs), StartDrill(Option<StartDrill>)}`
  - `input::start_esc_step(...)` pure helper with exhaustive unit tests

- [ ] **Step 1: Wire `StartTab`, `StartDrill`, and `Act` variants in `state.rs`, `acts.rs`, `app.rs`, `views/mod.rs`**
- [ ] **Step 2: Wire `Esc` step-back order and pin-drag Home guard in `input.rs` with unit tests**
- [ ] **Step 3: Implement Curated Home (`已固定`, `常用应用`, `最近使用`), App Library (`分类` cards / `列表` / `网格`), in-panel breadcrumb drill-down, steady height envelope, and pinyin `letters()` in `views/start.rs` with unit tests**
- [ ] **Step 4: Update Settings `开始和搜索` in `views/settings.rs` for `AppsAs::Library` and always-visible `Folders of the Windows menu` toggle**
- [ ] **Step 5: Run `cargo test -p smooth-shell` and verify all tests pass (0 warnings)**

---

### Task 4: Final Code Review, Fixes, Full CI Verification, Commit, Build & Relaunch

- [ ] **Step 1: Dispatch fresh read-only `research` subagent to review the full diff against the spec and all 5 Review Focus items**
- [ ] **Step 2: Fix any Critical/Important findings with RED→GREEN tests**
- [ ] **Step 3: Run full CI checks: `cargo fmt --all --check`, `RUSTFLAGS=-Dwarnings cargo clippy --workspace --all-targets --locked --keep-going`, `cargo test --workspace --locked`**
- [ ] **Step 4: Commit cleanly, build `fast` profile, and restart `smooth.exe` detached via `explorer.exe`**
