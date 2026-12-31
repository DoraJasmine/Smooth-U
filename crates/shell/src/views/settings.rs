//! Settings. Each page is a set of grouped inset cards; every change applies at once.
use super::bar::{limit, utc};
use super::welcome::mark;
use crate::ask::{Outcome, Who};
use crate::state::*;
use crate::ui::*;
use smooth_core::color::Color;
use smooth_core::config::*;
use smooth_core::date::minutes;
use smooth_core::i18n::{capital, english, percent, plural, tr, weekday_alone};
use smooth_core::release::Version;
use smooth_core::search::mentions;
use smooth_core::stash::Stash;
use smooth_core::tasks::Aside;
use smooth_core::usage::seats;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub const W: f32 = 920.0;
pub const H: f32 = 660.0;
const NAV: f32 = 228.0;
const SIDE_PAD: f32 = 28.0;
const ROW_PAD: f32 = 16.0;
const CARD_RADIUS: f32 = 16.0;
const NAV_RADIUS: f32 = 10.0;
const ROW_MIN_H: f32 = 45.0;
const ROW_SUB_MIN_H: f32 = 58.0;

fn page(p: Page) -> (char, &'static str) {
    match p {
        Page::General => (g::SETTINGS, tr("General")),
        Page::Look => (g::BRUSH, tr("Appearance")),
        Page::Liquid => (g::BRUSH, tr("Liquid")),
        Page::Shadows => (g::BRUSH, tr("Shadows")),
        Page::Motion => (g::SLIDERS, tr("Motion")),
        Page::Bar => (g::BAR, tr("Bar")),
        Page::Islands => (g::ISLANDS, tr("Islands")),
        Page::BarHide => (g::HIDE, tr("Hide by itself")),
        Page::Scroll => (g::MOUSE, tr("Scrolling")),
        Page::Apps => (g::APPS, tr("Apps and windows")),
        Page::AppsSwitcher => (g::WINDOW, "Alt+Tab"),
        Page::Home => (g::HOME, tr("Home panel")),
        Page::Quick => (g::SLIDERS, tr("Quick settings")),
        Page::HomeCalendar => (g::CALENDAR, tr("Calendar")),
        Page::Search => (g::SEARCH, tr("Start and search")),
        Page::Alerts => (g::BELL, tr("Notifications")),
        Page::AlertsApps => (g::APPS, tr("From other programs")),
        Page::Keys => (g::KEYBOARD, tr("Shortcuts")),
        Page::Ai => (g::BOLT, tr("AI and agents")),
        Page::AiKettu => (g::BOLT, "Kettu"),
        Page::AiAgents => (g::BOLT, tr("Agents")),
        Page::AiSources => (g::GLOBE, tr("Where the numbers come from")),
        Page::AiBar => (g::BAR, tr("On the bar")),
        Page::Feeds => (g::GLOBE, tr("Weather and accounts")),
        Page::Privacy => (g::SHIELD, tr("Privacy")),
        Page::About => (g::INFO, tr("About")),
    }
}

fn nav_row(ui: &mut Ui, r: Rect, x: Page, on: bool) {
    let c = ui.c;
    let (gl, name) = page(x);
    if on {
        ui.chosen(r, NAV_RADIUS, 0.14);
    }
    ui.spot(r, name, NAV_RADIUS, Act::Open(What::Settings(x))).role = Role::Radio(on);
    let mut q = r.inset(12.0, 0.0);
    ui.p.icon(gl, q.cut_left(18.0), 15.0, if on { c.accent } else { c.dim });
    q.cut_left(12.0);
    ui.text(name, q, 13.0, if on { 600 } else { 400 }, if on { c.text } else { c.text.alpha(0.88) });
    if x == Page::About && ui.st.update.newer().is_some() {
        ui.p.circle(r.right() - 14.0, r.cy(), 3.5, c.accent);
    }
}

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let mut a = ui.p.area();
    let mut nav = a.cut_left(NAV).inset(12.0, 14.0);

    // Pinned brand & search field.
    let mut top = nav.cut_top(44.0);
    top.cut_left(8.0);
    mark(ui, top.cut_left(22.0).center(20.0, 20.0));
    top.cut_left(10.0);
    ui.text(smooth_core::APP, top, 15.0, 600, c.text);
    nav.cut_top(4.0);
    ui.field(nav.cut_top(34.0), Field::Find, tr("Find a setting"), Some(g::SEARCH), 13.0);
    nav.cut_top(12.0);

    let finding = finding(ui.st);
    // Pin About cleanly to the bottom of the sidebar above subtle padding.
    let about_r = nav.cut_bottom(36.0);
    let div_gap = nav.cut_bottom(15.0);
    ui.p.fill(rect(div_gap.x + 8.0, div_gap.y + 7.0, div_gap.w - 16.0, 1.0), 0.0, c.line);
    nav_row(ui, about_r, Page::About, Page::About == p.root() && !finding);

    let main_nav: Vec<Page> = Page::NAV.into_iter().filter(|x| *x != Page::About).collect();
    let div_h = 11.0;
    let breaks = main_nav.iter().filter(|x| Page::NAV_BREAKS.contains(x)).count() as f32;
    let step = ((nav.h - breaks * div_h) / main_nav.len() as f32).min(36.0);
    for x in main_nav {
        if Page::NAV_BREAKS.contains(&x) {
            let d = nav.cut_top(div_h);
            ui.p.fill(rect(d.x + 10.0, d.cy(), d.w - 20.0, 1.0), 0.0, c.line);
        }
        let r = nav.cut_top(step).inset(0.0, 1.0);
        nav_row(ui, r, x, x == p.root() && !finding);
    }

    // Subtle inset 1px vertical divider between sidebar and detail pane.
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);

    let mut a = a.inset(SIDE_PAD, 18.0);
    let mut head = a.cut_top(40.0);
    ui.icon_button(head.cut_right(32.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    head.cut_right(4.0);
    ui.icon_button(head.cut_right(32.0).center(32.0, 32.0), g::MINIMIZE, tr("Minimize"), Act::MinimizeSettings);
    if !finding && p != Page::About {
        let (what, keys) = reset(p);
        if ui.st.cfg.reset(&keys) != ui.st.cfg {
            head.cut_right(8.0);
            let label = tr("Reset");
            let bw = ui.p.measure(label, 12.5, 600) + 24.0;
            let btn = head.cut_right(bw).center(bw, 28.0);
            let spot = ui.button(btn, None, label, Kind::Normal, Act::Open(What::Menu(Menu::Reset(p))));
            spot.detail = what.into();
            spot.tip = Some(what.into());
        }
    }
    if finding {
        ui.text(tr("Find a setting"), head, 20.0, 600, c.text);
    } else if let Some(parent) = p.parent() {
        let back = head.cut_left(30.0).center(30.0, 30.0);
        ui.plate(back, 9.0, c.track);
        ui.icon_button(back, g::BACK, tr("Back"), Act::Open(What::Settings(parent))).tip = Some(page(parent).1.into());
        head.cut_left(8.0);
        let parent_name = page(parent).1;
        let pw = ui.p.measure(parent_name, 13.5, 500) + 12.0;
        let crumb = head.cut_left(pw).center(pw, 30.0);
        ui.spot(crumb, parent_name, 8.0, Act::Open(What::Settings(parent)));
        ui.center(parent_name, crumb, 13.5, 500, c.dim);
        ui.p.icon(g::RIGHT, head.cut_left(16.0), 10.0, c.faint);
        head.cut_left(4.0);
        ui.text(page(p).1, head, 18.0, 600, c.text);
    } else {
        ui.text(page(p).1, head, 20.0, 600, c.text);
    }
    a.cut_top(10.0);

    // Measure the page by laying it out without painting.
    let h = 1e5 - fill(ui, rect(0.0, 0.0, a.w, 1e5), true, p);
    if finding && h == 0.0 {
        ui.center(tr("Nothing found"), a.center(a.w, 60.0), 13.5, 400, c.dim);
    }
    ui.out.body = Some((a, h + 20.0));
}

pub fn body(ui: &mut Ui, p: Page) {
    let a = ui.p.area();
    fill(ui, a, false, p);
}

/// Whether something is looked for, instead of a page being shown.
pub fn finding(st: &State) -> bool {
    !st.draft(Field::Find).trim().is_empty()
}

/// The rows of a page, or those of all pages that have to do with what is looked for. Returns the height that is left.
fn fill(ui: &mut Ui, a: Rect, dry: bool, p: Page) -> f32 {
    let mut l = List { ui, a, dry, warn: false, lost: None, find: None, in_group: false, group_rows: 0, has_group: false };
    if !finding(l.ui.st) {
        rows(&mut l, p);
        return l.a.h;
    }
    for p in Page::ALL {
        l.find = Some(Find { page: Some(p), section: "" });
        rows(&mut l, p);
    }
    l.a.h
}

struct List<'u, 'a, 'p> {
    ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    dry: bool,
    /// What the next row says below its title is a warning.
    warn: bool,
    /// The islands without room on the screen the settings are on, once somebody has asked.
    lost: Option<Vec<Island>>,
    /// Set while only the rows are wanted that have to do with what is looked for.
    find: Option<Find>,
    /// True while emitting rows inside a grouped inset card.
    in_group: bool,
    /// Number of visible rows already placed in the current grouped card.
    group_rows: usize,
    /// True once at least one group/section card has been drawn on this view.
    has_group: bool,
}
struct Find {
    /// Whose name goes above the next matching card; none once it stands there.
    page: Option<Page>,
    section: &'static str,
}

type Pick<'x> = (&'x str, bool, Change);

impl List<'_, '_, '_> {
    /// Grouped inset card: measures visible rows first so empty sections disappear completely,
    /// draws a single `c.card` rounded container, and separates sibling rows with `1px c.line` hairlines.
    fn card_group(&mut self, title: &'static str, f: impl FnMut(&mut Self)) {
        self.card_group_inner((!title.is_empty()).then_some(title), None, f);
    }
    fn card_group_with(&mut self, title: &'static str, label: &str, act: Option<Act>, f: impl FnMut(&mut Self)) {
        self.card_group_inner((!title.is_empty()).then_some(title), act.map(|a| (label, a)), f);
    }
    fn card_group_bare(&mut self, f: impl FnMut(&mut Self)) {
        self.card_group_inner(None, None, f);
    }
    fn card_group_inner(&mut self, title: Option<&'static str>, action: Option<(&str, Act)>, mut f: impl FnMut(&mut Self)) {
        if let Some(t) = title {
            if let Some(find) = &mut self.find {
                find.section = t;
            }
        }
        // Pass 1: measure height and row count without painting.
        let saved_a = self.a;
        let saved_dry = self.dry;
        let saved_warn = self.warn;
        let saved_in = self.in_group;
        let saved_rows = self.group_rows;
        let saved_page = self.find.as_ref().and_then(|x| x.page);
        let saved_sec = self.find.as_ref().map(|x| x.section);

        self.a = rect(saved_a.x, 0.0, saved_a.w, 1e5);
        self.dry = true;
        self.in_group = true;
        self.group_rows = 0;
        f(self);
        let count = self.group_rows;
        let body_h = (1e5 - self.a.h).max(0.0);

        self.a = saved_a;
        self.dry = saved_dry;
        self.warn = saved_warn;
        self.in_group = saved_in;
        self.group_rows = saved_rows;
        if let Some(find) = &mut self.find {
            find.page = saved_page;
            if let Some(sec) = saved_sec {
                find.section = sec;
            }
        }

        if count == 0 || body_h <= 0.0 {
            return;
        }

        // Heading / search breadcrumb above card.
        if self.find.is_none() {
            if self.has_group {
                self.a.cut_top(16.0);
            } else {
                self.a.cut_top(2.0);
            }
            if let Some(t) = title {
                let h = self.a.cut_top(24.0);
                if !self.dry {
                    self.ui.text(t, rect(h.x + 4.0, h.y, h.w - 4.0, 20.0), 12.5, 600, self.ui.c.dim);
                    if let Some((label, act)) = action {
                        let w = self.ui.p.measure(label, 12.5, 600) + 24.0;
                        self.ui.button(rect(h.right() - w, h.y - 3.0, w, 26.0), None, label, Kind::Normal, act).detail = t.into();
                    }
                }
                self.a.cut_top(6.0);
            }
        } else {
            let mut need_page = false;
            if let Some(find) = &mut self.find {
                if find.page.is_some() {
                    need_page = true;
                }
            }
            if need_page {
                if self.has_group {
                    self.a.cut_top(18.0);
                } else {
                    self.a.cut_top(2.0);
                }
                let p = self.find.as_mut().and_then(|x| x.page.take()).unwrap();
                let r = self.a.cut_top(26.0);
                if !self.dry {
                    let c = self.ui.c;
                    let label = match p.parent() {
                        Some(parent) => format!("{}  ›  {}", page(parent).1, page(p).1),
                        None => page(p).1.to_string(),
                    };
                    let w = (self.ui.p.measure(&label, 12.5, 600) + 28.0).min(r.w);
                    let pill = rect(r.x - 4.0, r.y, w, r.h);
                    self.ui.spot(pill, &label, 8.0, Act::Open(What::Settings(p)));
                    self.ui.text(&label, pill.inset(8.0, 0.0), 12.5, 600, c.dim);
                    self.ui.p.icon(g::RIGHT, rect(pill.right() - 18.0, pill.y, 12.0, pill.h), 9.0, c.dim);
                }
                self.a.cut_top(4.0);
            } else if self.has_group {
                self.a.cut_top(12.0);
            }
        }

        let card_r = self.a.cut_top(body_h);
        if !self.dry {
            self.ui.group_card(card_r, CARD_RADIUS);
        }

        // Pass 2: lay out and paint rows directly inside `card_r`.
        let after_a = self.a;
        self.a = card_r;
        self.in_group = true;
        self.group_rows = 0;
        f(self);
        self.a = after_a;
        self.in_group = saved_in;
        self.group_rows = saved_rows;
        self.has_group = true;
    }

    /// Take a row slot inside the current card (or a standalone card if called outside a group).
    /// Draws a `1px c.line` hairline inset `ROW_PAD` from both edges between sibling rows.
    fn slot(&mut self, height: f32) -> Rect {
        if self.in_group {
            let r = self.a.cut_top(height);
            if self.group_rows > 0 && !self.dry {
                self.ui.card_divider(rect(r.x, r.y, r.w, 1.0), ROW_PAD);
            }
            self.group_rows += 1;
            r
        } else {
            let r = self.a.cut_top(height + 6.0).inset(0.0, 3.0);
            if !self.dry {
                self.ui.group_card(r, CARD_RADIUS);
            }
            r
        }
    }

    /// Measure wrapped description height so Chinese/English explanations never truncate.
    fn measure_text(&self, title: &str, sub: &str, avail_w: f32) -> (f32, f32, f32) {
        let w = avail_w.max(96.0);
        let title_h = self.ui.p.shared().measure(title, 13.5, 400, Some(w)).1.ceil().max(20.0);
        if sub.is_empty() {
            (title_h, 0.0, (title_h + 24.0).max(ROW_MIN_H))
        } else {
            let sub_h = self.ui.p.shared().measure(sub, 12.0, 400, Some(w)).1.ceil();
            (title_h, sub_h, (12.0 + title_h + 3.0 + sub_h + 12.0).max(ROW_SUB_MIN_H))
        }
    }

    fn paint_text(&self, q: Rect, title: &str, sub: &str, title_h: f32, sub_h: f32, w: f32, weight: u16, sub_color: Color) {
        let c = self.ui.c;
        if sub.is_empty() {
            if title_h <= 22.0 {
                self.ui.text(title, rect(q.x, q.y, w, q.h), 13.5, weight, c.text);
            } else {
                let y0 = q.y + (q.h - title_h) * 0.5;
                self.ui.para(title, rect(q.x, y0, w, title_h), 13.5, c.text);
            }
        } else {
            let y0 = q.y + ((q.h - (title_h + 3.0 + sub_h)) * 0.5).max(10.0);
            if title_h <= 22.0 {
                self.ui.text(title, rect(q.x, y0, w, title_h), 13.5, weight, c.text);
            } else {
                self.ui.para(title, rect(q.x, y0, w, title_h), 13.5, c.text);
            }
            self.ui.para(sub, rect(q.x, y0 + title_h + 3.0, w, sub_h), 12.0, sub_color);
        }
    }

    fn status_badge(&self, q: Rect, label: &str, tone: Tone) -> f32 {
        let w = self.ui.p.measure(label, 11.5, 600) + 16.0;
        let p = rect(q.right() - w, q.cy() - 11.0, w, 22.0);
        self.ui.badge(label, p, tone);
        w
    }

    /// A clickable drill-down row leading to a sub-page, with optional leading icon, status badge, and right-aligned summary.
    /// Hidden during search so target sub-pages emit their actual matching settings directly.
    fn drill(&mut self, icon: Option<char>, title: &str, sub: &str, summary: &str, badge: Option<(&str, Tone)>, target: Page) {
        if self.find.is_some() {
            return;
        }
        let icon_w = if icon.is_some() { 38.0 } else { 0.0 };
        let badge_w = badge.map_or(0.0, |(lbl, _)| self.ui.p.measure(lbl, 11.5, 600) + 24.0);
        let sum_w = if summary.is_empty() { 0.0 } else { (self.ui.p.measure(summary, 12.0, 400) + 10.0).min(180.0) };
        let right_w = 18.0 + sum_w + badge_w;
        let text_w = (self.a.w - 2.0 * ROW_PAD - icon_w - right_w - 12.0).max(100.0);
        let (title_h, sub_h, h) = self.measure_text(title, sub, text_w);
        let r = self.slot(h.max(50.0));
        if self.dry {
            return;
        }
        let c = self.ui.c;
        let mut q = r.inset(ROW_PAD, 0.0);
        if let Some(gl) = icon {
            let box_r = q.cut_left(28.0).center(28.0, 28.0);
            self.ui.plate(box_r, 8.0, c.track);
            self.ui.p.icon(gl, box_r, 14.0, c.accent);
            q.cut_left(10.0);
        }
        let chev = q.cut_right(14.0);
        self.ui.p.icon(g::RIGHT, chev, 11.0, c.faint);
        if !summary.is_empty() {
            q.cut_right(6.0);
            let sr = q.cut_right(sum_w);
            self.ui.right(summary, sr, 12.0, 400, c.dim);
        }
        if let Some((lbl, tone)) = badge {
            q.cut_right(8.0);
            let bw = self.status_badge(q, lbl, tone);
            q.cut_right(bw);
        }
        self.paint_text(q, title, sub, title_h, sub_h, text_w, 400, c.dim);
        let spot = self.ui.spot(r, title, if self.in_group { 0.0 } else { CARD_RADIUS }, Act::Open(What::Settings(target)));
        spot.detail = if !summary.is_empty() { summary.into() } else { sub.into() };
    }

    /// Compact 2-column grid of boolean switches inside a grouped card.
    /// Falls back to individual rows during search so every toggle stays independently searchable.
    fn toggle_grid(&mut self, items: &[(&str, &str, bool, fn(&mut Config))]) {
        if self.find.is_some() {
            for (title, sub, on, f) in items {
                self.toggle(title, sub, *on, *f);
            }
            return;
        }
        for pair in items.chunks(2) {
            let r = self.slot(44.0);
            if self.dry {
                continue;
            }
            let half = r.w * 0.5;
            let left = rect(r.x, r.y, half, r.h);
            let right = rect(r.x + half, r.y, r.w - half, r.h);
            if pair.len() == 2 {
                self.ui.p.fill(rect(r.x + half, r.y + 9.0, 1.0, r.h - 18.0), 0.0, self.ui.c.line);
            }
            for (cell, &(title, sub, on, f)) in [left, right].into_iter().zip(pair.iter()) {
                let q = cell.inset(ROW_PAD, 0.0);
                self.ui.text(title, rect(q.x, q.y, (q.w - 50.0).max(40.0), q.h), 13.0, 400, self.ui.c.text);
                self.ui.toggle(cell, ROW_PAD, 0.0, on, title, Act::Set(Rc::new(f)));
                if !sub.is_empty() {
                    if let Some(spot) = self.ui.out.spots.last_mut() {
                        spot.tip = Some(sub.into());
                    }
                }
            }
        }
    }

    fn knob(&mut self, title: &str, sub: &str, k: Knob) {
        self.slider(title, sub, k.place(&self.ui.st.cfg.look), Slide::Knob(k));
    }
    fn slider(&mut self, title: &str, sub: &str, place: f32, to: Slide) {
        if let Some(q) = self.row(title, sub, 224.0) {
            self.ui.slider(rect(q.right() - 216.0, q.cy() - 14.0, 216.0, 28.0), place, None, title, to);
        }
    }
    fn sponsorship(&mut self) {
        let links = [("爱发电", "https://ifdian.net/a/Walifun"), ("Ko-fi", "https://ko-fi.com/walifun"), (tr("Sponsors"), "https://smoothu.walifun.com")];
        let widths = links.map(|(label, _)| (self.ui.p.measure(label, 13., 600) + 28.).max(80.));
        let title = tr("Support the author");
        let Some(mut row) = self.row(title, "", widths.iter().sum::<f32>() + 16.) else { return };
        for ((label, url), w) in links.into_iter().zip(widths).rev() {
            let button = row.cut_right(w).center(w, 32.);
            let spot = self.ui.button(button, None, label, Kind::Normal, Act::Url(url.into()));
            spot.detail = title.into();
            spot.tip = Some(url.into());
            row.cut_right(8.);
        }
    }
    fn performance_notice(&mut self) {
        let text = tr("Liquid glass uses more GPU resources and memory. If motion stutters, switch to Live.");
        let w = self.a.w - 2.0 * ROW_PAD - 30.0;
        let h = self.ui.p.shared().measure(text, 12.0, 400, Some(w)).1.ceil();
        let r = self.slot(h + 24.0);
        if !self.dry {
            let c = self.ui.c;
            let box_r = r.inset(12.0, 8.0);
            self.ui.p.fill(box_r, 10.0, c.warn.alpha(0.12));
            self.ui.p.icon(g::INFO, rect(box_r.x + 12.0, box_r.cy() - 9.0, 18.0, 18.0), 15.0, c.warn);
            self.ui.para(text, rect(box_r.x + 36.0, box_r.y + (box_r.h - h) * 0.5, w - 18.0, h), 12.0, c.text);
        }
    }
    /// Inline drag-to-reorder island preview strip inside the Layout grouped card.
    fn arrange(&mut self) {
        let r = self.slot(106.0);
        if self.dry {
            return;
        }
        let ui = &mut self.ui;
        let c = ui.c;
        let order = &ui.st.cfg.bar.order;
        let preview = &ui.st.preview;
        let selected = preview.selected(order);
        let mut a = r.inset(12.0, 9.0);
        let strip = a.cut_top(48.0);
        let pitch = strip.w / order.len().max(1) as f32;
        let mut positions = preview.positions(order);
        let index = positions.iter().position(|p| p.0 == selected).unwrap_or(0);
        if preview.dragging() {
            let target = rect(strip.x + pitch * index as f32, strip.y, pitch, strip.h).inset(3.0, 2.0);
            ui.p.fill(target, 12.0, c.accent.alpha(0.12));
            positions.sort_by_key(|p| p.0 == selected);
        }
        for (island, x) in positions {
            let glyph = island_glyph(island);
            let name = island_name(island);
            let caption = if island == Island::Status && pitch < 95.0 { tr("Clock") } else { name };
            let on = island == selected;
            let cell = rect(strip.x + x * pitch, strip.y, pitch, strip.h);
            let tile = cell.inset(3.0, if on && preview.dragging() { 0.0 } else { 2.0 });
            ui.p.fill(tile, 12.0, if on { c.accent } else { c.track });
            let col = if on { c.on_accent } else { c.text };
            let width = ui.p.measure(caption, 12.0, 600);
            if width + 36.0 < tile.w {
                let mut content = tile.center(24.0 + width, tile.h);
                ui.p.icon(glyph, content.cut_left(16.0), 15.0, col);
                content.cut_left(7.0);
                ui.text(caption, content, 12.0, 600, col);
            } else if width + 6.0 < tile.w {
                let mut content = tile.inset(0.0, 5.0);
                ui.p.icon(glyph, content.cut_top(20.0), 15.0, col);
                ui.center(caption, content, 12.0, 600, col);
            } else {
                ui.p.icon(glyph, tile, 17.0, col);
            }
            let spot = ui.spot(cell, name, 12.0, Act::SelectIsland(island));
            spot.glow = None;
            spot.role = Role::Radio(on);
            spot.tip = Some(name.into());
        }
        a.cut_top(8.0);
        let right = a.cut_right(32.0).center(30.0, 30.0);
        let left = a.cut_right(34.0).center(30.0, 30.0);
        for (btn, glyph, name, step, enabled) in [(left, g::LEFT, tr("Move left"), -1, index > 0), (right, g::RIGHT, tr("Move right"), 1, index + 1 < order.len())] {
            if enabled {
                ui.p.fill(btn, 10.0, c.track);
                ui.icon_button(btn, glyph, name, Act::MoveIsland(step)).tip = Some(name.into());
            } else {
                ui.p.icon(glyph, btn, 15.0, c.faint);
            }
        }
        // Subtle inline button to jump directly to the selected island's unified settings page.
        a.cut_right(6.0);
        let label = tr("Settings");
        let bw = ui.p.measure(label, 12.0, 600) + 22.0;
        let btn = a.cut_right(bw).center(bw, 28.0);
        let spot = ui.button(btn, None, label, Kind::Normal, Act::Open(What::Settings(Page::Islands)));
        spot.detail = island_name(selected).into();
        let status = format!("{}  {}/{}", island_name(selected), index + 1, order.len());
        let width = ui.p.measure(&status, 12.5, 600) + 12.0;
        ui.right(&status, a.cut_right(width), 12.5, 600, c.text);
        ui.text(tr("Drag to reorder or select and use the arrows."), a.inset(4.0, 0.0), 12.0, 400, c.dim);
    }

    /// Wrapping inline selectable chip strip showing all 16 bar islands (with active dots).
    fn island_chips(&mut self, selected: Island) {
        let pad_x = ROW_PAD;
        let pad_y = 12.0;
        let gap_x = 7.0;
        let gap_y = 7.0;
        let chip_h = 30.0;
        let max_w = (self.a.w - 2.0 * pad_x).max(120.0);

        let mut rows: Vec<Vec<(Island, f32)>> = vec![vec![]];
        let mut cur_w = 0.0;
        for &i in Island::ALL {
            let name = island_name(i);
            let w = island_chip_width(self.ui.p.measure(name, 12.0, 600), max_w);
            if !rows.last().unwrap().is_empty() && cur_w + gap_x + w > max_w {
                rows.push(vec![]);
                cur_w = 0.0;
            }
            if !rows.last().unwrap().is_empty() {
                cur_w += gap_x;
            }
            cur_w += w;
            rows.last_mut().unwrap().push((i, w));
        }

        let total_h = 2.0 * pad_y + rows.len() as f32 * chip_h + (rows.len().saturating_sub(1) as f32) * gap_y;
        let r = self.slot(total_h);
        if self.dry {
            return;
        }
        let c = self.ui.c;
        let cfg = &self.ui.st.cfg;
        let mut y = r.y + pad_y;
        for row in rows {
            let mut x = r.x + pad_x;
            for (i, w) in row {
                let chip = rect(x, y, w, chip_h);
                let on = i == selected;
                let placed = island_active(cfg, i);
                if on {
                    self.ui.chosen(chip, 9.0, 0.16);
                } else {
                    self.ui.plate(chip, 9.0, if placed { c.track } else { c.well });
                }
                let mut inner = chip.inset(CHIP_PAD_X, 0.0);
                let dot_r = inner.cut_left(CHIP_DOT);
                self.ui.p.circle(dot_r.cx(), dot_r.cy(), 3.0, if placed { c.good } else { c.faint.alpha(0.5) });
                inner.cut_left(CHIP_DOT_GAP);
                let icon_col = if on {
                    c.accent
                } else if placed {
                    c.dim
                } else {
                    c.faint
                };
                let text_col = if on || placed { c.text } else { c.dim };
                self.ui.p.icon(island_glyph(i), inner.cut_left(CHIP_ICON), 13.0, icon_col);
                inner.cut_left(CHIP_ICON_GAP);
                self.ui.text(island_name(i), inner, 12.0, if on { 600 } else { 400 }, text_col);
                let spot = self.ui.spot(chip, island_name(i), 9.0, Act::SelectIsland(i));
                spot.role = Role::Radio(on);
                x += w + gap_x;
            }
            y += chip_h + gap_y;
        }
    }

    /// Whether this row matches the active search query.
    fn wanted(&mut self, title: &str, sub: &str) -> bool {
        let Some(f) = &self.find else { return true };
        // Those who read about a setting in English find it in every language.
        let texts = [title, sub, f.section].map(|t| [t, english(t).unwrap_or("")]).concat();
        mentions(self.ui.st.draft(Field::Find), &texts)
    }

    /// Inline controls use the padded content area. A switch uses the entire row.
    fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        self.card(title, sub, ctl).map(|r| r.inset(ROW_PAD, 0.0))
    }

    fn card(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let warn = std::mem::take(&mut self.warn);
        if !self.wanted(title, sub) {
            return None;
        }
        // Away from its page a row says where it belongs when it has no subtitle of its own.
        let sub = self.find.as_ref().filter(|_| sub.is_empty()).map_or(sub, |f| f.section);
        let text_w = self.a.w - 2.0 * ROW_PAD - if ctl > 0.0 { ctl + 16.0 } else { 0.0 };
        let (title_h, sub_h, h) = self.measure_text(title, sub, text_w);
        let r = self.slot(h);
        if self.dry {
            return None;
        }
        let c = self.ui.c;
        let q = r.inset(ROW_PAD, 0.0);
        self.paint_text(q, title, sub, title_h, sub_h, text_w, 400, if warn { c.warn } else { c.dim });
        Some(r)
    }

    /// What to say about an island on the screen the settings are on: nothing, or that it has no room there.
    fn room(&mut self, i: Island) -> &'static str {
        let ui = &self.ui;
        self.warn = self.lost.get_or_insert_with(|| crate::layout::no_room(ui.st, ui.p.shared(), ui.ctx)).contains(&i);
        if self.warn {
            tr("Not enough room on this screen")
        } else {
            ""
        }
    }
    fn toggle(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        self.switch(title, sub, on, Act::Set(Rc::new(f)));
    }
    fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.card(title, sub, 44.0) {
            self.ui.toggle(r, ROW_PAD, if self.in_group { 0.0 } else { CARD_RADIUS }, on, title, act);
        }
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        self.choose(title, sub, &items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect::<Vec<_>>());
    }
    fn choose(&mut self, title: &str, sub: &str, items: &[(String, bool, Act)]) {
        let warn = std::mem::take(&mut self.warn);
        if !self.wanted(title, sub) {
            return;
        }
        let sub = self.find.as_ref().filter(|_| sub.is_empty()).map_or(sub, |f| f.section);
        let texts = items.iter().map(|i| self.ui.p.measure(&i.0, 12.5, 600) + 24.0);
        let (sum, widest) = texts.fold((0.0, 0.0), |(sum, widest): (f32, f32), w| (sum + w, widest.max(w)));
        let avail = self.a.w - 2.0 * ROW_PAD;
        let most = avail * 0.62;
        let even = widest * items.len() as f32;
        let w = if even <= most { even } else { sum.min(most) };
        let title_w = self.ui.p.measure(title, 13.5, 400);
        let stack = items.len() >= 4 && title_w + w + 24.0 > avail;

        if stack {
            let (title_h, sub_h, text_h) = self.measure_text(title, sub, avail);
            let h = (text_h - 10.0) + 8.0 + 34.0 + 12.0;
            let r = self.slot(h);
            if self.dry {
                return;
            }
            let c = self.ui.c;
            let q = r.inset(ROW_PAD, 0.0);
            let y0 = q.y + 11.0;
            self.ui.text(title, rect(q.x, y0, q.w, title_h), 13.5, 400, c.text);
            if !sub.is_empty() {
                self.ui.para(sub, rect(q.x, y0 + title_h + 2.0, q.w, sub_h), 12.0, if warn { c.warn } else { c.dim });
            }
            let seg = rect(q.x, r.bottom() - 46.0, q.w, 34.0);
            let from = self.ui.out.spots.len();
            self.ui.segments(seg, items);
            self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
            return;
        }

        let text_w = avail - w - 16.0;
        let (title_h, sub_h, h) = self.measure_text(title, sub, text_w);
        let r = self.slot(h);
        if self.dry {
            return;
        }
        let c = self.ui.c;
        let q = r.inset(ROW_PAD, 0.0);
        self.paint_text(q, title, sub, title_h, sub_h, text_w, 400, if warn { c.warn } else { c.dim });
        let seg = rect(q.right() - w, q.cy() - 17.0, w, 34.0);
        let from = self.ui.out.spots.len();
        self.ui.segments(seg, items);
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }

    /// A choice among many, which opens as a menu under the pointer.
    fn select(&mut self, title: &str, sub: &str, label: &str, widest: f32, menu: Menu) {
        let w = (widest + 68.0).min((self.a.w - 2.0 * ROW_PAD) * 0.5);
        let Some(q) = self.row(title, sub, w) else { return };
        let r = rect(q.right() - w, q.cy() - 16.0, w, 32.0);
        self.ui.p.icon(g::DOWN, rect(r.right() - 28.0, r.y, 18.0, r.h), 11.5, self.ui.c.dim);
        self.ui.button(r, None, label, Kind::Normal, Act::Open(What::Menu(menu))).detail = title.into();
    }

    /// A slider with the number it stands for.
    fn amount(&mut self, title: &str, label: &str, at: f32, slide: Slide) {
        let Some(q) = self.row(title, "", 248.0) else { return };
        self.ui.slider(rect(q.right() - 196.0, q.cy() - 14.0, 132.0, 28.0), at, None, title, slide);
        let color = self.ui.c.text;
        self.ui.right(label, rect(q.right() - 56.0, q.y, 56.0, q.h), 12.5, 600, color);
    }

    fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        let w = self.ui.p.measure(label, 13.0, 600) + 28.0;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.button(rect(q.right() - w, q.cy() - 16.0, w, 32.0), None, label, Kind::Normal, act).detail =
                [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        }
    }

    fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        let w = (self.a.w - 2.0 * ROW_PAD) * 0.38;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.field(rect(q.right() - w, q.cy() - 17.0, w, 34.0), f, hint, None, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }

    /// Quiet explanatory note outside or inside a card.
    fn note(&mut self, s: &str) {
        if self.find.is_some() {
            return;
        }
        if self.in_group {
            let w = self.a.w - 2.0 * ROW_PAD;
            let h = self.ui.p.shared().measure(s, 12.0, 400, Some(w)).1.ceil();
            let r = self.slot(h + 22.0);
            if !self.dry {
                self.ui.para(s, rect(r.x + ROW_PAD, r.y + 11.0, w, h), 12.0, self.ui.c.dim);
            }
        } else {
            let w = self.a.w - 8.0;
            let h = self.ui.p.shared().measure(s, 12.0, 400, Some(w)).1.ceil();
            let r = self.a.cut_top(h + 14.0);
            if !self.dry {
                self.ui.para(s, rect(r.x + 4.0, r.y + 6.0, w, h), 12.0, self.ui.c.dim);
            }
        }
    }
}

macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b = $val) as Change)),+]
    };
}

fn island_glyph(island: Island) -> char {
    match island {
        Island::Status => g::CLOCK,
        Island::Tray => g::APPS,
        Island::Pill => g::HOME,
        Island::Apps => g::APPS,
        Island::Cpu => g::CPU,
        Island::Memory => g::MEMORY,
        Island::Network => g::NETWORK,
        Island::Disk => g::DISK,
        Island::Ai => g::BOLT,
        Island::Github => g::CODE,
        Island::ScreenTime => g::TIMER,
        Island::Wallpaper => g::PICTURE,
        Island::Charge => g::DEVICE,
        Island::ActivityTimer | Island::ActivityMedia | Island::ActivityNext | Island::ActivityAgents => g::BOLT,
        Island::ShowDesktop | Island::Desktops | Island::Gpu => g::SCREEN,
    }
}

pub fn calendar_name(of: Calendar) -> &'static str {
    match of {
        Calendar::Off => tr("Off"),
        Calendar::Gregorian => tr("Gregorian calendar"),
        Calendar::Persian => tr("Persian calendar"),
        Calendar::Islamic => tr("Islamic calendar"),
        Calendar::Hebrew => tr("Hebrew calendar"),
        Calendar::Chinese => tr("Chinese lunar calendar"),
        Calendar::Vietnamese => tr("Vietnamese lunar calendar"),
        Calendar::Korean => tr("Korean lunar calendar"),
    }
}

/// A way to show the date is called what it looks like today.
pub fn date_name(st: &State, d: DateShows) -> String {
    if d == DateShows::Off {
        tr("Off").into()
    } else {
        st.bar_date(d)
    }
}

/// The ways of the pill to rest, with their names.
pub fn at_rest() -> [(AtRest, &'static str); 6] {
    [
        (AtRest::Greeting, tr("Greeting")),
        (AtRest::Date, tr("Date")),
        (AtRest::Weather, tr("Weather")),
        (AtRest::Words, tr("Your own words")),
        (AtRest::Dot, tr("Only a dot")),
        (AtRest::Nothing, tr("Nothing")),
    ]
}

/// How much of the limits the bar can show.
pub fn details() -> [(Detail, &'static str); 5] {
    [(Detail::Rings, tr("Only rings")), (Detail::Apart, tr("A ring for each account")), (Detail::Numbers, tr("Numbers")), (Detail::Marks, tr("Symbols too")), (Detail::Names, tr("Names too"))]
}

pub fn island_name(i: Island) -> &'static str {
    match i {
        Island::Status => tr("Clock and status"),
        Island::Tray => tr("Tray icons"),
        Island::Desktops => tr("Virtual desktops"),
        Island::Pill => tr("Pill"),
        Island::Apps => tr("Apps"),
        Island::Memory => tr("Memory"),
        Island::Cpu => tr("Processor"),
        Island::Gpu => tr("Graphics card"),
        Island::Disk => tr("Disks"),
        Island::Network => tr("Network"),
        Island::Ai => tr("AI limits"),
        Island::Github => "GitHub",
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
        Island::Charge => tr("Device charge"),
        Island::ShowDesktop => tr("Show desktop"),
        Island::ActivityTimer | Island::ActivityMedia | Island::ActivityNext | Island::ActivityAgents => tr("Pill"),
    }
}

/// The keys whose settings are on a page.
fn keys_of(p: Page) -> &'static [&'static str] {
    match p {
        Page::General => &["general.language", "general.size", "general.replace_taskbar", "games.step_aside", "tools.task_manager", "tools.file_manager", "tools.settings"],
        Page::Look => &["look.theme", "look.glass", "look.tint", "look.accent", "look.album_colour"],
        Page::Liquid => {
            &["look.glass_refraction", "look.glass_depth", "look.glass_dispersion", "look.glass_frost", "look.glass_light_angle", "look.glass_light_intensity", "look.glass_splay", "look.glass_border"]
        }
        Page::Shadows => &["look.shadows", "bar.shadow"],
        Page::Motion => &["look.corners", "look.border", "look.font", "look.animations", "look.style", "look.speed", "look.marquee", "look.saving"],
        Page::Bar => &[
            "bar.edge",
            "bar.order",
            "bar.left",
            "bar.right",
            "bar.positions",
            "bar.lock_apps",
            "bar.input_language",
            "bar.all_screens",
            "bar.screens",
            "bar.apps_on",
            "bar.floating_panels",
            "bar.reserve_space",
            "bar.distance",
            "bar.backing",
            "bar.locked",
            "bar.scrolling",
        ],
        Page::Islands => &[
            "bar.meters",
            "bar.disk",
            "bar.drive",
            "bar.adapter",
            "bar.bits",
            "bar.gpu",
            "bar.card",
            "bar.desktops",
            "bar.tray_arrow",
            "bar.tray_preview",
            "general.clock",
            "status.seconds",
            "status.date",
            "status.two_lines",
            "status.calendar",
            "status.hidden",
            "status.battery_percent",
            "status.devices",
            "status.keyboard",
            "status.keyboard_pill",
            "pill.at_rest",
            "pill.brightness",
            "pill.changes",
            "pill.music",
            "pill.keys",
            "pill.progress",
            "pill.player",
            "pill.lyrics",
            "home.new_songs",
        ],
        Page::BarHide => &[
            "bar.hide",
            "bar.hide_delay_ms",
            "bar.edge_glow",
            "bar.line",
            "bar.on_alert",
            "compact.inset",
            "compact.enabled",
            "compact.edge",
            "compact.position",
            "compact.time",
            "compact.date",
            "compact.battery",
            "compact.language",
            "compact.status",
        ],
        Page::Scroll => &[
            "scroll.on",
            "scroll.reach",
            "scroll.apps",
            "scroll.except",
            "scroll.boost_window_ms",
            "scroll.boost_curve",
            "scroll.max_speed",
            "scroll.stop_speed",
            "scroll.at_once",
            "scroll.feel",
            "scroll.own",
        ],
        Page::Apps => &[
            "bar.icon_size",
            "bar.magnify",
            "bar.growth",
            "bar.hop",
            "bar.round_icons",
            "bar.recycle_bin",
            "bar.middle_click_closes",
            "bar.several",
            "bar.wheel",
            "bar.marks",
            "bar.recent",
            "bar.titles",
            "bar.labels",
            "bar.jumps",
            "bar.badges",
            "bar.previews",
            "bar.peek",
        ],
        Page::AppsSwitcher => &["switcher.place", "switcher.by_click", "switcher.this_screen"],
        Page::Home => &[
            "home.media",
            "home.timer",
            "home.stash",
            "home.todo",
            "home.notifications",
            "home.calendar",
            "home.online_covers",
            "home.focus_minutes",
            "home.break_minutes",
            "home.timers",
            "home.ring",
        ],
        Page::Quick => &["quick.tiles", "quick.percent", "quick.all_screens", "quick.chime", "quick.drives"],
        Page::HomeCalendar => &["general.week", "general.calendar", "general.second_calendar", "home.remind_minutes"],
        Page::Search => &[
            "search.engine",
            "search.files",
            "search.everything",
            "search.windows_start",
            "search.start_at",
            "search.start_size",
            "search.pinned",
            "search.recent",
            "search.places",
            "search.all_apps",
            "search.apps_as",
            "search.folders",
            "bar.start_button",
            "bar.start_position",
        ],
        Page::Alerts => &[
            "alerts.do_not_disturb",
            "alerts.quiet_shared",
            "alerts.in_pill",
            "alerts.low_charge",
            "alerts.card",
            "alerts.screen",
            "alerts.codes",
            "alerts.over_full",
            "alerts.seconds",
            "alerts.shots",
            "alerts.downloads",
        ],
        Page::AlertsApps => &["alerts.only_ours", "alerts.flashing"],
        Page::Keys => &["general.win_key", "general.alt_tab", "general.media_keys", "general.clips_key", "general.search_key", "switcher.same_app"],
        Page::Ai => &[],
        Page::AiKettu => &["alerts.kettu", "alerts.kettu_url", "ai.kettu"],
        Page::AiAgents => &["alerts.agents", "alerts.copilot", "alerts.opencode", "ai.t3"],
        Page::AiSources => &["ai.claude", "ai.codex", "ai.ask_claude", "ai.ask_codex", "ai.orca"],
        Page::AiBar => &["ai.number", "ai.both", "ai.count", "ai.detail", "ai.grouped", "ai.warn"],
        Page::Feeds => &["weather.units", "weather.air"],
        Page::Privacy => &["feeds.clipboard", "feeds.skip_secrets", "feeds.forget_days", "feeds.remember"],
        Page::About => &["general.updates"],
    }
}

/// What starts over with a page and what that is called. With About it is everything that is on a page.
pub fn reset(p: Page) -> (&'static str, Vec<&'static str>) {
    match p {
        Page::About => (tr("Reset all settings"), Page::ALL.into_iter().flat_map(keys_of).copied().collect()),
        p => (tr("Reset this page"), keys_of(p).iter().chain(p.children().iter().flat_map(|c| keys_of(*c))).copied().collect()),
    }
}

fn rows(l: &mut List, p: Page) {
    page_rows(l, p);
}

fn page_rows(l: &mut List, p: Page) {
    match p {
        Page::General => general(l),
        Page::Look => look(l),
        Page::Liquid => look_liquid(l),
        Page::Shadows => look_shadows(l),
        Page::Motion => look_motion(l),
        Page::Bar => bar(l),
        Page::Islands => islands(l),
        Page::BarHide => bar_hide(l),
        Page::Scroll => scrolling(l),
        Page::Apps => apps(l),
        Page::AppsSwitcher => apps_switcher(l),
        Page::Home => home(l),
        Page::Quick => quick(l),
        Page::HomeCalendar => home_calendar(l),
        Page::Search => search(l),
        Page::Alerts => alerts(l),
        Page::AlertsApps => alerts_apps(l),
        Page::Keys => keys(l),
        Page::Ai => ai(l),
        Page::AiKettu => ai_kettu(l),
        Page::AiAgents => ai_agents(l),
        Page::AiSources => ai_sources(l),
        Page::AiBar => ai_bar(l),
        Page::Feeds => feeds(l),
        Page::Privacy => privacy(l),
        Page::About => about(l),
    }
}

fn general(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.card_group(tr("Basics"), |l| {
        let all = smooth_core::i18n::locales();
        let label = smooth_core::i18n::find(&cfg.general.language).map_or(tr("Auto"), |l| l.name());
        let widest = all.iter().map(|l| l.name()).chain([tr("Auto")]).map(|n| l.ui.p.measure(n, 13.0, 600)).fold(0.0, f32::max);
        l.select(tr("Language"), "", label, widest, Menu::Language);
        l.field(tr("What to call you"), "", Field::Name, st.user.split(' ').next().unwrap_or(""));
        let size = st.size.unwrap_or(cfg.general.size);
        l.amount(tr("Size"), &format!("{size}%"), (size - General::SIZE_MIN) / (General::SIZE_MAX - General::SIZE_MIN), Slide::Size);
    });
    l.card_group("Windows", |l| {
        if !st.installed {
            l.button(tr("Install Smooth U"), tr("Copies it to your programs and adds it to Start and to Installed apps"), tr("Install"), Act::Install);
        }
        use crate::install::Startup;
        let options = [(tr("No startup"), Startup::Off), (tr("Standard startup"), Startup::Normal), (tr("Fast startup"), Startup::Fast)];
        let items = options.map(|(label, mode)| (label.to_string(), st.autostart == mode, Act::Autostart(mode)));
        l.choose(tr("Start with Windows"), tr("Fast starts at sign-in without a delay"), &items);
        l.toggle(tr("Replace the taskbar"), tr("The Windows taskbar hides while this runs"), cfg.general.replace_taskbar, |c| c.general.replace_taskbar ^= true);
        l.toggle(tr("Step aside for games"), tr("Hides the bar in full-screen games. Win and Alt+Tab follow your shortcut settings"), cfg.games.step_aside, |c| c.games.step_aside ^= true);
    });
    stand_ins(l);
}

/// The three programs of Windows another one can take the place of.
fn stand_ins(l: &mut List) {
    l.card_group(tr("Programs"), |l| {
        for (t, title) in [(Tool::TaskManager, tr("Task Manager")), (Tool::Files, tr("File manager")), (Tool::Settings, tr("Windows settings"))] {
            match l.ui.st.cfg.tools.chosen(t) {
                Some(p) => l.button(title, p, tr("Reset"), Act::Set(Rc::new(move |c| c.tools.slot(t).clear()))),
                None => l.button(title, tr("The one that comes with Windows"), tr("Choose"), Act::ChooseTool(t)),
            }
        }
    });
}

fn hide_label(h: Hide) -> &'static str {
    match h {
        Hide::Never => tr("Never"),
        Hide::Covered => tr("When in the way"),
        Hide::Always => tr("Always"),
    }
}

fn agents_label(a: Agents) -> &'static str {
    match a {
        Agents::Off => tr("Off"),
        Agents::Needed => tr("When needed"),
        Agents::All => tr("Also when done"),
    }
}

fn island_active(cfg: &Config, i: Island) -> bool {
    if i == Island::Tray {
        cfg.bar.has_tray()
    } else {
        cfg.bar.zone(i).is_some()
    }
}

fn look(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let own = st.contrast.is_none();

    l.card_group(tr("Theme"), |l| {
        if !own {
            l.note(tr("A contrast theme is switched on in Windows, so its colours are used here too."));
        } else {
            l.pick(tr("Theme"), "", picks!(cfg.look.theme, look.theme; tr("Dark") => Theme::Dark, tr("Light") => Theme::Light, tr("Like Windows") => Theme::Auto));
            if st.look.transparency {
                l.pick(
                    tr("Background"),
                    tr("Live blurs what is behind; wallpaper costs less"),
                    picks!(cfg.look.glass, look.glass; tr("Live") => Glass::Live, tr("Wallpaper") => Glass::Wallpaper, tr("Solid") => Glass::Solid, tr("Liquid") => Glass::Liquid),
                );
                if cfg.look.glass == Glass::Live && st.saving() {
                    l.note(tr("Power is being saved, so the glass is made from the wallpaper for now."));
                }
            } else {
                l.note(tr("Transparency effects are switched off in Windows, so the glass is solid."));
            }
            if let Some(q) = l.row(tr("Tint"), tr("How strongly the glass is coloured"), 224.0) {
                let r = rect(q.right() - 216.0, q.cy() - 14.0, 216.0, 28.0);
                l.ui.slider(r, cfg.look.tint / Look::THICKEST, None, tr("Tint"), Slide::Tint);
            }
            accent(l);
            l.toggle(tr("Colour from the album cover"), "", cfg.look.album_colour, |c| c.look.album_colour ^= true);
        }
    });

    l.card_group(tr("Display"), |l| {
        if own && st.look.transparency && cfg.look.glass == Glass::Liquid {
            l.drill(Some(g::BRUSH), tr("Liquid"), tr("Glass"), "", Some((tr("On"), Tone::Accent)), Page::Liquid);
        }
        let shadow_sum = if own { format!("{} · {}%", percent(cfg.look.shadows), cfg.bar.shadow.opacity) } else { format!("{}%", cfg.bar.shadow.opacity) };
        l.drill(Some(g::BRUSH), tr("Shadows"), "", &shadow_sum, None, Page::Shadows);

        let motion_sum = if !st.moves() {
            tr("Off").to_string()
        } else {
            let style = match cfg.look.style {
                MotionStyle::Springy => tr("Springy"),
                MotionStyle::Calm => tr("Calm"),
                MotionStyle::Fluid => tr("Fluid"),
            };
            let speed = match cfg.look.speed {
                MotionSpeed::Relaxed => tr("Relaxed"),
                MotionSpeed::Normal => tr("Normal"),
                MotionSpeed::Snappy => tr("Snappy"),
            };
            format!("{style} · {speed}")
        };
        l.drill(Some(g::SLIDERS), tr("Motion"), tr("Typeface"), &motion_sum, None, Page::Motion);
    });
}

fn look_liquid(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let finding = l.find.is_some();
    l.card_group(tr("Liquid"), |l| {
        if !finding {
            l.performance_notice();
            if st.contrast.is_some() {
                l.note(tr("A contrast theme is switched on in Windows, so its colours are used here too."));
            } else if !st.look.transparency {
                l.note(tr("Transparency effects are switched off in Windows, so the glass is solid."));
            } else if cfg.look.glass != Glass::Liquid {
                l.note(tr("Live blurs what is behind; wallpaper costs less"));
            }
        }
        l.knob(tr("Refraction"), "", Knob::Bend);
        l.knob(tr("Lens depth"), "", Knob::Depth);
        l.knob(tr("Dispersion"), "", Knob::Fringe);
        l.knob(tr("Frost"), "", Knob::Blur);
        l.knob(tr("Light angle"), "", Knob::Angle);
        l.knob(tr("Specular intensity"), "", Knob::Intensity);
        l.knob(tr("Sheen spread"), "", Knob::Splay);
        l.knob(tr("Border opacity"), "", Knob::Border);
    });
}

fn look_shadows(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let own = st.contrast.is_none();
    l.card_group(tr("Shadows"), |l| {
        if own {
            l.amount(tr("Shadows"), &percent(cfg.look.shadows), cfg.look.shadows / 100.0, Slide::Shadows);
        }
        shadow_controls(l);
    });
}

fn look_motion(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let own = st.contrast.is_none();
    let finding = l.find.is_some();

    l.card_group(tr("Typeface"), |l| {
        l.amount(tr("Round corners"), &percent(cfg.look.corners), cfg.look.corners / 100.0, Slide::Corners);
        if own {
            l.pick(tr("Border"), "", picks!(cfg.look.border, look.border; tr("Off") => Border::Off, tr("Normal") => Border::Normal, tr("Clearer") => Border::Clear));
        }
        let font = Some(cfg.look.font.as_str()).filter(|f| !f.is_empty()).unwrap_or(tr("Like Windows"));
        let wide = l.ui.p.measure(font, 13.0, 600).max(100.0);
        l.select(tr("Typeface"), "", font, wide, Menu::Fonts);
    });

    l.card_group(tr("Motion"), |l| {
        l.pick(tr("Animations"), "", picks!(cfg.look.animations, look.animations; tr("Like Windows") => Animations::Windows, tr("On") => Animations::On, tr("Off") => Animations::Off));
        if !st.moves() && !finding {
            if cfg.look.animations == Animations::Windows {
                l.note(tr("Animation effects are switched off in Windows, so everything appears at once here too."));
            }
        } else {
            l.pick(tr("Character"), "", picks!(cfg.look.style, look.style; tr("Springy") => MotionStyle::Springy, tr("Calm") => MotionStyle::Calm, tr("Fluid") => MotionStyle::Fluid));
            l.pick(tr("Speed"), "", picks!(cfg.look.speed, look.speed; tr("Relaxed") => MotionSpeed::Relaxed, tr("Normal") => MotionSpeed::Normal, tr("Snappy") => MotionSpeed::Snappy));
            l.toggle(tr("Scroll long titles"), "", cfg.look.marquee, |c| c.look.marquee ^= true);
        }
        l.pick(
            tr("Save power"),
            tr("Calmer, with the wallpaper as glass"),
            picks!(cfg.look.saving, look.saving; tr("Like Windows") => Saving::Windows, tr("Always") => Saving::Always, tr("Never") => Saving::Never),
        );
    });
}

/// The choice of the screen that the rest of the page is about, if it is one alone.
fn only(l: &mut List) -> Option<String> {
    let st = l.ui.st;
    if st.choice().is_empty() {
        return None;
    }
    let mut picked = None;
    l.card_group_bare(|l| {
        let widest = st.choice().iter().map(|d| d.name.as_str()).chain([tr("All screens")]).map(|n| l.ui.p.measure(n, 13.0, 600)).fold(0.0, f32::max);
        l.select(tr("Settings for"), "", st.only().map_or(tr("All screens"), |d| &d.name), widest, Menu::Screens);
        picked = st.only().filter(|_| l.find.is_none()).map(|d| d.key.clone());
    });
    picked
}

/// Whether that screen has a bar. Returns what it is now.
fn has_bar(l: &mut List, key: &str) -> bool {
    let st = l.ui.st;
    let all: Vec<String> = st.displays.iter().map(|d| d.key.clone()).collect();
    let bars = st.cfg.bar.bars(&all.iter().map(|k| k.as_str()).collect::<Vec<_>>());
    let on = bars.iter().any(|n| all[*n] == key);
    let screen = key.to_owned();
    let toggle = Act::Set(Rc::new(move |c| c.bar.toggle_screen(&screen, &all.iter().map(|k| k.as_str()).collect::<Vec<_>>())));
    l.switch(tr("Bar on this screen"), if on && bars.len() == 1 { tr("One screen always keeps its bar") } else { "" }, on, toggle);
    on
}

fn hiding(l: &mut List, now: Hide, set: impl Fn(Hide) -> Change) {
    let items = [(tr("Never"), Hide::Never), (tr("When in the way"), Hide::Covered), (tr("Always"), Hide::Always)];
    l.pick(tr("Hide by itself"), tr("Touch the screen edge to bring it back"), &items.map(|(name, h)| (name, now == h, set(h))));
}

fn hiding_note(l: &mut List, now: Hide) {
    match now {
        Hide::Never => {}
        Hide::Covered => l.note(tr("The bar leaves while a window reaches it. The pill still comes out for notifications, codes and the volume.")),
        Hide::Always => l.note(tr("The pill still comes out for notifications, codes and the volume.")),
    }
}

fn bar(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let finding = l.find.is_some();

    if let Some(key) = only(l) {
        l.card_group(tr("Display"), |l| {
            if has_bar(l, &key) {
                let (now, all) = (cfg.bar.hide_on(&key), cfg.bar.hide);
                hiding(l, now, |h| {
                    let key = key.clone();
                    Rc::new(move |c: &mut Config| c.bar.on_screen(&key, |s| s.hide = (h != all).then_some(h)))
                });
                hiding_note(l, now);
                l.drill(Some(g::ISLANDS), tr("Islands"), tr("On the bar of this screen"), "", None, Page::Islands);
            }
        });
        return;
    }

    l.card_group(tr("Position"), |l| {
        l.pick(tr("Place on the screen"), "", picks!(cfg.bar.edge, bar.edge; tr("Bottom") => Edge::Bottom, tr("Top") => Edge::Top, tr("Left") => Edge::Left, tr("Right") => Edge::Right));
        l.amount(tr("Distance from the edge"), &format!("{} px", cfg.bar.distance as u32), cfg.bar.distance / Bar::DISTANCE_MAX, Slide::Distance);
        l.toggle(tr("On every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true);
        if cfg.bar.all_screens || finding {
            l.pick(
                tr("Open apps"),
                tr("On the bar of each screen"),
                picks!(cfg.bar.apps_on, bar.apps_on; tr("Every app") => AppsOn::Everywhere, tr("All on main") => AppsOn::MainAndOwn, tr("Only its own") => AppsOn::Own),
            );
        }
        let ends = if cfg.bar.edge.upright() { tr("Maximised windows end beside it") } else { tr("Maximised windows end above it") };
        let mut flags: Vec<(&str, &str, bool, fn(&mut Config))> = vec![];
        if !cfg.bar.edge.upright() || finding {
            flags.push((tr("Floating panels"), tr("Open panels without moving the icons on the bar"), cfg.bar.floating_panels, |c| c.bar.floating_panels ^= true));
        }
        if cfg.bar.hide == Hide::Never || finding {
            flags.push((tr("Keep space for the bar"), ends, cfg.bar.reserve_space, |c| c.bar.reserve_space ^= true));
        }
        if flags.len() == 2 && !finding {
            l.toggle_grid(&flags);
        } else {
            for (t, s, on, f) in flags {
                l.toggle(t, s, on, f);
            }
        }
        l.pick(
            tr("Background behind the bar"),
            tr("One strip of glass from side to side"),
            picks!(cfg.bar.backing, bar.backing; tr("Off") => Backing::Off, tr("When maximised") => Backing::Filled, tr("Always") => Backing::Always),
        );
    });

    l.card_group_with(tr("Layout"), tr("Reset"), Some(Act::Set(Rc::new(|c| c.bar.reset_layout()))), |l| {
        if !cfg.bar.edge.upright() && !cfg.bar.order.is_empty() && !finding {
            l.arrange();
            let selected = st.preview.selected(&cfg.bar.order);
            let percent = cfg.bar.position(selected);
            let title = format!("{}  ·  {}  {}%", island_name(selected), tr("Horizontal position"), percent);
            let reset = tr("Reset spacing");
            let width = l.ui.p.measure(reset, 12.5, 600) + 24.0;
            let slider = (l.a.w - width - l.ui.p.measure(&title, 13.5, 400) - 68.0).clamp(90.0, 220.0);
            if let Some(mut q) = l.row(&title, "", slider + width + 10.0) {
                let button = q.cut_right(width).center(width, 30.0);
                l.ui.button(button, None, reset, Kind::Normal, Act::Set(Rc::new(|c| c.bar.positions.clear())));
                q.cut_right(10.0);
                l.ui.slider(q.cut_right(slider).center(slider, 28.0), percent as f32 / 100.0, None, tr("Horizontal position"), Slide::Position(selected, cfg.bar.positions.clone()));
            }
        }
        let layout = |to: Layout| -> Change { Rc::new(move |c: &mut Config| c.bar.arrange(to)) };
        let now = cfg.bar.layout();
        l.pick(tr("Islands"), "", &[(tr("Middle"), Layout::Middle), (tr("As in Windows"), Layout::Windows)].map(|(name, to)| (name, now == Some(to), layout(to))));
        if !cfg.bar.edge.upright() && !finding {
            l.toggle_grid(&[
                (tr("Lock apps position"), "", cfg.bar.lock_apps, |c| c.bar.lock_apps ^= true),
                (tr("Lock the layout"), tr("Islands and apps stay where they are"), cfg.bar.locked, |c| c.bar.locked ^= true),
            ]);
        } else {
            if !cfg.bar.edge.upright() || finding {
                l.toggle(tr("Lock apps position"), "", cfg.bar.lock_apps, |c| c.bar.lock_apps ^= true);
            }
            l.toggle(tr("Lock the layout"), tr("Islands and apps stay where they are"), cfg.bar.locked, |c| c.bar.locked ^= true);
        }
        l.pick(tr("Mouse wheel over the bar"), "", picks!(cfg.bar.scrolling, bar.scrolling; tr("Volume") => Scrolling::Volume, tr("Switch desktops") => Scrolling::Desktops));
    });

    l.card_group_bare(|l| {
        let active = Island::ALL.iter().filter(|&&i| island_active(cfg, i)).count();
        let summary = format!("{active} / {}", Island::ALL.len());
        l.drill(Some(g::ISLANDS), tr("Islands"), "", &summary, None, Page::Islands);
        let hide_sum = if cfg.compact.enabled { format!("{} · {}", hide_label(cfg.bar.hide), tr("Compact status bar")) } else { hide_label(cfg.bar.hide).to_string() };
        l.drill(Some(g::HIDE), tr("Hide by itself"), "", &hide_sum, None, Page::BarHide);
    });
}

fn bar_hide(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let finding = l.find.is_some();
    let hides = cfg.bar.hide != Hide::Never || st.choice().iter().any(|d| cfg.bar.hide_on(&d.key) != Hide::Never);

    l.card_group(tr("Hide by itself"), |l| {
        hiding(l, cfg.bar.hide, |h| Rc::new(move |c: &mut Config| c.bar.hide = h));
        hiding_note(l, cfg.bar.hide);
        let ms = cfg.bar.hide_delay_ms;
        if let Some(mut q) = l.row(tr("Hide delay"), tr("Wait after the pointer leaves the bar"), 258.0) {
            l.ui.right(&tr("{} ms").replace("{}", &ms.to_string()), q.cut_right(70.0), 12.5, 600, l.ui.c.text);
            l.ui.slider(q.cut_right(188.0).center(188.0, 28.0), ms as f32 / 3000.0, None, tr("Hide delay"), Slide::HideDelay);
        }
        l.toggle(tr("Glow at the screen edge"), "", cfg.bar.edge_glow, |c| c.bar.edge_glow ^= true);
        l.toggle(tr("Thin line while hidden"), tr("Shows where the bar comes out, and turns amber when a program wants you"), cfg.bar.line, |c| c.bar.line ^= true);
        l.toggle(tr("Come out when a program wants you"), tr("And stay until you have looked at it"), cfg.bar.on_alert, |c| c.bar.on_alert ^= true);
    });

    let m = &cfg.compact;
    l.card_group(tr("Compact status bar"), |l| {
        if !hides && !finding {
            l.note(tr("Show when the bar hides"));
        }
        l.toggle(tr("Show when the bar hides"), tr("Hidden during full-screen video and games"), m.enabled, |c| c.compact.enabled ^= true);
        if m.enabled || finding {
            l.pick(tr("Compact bar edge"), "", picks!(m.edge, compact.edge; tr("Bottom") => Edge::Bottom, tr("Top") => Edge::Top));
            if let Some(q) = l.row(&format!("{}  {}%", tr("Horizontal position"), m.position), "", 224.0) {
                l.ui.slider(rect(q.right() - 216.0, q.cy() - 14.0, 216.0, 28.0), m.position as f32 / 100.0, None, tr("Compact bar position"), Slide::Compact);
            }
            if let Some(q) = l.row(&format!("{}  {}%", tr("Distance from edge"), m.inset), "", 224.0) {
                l.ui.slider(rect(q.right() - 216.0, q.cy() - 14.0, 216.0, 28.0), m.inset as f32 / 50.0, None, tr("Distance from edge"), Slide::CompactInset);
            }
            l.toggle_grid(&[
                (tr("Show time"), "", m.time, |c| c.compact.time ^= true),
                (tr("Show date"), "", m.date, |c| c.compact.date ^= true),
                (tr("Battery level"), "", m.battery, |c| c.compact.battery ^= true),
                (tr("Input language"), "", m.language, |c| c.compact.language ^= true),
                (tr("Network and volume"), "", m.status, |c| c.compact.status ^= true),
            ]);
        }
    });
}

fn island_placement_row(l: &mut List, i: Island) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    if i == Island::Tray && !cfg.bar.has_tray() {
        return;
    }
    let ends = match cfg.bar.edge.upright() {
        true => [tr("Top"), tr("Bottom")],
        false if st.rtl => [tr("Right"), tr("Left")],
        false => [tr("Left"), tr("Right")],
    };
    let now = cfg.bar.zone(i);
    let places = [(tr("Off"), None), (ends[0], Some(Zone::Left)), (tr("Middle"), Some(Zone::Middle)), (ends[1], Some(Zone::Right))];
    let places = places.iter().filter(|p| p.1.is_some() || !i.fixed() && i != Island::Tray);
    let places: Vec<_> = places
        .map(|(name, z)| {
            (*name, now == *z, {
                let z = *z;
                Rc::new(move |c: &mut Config| c.bar.put(i, z)) as Change
            })
        })
        .collect();
    let sub = l.room(i);
    l.pick(tr("Position"), sub, &places);
}

pub fn selected_island(st: &State) -> Island {
    st.preview.choice().unwrap_or(Island::Status)
}

fn islands(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let finding = l.find.is_some();

    if let Some(key) = only(l) {
        l.card_group(tr("On the bar of this screen"), |l| {
            if !has_bar(l, &key) {
                return;
            }
            for i in cfg.bar.islands().filter(|i| *i != Island::Pill && (*i != Island::Tray || cfg.bar.has_tray())) {
                let (on, key) = (cfg.bar.is_on(i, &key), key.clone());
                let act = Act::Set(Rc::new(move |c: &mut Config| {
                    c.bar.on_screen(&key, |s| {
                        s.without.retain(|x| *x != i);
                        s.without.extend(on.then_some(i));
                    })
                }));
                let here = st.only().is_some_and(|d| d.monitor == l.ui.ctx.monitor);
                let sub = if here { l.room(i) } else { "" };
                l.switch(island_name(i), sub, on, act);
            }
        });
        return;
    }

    let selected = selected_island(st);
    let show = |i| finding || selected == i;

    if !finding {
        l.card_group(tr("Islands"), |l| {
            l.island_chips(selected);
        });
    }

    if finding {
        l.card_group(tr("Display"), |l| {
            l.pick(
                tr("Meters"),
                tr("Memory, processor and the like"),
                picks!(cfg.bar.meters, bar.meters; tr("Full") => Meters::Full, tr("Compact") => Meters::Compact, tr("Only the number") => Meters::Number),
            );
        });
    }

    if show(Island::Disk) {
        l.card_group(island_name(Island::Disk), |l| {
            if !finding {
                island_placement_row(l, Island::Disk);
                if !cfg.bar.edge.upright() {
                    l.pick(
                        tr("Meters"),
                        tr("Memory, processor and the like"),
                        picks!(cfg.bar.meters, bar.meters; tr("Full") => Meters::Full, tr("Compact") => Meters::Compact, tr("Only the number") => Meters::Number),
                    );
                }
            }
            l.pick(tr("On the disk island"), "", picks!(cfg.bar.disk, bar.disk; tr("Free space") => DiskShows::Free, tr("Activity") => DiskShows::Activity));
            if st.stats.disks.len() > 1 {
                let all = [tr("All together").to_string()].into_iter().chain(st.stats.disks.iter().map(|d| d.name())).collect::<Vec<_>>();
                let widest = all.iter().map(|n| l.ui.p.measure(n, 13.0, 600)).fold(0.0, f32::max);
                let name = match cfg.bar.drives(&st.stats.disks, |d| d.letter) {
                    [d] => d.name(),
                    _ => all[0].clone(),
                };
                l.select(tr("Drive"), "", &name, widest, Menu::Drive);
            }
        });
    }
    if show(Island::Network) {
        l.card_group(island_name(Island::Network), |l| {
            if !finding {
                island_placement_row(l, Island::Network);
                if !cfg.bar.edge.upright() {
                    l.pick(
                        tr("Meters"),
                        tr("Memory, processor and the like"),
                        picks!(cfg.bar.meters, bar.meters; tr("Full") => Meters::Full, tr("Compact") => Meters::Compact, tr("Only the number") => Meters::Number),
                    );
                }
            }
            let id = &cfg.bar.adapter;
            let name = match st.adapters.iter().find(|a| a.id == *id) {
                _ if id.is_empty() => tr("Automatic"),
                Some(a) => &a.name,
                None if st.stats.adapter.is_empty() => tr("Not connected"),
                None => &st.stats.adapter,
            };
            let w = l.ui.p.measure(name, 13.0, 600);
            l.select(tr("Network adapter"), "", name, w, Menu::Adapter);
            let bytes = format!("{}{}", tr("MB"), tr("/s"));
            l.pick(tr("Speeds"), "", picks!(cfg.bar.bits, bar.bits; bytes.as_str() => false, tr("Mbps") => true));
        });
    }
    if show(Island::Gpu) {
        l.card_group(island_name(Island::Gpu), |l| {
            if !finding {
                island_placement_row(l, Island::Gpu);
                if !cfg.bar.edge.upright() {
                    l.pick(
                        tr("Meters"),
                        tr("Memory, processor and the like"),
                        picks!(cfg.bar.meters, bar.meters; tr("Full") => Meters::Full, tr("Compact") => Meters::Compact, tr("Only the number") => Meters::Number),
                    );
                }
            }
            let (cards, card) = (st.cards(), cfg.bar.card.as_str());
            if cards.len() > 1 || !card.is_empty() {
                let name = match card {
                    "" => tr("Automatic"),
                    _ if cards.contains(&card) || cards.is_empty() => card,
                    _ => tr("Not connected"),
                };
                let w = l.ui.p.measure(name, 13.0, 600);
                l.select(tr("Card to show"), "", name, w, Menu::Card);
            }
            l.warn = cfg.bar.gpu == GpuShows::Temperature && card.is_empty() && st.stats.gpus.first().is_some_and(|g| g.celsius.is_none());
            let sub = if l.warn { tr("This card does not tell its temperature") } else { "" };
            l.pick(
                tr("On the graphics card island"),
                sub,
                picks!(cfg.bar.gpu, bar.gpu; tr("Load") => GpuShows::Load, tr("Video memory") => GpuShows::Memory, tr("Temperature") => GpuShows::Temperature),
            );
        });
    }
    if show(Island::Desktops) {
        l.card_group(island_name(Island::Desktops), |l| {
            if !finding {
                island_placement_row(l, Island::Desktops);
            }
            l.pick(tr("On the desktops island"), "", picks!(cfg.bar.desktops, bar.desktops; tr("Dots") => Desks::Dots, tr("Numbers") => Desks::Numbers));
        });
    }
    if show(Island::Tray) {
        l.card_group(island_name(Island::Tray), |l| {
            if !finding {
                island_placement_row(l, Island::Tray);
            }
            l.button(tr("Tray icons"), "", tr("Choose"), Act::Open(What::Quick(Quick::Tray)));
            l.toggle(tr("An arrow for the other tray icons"), tr("Opens them next to the bar instead of in quick settings"), cfg.bar.tray_arrow, |c| {
                c.bar.tray_arrow ^= true;
                c.bar.place_tray();
            });
            l.toggle(tr("Native tray previews on hover"), "", cfg.bar.tray_preview, |c| c.bar.tray_preview ^= true);
            l.button(tr("Tray icons"), "", tr("Refresh"), Act::RefreshTray);
        });
    }
    if !finding && matches!(selected, Island::Cpu | Island::Memory) {
        l.card_group(island_name(selected), |l| {
            island_placement_row(l, selected);
            if !cfg.bar.edge.upright() {
                l.pick(
                    tr("Meters"),
                    tr("Memory, processor and the like"),
                    picks!(cfg.bar.meters, bar.meters; tr("Full") => Meters::Full, tr("Compact") => Meters::Compact, tr("Only the number") => Meters::Number),
                );
            }
        });
    }
    if !finding && matches!(selected, Island::Apps | Island::Ai | Island::Github | Island::ScreenTime | Island::Wallpaper | Island::Charge | Island::ShowDesktop) {
        l.card_group(island_name(selected), |l| {
            island_placement_row(l, selected);
            match selected {
                Island::Ai => l.button(tr("AI limits"), tr("On the bar"), tr("Settings"), Act::Open(What::Settings(Page::AiBar))),
                Island::Github => l.button("GitHub", tr("Weather and accounts"), tr("Settings"), Act::Open(What::Settings(Page::Feeds))),
                Island::Apps => l.button(tr("Apps and windows"), "", tr("Settings"), Act::Open(What::Settings(Page::Apps))),
                _ => {}
            }
        });
    }
    if show(Island::Status) {
        l.card_group(island_name(Island::Status), |l| {
            if !finding {
                island_placement_row(l, Island::Status);
            }
            let symbol = |l: &mut List, name: &str, s: Symbol| {
                let on = cfg.status.shows(s);
                l.switch(name, "", on, Act::Set(Rc::new(move |c| c.status.show(s, !on))));
            };
            let clock = cfg.status.shows(Symbol::Clock);
            symbol(l, tr("Show time"), Symbol::Clock);
            if clock || finding {
                l.pick(tr("Clock"), "", picks!(cfg.general.clock, general.clock; tr("Automatic") => Clock::Auto, tr("24 h") => Clock::H24, tr("12 h") => Clock::H12));
                l.toggle(tr("Show seconds"), "", cfg.status.seconds, |c| c.status.seconds ^= true);
            }
            let widest = DateShows::ALL.iter().map(|d| l.ui.p.measure(&date_name(st, *d), 13.0, 600)).fold(0.0, f32::max);
            l.select(tr("Date"), "", &date_name(st, cfg.status.date), widest, Menu::Date);
            if (clock && cfg.status.date != DateShows::Off) || finding {
                l.toggle(tr("Date below the time"), "", cfg.status.two_lines, |c| c.status.two_lines ^= true);
            }
            l.pick(tr("A click on the clock opens"), "", picks!(cfg.status.calendar, status.calendar; tr("Home") => false, tr("Calendar") => true));
            if cfg.weather.town.is_some() {
                symbol(l, tr("Weather"), Symbol::Weather);
            }
            symbol(l, tr("Network"), Symbol::Network);
            symbol(l, tr("Sound"), Symbol::Sound);
            if st.battery.is_some() || finding {
                symbol(l, tr("Battery"), Symbol::Battery);
                if cfg.status.shows(Symbol::Battery) || finding {
                    l.pick(
                        tr("Battery percentage"),
                        &tr("Low is {} or less").replace("{}", &percent(Status::LOW)),
                        picks!(cfg.status.battery_percent, status.battery_percent; tr("Always") => Percentage::Always, tr("When low") => Percentage::Low, tr("Never") => Percentage::Never),
                    );
                }
            }
            if st.net.bluetooth.is_some() || finding {
                l.toggle(tr("Batteries of devices"), tr("A small ring for each one that is connected over Bluetooth"), cfg.status.devices, |c| c.status.devices ^= true);
            }
            if !super::bar::opens_quick(st) {
                l.note(tr("Right-click the bar to open the quick settings."));
            }
            symbol(l, tr("Microphone in use"), Symbol::Microphone);
            symbol(l, tr("Camera in use"), Symbol::Camera);
            l.pick(
                tr("Keyboard language"),
                tr("Automatic: when there is more than one"),
                picks!(cfg.status.keyboard, status.keyboard; tr("Automatic") => Shows::Auto, tr("Always") => Shows::Always, tr("Never") => Shows::Never),
            );
            if cfg.status.keyboard != Shows::Never || finding {
                l.toggle(tr("Name it in the pill"), tr("For a moment, when the language changes"), cfg.status.keyboard_pill, |c| c.status.keyboard_pill ^= true);
            }
        });
    }
    if show(Island::Pill) {
        pill(l);
    }
}

fn pill(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let finding = l.find.is_some();
    l.card_group(tr("Pill"), |l| {
        if !finding {
            island_placement_row(l, Island::Pill);
        }
        let rests = at_rest();
        let widest = rests.iter().map(|r| l.ui.p.measure(r.1, 13.0, 600)).fold(0.0, f32::max);
        let label = rests.iter().find(|r| r.0 == cfg.pill.at_rest).map_or("", |r| r.1);
        let about = if cfg.pill.at_rest == AtRest::Nothing { tr("It comes back for music, timers and notifications") } else { tr("What it shows while nothing is going on") };
        l.select(tr("The pill at rest"), about, label, widest, Menu::AtRest);
        match cfg.pill.at_rest {
            AtRest::Words => l.field(tr("Your own words"), tr("Without any, it greets you"), Field::Words, &super::bar::greeting(st)),
            AtRest::Weather if cfg.weather.town.is_none() => l.button(tr("Town"), tr("Weather comes from Open-Meteo once you choose one"), tr("Choose"), Act::Open(What::Settings(Page::Feeds))),
            _ => {}
        }
        l.toggle(tr("Music"), tr("What plays is listed below, so that you can leave it out"), cfg.pill.music, |c| c.pill.music ^= true);
        if cfg.pill.music || finding {
            let mut all: Vec<&String> = cfg.pill.quiet.iter().chain(st.players.iter().map(|p| &p.app)).collect();
            all.sort();
            all.dedup();
            for app in all {
                let (on, app) = (!cfg.pill.quiet.contains(app), app.clone());
                let title = tr("Music from {}").replace("{}", &super::home::player_name(st, &app));
                l.switch(&title, "", on, Act::Set(Rc::new(move |c| if on { c.pill.quiet.push(app.clone()) } else { c.pill.quiet.retain(|q| *q != app) })));
            }
            l.toggle(tr("Show new songs in the pill"), tr("For a moment, also while it shows something else"), cfg.home.new_songs, |c| c.home.new_songs ^= true);
            l.toggle(tr("Keys for the music"), tr("Previous, pause and next while you point at the pill"), cfg.pill.keys, |c| c.pill.keys ^= true);
            l.toggle(tr("How far the song is"), tr("A thin line at the bottom of the pill"), cfg.pill.progress, |c| c.pill.progress ^= true);
            l.toggle(tr("The player on its own"), tr("A click on the music opens only the player instead of all of Home"), cfg.pill.player, |c| c.pill.player ^= true);
            l.toggle(tr("Lyrics"), tr("Title and artist of what plays go to lrclib.net"), cfg.pill.lyrics, |c| c.pill.lyrics ^= true);
        }
        if st.bright.is_some() || finding {
            l.toggle(tr("Brightness"), tr("The pill shows it instead of the Windows bubble"), cfg.pill.brightness, |c| c.pill.brightness ^= true);
        }
        l.toggle(tr("Small changes"), tr("Caps Lock, Num Lock and another sound output show for a moment"), cfg.pill.changes, |c| c.pill.changes ^= true);
    });
}

fn apps(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let finding = l.find.is_some();

    l.card_group(tr("Icons of the apps"), |l| {
        let size = cfg.bar.icon_size;
        l.amount(tr("App icon size"), &format!("{} px", size as u32), (size - Bar::ICON_SIZE_MIN) / (Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN), Slide::IconSize);
        l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
        if cfg.bar.magnify || finding {
            let v = (cfg.bar.growth - Bar::GROWTH_MIN) / (Bar::GROWTH_MAX - Bar::GROWTH_MIN);
            l.amount(tr("How much they grow"), &percent((cfg.bar.growth * 100.0).round() as u8), v, Slide::Growth);
        }
        if cfg.look.style == MotionStyle::Springy && !finding {
            l.toggle_grid(&[
                (tr("Let icons hop"), tr("On a click, while an app starts and when it wants attention"), cfg.bar.hop, |c| c.bar.hop ^= true),
                (tr("Round off square icons"), "", cfg.bar.round_icons, |c| c.bar.round_icons ^= true),
            ]);
        } else {
            if cfg.look.style == MotionStyle::Springy || finding {
                l.toggle(tr("Let icons hop"), tr("On a click, while an app starts and when it wants attention"), cfg.bar.hop, |c| c.bar.hop ^= true);
            }
            l.toggle(tr("Round off square icons"), "", cfg.bar.round_icons, |c| c.bar.round_icons ^= true);
        }
        l.pick(tr("Marks under open apps"), "", picks!(cfg.bar.marks, bar.marks; tr("Dots") => Marks::Dots, tr("Lines") => Marks::Lines, tr("Off") => Marks::None));
    });

    l.card_group(tr("On the bar"), |l| {
        l.toggle(tr("Middle-click to close an app"), tr("Closes all its windows instead of opening a new one"), cfg.bar.middle_click_closes, |c| c.bar.middle_click_closes ^= true);
        l.pick(tr("Several windows of an app"), "", picks!(cfg.bar.several, bar.several; tr("Next one") => Several::Next, tr("Show all") => Several::Show, tr("An icon each") => Several::Apart));
        if (cfg.bar.several == Several::Apart && !cfg.bar.edge.upright()) || finding {
            l.toggle(tr("Titles next to the icons"), tr("While there is room for them"), cfg.bar.titles, |c| c.bar.titles ^= true);
        }
        l.pick(tr("Scrolling over an app"), "", picks!(cfg.bar.wheel, bar.wheel; tr("Off") => Wheel::Nothing, tr("Its windows") => Wheel::Windows, tr("Volume") => Wheel::Volume));
        let n = cfg.bar.recent;
        l.amount(tr("Recently used apps"), &n.to_string(), n as f32 / Bar::RECENT_MAX as f32, Slide::Recent);
        if cfg.bar.several != Several::Apart || finding {
            let which = picks!(cfg.bar.previews, bar.previews; tr("Always") => Previews::Always, tr("Several windows") => Previews::Several, tr("Off") => Previews::Never);
            l.pick(tr("Window previews"), tr("While pointing at an app"), which);
        }
        l.toggle(tr("Peek at windows"), tr("Shows a window while pointing at its preview, and the desktop at its button"), cfg.bar.peek, |c| c.bar.peek ^= true);
        l.toggle_grid(&[
            (tr("Recycle Bin"), tr("Behind the apps, to drop files on"), cfg.bar.recycle_bin, |c| c.bar.recycle_bin ^= true),
            (tr("Show names while pointing"), "", cfg.bar.labels, |c| c.bar.labels ^= true),
            (tr("What apps offer in their menu"), tr("Recent folders and the like, on a right click"), cfg.bar.jumps, |c| c.bar.jumps ^= true),
            (tr("Show badges on apps"), tr("Such as unread messages, or how far a copy is"), cfg.bar.badges, |c| c.bar.badges ^= true),
        ]);
    });

    let has_hidden = !cfg.bar.hidden_apps.is_empty() || !st.left_out.is_empty() || !cfg.bar.always_show.is_empty();
    if cfg.general.alt_tab || has_hidden {
        l.card_group_bare(|l| {
            let place = match cfg.switcher.place {
                SwitcherAt::Middle => tr("Middle"),
                SwitcherAt::Bar => tr("At the bar"),
            };
            let summary = if cfg.general.alt_tab { place } else { tr("Off") };
            l.drill(Some(g::WINDOW), "Alt+Tab", tr("Always show"), summary, None, Page::AppsSwitcher);
        });
    }
}

fn apps_switcher(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let finding = l.find.is_some();

    l.card_group("Alt+Tab", |l| {
        if !cfg.general.alt_tab && !finding {
            l.note(tr("Taken over from Windows"));
        }
        l.pick(tr("Place on the screen"), "", picks!(cfg.switcher.place, switcher.place; tr("Middle") => SwitcherAt::Middle, tr("At the bar") => SwitcherAt::Bar));
        l.toggle(tr("Only windows of this screen"), tr("The one the pointer is on"), cfg.switcher.this_screen, |c| c.switcher.this_screen ^= true);
        l.toggle(tr("Choose only by click"), tr("Pointing at a window does not select it"), cfg.switcher.by_click, |c| c.switcher.by_click ^= true);
    });

    if !cfg.bar.hidden_apps.is_empty() {
        l.card_group(tr("Hidden from the bar"), |l| {
            for id in &cfg.bar.hidden_apps {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Hidden from the bar"), tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
            }
        });
    }

    let closed = cfg.bar.always_show.iter().filter(|id| !st.left_out.iter().any(|a| a.0 == **id)).map(|id| (id, None));
    let apps: Vec<_> = st.left_out.iter().map(|(id, why)| (id, Some(*why))).chain(closed).collect();
    if !apps.is_empty() {
        l.card_group(tr("Always show"), |l| {
            l.note(tr("Windows of these apps stay out of the bar and Alt+Tab, as in Windows. Switch on the ones you miss."));
            for (id, why) in &apps {
                let (k, on) = ((*id).clone(), cfg.bar.always_show.contains(id));
                let sub = match why {
                    Some(Aside::Asked) => tr("Asks to be left out"),
                    Some(Aside::ClickThrough) => tr("Lets clicks through"),
                    None => "",
                };
                l.switch(&st.app_name(id), sub, on, Act::Set(Rc::new(move |c| if on { c.bar.always_show.retain(|x| *x != k) } else { c.bar.always_show.push(k.clone()) })));
            }
        });
    }
}

fn home(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.card_group(tr("What the pill opens"), |l| {
        l.toggle_grid(&[
            (tr("Music"), "", cfg.home.media, |c| c.home.media ^= true),
            (tr("Timer and focus"), "", cfg.home.timer, |c| c.home.timer ^= true),
            (tr("Stash"), tr("Remembers what you copied"), cfg.home.stash, |c| c.home.stash ^= true),
            (tr("To do"), "", cfg.home.todo, |c| c.home.todo ^= true),
            (tr("Notifications"), "", cfg.home.notifications, |c| c.home.notifications ^= true),
            (tr("Calendar"), "", cfg.home.calendar, |c| c.home.calendar ^= true),
        ]);
        l.toggle(tr("Online album artwork"), tr("Send title and artist to MusicBrainz only when local art is missing"), cfg.home.online_covers, |c| c.home.online_covers ^= true);
    });
    l.card_group(tr("Timer and focus"), |l| {
        l.toggle(tr("Ring when the time is up"), "", cfg.home.ring, |c| c.home.ring ^= true);
        l.pick(tr("Quick timers"), tr("Minutes"), picks!(cfg.home.timers, home.timers; "3 · 10" => [3, 10], "5 · 15" => [5, 15], "10 · 30" => [10, 30], "20 · 60" => [20, 60]));
        l.pick(tr("Focus"), tr("Minutes"), picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
        l.pick(tr("Break after focus"), tr("Starts by itself"), picks!(cfg.home.break_minutes, home.break_minutes; tr("Off") => 0, "5" => 5, "10" => 10, "15" => 15));
    });
    l.card_group_bare(|l| {
        l.drill(Some(g::CALENDAR), tr("Calendar"), "", calendar_name(cfg.general.calendar), None, Page::HomeCalendar);
        let tile_count = cfg.quick.tiles.iter().filter(|t| super::quick::useful(st, **t)).count();
        l.drill(Some(g::SLIDERS), tr("Quick settings"), "", &plural(tile_count as u64, "item", "items"), None, Page::Quick);
    });
}

fn home_calendar(l: &mut List) {
    let cfg = &l.ui.st.cfg;
    l.card_group(tr("Calendar"), |l| {
        let [monday, saturday, sunday] = [0, 5, 6].map(|w| capital(weekday_alone(w)));
        l.pick(tr("First day of the week"), "", picks!(cfg.general.week, general.week; tr("Automatic") => Week::Auto, &monday => Week::Monday, &saturday => Week::Saturday, &sunday => Week::Sunday));
        let widest = Calendar::ALL.iter().map(|of| l.ui.p.measure(calendar_name(*of), 13.0, 600)).fold(0.0, f32::max);
        l.select(tr("Calendar"), "", calendar_name(cfg.general.calendar), widest, Menu::Calendar);
        let second = Some(cfg.general.second_calendar).filter(|of| *of != cfg.general.calendar).unwrap_or(Calendar::Off);
        l.select(tr("Second calendar"), tr("Such as lunar days, below those of the month"), calendar_name(second), widest, Menu::SecondCalendar);
        l.pick(tr("Remind before events"), tr("Minutes"), picks!(cfg.home.remind_minutes, home.remind_minutes; tr("Off") => 0, "5" => 5, "10" => 10, "15" => 15, "30" => 30, "60" => 60));
    });
}

fn quick(l: &mut List) {
    let st = l.ui.st;
    let there = |t: &Tile, wide| t.wide() == wide && super::quick::useful(st, *t);
    for (wide, title) in [(true, tr("Wide tiles")), (false, tr("Small tiles"))] {
        l.card_group(title, |l| {
            let shown: Vec<Tile> = st.cfg.quick.tiles.iter().copied().filter(|t| there(t, wide)).collect();
            for (i, t) in shown.iter().enumerate() {
                tile(l, *t, Some((i > 0, i + 1 < shown.len())));
            }
            for t in Tile::ALL.iter().filter(|t| there(t, wide) && !shown.contains(t)) {
                tile(l, *t, None);
            }
            if !wide {
                l.toggle(tr("Sticks and disks to eject"), tr("A line for each one, only while it is plugged in"), st.cfg.quick.drives, |c| c.quick.drives ^= true);
            }
        });
    }
    l.card_group(tr("Sliders"), |l| {
        l.toggle(tr("Show percentages"), "", st.cfg.quick.percent, |c| c.quick.percent ^= true);
        l.toggle(tr("One brightness slider for all screens"), "", st.cfg.quick.all_screens, |c| c.quick.all_screens ^= true);
        l.toggle(tr("Sound after changing the volume"), "", st.cfg.quick.chime, |c| c.quick.chime ^= true);
    });
}

/// `places`: whether there is another one before and after it, if it is shown.
fn tile(l: &mut List, t: Tile, places: Option<(bool, bool)>) {
    let name = super::quick::tile(t).1;
    let detail = if t == Tile::DarkMode { tr("Of Windows and the apps") } else { "" };
    let Some(r) = l.card(name, detail, 120.0) else { return };
    l.ui.toggle(r, ROW_PAD, if l.in_group { 0.0 } else { CARD_RADIUS }, places.is_some(), name, Act::Set(Rc::new(move |c| c.quick.toggle(t))));
    let Some((before, after)) = places else { return };
    let mut a = rect(r.right() - ROW_PAD - 122.0, r.cy() - 16.0, 68.0, 32.0);
    for (there, back, glyph, label) in [(before, true, g::UP, tr("Move up")), (after, false, g::DOWN, tr("Move down"))] {
        let b = a.cut_left(34.0).center(32.0, 32.0);
        if there {
            l.ui.icon_button(b, glyph, label, Act::Set(Rc::new(move |c| c.quick.step(t, back)))).detail = name.into();
        }
    }
}

fn search(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let finding = l.find.is_some();
    l.card_group(tr("Search"), |l| {
        let name = Engine::KNOWN.iter().find(|k| k.0 == cfg.search.engine).map_or(tr("Another one"), |k| k.1);
        let widest = Engine::KNOWN.iter().map(|k| k.1).chain([tr("Another one")]).map(|n| l.ui.p.measure(n, 13.0, 600)).fold(0.0, f32::max);
        l.select(tr("Search the web with"), "", name, widest, Menu::Engine);
        if cfg.search.engine == Engine::Own {
            let fits = cfg.search.own.is_empty() || site(&cfg.search.own).is_some();
            l.field(tr("Address of the search"), if fits { tr("With %s where your words go") } else { tr("This is not an address with %s in it") }, Field::Engine, "https://example.com/?q=%s");
        }
        if cfg.search.files && !finding {
            l.toggle_grid(&[
                (tr("Find files"), tr("Uses the index Windows already keeps"), cfg.search.files, |c| c.search.files ^= true),
                ("Everything", tr("While that program is running, it finds the files, on all disks"), cfg.search.everything, |c| c.search.everything ^= true),
            ]);
        } else {
            l.toggle(tr("Find files"), tr("Uses the index Windows already keeps"), cfg.search.files, |c| c.search.files ^= true);
            if cfg.search.files || finding {
                l.toggle("Everything", tr("While that program is running, it finds the files, on all disks"), cfg.search.everything, |c| c.search.everything ^= true);
            }
        }
    });
    l.card_group(tr("Start"), |l| {
        let look = |to: StartButton| Act::Set(Rc::new(move |c: &mut Config| c.bar.start_button = to));
        let now = cfg.bar.start_button;
        let mut buttons = vec![
            (smooth_core::APP.to_string(), now == StartButton::Smooth, look(StartButton::Smooth)),
            (tr("Squares").into(), now == StartButton::Squares, look(StartButton::Squares)),
            (tr("Picture…").into(), now == StartButton::Picture, Act::ChooseIcon(super::bar::START.into())),
        ];
        if cfg.general.win_key {
            buttons.push((tr("No button").into(), now == StartButton::Hidden, look(StartButton::Hidden)));
        }
        l.choose(tr("Start button"), if now == StartButton::Hidden && cfg.general.win_key { tr("The Windows key still opens Start") } else { "" }, &buttons);
        l.toggle(tr("Use the Start menu of Windows"), if cfg.general.search_key { tr("Win+S still opens this one") } else { "" }, cfg.search.windows_start, |c| c.search.windows_start ^= true);
        let places = [(tr("At the pill"), StartAt::Pill), (tr("In the middle"), StartAt::Middle), (tr("At its button"), StartAt::Button)];
        let places = &places[cfg.bar.floats() as usize..];
        let now = places.iter().map(|p| p.1).find(|p| *p == cfg.search.start_at).unwrap_or(StartAt::Button);
        let put = |to: StartAt| -> Change { Rc::new(move |c: &mut Config| c.search.start_at = to) };
        l.pick(tr("Where Start opens"), "", &places.iter().map(|(name, to)| (*name, now == *to, put(*to))).collect::<Vec<_>>());
        l.pick(tr("Size of Start"), "", picks!(cfg.search.start_size, search.start_size; tr("Small") => StartSize::Small, tr("Normal") => StartSize::Normal, tr("Large") => StartSize::Large));
        l.toggle_grid(&[
            (tr("Show pinned apps"), "", cfg.search.pinned, |c| c.search.pinned ^= true),
            (tr("Show recent files"), "", cfg.search.recent, |c| c.search.recent ^= true),
            (tr("Folders beside the power button"), tr("Documents, downloads and pictures"), cfg.search.places, |c| c.search.places ^= true),
            (tr("Show all apps"), tr("Without them only the pinned ones; search still finds everything"), cfg.search.all_apps, |c| c.search.all_apps ^= true),
        ]);
        if cfg.search.pinned || finding {
            l.button(tr("Pins of the Windows menu"), tr("Adds them to those here, once. What is in a folder comes as single apps"), tr("Take over"), Act::TakePins);
        }
        if cfg.search.all_apps || finding {
            l.pick(tr("Arrange all apps"), "", picks!(cfg.search.apps_as, search.apps_as; tr("Grid") => AppsAs::Grid, tr("List") => AppsAs::List));
            if cfg.search.apps_as == AppsAs::List || finding {
                l.toggle(tr("Folders of the Windows menu"), tr("Apps that Windows keeps together stay together"), cfg.search.folders, |c| c.search.folders ^= true);
            }
            for id in &cfg.search.hidden {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Hidden from Start"), tr("Show again"), Act::Set(Rc::new(move |c| c.search.hidden.retain(|x| *x != k))));
            }
        }
    });
    l.note(tr("Type a sum to calculate it, “timer 10” to start a timer, “yt”, “gh”, “wiki” or “maps” and a few words to search there."));
}

/// Pure notification settings — coding agents live under `Page::Ai`.
fn alerts(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let finding = l.find.is_some();

    l.card_group(tr("Focus"), |l| {
        l.toggle(tr("Do not disturb"), tr("New ones wait quietly in the home panel"), cfg.alerts.do_not_disturb, |c| c.alerts.do_not_disturb ^= true);
        l.toggle(tr("Quiet while the screen is shared"), tr("Or recorded, or shown the same by a projector"), cfg.alerts.quiet_shared, |c| c.alerts.quiet_shared ^= true);
        l.toggle(tr("Over full screen"), tr("New ones and login codes also show over a video or a game"), cfg.alerts.over_full, |c| c.alerts.over_full ^= true);
    });

    l.card_group(tr("Position"), |l| {
        let places =
            [(tr("Off"), None), (tr("Pill"), Some(Corner::Off)), ("↖", Some(Corner::TopLeft)), ("↗", Some(Corner::TopRight)), ("↙", Some(Corner::BottomLeft)), ("↘", Some(Corner::BottomRight))];
        let place = cfg.alerts.in_pill.then_some(cfg.alerts.card);
        let set = |p: Option<Corner>| Rc::new(move |c: &mut Config| (c.alerts.in_pill, c.alerts.card) = (p.is_some(), p.unwrap_or(Corner::Off))) as Change;
        l.pick(tr("Show new ones"), tr("In the pill or in a corner of the screen"), &places.map(|(name, p)| (name, p == place, set(p))));
        if cfg.bar.all_screens || finding {
            l.pick(tr("On which screen"), "", picks!(cfg.alerts.screen, alerts.screen; tr("All screens") => TellOn::All, tr("Main screen") => TellOn::Main, tr("The one in use") => TellOn::Used));
        }
        l.pick(tr("For how long"), "", picks!(cfg.alerts.seconds, alerts.seconds; tr("4 s") => 4, tr("6 s") => 6, tr("10 s") => 10, tr("20 s") => 20, tr("Stay") => 0));
    });

    l.card_group(tr("Notifications"), |l| {
        l.toggle_grid(&[
            (tr("Low charge"), tr("At 20 and 10 percent"), cfg.alerts.low_charge, |c| c.alerts.low_charge ^= true),
            (tr("Offer login codes"), tr("A code from a message is one click from the clipboard"), cfg.alerts.codes, |c| c.alerts.codes ^= true),
            (tr("Screenshots"), tr("They wait in the pill for a moment, to be dragged where you need them"), cfg.alerts.shots, |c| c.alerts.shots ^= true),
            (tr("Downloads"), tr("A file waits in the pill once it is complete, to be opened or dragged away"), cfg.alerts.downloads, |c| c.alerts.downloads ^= true),
        ]);
    });

    l.card_group_bare(|l| {
        let count = cfg.alerts.muted.len() + cfg.alerts.no_flash.len();
        let summary = if count > 0 {
            plural(count as u64, "item", "items")
        } else if cfg.alerts.only_ours {
            tr("On").into()
        } else {
            tr("Off").into()
        };
        let badge = st.notes_denied.then_some((tr("Off"), Tone::Warn));
        l.drill(Some(g::APPS), tr("From other programs"), tr("Hide the banners of Windows"), &summary, badge, Page::AlertsApps);
    });
}

fn alerts_apps(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let finding = l.find.is_some();

    l.card_group(tr("From other programs"), |l| {
        if st.notes_denied {
            l.button(tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"), tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()));
        }
        if !cfg.alerts.in_pill && !finding {
            l.note(tr("In the pill or in a corner of the screen"));
        }
        l.toggle(tr("Hide the banners of Windows"), tr("Except for calls, alarms and reminders, which have buttons"), cfg.alerts.only_ours, |c| c.alerts.only_ours ^= true);
        l.toggle(tr("When a window or a tray icon flashes"), tr("Some messengers do nothing else when somebody writes"), cfg.alerts.flashing, |c| c.alerts.flashing ^= true);
        for id in &cfg.alerts.muted {
            let k = id.clone();
            l.button(&st.app_name(id), tr("New ones wait quietly in the home panel"), tr("Remove"), Act::Set(Rc::new(move |c| c.alerts.muted.retain(|x| *x != k))));
        }
        for id in &cfg.alerts.no_flash {
            let k = id.clone();
            l.button(&st.app_name(id), tr("Ignore when it flashes"), tr("Remove"), Act::Set(Rc::new(move |c| c.alerts.no_flash.retain(|x| *x != k))));
        }
    });
}

fn keys(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let finding = l.find.is_some();

    l.card_group(tr("Taken over from Windows"), |l| {
        l.toggle(tr("Windows key"), tr("Start, Win+1–9, Win+A, Win+N, Win+B, Win+S, Win+X"), cfg.general.win_key, |c| c.general.win_key ^= true);
        if cfg.general.win_key || finding {
            l.toggle("Win+S", tr("Opens this search. Switched off, that of Windows"), cfg.general.search_key, |c| c.general.search_key ^= true);
        }
        l.toggle("Alt+Tab", tr("Live window switcher; type to filter, Del or Ctrl+W closes"), cfg.general.alt_tab, |c| c.general.alt_tab ^= true);
        if cfg.general.alt_tab || finding {
            l.toggle(tr("Alt and the key above Tab"), tr("Goes through the windows of the app in front"), cfg.switcher.same_app, |c| c.switcher.same_app ^= true);
        }
        l.toggle(tr("Volume keys"), tr("The pill shows the volume instead of the Windows bubble"), cfg.general.media_keys, |c| c.general.media_keys ^= true);
        if cfg.feeds.clipboard {
            l.toggle("Win+V", tr("What you copied, with pictures and a search"), cfg.general.clips_key, |c| c.general.clips_key ^= true);
        } else {
            l.toggle("Win+V", tr("Needs “Remember what I copy”, under Privacy"), cfg.general.clips_key, |c| c.general.clips_key ^= true);
            if cfg.general.clips_key && !finding {
                l.button(tr("Privacy"), tr("Remember what I copy"), tr("Open"), Act::Open(What::Settings(Page::Privacy)));
            }
        }
    });

    let all_keys = [
        ("Win", tr("Start and search")),
        ("Win + 1…9", tr("Open or switch to an app on the bar")),
        ("Win + Shift + 1…9", tr("New window of that app")),
        ("Win + A", tr("Quick settings")),
        ("Win + X", tr("System tools")),
        ("Win + N", tr("Notifications")),
        ("Win + B", tr("Apps in the background")),
        ("Win + V", tr("What you copied")),
        ("Win + Ctrl + V", tr("Sound")),
        ("Alt + Tab", tr("Switch windows")),
        ("Ctrl + ↵", tr("Open a result as administrator")),
        ("Esc", tr("Close")),
    ];
    l.card_group(tr("All shortcuts"), |l| {
        if finding {
            for (k, t) in all_keys {
                if let Some(q) = l.row(t, "", 170.0) {
                    let w = l.ui.p.measure(k, 12.0, 600) + 18.0;
                    let r = rect(q.right() - w, q.cy() - 13.0, w, 26.0);
                    l.ui.plate(r, 8.0, l.ui.c.track);
                    l.ui.center(k, r, 12.0, 600, l.ui.c.text);
                }
            }
            return;
        }
        for pair in all_keys.chunks(2) {
            let r = l.slot(38.0);
            if l.dry {
                continue;
            }
            let half = r.w * 0.5;
            let left = rect(r.x, r.y, half, r.h);
            let right = rect(r.x + half, r.y, r.w - half, r.h);
            if pair.len() == 2 {
                l.ui.p.fill(rect(r.x + half, r.y + 8.0, 1.0, r.h - 16.0), 0.0, l.ui.c.line);
            }
            for (cell, &(k, t)) in [left, right].into_iter().zip(pair.iter()) {
                let mut q = cell.inset(12.0, 0.0);
                let kw = (l.ui.p.measure(k, 11.0, 600) + 14.0).min(q.w * 0.52);
                let pill = rect(q.right() - kw, q.cy() - 11.5, kw, 23.0);
                l.ui.plate(pill, 7.0, l.ui.c.track);
                l.ui.center(k, pill, 11.0, 600, l.ui.c.text);
                q.cut_right(kw + 8.0);
                l.ui.text(t, q, 12.0, 400, l.ui.c.dim);
            }
        }
    });
    l.note(tr("While a window that runs as administrator is in front, Windows keeps these keys to itself."));
}

/// How it went when a program was asked for its limits.
fn asked(o: Outcome, who: Who) -> String {
    match o {
        Outcome::None | Outcome::Limits => tr("Starts it for a moment now and then. That costs nothing from the limit"),
        Outcome::Missing if who == Who::Claude => tr("Claude Code was not found on this computer"),
        Outcome::Missing => tr("Codex was not found on this computer"),
        Outcome::Old => tr("Your Claude Code is too old for this. Please update it"),
        Outcome::Silent => return tr("{} did not answer. Smooth U will try again").replace("{}", if who == Who::Claude { "Claude Code" } else { "Codex" }),
        Outcome::Nothing => tr("It named no limits. Is it up to date and signed in with a plan?"),
        Outcome::Spent => tr("Stopped until Smooth U restarts, as asking was not free"),
    }
    .into()
}

/// Compact AI & Coding Agents hub — each domain drills down cleanly.
fn ai(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;

    l.card_group(tr("Agents"), |l| {
        if st.found.kettu || cfg.alerts.kettu != Agents::Off || !cfg.alerts.kettu_url.is_empty() || cfg.ai.kettu || st.found.kettu_limits.is_some() {
            let (badge_lbl, badge_tone) = match st.kettu_source {
                Some(smooth_platform::kettu::Source::Bridge) => (tr("Connected to Kettu plugin"), Tone::Good),
                Some(smooth_platform::kettu::Source::Snapshot) => (tr("Using Kettu snapshot"), Tone::Accent),
                None => (tr("Not connected"), Tone::Neutral),
            };
            l.drill(Some(g::BOLT), "Kettu", tr("The pill tells, a click opens the thread"), agents_label(cfg.alerts.kettu), Some((badge_lbl, badge_tone)), Page::AiKettu);
        }
        let active_agents = [cfg.alerts.agents != Agents::Off, cfg.alerts.copilot != Agents::Off, cfg.alerts.opencode != Agents::Off].into_iter().filter(|&x| x).count();
        let agent_sum = if active_agents > 0 { format!("{active_agents} / 3") } else { tr("Off").into() };
        l.drill(Some(g::BOLT), tr("Agents"), "T3 Code · GitHub Copilot · OpenCode", &agent_sum, None, Page::AiAgents);
    });

    l.card_group(tr("AI limits"), |l| {
        let src_sum = if !st.accounts.is_empty() {
            plural(st.accounts.len() as u64, "account with limits", "accounts with limits")
        } else {
            let active = [cfg.ai.claude, cfg.ai.codex, cfg.ai.orca, cfg.ai.t3, cfg.ai.kettu, !cfg.ai.sources.is_empty()].into_iter().filter(|&x| x).count();
            if active > 0 {
                plural(active as u64, "item", "items")
            } else {
                tr("Off").into()
            }
        };
        l.drill(Some(g::GLOBE), tr("Where the numbers come from"), "Claude · Codex · Orca", &src_sum, None, Page::AiSources);

        let bar_sum = if cfg.bar.zone(Island::Ai).is_some() { details().iter().find(|d| d.0 == cfg.ai.detail).map_or(tr("On"), |d| d.1) } else { tr("Off") };
        l.drill(Some(g::BAR), tr("On the bar"), tr("Show this island"), bar_sum, None, Page::AiBar);
    });
}

fn ai_kettu(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let (status, status_tone) = match st.kettu_source {
        Some(smooth_platform::kettu::Source::Bridge) => (tr("Connected to Kettu plugin"), Tone::Good),
        Some(smooth_platform::kettu::Source::Snapshot) => (tr("Using Kettu snapshot"), Tone::Accent),
        None if cfg.alerts.kettu_url.is_empty() => (tr("Paste the address from Kettu's Smooth U Bridge plugin"), Tone::Neutral),
        None => (tr("Not connected"), Tone::Warn),
    };
    let pill_label = match st.kettu_source {
        Some(smooth_platform::kettu::Source::Bridge) => tr("Connected to Kettu plugin"),
        Some(smooth_platform::kettu::Source::Snapshot) => tr("Using Kettu snapshot"),
        None => tr("Not connected"),
    };
    l.card_group("Kettu", |l| {
        let status_title = format!("Kettu · {}", tr("Agents"));
        if let Some(q) = l.row(&status_title, "", l.ui.p.measure(pill_label, 11.5, 600) + 20.0) {
            l.status_badge(q, pill_label, status_tone);
        }
        l.pick(
            &format!("Kettu · {}", tr("Notifications")),
            tr("The pill tells, a click opens the thread"),
            picks!(cfg.alerts.kettu, alerts.kettu; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
        );
        let limits_sub = match st.found.kettu_limits {
            Some(n) if cfg.ai.kettu => format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits")),
            None if cfg.ai.kettu && st.kettu_source.is_some() => tr("Reads what it writes down on this PC").into(),
            None if cfg.ai.kettu => tr("Not connected").into(),
            _ => tr("Nothing is read").into(),
        };
        l.toggle(&format!("Kettu · {}", tr("AI limits")), &limits_sub, cfg.ai.kettu, |c| c.ai.kettu ^= true);
        l.field(tr("Bridge address"), status, Field::KettuUrl, "http://127.0.0.1:…");
    });
}

fn ai_agents(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let finding = l.find.is_some();

    l.card_group("T3 Code", |l| {
        l.pick(
            &format!("T3 Code · {}", tr("Notifications")),
            if st.found.t3.is_some() { tr("The pill tells, a click opens the thread") } else { tr("T3 Code is not on this computer") },
            picks!(cfg.alerts.agents, alerts.agents; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
        );
        match st.found.t3 {
            Some(n) => {
                let sub = if cfg.ai.t3 { format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits")) } else { tr("Nothing is read").into() };
                l.toggle(&format!("T3 Code · {}", tr("AI limits")), &sub, cfg.ai.t3, |c| c.ai.t3 ^= true);
            }
            None => {
                let _ = l.row(&format!("T3 Code · {}", tr("AI limits")), tr("Not on this PC. It knows the limits of all accounts you use in it"), 0.0);
            }
        }
    });

    if st.found.copilot || cfg.alerts.copilot != Agents::Off || finding {
        l.card_group("GitHub Copilot", |l| {
            l.pick(
                &format!("GitHub Copilot · {}", tr("Agents")),
                tr("The pill tells, a click opens its window"),
                picks!(cfg.alerts.copilot, alerts.copilot; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
            );
        });
    }
    if st.found.opencode || cfg.alerts.opencode != Agents::Off || finding {
        l.card_group("OpenCode", |l| {
            l.pick(
                &format!("OpenCode · {}", tr("Agents")),
                tr("Cannot tell when it asks for permission"),
                picks!(cfg.alerts.opencode, alerts.opencode; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
            );
        });
    }
}

fn ai_sources(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let finding = l.find.is_some();

    l.card_group("Claude · Codex", |l| {
        let (now, sub) = match (cfg.ai.claude, st.claude_ready, st.found.claude) {
            (true, true, _) => (Claude::Code, tr("Connected: limits update while you use it")),
            (true, _, true) => (Claude::App, tr("Claude Code also tells when limits start over")),
            (false, _, true) => (Claude::Off, tr("Nothing is read")),
            (true, ..) if cfg.ai.ask_claude => (Claude::Code, tr("Reads your limits from Claude Code, never your account")),
            _ => (Claude::Off, tr("Reads your limits from Claude Code, never your account")),
        };
        let mut ways = vec![(tr("Off"), Claude::Off), (tr("App"), Claude::App), ("Claude Code", Claude::Code)];
        ways.retain(|w| w.1 != Claude::App || st.found.claude);
        l.choose("Claude", sub, &ways.into_iter().map(|(n, c)| (n.to_string(), now == c, Act::Claude(c))).collect::<Vec<_>>());
        l.toggle(tr("Ask Claude Code for its limits"), &asked(st.found.asked[Who::Claude as usize], Who::Claude), cfg.ai.claude && cfg.ai.ask_claude, |c| {
            c.ai.ask_claude = !(c.ai.claude && c.ai.ask_claude);
            c.ai.claude |= c.ai.ask_claude;
        });

        l.toggle("Codex", tr("Reads what it writes down on this PC"), cfg.ai.codex, |c| {
            c.ai.codex ^= true;
            c.ai.ask_codex &= c.ai.codex;
        });
        l.toggle(tr("Ask Codex for its limits"), &asked(st.found.asked[Who::Codex as usize], Who::Codex), cfg.ai.codex && cfg.ai.ask_codex, |c| {
            c.ai.ask_codex = !(c.ai.codex && c.ai.ask_codex);
            c.ai.codex |= c.ai.ask_codex;
        });

        if cfg.ai.orca || st.found.orca.is_some() || finding {
            let sub = match st.found.orca {
                Some(n) if cfg.ai.orca => format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits")),
                None if cfg.ai.orca => tr("Not connected").into(),
                _ => tr("Nothing is read").into(),
            };
            l.toggle("Orca", &sub, cfg.ai.orca, |c| c.ai.orca ^= true);
        }
    });

    l.card_group(tr("Where the numbers come from"), |l| {
        for (i, s) in cfg.ai.sources.iter().enumerate() {
            let name = if s.starts_with("https://") { short_url(s) } else { smooth_platform::util::file_stem(s) };
            let sub = match st.found.own.get(i) {
                Some(0) => tr("No limits in there").to_string(),
                Some(n) => plural(*n as u64, "account with limits", "accounts with limits"),
                None => String::new(),
            };
            let gone = s.clone();
            l.button(&name, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.ai.sources.retain(|x| *x != gone))));
        }
        l.field(tr("Something else"), tr("A JSON file or an https:// address"), Field::Limits, "C:\\…\\limits.json");
        l.button(tr("Example of such a file"), tr("Any program or script can write one"), tr("Copy"), Act::Copy(EXAMPLE.into()));
    });

    if !st.accounts.is_empty() {
        l.card_group(tr("Accounts"), |l| {
            for (p, seat) in st.accounts.iter().zip(seats(&cfg.ai, &st.accounts)) {
                let left = match &p.shown(&cfg.ai, utc(st))[..] {
                    [] => p.balance.as_ref().map_or(String::new(), |b| tr("{} left").replace("{}", &b.text())),
                    [w] => limit(&cfg.ai, w.used),
                    all => all.iter().map(|w| super::bar::percent(cfg.ai.shown(w.used / 100.0))).collect::<Vec<_>>().join(" · "),
                };
                let sub = [&p.maker, &left].into_iter().filter(|s| !s.is_empty() && **s != p.name).cloned().collect::<Vec<_>>().join(smooth_core::i18n::comma());
                let to = |s: Showing| -> Change {
                    let id = p.id.clone();
                    Rc::new(move |c: &mut Config| {
                        c.ai.accounts.insert(id.clone(), s);
                    })
                };
                l.pick(&p.name, &sub, &[(tr("On the bar"), Showing::Bar), (tr("In the panel"), Showing::Panel), (tr("Hidden"), Showing::Hidden)].map(|(n, s)| (n, seat == s, to(s))));
            }
        });
    }
}

fn ai_bar(l: &mut List) {
    let cfg = &l.ui.st.cfg;
    let finding = l.find.is_some();
    l.card_group(tr("On the bar"), |l| {
        let on = cfg.bar.zone(Island::Ai).is_some();
        let sub = l.room(Island::Ai);
        l.switch(tr("Show this island"), sub, on, Act::Set(Rc::new(move |c| c.bar.put(Island::Ai, (!on).then_some(Zone::Middle)))));
        let all = details();
        let widest = all.iter().map(|d| l.ui.p.measure(d.1, 13.0, 600)).fold(0.0, f32::max);
        let label = all.iter().find(|d| d.0 == cfg.ai.detail).map_or("", |d| d.1);
        l.select(tr("How much to show"), tr("A click always shows everything"), label, widest, Menu::Limits);
        l.pick(tr("Numbers and rings show"), "", picks!(cfg.ai.count, ai.count; tr("What is left") => Count::Left, tr("What is used") => Count::Used));
        l.toggle(tr("Session and week together"), tr("Each account has a ring of its own, the session around the week"), cfg.ai.both, |c| c.ai.both ^= true);
        if !cfg.ai.both || finding {
            l.pick(tr("Which limit"), "", picks!(cfg.ai.number, ai.number; tr("The most used") => Number::Fullest, tr("Session") => Number::Session, tr("Week") => Number::Week));
        }
        l.toggle(tr("Accounts of one service together"), tr("In short lines, for those who have many"), cfg.ai.grouped, |c| c.ai.grouped ^= true);
        l.toggle(tr("Tell me about my limits"), tr("When one is nearly used up, and when it is back"), cfg.ai.warn, |c| c.ai.warn ^= true);
    });
}

fn feeds(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.card_group(tr("Weather"), |l| {
        match &cfg.weather.town {
            Some(t) => l.button(&t.name, &t.region, tr("Remove"), Act::Set(Rc::new(|c| c.weather.town = None))),
            None => {
                l.field(tr("Town"), tr("Weather comes from Open-Meteo once you choose one"), Field::Town, tr("Search for a town"));
                for t in st.towns.iter().take(6) {
                    l.button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()));
                }
                if st.towns.is_empty() {
                    l.button(tr("Where I am"), tr("Asks Windows once, to about a kilometre"), tr("Choose"), Act::Here);
                }
            }
        }
        l.pick(tr("Units"), "", picks!(cfg.weather.units, weather.units; "°C" => Units::Celsius, "°F" => Units::Fahrenheit));
        if cfg.weather.town.is_some() || l.find.is_some() {
            l.toggle(tr("Air quality"), tr("With °C by the European index, with °F by the American one"), cfg.weather.air, |c| c.weather.air ^= true);
        }
    });
    l.card_group(tr("Calendars"), |l| {
        for (i, u) in cfg.feeds.calendars.iter().enumerate() {
            l.button(
                &short_url(u),
                tr("Refreshes every half hour"),
                tr("Remove"),
                Act::Set(Rc::new(move |c| {
                    if i < c.feeds.calendars.len() {
                        c.feeds.calendars.remove(i);
                    }
                })),
            );
        }
        l.field(tr("Add a calendar"), tr("Private .ics address from Google, Outlook or Apple"), Field::Calendar, "https://… or C:\\…ics");
        l.note(tr("Holidays come the same way: from the .ics address of a calendar with those of your country."));
    });
    l.card_group(tr("Accounts"), |l| {
        l.field("GitHub", tr("Shows public contributions of this user"), Field::Github, tr("User name"));
    });
}

fn privacy(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let finding = l.find.is_some();

    l.card_group(tr("What stays here"), |l| {
        l.toggle(tr("Remember what I copy"), tr("Passwords from password managers are always skipped"), cfg.feeds.clipboard, |c| c.feeds.clipboard ^= true);
        if cfg.feeds.clipboard || finding {
            l.toggle(tr("Leave out keys and tokens"), tr("Text that looks like an access key or a private key is not remembered"), cfg.feeds.skip_secrets, |c| c.feeds.skip_secrets ^= true);
        }
        l.pick(
            tr("Forget copied things after"),
            tr("What you keep stays"),
            picks!(cfg.feeds.forget_days, feeds.forget_days; tr("Never") => 0, tr("1 day") => 1, tr("1 week") => 7, tr("1 month") => 30),
        );
        l.pick(
            tr("How many copied things are remembered"),
            &tr("And up to {} pictures").replace("{}", &Stash::pictures(cfg.feeds.remember).to_string()),
            picks!(cfg.feeds.remember, feeds.remember; "50" => 50, "150" => 150, "500" => 500),
        );
    });
    l.note(tr("There is no account and no tracking. Notes, clipboard and screen time live in one folder on this PC and are never sent anywhere."));
    l.note(tr("Login codes are forgotten when Smooth U closes, unless you pin one. Notifications are only read while the home panel, the pill or login codes need them."));

    l.card_group(tr("Your data"), |l| {
        l.button(tr("Your data"), "", tr("Open folder"), Act::Url(smooth_platform::util::data_dir().to_string_lossy().into_owned()));
        l.button(tr("Settings in a file"), tr("For another PC or to be safe. The addresses of your calendars are in it too"), tr("Save…"), Act::KeepSettings);
        l.button(tr("Settings from a file"), tr("Takes the place of what is set now"), tr("Load…"), Act::LoadSettings);
    });
    l.note(tr("GitHub is asked for new versions, unless you switch that off. The rest only if you switch it on: weather (Open-Meteo), calendars at the addresses you add, public contributions from GitHub. Web searches open in your browser."));
    l.note(tr("Lyrics come from lrclib.net, also only if you switch them on. It is told the title and the artist of each song, once."));
}

fn about(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let u = &st.update;

    // Clean hero card with version, mark, update action & auto-update toggle.
    l.card_group_bare(|l| {
        let hero = l.slot(76.0);
        if !l.dry {
            let mut q = hero.inset(ROW_PAD, 0.0);
            mark(l.ui, q.cut_left(40.0).center(36.0, 36.0));
            q.cut_left(14.0);
            let col = l.ui.c;
            let ver = format!("{} {}", tr("Version"), Version::own());
            let mut info = q;
            let action = match (&u.stage, u.newer()) {
                (Stage::Fetching(_) | Stage::Ready, _) => Some((tr("Fetching the new version"), None)),
                (_, Some(r)) => Some((tr("See what is new"), Some((Act::Open(What::Update), r.version.to_string())))),
                (Stage::Looking, _) => Some((tr("Looking for a new version…"), None)),
                (Stage::Failed(_), _) => Some((tr("Look again"), Some((Act::LookForUpdate, String::new())))),
                (Stage::Rest, None) if u.looked.is_some() => Some((tr("Look again"), Some((Act::LookForUpdate, String::new())))),
                (Stage::Rest, None) => Some((tr("Look for a new one"), Some((Act::LookForUpdate, String::new())))),
            };
            if let Some((lbl, Some((act, _)))) = &action {
                let bw = l.ui.p.measure(lbl, 13.0, 600) + 28.0;
                let btn = info.cut_right(bw).center(bw, 32.0);
                l.ui.button(btn, None, lbl, if u.newer().is_some() { Kind::Primary } else { Kind::Normal }, act.clone());
                info.cut_right(12.0);
            }
            l.ui.text(smooth_core::APP, rect(info.x, info.y + 16.0, info.w, 22.0), 17.0, 600, col.text);
            let last = u.looked.map_or(String::new(), |t| tr("looked at {}").replace("{}", &st.clock(minutes(t))));
            let sub = match (&u.stage, u.newer()) {
                (Stage::Fetching(_) | Stage::Ready, _) => format!("{ver} · {}", tr("Fetching the new version")),
                (_, Some(r)) => format!("{ver} · {}", tr("Smooth U {} is here").replace("{}", &r.version.to_string())),
                (Stage::Looking, _) => format!("{ver} · {}", tr("Looking for a new version…")),
                (Stage::Failed(e), _) => format!("{ver} · {e}"),
                (Stage::Rest, None) if u.looked.is_some() => format!("{ver} · {} · {last}", tr("This is the newest version")),
                (Stage::Rest, None) => ver,
            };
            l.ui.text(&sub, rect(info.x, info.y + 40.0, info.w, 18.0), 12.0, 400, col.dim);
        }
        l.toggle(tr("Look for new versions"), tr("Asks GitHub a few times a day; nothing is installed by itself"), cfg.general.updates, |c| c.general.updates ^= true);
    });

    if !cfg!(target_arch = "aarch64") {
        l.note(crate::update::sources());
    }

    l.card_group(tr("Support the author"), |l| {
        l.sponsorship();
    });

    l.note(tr("Free software under the GPL 3.0 licence. An independent project, not connected with Microsoft."));

    // Visually separated destructive / exit actions at the very bottom.
    let (what, keys) = reset(Page::About);
    l.card_group_bare(|l| {
        if l.find.is_some() || cfg.reset(&keys) != *cfg {
            l.button(what, tr("What you pinned, hid or named stays"), tr("Reset"), Act::Open(What::Menu(Menu::Reset(Page::About))));
        }
        l.button(tr("Quit"), tr("The Windows taskbar comes back at once"), tr("Quit"), Act::Quit);
    });
}

/// Limits from anywhere, in the format of `usage::own`.
const EXAMPLE: &str = r#"{"name": "Budget", "windows": [{"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200}]}"#;

fn accent(l: &mut List) {
    let st = l.ui.st;
    let cur = st.cfg.look.accent.clone();
    let Some(q) = l.row(tr("Accent"), tr("Automatic follows the wallpaper"), 321.0) else { return };
    let c = l.ui.c;
    let choices = ["", "windows", "#7aa2f7", "#a78bfa", "#f472b6", "#fb7185", "#fb923c", "#facc15", "#4ade80", "#2dd4bf", "#ffffff"];
    let mut x = q.right();
    for hex in choices.iter().rev() {
        let r = rect(x - 28.0, q.cy() - 13.0, 26.0, 26.0);
        x -= 29.0;
        let letter = match *hex {
            "" => "A",
            "windows" => "W",
            _ => "",
        };
        let own = st.look.accent.filter(|_| *hex == "windows").map(|c| smooth_core::color::readable(smooth_core::color::rgb(c)));
        let col = own.or(smooth_core::color::Color::parse(hex)).unwrap_or(st.accent);
        l.ui.p.circle(r.cx(), r.cy(), 10.0, col);
        if *hex == "#ffffff" {
            l.ui.p.ring(r.cx(), r.cy(), 9.6, 1.0, 1.0, c.faint, c.faint);
        }
        if !letter.is_empty() {
            l.ui.center(letter, r, 11.0, 600, smooth_core::color::rgb(0x101014));
        }
        if *hex == cur {
            l.ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        let v = hex.to_string();
        let name = match *hex {
            "" => tr("Automatic"),
            "windows" => tr("As in Windows"),
            _ => hex,
        };
        l.ui.spot(r, name, 13.0, Act::Set(Rc::new(move |c| c.look.accent = v.clone()))).role = Role::Radio(*hex == cur);
    }
}

/// Where a calendar comes from, without what is secret in its address.
fn short_url(u: &str) -> String {
    match u.split_once("://") {
        Some((_, rest)) => format!("{}/…", rest.split('/').next().unwrap_or(rest)),
        None => u.rsplit('\\').next().unwrap_or(u).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_page_has_one_place_in_navigation() {
        for p in Page::ALL {
            let root = p.root();
            assert!(Page::NAV.contains(&root), "{p:?}");
            match p.parent() {
                Some(parent) => assert!(parent.children().contains(&p), "{p:?}"),
                None => assert_eq!(p, root),
            }
        }
    }

    #[test]
    fn every_setting_is_on_one_page_or_stays_when_all_start_over() {
        let stays = [
            "general.name",
            "general.welcomed",
            "games.exes",
            "bar.pins",
            "bar.start_pins",
            "bar.hidden_apps",
            "bar.always_show",
            "bar.icons",
            "bar.profiles",
            "bar.tray_pins",
            "bar.tray_order",
            "bar.by_tray",
            "bar.tray_hidden",
            "pill.words",
            "pill.quiet",
            "search.own",
            "search.hidden",
            "alerts.muted",
            "bar.collapsed",
            "alerts.no_flash",
            "weather.town",
            "feeds.github",
            "feeds.calendars",
            "ai.sources",
            "ai.accounts",
        ];
        let on_pages = reset(Page::About).1;
        let mut all: Vec<&str> = on_pages.iter().chain(&stays).copied().collect();
        all.sort();
        assert!(all.windows(2).all(|w| w[0] != w[1]), "twice: {all:?}");
        let first = serde_json::to_value(Config::default()).unwrap();
        for (section, keys) in first.as_object().unwrap() {
            for key in keys.as_object().unwrap().keys() {
                let name = format!("{section}.{key}");
                assert!(all.contains(&name.as_str()), "{name} is on no page, see keys_of");
            }
        }
        for name in on_pages {
            let (section, key) = name.split_once('.').unwrap();
            assert!(!first[section][key].is_null(), "{name}");
        }
    }

    #[test]
    fn subpage_header_has_back_button_to_parent() {
        let easel = crate::ui::tests::Easel::new();
        let st = crate::ui::tests::state();
        let out = easel.draw(&st, crate::ui::tests::screen(1080.0), (W, H), |ui| draw(ui, Page::Shadows));
        assert!(out.spots.iter().any(|s| s.r.y < 70.0 && matches!(s.act, Act::Open(What::Settings(Page::Look)))), "expected back/parent breadcrumb spot to Page::Look in header");
    }

    #[test]
    fn header_includes_minimize_and_close_buttons() {
        let easel = crate::ui::tests::Easel::new();
        let st = crate::ui::tests::state();
        let out = easel.draw(&st, crate::ui::tests::screen(1080.0), (W, H), |ui| draw(ui, Page::General));
        let min_spot = out.spots.iter().find(|s| s.r.y < 70.0 && matches!(s.act, Act::MinimizeSettings)).expect("expected Minimize button in header");
        let close_spot = out.spots.iter().find(|s| s.r.y < 70.0 && matches!(s.act, Act::Close)).expect("expected Close button in header");
        assert!(min_spot.r.right() <= close_spot.r.x, "Minimize ({:?}) should sit strictly left of Close ({:?})", min_spot.r, close_spot.r);
    }

    #[test]
    fn top_right_reset_appears_only_when_modified() {
        let easel = crate::ui::tests::Easel::new();
        let mut st = crate::ui::tests::state();
        let has_header_reset = |st: &State, p: Page| {
            let out = easel.draw(st, crate::ui::tests::screen(1080.0), (W, H), |ui| draw(ui, p));
            out.spots.iter().any(|s| s.r.y < 70.0 && matches!(s.act, Act::Open(What::Menu(Menu::Reset(q))) if q == p))
        };
        assert!(!has_header_reset(&st, Page::Bar));
        assert!(!has_header_reset(&st, Page::Islands));
        st.cfg.status.seconds = !st.cfg.status.seconds;
        assert!(has_header_reset(&st, Page::Islands), "sub-page header should show scoped Reset");
        assert!(has_header_reset(&st, Page::Bar), "root page header should show Reset when child sub-page differs");
    }

    #[test]
    fn drill_and_toggle_grid_primitives_work() {
        let easel = crate::ui::tests::Easel::new();
        let st = crate::ui::tests::state();
        let out = easel.draw(&st, crate::ui::tests::screen(1080.0), (636.0, 400.0), |ui| {
            let mut l = List { ui, a: rect(0.0, 0.0, 636.0, 400.0), dry: false, warn: false, lost: None, find: None, in_group: false, group_rows: 0, has_group: false };
            l.card_group_bare(|l| {
                l.drill(Some(g::BRUSH), "Shadows", "Offsets", "65%", Some(("On", Tone::Good)), Page::Shadows);
                l.toggle_grid(&[("Music", "Play", true, |c| c.home.media ^= true), ("To do", "", false, |c| c.home.todo ^= true)]);
            });
        });
        assert!(out.spots.iter().any(|s| matches!(s.act, Act::Open(What::Settings(Page::Shadows)))));
        assert!(out.spots.iter().filter(|s| matches!(s.role, Role::Toggle(_))).count() == 2);
    }

    #[test]
    fn tray_is_reachable_on_default_config() {
        let easel = crate::ui::tests::Easel::new();
        let mut st = crate::ui::tests::state();
        assert!(!st.cfg.bar.has_tray(), "default config starts with tray hidden");
        let out = easel.draw(&st, crate::ui::tests::screen(1080.0), (636.0, 900.0), |ui| body(ui, Page::Islands));
        assert!(out.spots.iter().any(|s| matches!(s.act, Act::SelectIsland(Island::Tray))), "Tray chip must be visible on default config");

        st.preview.pick(Island::Tray);
        let out = easel.draw(&st, crate::ui::tests::screen(1080.0), (636.0, 900.0), |ui| body(ui, Page::Islands));
        assert!(out.spots.iter().any(|s| matches!(s.act, Act::Open(What::Quick(Quick::Tray)))));
        assert!(out.spots.iter().any(|s| matches!(s.act, Act::RefreshTray)));
        assert!(!out.spots.iter().any(|s| s.detail == tr("Position") && s.label == tr("Left")), "no placement row when tray is inactive");

        st.cfg.bar.tray_arrow = true;
        let out = easel.draw(&st, crate::ui::tests::screen(1080.0), (636.0, 900.0), |ui| body(ui, Page::Islands));
        assert!(out.spots.iter().any(|s| s.detail == tr("Position") && s.label == tr("Left")), "placement row appears once tray is active");
    }

    #[test]
    fn gated_subpages_never_render_blank() {
        let easel = crate::ui::tests::Easel::new();
        let mut st = crate::ui::tests::state();
        st.cfg.general.alt_tab = false;
        st.cfg.alerts.in_pill = false;
        for p in [Page::Liquid, Page::BarHide, Page::AppsSwitcher, Page::AiKettu, Page::AlertsApps] {
            let out = easel.draw(&st, crate::ui::tests::screen(1080.0), (W, H), |ui| draw(ui, p));
            let h = out.body.unwrap().1;
            assert!(h > 120.0, "{p:?} rendered blank or near-empty ({h}px)");
        }
    }

    #[test]
    fn search_finds_subpage_settings_without_drill_rows() {
        let easel = crate::ui::tests::Easel::new();
        for (query, expected) in [("Refraction", Page::Liquid), ("Compact status bar", Page::BarHide), ("Kettu", Page::AiKettu), ("Alt+Tab", Page::AppsSwitcher)] {
            let mut st = crate::ui::tests::state();
            st.drafts.insert(Field::Find, smooth_core::edit::TextBox::new(query));
            let head = easel.draw(&st, crate::ui::tests::screen(1080.0), (W, H), |ui| draw(ui, Page::General));
            assert!(head.body.unwrap().1 > 80.0, "search '{query}' found nothing");
            let out = easel.draw(&st, crate::ui::tests::screen(1080.0), (636.0, 2400.0), |ui| body(ui, Page::General));
            assert!(out.spots.iter().any(|s| matches!(s.act, Act::Open(What::Settings(p)) if p == expected)), "search '{query}' should link directly to {expected:?}");
        }
    }

    #[test]
    fn root_pages_stay_within_compact_height_budget() {
        let easel = crate::ui::tests::Easel::new();
        let st = crate::ui::tests::state();
        for p in Page::NAV {
            let out = easel.draw(&st, crate::ui::tests::screen(1080.0), (W, H), |ui| draw(ui, p));
            let h = out.body.unwrap().1;
            assert!(h <= 820.0, "{p:?} exceeded compact height budget: {h:.0}px > 820px");
        }
    }

    #[test]
    fn single_screen_mode_renders_bar_and_islands_cleanly() {
        let easel = crate::ui::tests::Easel::new();
        let mut st = crate::ui::tests::state();
        st.displays = vec![Display { monitor: 1, key: "m1".into(), name: "Main".into() }, Display { monitor: 2, key: "m2".into(), name: "Side".into() }];
        st.only = Some("m2".into());
        let bar_head = easel.draw(&st, crate::ui::tests::screen(1080.0), (W, H), |ui| draw(ui, Page::Bar));
        assert!(bar_head.body.unwrap().1 > 100.0);
        let bar_body = easel.draw(&st, crate::ui::tests::screen(1080.0), (636.0, 900.0), |ui| body(ui, Page::Bar));
        assert!(bar_body.spots.iter().any(|s| matches!(s.act, Act::Open(What::Settings(Page::Islands)))));
        let isl_head = easel.draw(&st, crate::ui::tests::screen(1080.0), (W, H), |ui| draw(ui, Page::Islands));
        assert!(isl_head.body.unwrap().1 > 100.0);
    }

    #[test]
    fn island_chip_width_leaves_full_room_for_label_text() {
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let max_w = 560.0;
        for sample in ["时钟和状态", "胶囊", "应用", "屏幕使用时间", "Clock and status", "Device charge"] {
            let text_w = sh.measure(sample, 12.0, 600, None).0;
            let w = island_chip_width(text_w, max_w);
            let mut inner = rect(0.0, 0.0, w, 30.0).inset(CHIP_PAD_X, 0.0);
            inner.cut_left(CHIP_DOT);
            inner.cut_left(CHIP_DOT_GAP);
            inner.cut_left(CHIP_ICON);
            inner.cut_left(CHIP_ICON_GAP);
            assert!(inner.w >= text_w.ceil(), "{sample}: text box width {} < measured text width {}", inner.w, text_w);
        }
        // Also verify real rendered island chip spots have full width for every island label.
        let easel = crate::ui::tests::Easel::new();
        let st = crate::ui::tests::state();
        let out = easel.draw(&st, crate::ui::tests::screen(1080.0), (636.0, 900.0), |ui| body(ui, Page::Islands));
        let chrome = 2.0 * CHIP_PAD_X + CHIP_DOT + CHIP_DOT_GAP + CHIP_ICON + CHIP_ICON_GAP;
        for &i in Island::ALL {
            let spot = out.spots.iter().find(|s| matches!(s.act, Act::SelectIsland(x) if x == i)).expect("missing island chip spot");
            let text_w = sh.measure(island_name(i), 12.0, 600, None).0;
            assert!(spot.r.w - chrome >= text_w.ceil(), "{i:?}: chip width {} leaves {} < text {}", spot.r.w, spot.r.w - chrome, text_w);
        }
    }
}

const CHIP_PAD_X: f32 = 9.0;
const CHIP_DOT: f32 = 10.0;
const CHIP_DOT_GAP: f32 = 4.0;
const CHIP_ICON: f32 = 14.0;
const CHIP_ICON_GAP: f32 = 5.0;
const CHIP_TEXT_SLACK: f32 = 4.0;

fn island_chip_width(text_w: f32, max_w: f32) -> f32 {
    let chrome = 2.0 * CHIP_PAD_X + CHIP_DOT + CHIP_DOT_GAP + CHIP_ICON + CHIP_ICON_GAP + CHIP_TEXT_SLACK;
    (text_w.ceil() + chrome).min(max_w)
}

mod scroll;
use scroll::scrolling;
use smooth_core::{
    knob::Knob,
    scroll::{file_name, is, Dial},
};

fn shadow_controls(l: &mut List) {
    let st = l.ui.st;
    let shadow = st.cfg.bar.shadow;
    if l.find.is_none() {
        let mut head = l.slot(76.0).inset(ROW_PAD, 0.0);
        if !l.dry {
            let ui = &mut l.ui;
            let c = ui.c;
            let reset = tr("Reset shadow");
            let w = ui.p.measure(reset, 13.0, 600) + 28.0;
            ui.button(head.cut_right(w).center(w, 32.0), None, reset, Kind::Normal, Act::Set(Rc::new(|c| c.bar.shadow = Default::default())));
            let r = head.cut_left(156.0).center(100.0, 30.0);
            let preview = r.offset(shadow.x as f32 * 0.5, shadow.y as f32 * 0.5);
            for i in (0..=10).rev() {
                let g = i as f32;
                let alpha = (if c.dark { 0.082 } else { 0.047 }) * (1.0 - g / 11.0) * shadow.opacity as f32 / 100.0;
                ui.p.fill(preview.inset(-g, -g), 15.0 + g, Color::BLACK.alpha(alpha));
            }
            ui.p.fill(r, 15.0, c.solid);
            ui.p.stroke(r, 15.0, 1.0, c.rim.0);
            let mut q = r.inset(13.0, 0.0);
            ui.p.icon(g::CLOCK, q.cut_left(18.0), 14.0, c.text);
            ui.center(&st.clock(minutes(st.now)), q, 12.0, 600, c.text);
            ui.text(tr("Set opacity to 0% to hide the shadow"), head.inset(4.0, 0.0), 12.0, 400, c.dim);
        }
    }
    let pct = |v: i16| (v as f32 / BarShadow::RANGE as f32 + 1.0) / 2.0;
    for (label, detail, value, slide) in [
        (tr("Horizontal offset"), shadow.x.to_string(), pct(shadow.x), Slide::ShadowX),
        (tr("Vertical offset"), shadow.y.to_string(), pct(shadow.y), Slide::ShadowY),
        (tr("Shadow opacity"), format!("{}%", shadow.opacity), shadow.opacity as f32 / 100.0, Slide::ShadowOpacity),
    ] {
        if let Some(mut q) = l.row(label, "", 300.0) {
            l.ui.right(&detail, q.cut_right(56.0), 12.5, 600, l.ui.c.text);
            let r = q.cut_right(244.0).center(244.0, 28.0);
            l.ui.slider(r, value, None, label, slide);
        }
    }
}
