# Start Menu Redesign: Curated Home + App Library + Suite Folding

**Date:** 2026-12-31
**Status:** Proposed (awaiting user approval)

## Intent & Problem

Smooth U's Start menu (`What::Start`) currently stacks `Pinned`, `Recent`, and a flat `All apps` grid vertically inside one scrolling list. On a typical Windows machine with developer suites (e.g., Anaconda, Visual Studio, Qt, Windows Kits), this causes four compounding usability problems:

1. **Flat sprawl**: Dozens of companion utilities (`Anaconda Prompt`, `Anaconda PowerShell Prompt`, `Application Verifier`, `Assistant 5.15...`) flood the top-level grid with truncated labels.
2. **Cluttered first impression**: Every time the user opens Start, the bottom half is immediately crowded by a dense ungrouped wall of icons, leaving only 2–3 rows visible and forcing heavy scrolling.
3. **No category browsing or inline view switching**: Users cannot browse apps by purpose (like iPadOS/macOS App Library or Windows 11 Category view), and switching between Grid and List requires leaving Start to open Settings.
4. **Broken Chinese A–Z indexing**: `smooth_core::applist::letter()` lumps all CJK characters (`>= 0x2E80`) into a single trailing `…` bucket, making `A–Z` jump useless for Chinese apps.

The user wants a unified Start menu combining:
- A clean **Curated Home** view (default on open)
- An **App Library** view with automatic category cards + inline `分类 / 列表 / 网格` switching
- **Automatic folding of companion/subsidiary tools** into suite folder tiles
- **Chinese pinyin A–Z indexing** for List and Grid views

## Goals

- Split Start's idle (non-searching) content into two top-level tabs right below the search bar: **首页 (Home)** and **应用库 (Library)**.
- Keep **Home** focused on immediate everyday launchers: **已固定 (Pinned)** + **常用应用 (Frequently used)** + **最近使用 (Recent)**.
- Give **Library** three inline-switchable views (`分类` / `列表` / `网格`), defaulting to **分类 (App Library category cards)** across 8 curated categories + `其他`.
- Automatically fold Start Menu suites (≥2 shortcuts sharing a Windows Start Menu folder) and companion utilities (uninstallers, prompts, docs, helpers sharing an install directory) into **4-quadrant glass suite tiles** reusing Smooth U's existing `folder_icon` visual language.
- Use **in-panel drill-down** with breadcrumb navigation (`← 应用库 / 开发与终端 / Anaconda3`) and `Esc` step-back when opening a category or suite.
- Add **Chinese pinyin initial indexing** (`A`–`Z`) for both Simplified and Traditional Chinese app names using zero external crate dependencies.
- Keep global search (`typing anywhere in Start`) searching **every** app—including folded companion tools and hidden-from-home apps—with zero behavior regression.

## Non-Goals & Anti-Goals

- **No custom user-edited category overrides in v1**: automatic rule-based categorization is deterministic and offline; users can always pin any app (including suite members) to `已固定` or organize pinned folders manually.
- **No replacing `StartFolder` for Pinned folders**: user-created folders inside `已固定` keep their existing drag-to-group, rename, and `StartFolder` popup behavior untouched.
- **Anti-goal**: folding companion tools must never make a tool unlaunchable or unsearchable. Every member remains directly launchable inside its suite tile and directly findable via Start search.

## Approaches Considered

### Approach 1 (Chosen): Suite Folder Tiles + In-Panel Drill-Down
- Multi-shortcut Start Menu folders and companion tools sharing an install directory fold into a **4-quadrant glass suite tile** (matching existing pinned folder aesthetics).
- Opening a category card's overflow cluster (`⊞`) or a suite tile drills down **in-place** inside Start's body with a breadcrumb bar (`← 应用库 / 分类 / 套件`), stepping back cleanly on click or `Esc`.
- **Why chosen**: Avoids heuristic guesswork about which binary is the "primary" app in toolkits like `Anaconda` or `Windows Kits`, avoids tiny dual-hit-target badges on 92×92 tiles, scales cleanly to 20+ apps per category, and matches the 2-level drill-down pattern already used in Smooth U's Settings window.

### Approach 2 (Rejected): Primary App Tile with Corner Sub-Menu Badge + Centered Modal Popup
- Guess one primary app per suite, add a miniature corner badge to open a companion list, and open categories in a centered floating popup (`StartFolder`-style).
- **Why rejected**: Fragile primary-app heuristics for multi-tool suites, cramped hit targets inside 92×92 tiles, and cramped popup height for large categories.

## Detailed Design

### 1. Core Library Engine (`crates/core/src/library.rs`, `crates/core/src/applist.rs`, `crates/core/src/config.rs`)

#### Config (`crates/core/src/config.rs`)
- Extend `AppsAs`:
  ```rust
  AppsAs { Library, Grid, List }
  ```
  - Default in `SearchCfg::default()`: `AppsAs::Library`.
  - Serde remains `#[serde(rename_all = "kebab-case")]` (`"library"`, `"grid"`, `"list"`), preserving full backward compatibility for existing `config.toml` files that specify `"grid"` or `"list"`.
- `Bar.collapsed: [bool; 3]` slot semantics on Home:
  - `collapsed[0]`: `已固定` (Pinned)
  - `collapsed[1]`: `最近使用` (Recent)
  - `collapsed[2]`: `常用应用` (Frequently used)
- Note on app loading (`crates/shell/src/app.rs`): Load Windows Start Menu `app.folder` metadata whenever `cfg.search.folders` is `true` (previously gated on `apps_as == AppsAs::List`), because `AppsAs::Library` and `AppsAs::Grid` suite folding both consume `app.folder`.

#### Categories (`crates/core/src/library.rs`)
Define `AppCategory` in fixed display order:
1. `Dev` — `Development & terminal` (`开发与终端`)
2. `Ai` — `AI & productivity` (`AI 与效率`)
3. `Web` — `Browsers & web` (`浏览与网络`)
4. `Social` — `Social & chat` (`社交通讯`)
5. `Media` — `Media & entertainment` (`影音与娱乐`)
6. `Creative` — `Design & creative` (`图形与创作`)
7. `Games` — `Games` (`游戏`)
8. `System` — `System & utilities` (`系统与实用工具`)
9. `Other` — `Other` (`其他`)

Rule-based offline classification inspects `(id, name, folder, target_stem, place)` case-insensitively:
- `steam:` IDs or Steam/Epic/WeGame/Xbox/Riot/Battle.net/Minecraft/Genshin/etc. → `Games`
- Dev IDEs, terminals, SDKs, Git, Docker, Python/Anaconda/Node/Rust/Qt/Visual Studio/Windows Kits/JetBrains/VS Code/Cursor/Antigravity/Kettu/DB tools → `Dev`
- Browsers (Edge, Chrome, Firefox, Brave, Arc, Opera, Vivaldi), proxies/VPN/downloaders (Clash, Tailscale, WireGuard, Clash Verge, IDM, Motrix) → `Web`
- Chat & mail (WeChat/微信, QQ, TIM, DingTalk/钉钉, Feishu/飞书, Lark, WeCom/企业微信, Discord, Telegram, Slack, Teams, Outlook, Thunderbird) → `Social`
- Music/video/streaming (QQ Music/QQ音乐, NetEase/网易云音乐, Spotify, Apple Music, KuGou/酷狗, Soda/汽水, PotPlayer, VLC, mpv, Bilibili/哔哩哔哩, iQIYI, OBS/Douyu) → `Media`
- Design/audio/video creation (Photoshop, Illustrator, Premiere, After Effects, Lightroom, Figma, Blender, DaVinci, CapCut/剪映, GIMP, Inkscape, Audacity, Paint.NET, Canva) → `Creative`
- Office/notes/AI/files (Word, Excel, PowerPoint, OneNote, WPS, LibreOffice, Notion, Obsidian, Typora, Logseq, Arke, Everything, Listary, ChatGPT, Claude, DeepSeek, Doubao/豆包, Kimi) → `Ai`
- Windows built-ins, system/hardware tools (Settings, Control Panel, Task Manager, Registry, Device Manager, Calculator, Snipping Tool, Notepad, PowerToys, 7-Zip, WinRAR, Bandizip, CPU-Z, HWiNFO, GPU-Z, Driver/Printer utilities like Brother/HP/NVIDIA/AMD/Intel) → `System`
- Unmatched → `Other`

Empty categories are omitted from the Library grid.

#### Suite & Companion Folding (`crates/core/src/library.rs`)
Pure function `fold_suites(apps: &[AppRef], use_folders: bool) -> Vec<LibraryItem>`:
```rust
pub enum LibraryItem {
    App(usize), // index into input apps slice
    Suite {
        name: String,
        members: Vec<usize>, // sorted: primary/non-companion apps first, then alphabetical
    },
}
```
Two deterministic passes:
1. **Start Menu folder grouping** (when `use_folders == true`):
   - Group all apps with non-empty `folder` by normalized folder key (`key(folder)`).
   - Groups with `len >= 2` become `LibraryItem::Suite { name: clean_folder_name(folder), members }`.
   - `clean_folder_name` trims redundant architecture suffixes like ` (64-bit)` / ` (32-bit)` for cleaner labels while keeping identity stable.
2. **Same-directory companion absorption** (for remaining ungrouped apps):
   - Detect companion/auxiliary shortcuts by: `app.shared == true` (arg-passing wrappers like `cmd.exe`/`powershell.exe` prompts) OR name matching auxiliary keywords (`uninstall`, `卸载`, `help`, `帮助`, `manual`, `documentation`, `readme`, `release notes`, `license`, `assistant`, `linguist`, `designer`, `verifier`, `prompt`, `updater`, `repair`, `diagnostic`, `crash`).
   - If a companion app shares a non-system parent directory (`target` parent dir, excluding `%SystemRoot%`, `%SystemRoot%\System32`, `%SystemRoot%\SysWOW64`, `Program Files`, `Program Files (x86)`, `AppData\Local`) with one or more sibling apps, fold the sibling(s) + companion(s) into a `LibraryItem::Suite` named after the primary non-companion sibling (or common folder name if none).
   - Standalone ungrouped apps remain `LibraryItem::App(idx)`.
- Inside each `Suite`, members are ordered with non-companion apps first, then companion utilities alphabetically.
- Inside each `AppCategory` card, items are ranked by usage frequency/recency (using `ScreenTime::lately()` + `habits` frequency), breaking ties alphabetically — so the 3 direct-launch slots always surface the apps the user actually uses.

#### Chinese Pinyin Initial Indexing (`crates/platform/src/util.rs`, `crates/core/src/applist.rs`)
- Add `pub fn pinyin_initial(c: char) -> Option<char>` in `crates/platform/src/util.rs`:
  - Fast-path non-CJK (`!(('\u{4E00}'..='\u{9FFF}').contains(&c) || ('\u{3400}'..='\u{4DBF}').contains(&c))`) → `None`.
  - First map Traditional → Simplified via existing `simplify_chinese(&c.to_string())`.
  - Convert the Simplified char to CP936 (GBK/GB2312) via `WideCharToMultiByte(936, ...)` (Windows `Win32_Globalization`, already enabled in `Cargo.toml`).
  - If the resulting 2-byte GB2312 code `(hi, lo)` falls in Level-1 Hanzi (`0xB0A1..=0xD7F9`), binary-search the standard 23-entry GB2312 pinyin boundary table (`A`..`Z`, excluding `I`/`U`/`V`) to return `Some('A'..='Z')`. Otherwise return `None` (falls back to `…`).
- Extend `smooth_core::applist` with `letter_with(name: &str, cjk: impl Fn(char) -> Option<char>) -> (u8, char)` (and `rows_with` / `letters_with`), keeping existing `rows` / `letters` as thin wrappers passing `|_| None` so `smooth-core` stays 100% pure Rust and backward-compatible.
- Cache precomputed `pub initial: Option<char>` on `smooth_platform::apps::App` when apps are enumerated (so rendering/sorting does zero Win32 calls per frame!).

### 2. Start Navigation & State (`crates/shell/src/state.rs`, `crates/shell/src/acts.rs`, `crates/shell/src/input.rs`, `crates/shell/src/app.rs`)

Add runtime-only Start navigation state to `State`:
```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StartTab {
    #[default]
    Home,
    Library,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartDrill {
    Category(AppCategory),
    Suite {
        category: Option<AppCategory>,
        name: String,
    },
}
```
- Fields on `State`:
  - `pub start_tab: StartTab` (default `StartTab::Home`)
  - `pub start_drill: Option<StartDrill>` (default `None`)
- Reset behavior: When `What::Start` closes (in `App::close` / `App::open`), reset `start_tab = StartTab::Home` and `start_drill = None` so every fresh Start open lands cleanly on Home.
- New actions on `Act`:
  - `Act::StartTab(StartTab)` — switches between `Home` and `Library` (clears `start_drill` when switching tabs).
  - `Act::StartView(AppsAs)` — switches `cfg.search.apps_as` inline (`Library` / `List` / `Grid`), clears `start_drill`, triggers `jobs::apps` if `folders` metadata wasn't loaded yet.
  - `Act::StartDrill(Option<StartDrill>)` — drills into a category or suite, or navigates back via breadcrumb (`None` → Library root, `Some(Category(c))` → back from suite to its parent category).
- `Esc` navigation order in `input.rs` (when `What::Start` is active and no menu/Settings window intercepts):
  1. Non-empty search query → clear search query (returns to current tab/drill)
  2. Open `start_folder` (Pinned folder popup) → close folder (existing)
  3. `start_drill == Some(Suite { category: Some(c), .. })` → step back to `Some(Category(c))`
  4. `start_drill.is_some()` → step back to `None` (Library root)
  5. `start_tab == StartTab::Library` → step back to `StartTab::Home`
  6. Otherwise → close Start (existing)
- `views::key` (`crates/shell/src/views/mod.rs`):
  Include `(searching, st.start_tab, &st.start_drill, st.cfg.search.apps_as)` in `What::Start`'s page/content key so switching tabs, changing view modes, or drilling in/out resets scroll offset to top and runs Smooth U's crisp page transition animation.

### 3. UI Layout & Interaction (`crates/shell/src/views/start.rs`, `crates/shell/src/views/settings.rs`, `crates/shell/src/views/menu.rs`)

#### Top Bar (below Search input, height `34px`)
- Left: 2-segment pill switcher **`首页` | `应用库`** (hidden only if `!cfg.search.all_apps`, in which case Start stays on Home without the Library tab).
- Right (visible when `start_tab == StartTab::Library && start_drill.is_none()`):
  - Compact 3-way view selector **`分类` | `列表` | `网格`** (`Act::StartView`).
  - In `列表` or `网格` mode, show the `A–Z` jump button right beside it (opening `Menu::Letters`, now with pinyin-resolved `A`–`Z` letters!).
- When `start_drill.is_some()`:
  - The bar right below Search becomes the breadcrumb bar: **`← 应用库`** (or **`← 开发与终端`**) + current category/suite title + member count.

#### Curated Home (`StartTab::Home`)
1. **已固定 (`Pinned`)**: unchanged pin grid, drag-and-drop reorder/folder creation, `StartFolder` popup, right-click `Menu::StartApp` / `Menu::StartFolder`.
2. **常用应用 (`Frequently used`)**:
   - Up to `cols(st, false)` apps (5 / 6 / 8 depending on `StartSize`), sourced by ranking `st.apps` (not hidden, not already in `start_pins`) against `st.screen.lately()` + recent launch `habits` + currently open window owners.
   - Collapsible via header (`collapsed[2]`); omitted when 0 frequent apps are available.
   - Each tile launches on click (`Act::Launch`) and supports right-click `Menu::StartApp` (including `Pin to Start`).
3. **最近使用 (`Recent`)**: unchanged 2-column recent files section (`collapsed[1]`).
- Notice: Start's panel height stays crisp and predictable (`rest(st, ctx)` keeps the same width/max-height envelope as before so it never feels oversized or cramped).

#### App Library (`StartTab::Library`)
- **`AppsAs::Library` (分类 — default)**:
  - Responsive category card columns: `2` columns for `StartSize::Small`, `3` columns for `StartSize::Normal` and `StartSize::Large`.
  - Card geometry (e.g., `~194×196` on Normal, `10px` gap, `16px` glass card radius matching Smooth U's card style):
    - Top header (`32px`): Category name (left, 13px semibold) + item count (right, 11.5px faint). Clicking the header drills into `StartDrill::Category(cat)`.
    - Body (`2×2` grid of `~74×74` slots):
      - For items `0..3`: render icon + short 1-line name. Clicking a single `LibraryItem::App` **launches immediately**; clicking a `LibraryItem::Suite` drills into `StartDrill::Suite { category: Some(cat), name }`. Right-click on single apps opens `Menu::StartApp`.
      - For slot `3` (bottom-right):
        - If category has `== 4` items and item `3` is `LibraryItem::App`, render it directly as a 4th launchable app.
        - If category has `> 4` items (or item `3` is a `Suite` with additional items), render a **2×2 mini-icon cluster** (reusing `folder_icon`) showing up to 4 preview icons from items `3..`, with a subtle `+N` or label; clicking drills into `StartDrill::Category(cat)`.
- **`AppsAs::Grid` (网格)**:
  - Displays folded `LibraryItem`s (apps + suite 4-quadrant tiles) sorted by pinyin-aware `A–Z`.
  - Clicking an app launches it; clicking a suite drills into `StartDrill::Suite { category: None, name }`.
  - `A–Z` jump scrolls accurately to the row containing the first item under that letter.
- **`AppsAs::List` (列表)**:
  - Keeps existing alphabetical letter headers + expandable `Row::Folder` rows, upgraded to use pinyin-aware letter grouping so Chinese apps sort into `A`–`Z`!
- **Drill-Down View (`StartDrill::Category` / `StartDrill::Suite`)**:
  - `Category(cat)`: displays all `LibraryItem`s in `cat` as a `cols(st, false)`-column tile grid (apps launch directly; suites show 4-quadrant glass tiles and drill one level deeper into `Suite { category: Some(cat), name }`).
  - `Suite { name, .. }`: displays all member apps of that suite as a `cols(st, false)`-column tile grid, each directly launchable and right-clickable (`Menu::StartApp`, so users can pin any specific companion tool like `Anaconda Prompt` to Home!).

#### Settings & i18n (`crates/shell/src/views/settings.rs`, `crates/core/src/lang/*.txt`)
- In Settings → `开始和搜索`:
  - `Arrange all apps` picker offers 3 options: **`Library` (应用库 / 分类)**, **`Grid` (网格)**, **`List` (列表)**.
  - `Folders of the Windows menu` toggle is shown for **all** `AppsAs` modes (not only `List`), since `Library` and `Grid` now fold Start Menu folders too.
- Add all new translation keys across all 39 `crates/core/src/lang/*.txt` files (with idiomatic Simplified/Traditional Chinese in `zh-cn.txt` and `zh-tw.txt`, and English labels in other locales where needed to keep `i18n::tests::catalogs_are_whole` and `search::tests::everything_has_a_translation` 100% green).

- **Fixed panel geometry across tabs**: When `cfg.search.all_apps` is enabled, `start::rest(st, ctx)` keeps a steady height envelope across `Home`, `Library`, and drill-down views (using `StartSize`'s target height clamped to screen room) so switching `首页 ↔ 应用库` or drilling into a category never causes the Start panel frame to jump. When `!cfg.search.all_apps`, `rest()` shrinks cleanly to Home's content height as before.
- **Pin drag & letter jump scoping**: Pin drag-and-drop only activates on `StartTab::Home` (`start_drill.is_none()`). `start::letters(st)` computes scroll offsets starting from `y = 0.0` inside the `Library` body (for folded `AppsAs::Grid` and `AppsAs::List`).

## Calls Made (For User Review)

- **Default `apps_as` becomes `AppsAs::Library`**: Existing configs that explicitly saved `apps_as = "grid"` or `"list"` stay untouched, while default configs (and switching inline) get the new category cards right away.
- **Frequent apps exclude already-pinned apps**: So the Home tab never shows duplicate icons between `已固定` and `常用应用`.
- **Single-click launch on top 3 items in each category card**: Mirrors iOS/iPadOS App Library ergonomics (zero extra click for your top apps in every category), while the 4th slot / card title drills into the full category.
- **Opening Start always resets to `Home`**: Avoids leaving users stranded inside a deep suite drill-down next time they press `Win`.

## Verification Plan

- `smooth-core` unit tests:
  - `library.rs`: category rule accuracy (global + Chinese apps + `steam:` games), Start Menu folder suite folding, same-directory companion absorption, empty category omission, usage-priority ordering inside category cards.
  - `applist.rs`: `letter_with` / `rows_with` / `letters_with` with simulated CJK pinyin initials sorting Chinese apps into `A`–`Z`.
  - `config.rs`: `AppsAs::Library` default & serde roundtrip + backward-compatible `"grid"` / `"list"` parsing.
  - `i18n.rs`: `catalogs_are_whole` passing across all 39 locales.
- `smooth-platform` unit tests:
  - `util.rs`: `pinyin_initial` for Simplified Chinese (`微→W`, `剪→J`, `网→W`), Traditional Chinese (`網→W`, `騰→T`), ASCII (`None`), punctuation (`None`).
- `smooth-shell` unit tests:
  - `views/start.rs`: Home vs Library tab heights & sizing; `Frequent` excludes pinned & hidden apps; category card layout & direct-launch vs overflow drill-down; suite drill-down; pinyin-aware `letters()` jump positions in Grid & List.
  - `input.rs`: `Esc` step-back order (`Search → StartFolder → Suite → Category → Library → Home → Close`).
  - `search.rs`: `everything_has_a_translation` passes; folded companion tools remain 100% searchable.
- Full CI verification: `cargo fmt --all --check`, `RUSTFLAGS=-Dwarnings cargo clippy --workspace --all-targets --locked --keep-going`, `cargo test --workspace --locked`.
