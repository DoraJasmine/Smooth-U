//! Start and search are one panel: typing turns the first into the second.
use crate::state::*;
use crate::ui::*;
use smooth_core::applist::{self, Row};
use smooth_core::color::{rgb, Color};
use smooth_core::config::{AppsAs, StartAt, StartSize};
use smooth_core::i18n::tr;
use smooth_core::library::{self, AppCategory, AppRef, CategoryCard, LibraryItem};
use smooth_core::start::Tile;
use smooth_core::{rect, Rect};
use std::collections::{HashMap, HashSet};

const PAD: f32 = 18.0;
const TILE: f32 = 92.0;
const COLUMN: f32 = 604.0 / 6.0;
pub const ICON_SIZE: f32 = 40.0;
pub const FOLDER_RADIUS: f32 = 11.5;
const HEADER: f32 = 30.0;
const FOLDER_COLS: usize = 4;
pub const ROWS: usize = 7;
const ROW: f32 = 50.0;
/// The card next to the results: its picture, names and button, and a line for everything else that can be done.
const CARD: f32 = 198.0;
const LINE: f32 = 34.0;
/// What stands above the recent files and sections.
const HEADING: f32 = 34.0;
const FILE: f32 = 48.0;
/// All apps as a list: a letter, and an app or a folder.
const LETTER: f32 = 30.0;
const APP: f32 = 42.0;
const AZ: &str = "A–Z";
/// Top navigation / view switcher strip below the search bar.
const NAV_H: f32 = 34.0;
const NAV_GAP: f32 = 8.0;
/// App Library category card dimensions.
const CAT_CARD_H: f32 = 196.0;
const CAT_GAP: f32 = 10.0;

/// How many apps are next to each other, how many rows of pins there are before one has to scroll, and how many rows of library/apps.
fn shape(st: &State) -> (usize, usize, f32) {
    match st.cfg.search.start_size {
        StartSize::Small => (5, 2, 1.8),
        StartSize::Normal => (6, 3, 2.2),
        StartSize::Large => (8, 4, 2.6),
    }
}
fn category_cols(st: &State) -> usize {
    match st.cfg.search.start_size {
        StartSize::Small => 2,
        StartSize::Normal | StartSize::Large => 3,
    }
}
/// How many pins are next to each other, in Start itself and in a folder.
pub fn cols(st: &State, folder: bool) -> usize {
    if folder {
        FOLDER_COLS
    } else {
        shape(st).0
    }
}
/// The apps eligible for the App Library and All Apps views.
fn listed(st: &State) -> Vec<&smooth_platform::apps::App> {
    let s = &st.cfg.search;
    st.apps.iter().filter(|a| s.all_apps && !s.hidden.contains(&a.id)).collect()
}
fn app_refs<'a>(apps: &[&'a smooth_platform::apps::App]) -> Vec<AppRef<'a>> {
    apps.iter().map(|a| AppRef { id: &a.id, name: &a.name, target: &a.target, place: &a.place, folder: &a.folder, shared: a.shared, initial: a.initial }).collect()
}
fn cjk_initial(c: char) -> Option<char> {
    smooth_platform::util::pinyin_initial(c)
}
/// Ranks installed app IDs by recent/frequent usage (lower = higher priority).
fn usage_rank<'a>(st: &'a State, apps: &[&'a smooth_platform::apps::App]) -> HashMap<&'a str, usize> {
    let mut rank: HashMap<&'a str, usize> = HashMap::new();
    let mut next = 0usize;
    let mut add = |id: &'a str| {
        rank.entry(id).or_insert_with(|| {
            let r = next;
            next += 1;
            r
        });
    };
    let by_id: HashMap<&str, &'a str> = apps.iter().map(|a| (a.id.as_str(), a.id.as_str())).collect();
    let by_name: HashMap<String, &'a str> = apps.iter().map(|a| (a.name.to_lowercase(), a.id.as_str())).collect();
    for id in st.closed.iter() {
        if let Some(&known) = by_id.get(id.as_str()) {
            add(known);
        }
    }
    for name in st.screen.lately() {
        if let Some(&known) = by_id.get(name).or_else(|| by_name.get(&name.to_lowercase())) {
            add(known);
        }
    }
    for w in &st.wins {
        if let Some(owner) = st.owner.get(&w.hwnd) {
            if let Some(&known) = by_id.get(owner.as_str()) {
                add(known);
            }
        }
    }
    rank
}
/// Frequently used apps shown on the curated Home tab (excluding apps already pinned in Start).
fn frequent_apps(st: &State) -> Vec<&smooth_platform::apps::App> {
    let all = listed(st);
    if all.is_empty() {
        return vec![];
    }
    let rank = usage_rank(st, &all);
    if rank.is_empty() {
        return vec![];
    }
    let pins = st.start_pins();
    let mut pinned: HashSet<&str> = HashSet::new();
    for p in &pins.0 {
        match p {
            smooth_core::start::Pin::App(id) => {
                pinned.insert(id.as_str());
            }
            smooth_core::start::Pin::Folder(f) => {
                for id in &f.apps {
                    pinned.insert(id.as_str());
                }
            }
        }
    }
    let mut picked: Vec<(&smooth_platform::apps::App, usize)> = all.into_iter().filter(|a| !pinned.contains(a.id.as_str())).filter_map(|a| rank.get(a.id.as_str()).map(|&r| (a, r))).collect();
    picked.sort_by_key(|&(_, r)| r);
    picked.truncate(cols(st, false));
    picked.into_iter().map(|(a, _)| a).collect()
}
/// Folded items (standalone apps + companion-tool suites) for the Library Grid and suite drill-down.
/// Always folds Start Menu suites in Library/Grid so upgrading configs (`folders = false` from v0.7.0) still fold companion suites.
fn folded_items(all: &[&smooth_platform::apps::App]) -> Vec<LibraryItem> {
    let refs = app_refs(all);
    library::fold_suites_with(&refs, true, cjk_initial)
}
/// Populated App Library category cards, ranked by usage.
fn library_cards(st: &State, all: &[&smooth_platform::apps::App]) -> Vec<CategoryCard> {
    let refs = app_refs(all);
    let rank = usage_rank(st, all);
    library::build_library_with(&refs, true, &rank, cjk_initial)
}
/// All apps as a pinyin-sorted list with suites/companion tools folded into expandable folder rows.
fn rows(st: &State) -> Vec<Row> {
    let all = listed(st);
    let refs = app_refs(&all);
    let items = folded_items(&all);
    let (mut out, mut last) = (vec![], None);
    for item in items {
        let label = item.label(&refs);
        let l = applist::letter_with(label, cjk_initial).1;
        if last != Some(l) {
            last = Some(l);
            out.push(Row::Letter(l));
        }
        match item {
            LibraryItem::App(at) => out.push(Row::App { at, inside: false }),
            LibraryItem::Suite { name, members, .. } => {
                let open = st.open_folders.contains(&name);
                out.push(Row::Folder { name, count: members.len(), open });
                if open {
                    out.extend(members.into_iter().map(|at| Row::App { at, inside: true }));
                }
            }
        }
    }
    out
}
fn row_height(r: &Row) -> f32 {
    if matches!(r, Row::Letter(_)) {
        LETTER
    } else {
        APP
    }
}
/// The letters all apps begin with, and their scroll `y` offset inside the Library body.
pub fn letters(st: &State) -> Vec<(char, f32)> {
    let mut y = 0.0;
    match st.cfg.search.apps_as {
        AppsAs::Library => vec![],
        AppsAs::Grid => {
            let all = listed(st);
            let refs = app_refs(&all);
            let items = library::fold_suites_with(&refs, true, cjk_initial);
            let c = cols(st, false);
            let mut out: Vec<(char, f32)> = vec![];
            for (i, item) in items.iter().enumerate() {
                let l = applist::letter_with(item.label(&refs), cjk_initial).1;
                if !out.iter().any(|o| o.0 == l) {
                    out.push((l, (i / c) as f32 * TILE));
                }
            }
            out
        }
        AppsAs::List => {
            let mut out = vec![];
            for r in rows(st) {
                if let Row::Letter(l) = r {
                    out.push((l, y));
                }
                y += row_height(&r);
            }
            out
        }
    }
}
fn searching(st: &State) -> bool {
    !st.query(Field::Search).trim().is_empty()
}
pub fn has_nav(st: &State) -> bool {
    st.cfg.search.all_apps && !listed(st).is_empty()
}

/// Keeps `start_tab` and `start_drill` valid after apps are hidden, uninstalled, or reloaded.
pub fn reconcile(st: &mut State) {
    if !has_nav(st) {
        st.start_tab = StartTab::Home;
        st.start_drill = None;
        return;
    }
    let all = listed(st);
    let Some(drill) = st.start_drill.clone() else { return };
    match drill {
        StartDrill::Suite { category, id, .. } => {
            let exists = folded_items(&all).iter().any(|it| matches!(it, LibraryItem::Suite { id: sid, .. } if *sid == id));
            if !exists {
                st.start_drill = category.filter(|cat| library_cards(st, &all).iter().any(|c| c.category == *cat)).map(StartDrill::Category);
            }
        }
        StartDrill::Category(cat) => {
            if !library_cards(st, &all).iter().any(|c| c.category == cat) {
                st.start_drill = None;
            }
        }
    }
}

/// Of the pins with their heading, up to that many rows of them.
fn pins_height(st: &State, most: usize) -> f32 {
    if !st.cfg.search.pinned {
        return 0.0;
    }
    if st.cfg.bar.collapsed[0] {
        return HEADER;
    }
    let count = st.cfg.bar.start_pins.as_ref().map_or_else(|| st.pins().len(), |p| p.0.len());
    HEADER + count.div_ceil(cols(st, false)).clamp(1, most) as f32 * TILE
}
fn frequent_height(st: &State) -> f32 {
    if frequent_apps(st).is_empty() {
        return 0.0;
    }
    if st.cfg.bar.collapsed[2] {
        return HEADING;
    }
    HEADING + TILE
}
fn files_height(st: &State) -> f32 {
    match recent(st) {
        0 => 0.0,
        _ if st.cfg.bar.collapsed[1] => HEADING,
        n => HEADING + n.div_ceil(2) as f32 * FILE,
    }
}
fn home_content_height(st: &State) -> f32 {
    pins_height(st, usize::MAX) + frequent_height(st) + files_height(st)
}
fn library_content_height(st: &State) -> f32 {
    let all = listed(st);
    if all.is_empty() {
        return 0.0;
    }
    if let Some(drill) = &st.start_drill {
        let count = match drill {
            StartDrill::Category(cat) => library_cards(st, &all).into_iter().find(|c| c.category == *cat).map_or(0, |c| c.items.len()),
            StartDrill::Suite { id, .. } => folded_items(&all)
                .into_iter()
                .find_map(|item| match item {
                    LibraryItem::Suite { id: sid, members, .. } if sid == *id => Some(members.len()),
                    _ => None,
                })
                .unwrap_or(0),
        };
        return (count.div_ceil(cols(st, false)).max(1)) as f32 * TILE;
    }
    match st.cfg.search.apps_as {
        AppsAs::Library => {
            let cards = library_cards(st, &all);
            let rows = cards.len().div_ceil(category_cols(st));
            if rows == 0 {
                0.0
            } else {
                rows as f32 * CAT_CARD_H + (rows.saturating_sub(1)) as f32 * CAT_GAP + 8.0
            }
        }
        AppsAs::Grid => folded_items(&all).len().div_ceil(cols(st, false)) as f32 * TILE,
        AppsAs::List => rows(st).iter().map(row_height).sum::<f32>(),
    }
}
fn list_height(st: &State) -> f32 {
    if st.start_tab == StartTab::Library && has_nav(st) {
        library_content_height(st)
    } else {
        home_content_height(st)
    }
}
/// Steady visible height envelope across Home, Library, and drill-down when the App Library is enabled.
fn shown_height(st: &State) -> f32 {
    let (_, pins, lib_rows) = shape(st);
    let [_, files_closed, freq_closed] = st.cfg.bar.collapsed;
    let alone = (files_closed || recent(st) == 0) && (freq_closed || frequent_apps(st).is_empty()) && !has_nav(st);
    let home = pins_height(st, if alone { pins + 2 } else { pins }) + frequent_height(st) + files_height(st);
    if !has_nav(st) {
        return home;
    }
    let steady = lib_rows * CAT_CARD_H + CAT_GAP;
    home.max(steady)
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if searching(st) {
        let list = (st.results.len().min(ROWS) as f32 * ROW).max(CARD + 3.0 * LINE);
        // Enough for any of them, so that it stays as it is while going through the list.
        let list = st.results.iter().take(ROWS).map(|h| CARD + h.more.len() as f32 * LINE).fold(list, f32::max);
        return (800.0f32.min(ctx.w - 24.0), PAD + 48.0 + 12.0 + list + 12.0 + 20.0 + PAD);
    }
    rest(st, ctx)
}
/// While nothing is looked for.
fn rest(st: &State, ctx: Ctx) -> (f32, f32) {
    let w = 2.0 * PAD + shape(st).0 as f32 * COLUMN;
    let nav = if has_nav(st) { NAV_H + NAV_GAP } else { 0.0 };
    // In the middle of the screen it leaves the bar alone.
    let room = ctx.h - if st.cfg.search.start_at == StartAt::Middle { (2.0 * crate::layout::strip(st)).max(120.0) } else { 24.0 };
    (w.min(ctx.w - 24.0), (PAD + 48.0 + 10.0 + nav + shown_height(st) + 10.0 + 40.0 + PAD).min(room))
}
/// Where it is in the middle of the screen. The field stays where it is when typing turns Start into search.
pub fn middle(st: &State, ctx: Ctx, s: (f32, f32)) -> Rect {
    let (m, top) = (crate::layout::middle(ctx, s), crate::layout::middle(ctx, rest(st, ctx)).y);
    rect(m.x, top.min(ctx.h - s.1 - 12.0).max(12.0), s.0, s.1)
}

fn draw_nav_bar(ui: &mut Ui, mut bar: Rect) {
    let (st, c) = (ui.st, ui.c);
    if let Some(drill) = &st.start_drill {
        let (back_label, back_to, title) = match drill {
            StartDrill::Category(cat) => (tr("Library"), None, tr(cat.key()).to_string()),
            StartDrill::Suite { category: Some(cat), name, .. } => (tr(cat.key()), Some(StartDrill::Category(*cat)), name.clone()),
            StartDrill::Suite { category: None, name, .. } => (tr("Library"), None, name.clone()),
        };
        let bw = (ui.p.measure(back_label, 12.5, 600) + 34.0).clamp(76.0, 180.0);
        let back = bar.cut_left(bw).center(bw, 28.0);
        ui.button(back, Some(g::LEFT), back_label, Kind::Normal, Act::StartDrill(back_to));
        bar.cut_left(10.0);
        ui.text(&title, bar, 14.0, 600, c.text);
        return;
    }

    // Left: primary [ Home | Library ] segmented switcher.
    let home_w = ui.p.measure(tr("Home"), 12.5, 600) + 28.0;
    let lib_w = ui.p.measure(tr("Library"), 12.5, 600) + 28.0;
    let seg_w = (home_w.max(lib_w) * 2.0 + 6.0).min(bar.w * 0.48);
    let left = bar.cut_left(seg_w).center(seg_w, 30.0);
    ui.segments(
        left,
        &[(tr("Home").to_string(), st.start_tab == StartTab::Home, Act::StartTab(StartTab::Home)), (tr("Library").to_string(), st.start_tab == StartTab::Library, Act::StartTab(StartTab::Library))],
    );

    if st.start_tab != StartTab::Library {
        return;
    }

    // Right: optional A–Z jump button (for Grid & List) + [ Categories | List | Grid ] switcher.
    if st.cfg.search.apps_as != AppsAs::Library {
        let az_w = ui.p.measure(AZ, 12.0, 600) + 18.0;
        let az = bar.cut_right(az_w).center(az_w, 28.0);
        ui.plate(az, 9.0, c.card);
        ui.spot(az, tr("Go to a letter"), 9.0, Act::Open(What::Menu(Menu::Letters))).tip = Some(tr("Go to a letter").into());
        ui.center(AZ, az, 12.0, 600, c.text);
        bar.cut_right(6.0);
    }
    let labels = [(tr("Categories"), AppsAs::Library), (tr("List"), AppsAs::List), (tr("Grid"), AppsAs::Grid)];
    let each = labels.iter().map(|(l, _)| ui.p.measure(l, 12.0, 600) + 20.0).fold(0.0f32, f32::max);
    let vw = (each * 3.0 + 8.0).min(bar.w);
    let right = bar.cut_right(vw).center(vw, 30.0);
    let segs: Vec<(String, bool, Act)> = labels.into_iter().map(|(l, v)| (l.to_string(), st.cfg.search.apps_as == v, Act::StartView(v))).collect();
    ui.segments(right, &segs);
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    ui.field(a.cut_top(48.0), Field::Search, tr("Search apps, files and the web"), Some(g::SEARCH), 15.0);
    a.cut_top(10.0);
    if searching(st) {
        return results(ui, a);
    }
    if has_nav(st) {
        let nav = a.cut_top(NAV_H);
        draw_nav_bar(ui, nav);
        a.cut_top(NAV_GAP);
    }
    let mut foot = a.cut_bottom(40.0);
    a.cut_bottom(10.0);
    ui.out.body = Some((a, list_height(st)));

    // From the right. The first one behind a menu, so that no single click turns the computer off.
    let mut buttons =
        vec![(g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))), (g::LOCK, tr("Lock"), Act::Session(Session::Lock)), (g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into()))];
    if st.cfg.search.places {
        // By the names Windows has for them, wherever they are.
        buttons.extend(
            [(g::PICTURE, tr("Pictures"), "shell:My Pictures"), (g::DOWNLOAD, tr("Downloads"), "shell:Downloads"), (g::FILE, tr("Documents"), "shell:Personal")]
                .map(|(gl, l, at)| (gl, l, Act::Url(at.into()))),
        );
    }
    let me = foot.cut_left((foot.w - 40.0 * buttons.len() as f32).min(260.0));
    let pic = rect(me.x, me.cy() - 15.0, 30.0, 30.0);
    let name = Some(st.cfg.general.name.trim()).filter(|n| !n.is_empty()).unwrap_or(&st.user);
    match st.user_picture.as_ref().and_then(|p| st.icon(p)) {
        Some(b) => ui.p.image(&b, pic, 15.0, 1.0),
        None => {
            ui.p.fill(pic, 15.0, c.accent);
            let initial: String = name.chars().next().unwrap_or('S').to_uppercase().collect();
            ui.center(&initial, pic, 13.5, 600, c.on_accent);
        }
    }
    ui.text(name, rect(pic.right() + 10.0, me.y, me.w - 40.0, me.h), 13.0, 600, c.text);
    ui.spot(me.inset(-4.0, 1.0), tr("Account settings"), 16.0, Act::Url("ms-settings:yourinfo".into()));
    for (gl, l, act) in buttons {
        let b = foot.cut_right(40.0);
        ui.icon_button(b.center(36.0, 36.0), gl, l, act).tip = Some(l.into());
    }
}
fn recent(st: &State) -> usize {
    if st.cfg.search.recent {
        st.recent.len().min(6)
    } else {
        0
    }
}

fn app_icon(ui: &Ui, r: Rect, id: &str) {
    ui.picture(&IconRef::App(id.into()), r);
}

/// Centre incomplete rows and let a single row use slightly larger icons.
fn miniature(r: Rect, count: usize, i: usize) -> Rect {
    let size = if count <= 2 { 16.0 } else { 14.0 };
    let x = match (count, i) {
        (1, _) | (3, 2) => 0.0,
        (_, 0 | 2) => -8.0,
        _ => 8.0,
    };
    let y = if count <= 2 {
        0.0
    } else if i < 2 {
        -8.0
    } else {
        8.0
    };
    r.center(size, size).offset(x, y)
}

fn folder_icon<'a>(ui: &Ui, r: Rect, apps: impl Iterator<Item = &'a str> + Clone) {
    if !ui.p.sees(r.inset(-4.0, -4.0)) {
        return;
    }
    if ui.c.edge.is_some() {
        ui.plate(r, FOLDER_RADIUS, ui.c.card);
    }
    let (shadow, top, bottom, rim) = if ui.c.edge.is_some() {
        (0.0, Color::WHITE.alpha(0.0), Color::WHITE.alpha(0.0), 0.0)
    } else if ui.c.dark {
        (0.24, Color::WHITE.alpha(0.33), rgb(0xb9c9ec).alpha(0.18), 0.26)
    } else {
        (0.115, Color::WHITE.alpha(0.90), rgb(0xfafcff).alpha(0.46), 0.84)
    };
    for i in (0..5).rev() {
        let spread = i as f32 * 0.42;
        let shade = rgb(0x02091b).alpha(shadow * (5 - i) as f32 / 15.0);
        ui.p.fill(r.inset(-spread, -spread).offset(0.0, 1.35), FOLDER_RADIUS + spread, shade);
    }
    ui.p.fill_gradient(r, FOLDER_RADIUS, &[(0.0, top), (1.0, bottom)], false);
    ui.p.stroke(r, FOLDER_RADIUS, 0.9, Color::WHITE.alpha(rim));
    ui.p.stroke(r.inset(1.0, 1.0), FOLDER_RADIUS - 1.0, 0.5, Color::WHITE.alpha(0.08));
    let preview = apps.take(4);
    let count = preview.clone().count();
    for (i, id) in preview.enumerate() {
        app_icon(ui, miniature(r, count, i), id);
    }
}

pub fn drag_icon(ui: &Ui, tile: &Tile) {
    let r = ui.p.area().center(ICON_SIZE, ICON_SIZE);
    match tile {
        Tile::App(id) => app_icon(ui, r, id),
        Tile::Folder(id) => {
            if let Some(f) = ui.st.cfg.bar.start_pins.as_ref().and_then(|p| p.folder(*id)) {
                folder_icon(ui, r, f.apps.iter().map(String::as_str));
            }
        }
    }
}

pub fn folder_size(st: &State, ctx: Ctx) -> (f32, f32) {
    let count = st.start_folder().map_or(0, |f| f.apps.len());
    let rows = count.div_ceil(FOLDER_COLS).clamp(1, 3);
    let height = 80.0 + TILE * rows as f32;
    (436.0, height.min(size(st, ctx).1 - 32.0))
}

pub fn folder(ui: &mut Ui) {
    let Some(f) = ui.st.start_folder() else { return };
    let mut a = ui.p.area().inset(PAD, PAD);
    let header = a.cut_top(38.0);
    if ui.st.field == Some(Field::FolderName) {
        ui.field(header.inset(24.0, 0.0), Field::FolderName, tr("Folder name"), None, 16.0);
    } else {
        let width = (ui.p.measure(&f.name, 16.0, 600) + 32.0).clamp(72.0, header.w);
        let title = header.center(width, header.h);
        let s = ui.spot(title, &f.name, 12.0, Act::EditFolder(f.id));
        s.tip = Some(tr("Rename").into());
        ui.center(&f.name, title.inset(8.0, 0.0), 16.0, 600, ui.c.text);
    }
    a.cut_top(6.0);
    ui.out.body = Some((a, TILE * f.apps.len().div_ceil(FOLDER_COLS).max(1) as f32));
}

pub fn folder_body(ui: &mut Ui) {
    let Some(f) = ui.st.start_folder() else { return };
    let mut a = ui.p.area();
    grid(ui, &mut a, Some(f.id));
}

/// The icon inside the shortcut's clickable area, also the origin of a folder opening.
pub fn tile_icon(spot: Rect) -> Rect {
    rect(spot.cx() - ICON_SIZE / 2.0, spot.y + 12.0, ICON_SIZE, ICON_SIZE)
}

fn tile_name(ui: &Ui, r: Rect, name: &str) {
    ui.center(name, rect(r.x + 5.0, r.bottom() - 31.0, r.w - 10.0, 20.0), 12.0, 400, ui.c.text);
}

/// Draw both the static tiles and their individual layers during a drag.
pub fn paint_tile(ui: &Ui, r: Rect, tile: &Tile, group: Option<&str>) {
    let q = r.inset(4.0, 3.0);
    let icon = tile_icon(q);
    let pins = ui.st.cfg.bar.start_pins.as_ref();
    match (tile, group) {
        (Tile::App(id), None) => {
            app_icon(ui, icon, id);
            tile_name(ui, r, &ui.st.app_name(id));
        }
        (Tile::App(id), Some(held)) => {
            folder_icon(ui, icon, [id.as_str(), held].into_iter());
            let base = tr("New folder");
            let name = pins.map_or_else(|| base.to_owned(), |p| p.folder_name(base));
            tile_name(ui, r, &name);
        }
        (Tile::Folder(id), _) => {
            let Some(f) = pins.and_then(|p| p.folder(*id)) else { return };
            folder_icon(ui, icon, f.apps.iter().map(String::as_str).chain(group));
            tile_name(ui, r, &f.name);
        }
    }
    if group.is_some() {
        ui.p.stroke(q.inset(1.0, 1.0), 15.0, 2.0, ui.c.accent);
    }
}

fn grid(ui: &mut Ui, a: &mut Rect, folder: Option<u32>) {
    let st = ui.st;
    let cols = cols(st, folder.is_some());
    let drag = st.pin_drag.as_ref().filter(|d| d.folder == folder);
    let tiles = st.start_pins().tiles(folder).unwrap_or_default();
    if tiles.is_empty() && folder.is_none() {
        ui.text(tr("Right-click an app to pin it here"), a.cut_top(TILE).inset(6.0, 0.0), 13.0, 400, ui.c.faint);
    }
    for row in tiles.chunks(cols) {
        for (i, r) in a.cut_top(TILE).columns(cols, 0.0).into_iter().enumerate() {
            ui.out.pin_cells.push(r);
            let Some(tile) = row.get(i) else { continue };
            if drag.is_some() {
                continue;
            }
            let q = r.inset(4.0, 3.0);
            let act = Act::StartTile(tile.clone());
            match tile {
                Tile::App(id) => {
                    ui.spot(q, &st.app_name(id), 16.0, act).alt = Act::Open(What::Menu(Menu::StartApp(id.clone())));
                }
                Tile::Folder(id) => {
                    let Some(f) = st.cfg.bar.start_pins.as_ref().and_then(|p| p.folder(*id)) else { continue };
                    let s = ui.spot(q, &f.name, 16.0, act);
                    s.alt = Act::Open(What::Menu(Menu::StartFolder(*id)));
                    s.detail = tr("Folder").into();
                    s.tip = Some(f.name.clone());
                }
            }
            paint_tile(ui, r, tile, None);
        }
    }
    if let Some(d) = drag {
        if let Some(r) = ui.out.pin_cells.get(d.gap).filter(|_| d.target == smooth_core::start::Target::Insert) {
            ui.chosen(r.inset(5.0, 4.0), 16.0, 0.13);
        }
    }
}

fn header(ui: &mut Ui, mut r: Rect, n: usize, title: &str) -> bool {
    r = r.inset(2., 2.);
    let closed = ui.st.cfg.bar.collapsed[n];
    let action = if closed { tr("Expand") } else { tr("Collapse") };
    let s = ui.spot(r, &format!("{title} · {action}"), 10.0, Act::Fold(n));
    s.tip = Some(action.into());
    let button = r.cut_right(30.0).center(26.0, 26.0);
    ui.p.fill(button, 10.0, ui.c.card);
    ui.p.icon(if closed { g::RIGHT } else { g::DOWN }, button, 11.0, ui.c.text);
    r.cut_left(4.0);
    ui.text(title, r.cut_left(160.0), 13.0, 600, ui.c.text);
    !closed
}

fn draw_library_item_tile(ui: &mut Ui, r: Rect, all: &[&smooth_platform::apps::App], item: &LibraryItem, parent_cat: Option<AppCategory>) {
    let q = r.inset(4.0, 3.0);
    match item {
        LibraryItem::App(i) => {
            let app = all[*i];
            ui.spot(q, &app.name, 16.0, Act::Launch(app.id.clone())).alt = Act::Open(What::Menu(Menu::StartApp(app.id.clone())));
            app_icon(ui, tile_icon(q), &app.id);
            tile_name(ui, r, &app.name);
        }
        LibraryItem::Suite { id, name, members } => {
            let s = ui.spot(q, name, 16.0, Act::StartDrill(Some(StartDrill::Suite { category: parent_cat, id: id.clone(), name: name.clone() })));
            s.detail = format!("{} · {}", tr("Suite"), members.len());
            s.tip = Some(name.clone());
            folder_icon(ui, tile_icon(q), members.iter().map(|&i| all[i].id.as_str()));
            tile_name(ui, r, name);
        }
    }
}

fn draw_category_card(ui: &mut Ui, card_r: Rect, all: &[&smooth_platform::apps::App], card: &CategoryCard) {
    // Always register every spot regardless of strip culling, because `surface.rs` keeps the spots from the last painted strip.
    let visible = ui.p.sees(card_r.inset(-4.0, -4.0));
    let c = ui.c;
    if visible {
        ui.group_card(card_r, 16.0);
    }
    let mut inner = card_r.inset(10.0, 8.0);
    let head = inner.cut_top(26.0);
    let title = tr(card.category.key());
    let s = ui.spot(head.inset(-4.0, -2.0), title, 10.0, Act::StartDrill(Some(StartDrill::Category(card.category))));
    s.detail = card.items.len().to_string();
    if visible {
        let count_w = ui.p.measure(&card.items.len().to_string(), 11.5, 400) + 8.0;
        let mut hr = head;
        ui.right(&card.items.len().to_string(), hr.cut_right(count_w), 11.5, 400, c.faint);
        ui.text(title, hr, 13.0, 600, c.text);
    }

    inner.cut_top(4.0);
    let row_h = inner.h / 2.0;
    let top_row = inner.cut_top(row_h).columns(2, 4.0);
    let bot_row = inner.columns(2, 4.0);
    let slots = [top_row[0], top_row[1], bot_row[0], bot_row[1]];

    let draw_slot = |ui: &mut Ui, slot: Rect, item: &LibraryItem| {
        let q = slot.inset(2.0, 2.0);
        let icon = rect(q.cx() - 18.0, q.y + 6.0, 36.0, 36.0);
        let label_r = rect(q.x + 2.0, q.bottom() - 22.0, q.w - 4.0, 18.0);
        match item {
            LibraryItem::App(i) => {
                let app = all[*i];
                ui.spot(q, &app.name, 12.0, Act::Launch(app.id.clone())).alt = Act::Open(What::Menu(Menu::StartApp(app.id.clone())));
                if visible {
                    app_icon(ui, icon, &app.id);
                    ui.center(&app.name, label_r, 11.0, 400, c.text);
                }
            }
            LibraryItem::Suite { id, name, members } => {
                let s = ui.spot(q, name, 12.0, Act::StartDrill(Some(StartDrill::Suite { category: Some(card.category), id: id.clone(), name: name.clone() })));
                s.detail = format!("{} · {}", tr("Suite"), members.len());
                if visible {
                    folder_icon(ui, icon, members.iter().map(|&i| all[i].id.as_str()));
                    ui.center(name, label_r, 11.0, 400, c.text);
                }
            }
        }
    };

    for (idx, item) in card.items.iter().take(3).enumerate() {
        draw_slot(ui, slots[idx], item);
    }
    if card.items.len() == 4 {
        draw_slot(ui, slots[3], &card.items[3]);
    } else if card.items.len() > 4 {
        let slot = slots[3];
        let q = slot.inset(2.0, 2.0);
        let icon = rect(q.cx() - 18.0, q.y + 6.0, 36.0, 36.0);
        let label_r = rect(q.x + 2.0, q.bottom() - 22.0, q.w - 4.0, 18.0);
        let more = format!("+{}", card.items.len() - 3);
        let s = ui.spot(q, title, 12.0, Act::StartDrill(Some(StartDrill::Category(card.category))));
        s.detail = more.clone();
        if visible {
            folder_icon(ui, icon, card.items[3..].iter().map(|it| all[it.first_index()].id.as_str()));
            ui.center(&more, label_r, 11.0, 600, c.dim);
        }
    }
}

fn draw_library(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let all = listed(st);
    if all.is_empty() {
        return;
    }
    if let Some(drill) = &st.start_drill {
        let cols = cols(st, false);
        match drill {
            StartDrill::Category(cat) => {
                let Some(card) = library_cards(st, &all).into_iter().find(|c| c.category == *cat) else {
                    ui.empty(a, g::APPS, tr("Nothing found"), tr(cat.key()));
                    return;
                };
                for row in card.items.chunks(cols) {
                    for (item, r) in row.iter().zip(a.cut_top(TILE).columns(cols, 0.0)) {
                        draw_library_item_tile(ui, r, &all, item, Some(*cat));
                    }
                }
            }
            StartDrill::Suite { id, name, .. } => {
                let members = folded_items(&all).into_iter().find_map(|item| match item {
                    LibraryItem::Suite { id: sid, members, .. } if sid == *id => Some(members),
                    _ => None,
                });
                let Some(members) = members else {
                    ui.empty(a, g::FOLDER, tr("Nothing found"), name);
                    return;
                };
                for row in members.chunks(cols) {
                    for (&idx, r) in row.iter().zip(a.cut_top(TILE).columns(cols, 0.0)) {
                        let app = all[idx];
                        let q = r.inset(4.0, 3.0);
                        ui.spot(q, &app.name, 16.0, Act::Launch(app.id.clone())).alt = Act::Open(What::Menu(Menu::StartApp(app.id.clone())));
                        app_icon(ui, tile_icon(q), &app.id);
                        tile_name(ui, r, &app.name);
                    }
                }
            }
        }
        return;
    }

    match st.cfg.search.apps_as {
        AppsAs::Library => {
            let cards = library_cards(st, &all);
            let ncols = category_cols(st);
            for (ri, row) in cards.chunks(ncols).enumerate() {
                if ri > 0 {
                    a.cut_top(CAT_GAP);
                }
                for (card, r) in row.iter().zip(a.cut_top(CAT_CARD_H).columns(ncols, CAT_GAP)) {
                    draw_category_card(ui, r, &all, card);
                }
            }
        }
        AppsAs::List => list(ui, a),
        AppsAs::Grid => {
            let items = folded_items(&all);
            let cols = cols(st, false);
            for row in items.chunks(cols) {
                for (item, r) in row.iter().zip(a.cut_top(TILE).columns(cols, 0.0)) {
                    draw_library_item_tile(ui, r, &all, item, None);
                }
            }
        }
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    if st.start_tab == StartTab::Library && has_nav(st) {
        return draw_library(ui, a);
    }

    if st.cfg.search.pinned && header(ui, a.cut_top(HEADER), 0, tr("Pinned")) {
        grid(ui, &mut a, None);
    }
    let freq = frequent_apps(st);
    if !freq.is_empty() && header(ui, a.cut_top(HEADING), 2, tr("Frequently used")) {
        let cols = cols(st, false);
        for (app, r) in freq.iter().zip(a.cut_top(TILE).columns(cols, 0.0)) {
            let q = r.inset(4.0, 3.0);
            ui.spot(q, &app.name, 16.0, Act::Launch(app.id.clone())).alt = Act::Open(What::Menu(Menu::StartApp(app.id.clone())));
            app_icon(ui, tile_icon(q), &app.id);
            tile_name(ui, r, &app.name);
        }
    }
    if recent(st) > 0 && header(ui, a.cut_top(HEADING), 1, tr("Recent")) {
        for row in st.recent[..recent(st)].chunks(2) {
            for ((name, path), mut r) in row.iter().zip(a.cut_top(FILE).columns(2, 6.0)) {
                r = r.inset(2.0, 2.0);
                ui.spot(r, name, 12.0, Act::Url(path.clone())).alt = Act::Open(What::Menu(Menu::File(path.clone())));
                r.cut_left(8.0);
                ui.picture(&IconRef::File(path.clone()), r.cut_left(28.0).center(26.0, 26.0));
                r.cut_left(10.0);
                ui.text(name, r, 12.5, 400, c.text);
            }
        }
    }
}

fn list(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let all = listed(st);
    for row in rows(st) {
        let r = a.cut_top(row_height(&row)).inset(2.0, 1.0);
        let (pic, text) = (rect(r.x + 10.0, r.cy() - 13.0, 26.0, 26.0), rect(r.x + 48.0, r.y, r.w - 60.0, r.h));
        match row {
            Row::Letter(l) => {
                ui.spot(r, &l.to_string(), 10.0, Act::Open(What::Menu(Menu::Letters))).detail = tr("Go to a letter").into();
                ui.text(&l.to_string(), r.inset(14.0, 0.0), 12.5, 600, c.dim);
            }
            Row::Folder { name, count, open } => {
                ui.spot(r, &name, 12.0, Act::AppFolder(name.clone())).role = Role::Toggle(open);
                ui.p.icon(g::FOLDER, pic, 20.0, c.accent);
                ui.p.icon(if open { g::UP } else { g::DOWN }, rect(r.right() - 34.0, r.y, 24.0, r.h), 11.0, c.dim);
                ui.right(&count.to_string(), rect(r.right() - 84.0, r.y, 46.0, r.h), 12.0, 400, c.faint);
                ui.text(&name, rect(text.x, r.y, text.w - 80.0, r.h), 13.0, 400, c.text);
            }
            Row::App { at, inside } => {
                let app = all[at];
                let by = if inside { 32.0 } else { 0.0 };
                let r = rect(r.x + by, r.y, r.w - by, r.h);
                ui.spot(r, &app.name, 12.0, Act::Launch(app.id.clone())).alt = Act::Open(What::Menu(Menu::StartApp(app.id.clone())));
                app_icon(ui, pic.offset(by, 0.0), &app.id);
                ui.text(&app.name, rect(text.x + by, r.y, text.w - by, r.h), 13.0, 400, c.text);
            }
        }
    }
}

fn results(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut foot = a.cut_bottom(20.0);
    for (key, what) in [("Enter", tr("Open")), ("Ctrl + Enter", tr("As administrator")), ("↑ ↓", tr("Choose")), ("Esc", tr("Close"))] {
        let w = ui.p.measure(key, 11.0, 600) + 12.0;
        let k = foot.cut_left(w);
        ui.plate(k, 6.0, c.track);
        ui.center(key, k, 11.0, 600, c.dim);
        foot.cut_left(7.0);
        let w = ui.p.measure(what, 11.5, 400) + 18.0;
        ui.text(what, foot.cut_left(w), 11.5, 400, c.faint);
    }
    a.cut_bottom(12.0);
    let mut side = a.cut_right(a.w * 0.4);
    a.cut_right(14.0);
    if st.results.is_empty() {
        let q = st.query(Field::Search);
        ui.empty(a, g::SEARCH, tr("Nothing found"), &q);
        return;
    }
    for (i, h) in st.results.iter().take(ROWS).enumerate() {
        let r = a.cut_top(ROW);
        let q = r.inset(0.0, 1.5);
        if i == st.selected {
            ui.out.ring = Some((q, 13.0));
        }
        let s = ui.spot(q, &format!("{}. {}", h.title, h.kind), 13.0, Act::Result(i));
        s.role = Role::Radio(i == st.selected);
        s.alt = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
            (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
            _ => Act::None,
        };
        let mut r = q.inset(10.0, 0.0);
        ui.picture(&h.icon, r.cut_left(30.0).center(28.0, 28.0));
        r.cut_left(12.0);
        let w = ui.p.measure(h.kind, 11.5, 400) + 4.0;
        ui.right(h.kind, r.cut_right(w), 11.5, 400, c.faint);
        r.cut_right(8.0);
        if h.sub.is_empty() {
            ui.text(&h.title, r, 13.5, 600, c.text);
        } else {
            ui.text(&h.title, rect(r.x, r.y + 5.0, r.w, 20.0), 13.5, 600, c.text);
            ui.text(&h.sub, rect(r.x, r.y + 24.0, r.w, 17.0), 11.5, 400, c.dim);
        }
    }
    let Some(h) = st.results.get(st.selected) else { return };
    ui.card(side);
    side = side.inset(14.0, 16.0);
    let file = matches!(h.icon, IconRef::File(_));
    let pic = side.cut_top(if file { 76.0 } else { 62.0 });
    match &h.icon {
        IconRef::File(p) => ui.picture(&IconRef::File(format!("preview:{p}")), pic.center(110.0, 72.0)),
        i => ui.picture(i, pic.center(58.0, 58.0)),
    }
    side.cut_top(10.0);
    ui.center(&h.title, side.cut_top(24.0), 16.0, 600, c.text);
    ui.center(if h.sub.is_empty() { h.kind } else { &h.sub }, side.cut_top(20.0), 12.0, 400, c.dim);
    side.cut_top(12.0);
    ui.button(side.cut_top(36.0), None, tr("Open"), Kind::Primary, Act::Result(st.selected));
    for (gl, l, act) in &h.more {
        if side.h < LINE {
            break;
        }
        side.cut_top(2.0);
        let mut r = side.cut_top(32.0);
        let bad = *gl == g::DELETE;
        ui.spot(r, l, 10.0, act.clone());
        r.cut_left(10.0);
        ui.p.icon(*gl, r.cut_left(18.0), 14.0, if bad { c.bad } else { c.dim });
        r.cut_left(10.0);
        ui.text(l, r, 13.0, 400, if bad { c.bad } else { c.text });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::config::Config;

    fn state(cfg: Config) -> State {
        State::new(cfg, smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None })
    }
    fn app(id: &str, name: &str) -> smooth_platform::apps::App {
        let initial = name.trim_start().chars().next().and_then(cjk_initial);
        smooth_platform::apps::App { id: id.into(), name: name.into(), initial, ..Default::default() }
    }

    #[test]
    fn start_in_the_middle_keeps_its_field_in_place_and_off_the_bar() {
        let mut cfg = Config::default();
        cfg.search.start_at = StartAt::Middle;
        let mut st = state(cfg);
        st.taskbar_pins = (0..20).map(|i| i.to_string()).collect();
        for size in [StartSize::Small, StartSize::Normal, StartSize::Large] {
            st.cfg.search.start_size = size;
            for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (960.0, 540.0)] {
                let ctx = Ctx { apps: 0, monitor: 0, w, h };
                st.drafts.clear();
                let start = middle(&st, ctx, super::size(&st, ctx));
                st.drafts.insert(Field::Search, smooth_core::edit::TextBox::new("notes"));
                let search = middle(&st, ctx, super::size(&st, ctx));
                assert!(start.x >= 0.0 && start.right() <= w && start.bottom() <= h - 60.0, "{start:?} on {w}x{h}");
                assert!(search.bottom() <= h && search.y <= start.y, "{search:?} on {w}x{h}");
                assert!(h < 600.0 || search.y == start.y);
            }
        }
    }

    #[test]
    fn a_letter_leads_to_where_its_apps_are_including_chinese_pinyin() {
        let mut st = state(Config::default());
        st.start_tab = StartTab::Library;
        st.cfg.search.apps_as = AppsAs::Grid;
        st.apps = ["Alpha", "Beta", "Bravo", "Calc", "Delta", "Echo", "Fax", "Golf", "微信", "剪映"].map(|n| app(n, n)).into();
        // Grid starts at y = 0 inside Library body; Chinese apps sort under their pinyin initials ('J', 'W').
        let grid_letters = letters(&st);
        assert!(grid_letters.iter().any(|&(c, _)| c == 'J'), "expected 剪映 under J: {grid_letters:?}");
        assert!(grid_letters.iter().any(|&(c, _)| c == 'W'), "expected 微信 under W: {grid_letters:?}");
        assert_eq!(grid_letters.iter().find(|l| l.0 == 'G'), Some(&('G', TILE)));

        st.cfg.search.apps_as = AppsAs::List;
        let list_letters = letters(&st);
        assert_eq!(list_letters[0], ('A', 0.0));
        assert_eq!(list_letters[1], ('B', LETTER + APP));
        assert!(list_letters.iter().any(|&(c, _)| c == 'W'));
        assert_eq!(list_height(&st), 9.0 * LETTER + 10.0 * APP);

        st.cfg.search.hidden = vec!["Alpha".into()];
        assert_eq!(letters(&st)[0], ('B', 0.0));
        (st.cfg.search.pinned, st.cfg.search.all_apps) = (false, false);
        assert_eq!(list_height(&st), 0.0);
    }

    #[test]
    fn frequent_apps_excludes_pinned_and_hidden_and_respects_usage_order() {
        let mut st = state(Config::default());
        st.apps = ["edge", "code", "wechat", "qqm"].map(|n| app(n, n)).into();
        st.cfg.bar.pins = Some(vec!["edge".into()]);
        st.cfg.search.hidden = vec!["qqm".into()];
        st.closed = vec!["wechat".into(), "edge".into(), "code".into(), "qqm".into()];
        let freq: Vec<&str> = frequent_apps(&st).into_iter().map(|a| a.id.as_str()).collect();
        assert_eq!(freq, vec!["wechat", "code"]);
    }

    #[test]
    fn start_panel_keeps_steady_height_across_home_library_and_drilldown() {
        let mut st = state(Config::default());
        st.apps = ["Visual Studio Code", "Antigravity", "Microsoft Edge", "微信", "QQ音乐"].map(|n| app(n, n)).into();
        let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };
        let home_sz = super::size(&st, ctx);
        st.start_tab = StartTab::Library;
        let lib_sz = super::size(&st, ctx);
        st.start_drill = Some(StartDrill::Category(AppCategory::Dev));
        let drill_sz = super::size(&st, ctx);
        assert_eq!(home_sz, lib_sz);
        assert_eq!(lib_sz, drill_sz);
    }

    #[test]
    fn library_category_card_launches_top_apps_and_drills_on_overflow() {
        let mut st = state(Config::default());
        st.start_tab = StartTab::Library;
        st.cfg.search.apps_as = AppsAs::Library;
        st.apps = ["Visual Studio Code", "Cursor", "Antigravity", "Kettu", "GitHub Desktop"].map(|n| smooth_platform::apps::App { id: n.into(), name: n.into(), ..Default::default() }).into();
        let h = crate::ui::tests::Easel::new();
        let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };
        let out = h.draw(&st, ctx, (640.0, 500.0), body);
        let launches = out.spots.iter().filter(|s| matches!(s.act, Act::Launch(_))).count();
        let drills = out.spots.iter().filter(|s| matches!(s.act, Act::StartDrill(Some(StartDrill::Category(AppCategory::Dev))))).count();
        assert_eq!(launches, 3, "top 3 dev apps should launch directly");
        assert!(drills >= 2, "header and +N overflow cluster should drill into Dev category");
    }

    #[test]
    fn category_card_spots_survive_lower_strip_paint_and_list_folds_suites_even_with_legacy_config() {
        let mut st = state(Config::default());
        st.cfg.search.folders = false; // legacy config from v0.7.0
        st.start_tab = StartTab::Library;
        st.cfg.search.apps_as = AppsAs::Library;
        st.apps = vec![
            smooth_platform::apps::App { id: "a1".into(), name: "Anaconda Prompt".into(), folder: "Anaconda (MiniConda)".into(), shared: true, ..Default::default() },
            smooth_platform::apps::App { id: "a2".into(), name: "Anaconda PowerShell Prompt".into(), folder: "Anaconda (MiniConda)".into(), shared: true, ..Default::default() },
            app("code", "Visual Studio Code"),
            app("edge", "Microsoft Edge"),
            app("wx", "微信"),
            app("qqm", "QQ音乐"),
            app("bl", "Blender"),
            app("steam:1", "Game"),
            app("calc", "Calculator"),
            app("misc", "CustomTool"),
        ];
        // Simulate painting ONLY a lower scrolled strip (y shifted by -420) like `surface.rs` strip 1.
        let h = crate::ui::tests::Easel::new();
        let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };
        let out = h.draw(&st, ctx, (640.0, 260.0), |ui| {
            let mut inner_spots = vec![];
            ui.p.inner(rect(0.0, -420.0, 640.0, 700.0), |p| {
                let mut sub = Ui::new(p, ui.st, ui.ctx);
                body(&mut sub);
                inner_spots = sub.done().spots;
            });
            ui.out.spots = inner_spots;
        });
        assert!(out.spots.iter().any(|s| matches!(s.act, Act::StartDrill(Some(StartDrill::Category(AppCategory::Dev))))), "top-row Dev card spot must survive lower strip paint");
        assert!(out.spots.iter().any(|s| matches!(&s.act, Act::Launch(id) if id == "code")), "top-row app launch spot must survive lower strip paint");

        // List view also folds suites even when legacy `folders = false`, and letter headers span the full row width.
        let list_rows = rows(&st);
        assert!(list_rows.iter().any(|r| matches!(r, Row::Folder { name, count: 2, .. } if name == "Anaconda (MiniConda)")));
        st.cfg.search.apps_as = AppsAs::List;
        let list_out = h.draw(&st, ctx, (640.0, 500.0), body);
        let letter_spot = list_out.spots.iter().find(|s| matches!(s.act, Act::Open(What::Menu(Menu::Letters)))).expect("letter header spot");
        assert!(letter_spot.r.w >= 630.0, "letter header row should be full-width clickable, got {}", letter_spot.r.w);
    }

    #[test]
    fn reconcile_steps_back_from_dissolved_suite_empty_category_and_disabled_all_apps() {
        let mut st = state(Config::default());
        st.cfg.search.folders = false; // legacy config: Library/Grid still fold suites
        st.apps = vec![
            smooth_platform::apps::App { id: "a1".into(), name: "Anaconda Prompt".into(), folder: "Anaconda3".into(), shared: true, ..Default::default() },
            smooth_platform::apps::App { id: "a2".into(), name: "Anaconda Navigator".into(), folder: "Anaconda3".into(), ..Default::default() },
            smooth_platform::apps::App { id: "code".into(), name: "Visual Studio Code".into(), ..Default::default() },
        ];
        st.start_tab = StartTab::Library;
        st.start_drill = Some(StartDrill::Suite { category: Some(AppCategory::Dev), id: "folder:anaconda3".into(), name: "Anaconda3".into() });
        reconcile(&mut st);
        assert!(matches!(st.start_drill, Some(StartDrill::Suite { .. })), "suite stays open while 2 members exist");
        // Hide 1 of 2 members -> suite dissolves, drill steps back to parent Category::Dev.
        st.cfg.search.hidden.push("a1".into());
        reconcile(&mut st);
        assert_eq!(st.start_drill, Some(StartDrill::Category(AppCategory::Dev)));
        // Hide remaining Dev apps -> empty category steps back to Library root.
        st.cfg.search.hidden.extend(["a2".into(), "code".into()]);
        st.apps.push(app("edge", "Microsoft Edge"));
        reconcile(&mut st);
        assert_eq!(st.start_drill, None);
        assert_eq!(st.start_tab, StartTab::Library);
        // Disable all_apps -> resets to Home.
        st.cfg.search.all_apps = false;
        reconcile(&mut st);
        assert_eq!((st.start_tab, st.start_drill), (StartTab::Home, None));
    }

    #[test]
    fn folder_previews_centre_each_row_inside_the_tile() {
        let r = rect(31.5, 72.0, ICON_SIZE, ICON_SIZE);
        for count in 1..=4 {
            let icons: Vec<_> = (0..count).map(|i| miniature(r, count, i)).collect();
            for row in icons.chunks(2) {
                assert_eq!((row[0].x + row.last().unwrap().right()) / 2.0, r.cx());
                if row.len() == 2 {
                    assert!(row[0].right() <= row[1].x);
                }
            }
            assert_eq!((icons[0].y + icons.last().unwrap().bottom()) / 2.0, r.cy());
            if count > 2 {
                assert!(icons[0].bottom() < icons[2].y);
            }
        }
    }
}
