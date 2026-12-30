//! Standalone top-level borderless glass window hosting Smooth U Settings.
use crate::overlay::{Panel, Slot};
use crate::state::{Page, State, What};
use crate::surface::{px, Cx, Place, Surface};
use crate::ui::{Ctx, Spot};
use crate::views;
use crate::win;
use smooth_compose::parts::Lens;
use smooth_compose::{Backdrop, Gfx, GlassStyle, Shape};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::util::Monitor;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::RECT;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

/// Minimum logical width/height of the standalone Settings window on very small monitors.
const MIN_LOGICAL: f32 = 320.0;
/// Inner margin kept around dropdown menus, tooltips, and color pickers inside Settings.
const POPUP_MARGIN: f32 = 8.0;
/// Windows 11 `DWMWCP_ROUND` corner radius in monitor DIPs.
const DWM_ROUND_RADIUS: f32 = 8.0;

/// Compute `(scale, logical_w, logical_h, px_w, px_h)` for the Settings window on a monitor.
pub fn window_size(cfg_size: f32, monitor_w: i32, monitor_h: i32, monitor_scale: f32) -> (f32, f32, f32, i32, i32) {
    let scale = monitor_scale * cfg_size / 100.0;
    let max_w = (monitor_w as f32 / scale - 24.0).max(MIN_LOGICAL);
    let max_h = (monitor_h as f32 / scale - 90.0).max(MIN_LOGICAL);
    let logical_w = views::settings::W.min(max_w);
    let logical_h = views::settings::H.min(max_h);
    let px_w = (logical_w * scale).round() as i32;
    let px_h = (logical_h * scale).round() as i32;
    (scale, logical_w, logical_h, px_w, px_h)
}

/// Choose the initial top-left desktop pixel position on `m`: clamp `saved` onto `m` if present,
/// or center on `m` otherwise.
pub fn initial_pos(saved: Option<(i32, i32)>, win_px: (i32, i32), m: &Monitor) -> (i32, i32) {
    let max_x = (m.x + m.w - win_px.0).max(m.x);
    let max_y = (m.y + m.h - win_px.1).max(m.y);
    let (x, y) = match saved {
        Some((sx, sy)) => (sx, sy),
        None => (m.x + (m.w - win_px.0) / 2, m.y + (m.h - win_px.1) / 2),
    };
    (x.clamp(m.x, max_x), y.clamp(m.y, max_y))
}

/// Clamp a popup (dropdown menu, tooltip, or color picker) of `size` near `at` so it stays
/// completely inside `(8.0..bounds.0 - 8.0, 8.0..bounds.1 - 8.0)`.
pub fn clamp_popup(at: (f32, f32), size: (f32, f32), bounds: (f32, f32)) -> Rect {
    let max_w = (bounds.0 - POPUP_MARGIN * 2.0).max(0.0);
    let max_h = (bounds.1 - POPUP_MARGIN * 2.0).max(0.0);
    let w = size.0.clamp(0.0, max_w);
    let h = size.1.clamp(0.0, max_h);
    let max_x = (bounds.0 - POPUP_MARGIN - w).max(POPUP_MARGIN);
    let max_y = (bounds.1 - POPUP_MARGIN - h).max(POPUP_MARGIN);
    rect(at.0.clamp(POPUP_MARGIN, max_x), at.1.clamp(POPUP_MARGIN, max_y), w, h)
}

/// Choose the window origin when handling a queued `WM_DPICHANGED`: prefer the live window rect
/// when not minimized (falling back to `saved_pos`), never snapping back to a stale mid-drag
/// `suggested` origin.
pub(crate) fn dpi_changed_origin(live: Option<(i32, i32)>, iconic: bool, saved_pos: (i32, i32), _suggested: (i32, i32, i32, i32)) -> (i32, i32) {
    if iconic {
        saved_pos
    } else {
        live.unwrap_or(saved_pos)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MonitorSync {
    pub monitor: isize,
    pub monitor_size: (i32, i32),
    pub monitor_scale: f32,
    pub pos: (i32, i32),
    pub scale: f32,
    pub logical_size: (f32, f32),
    pub px_size: (i32, i32),
}

impl MonitorSync {
    /// Recompute monitor geometry, scale, logical/pixel dimensions, and clamped position for `m`.
    /// Returns `(changed, place_without_resize)`.
    pub(crate) fn sync_monitor(&mut self, cfg_size: f32, m: &Monitor) -> (bool, bool) {
        let (scale, w, h, px_w, px_h) = window_size(cfg_size, m.w, m.h, m.scale);
        let next_pos = initial_pos(Some(self.pos), (px_w, px_h), m);
        let moved = next_pos != self.pos;
        let resized = (scale - self.scale).abs() > 1e-4 || (px_w, px_h) != self.px_size;
        let changed = moved
            || resized
            || m.id != self.monitor
            || (m.w, m.h) != self.monitor_size
            || (m.scale - self.monitor_scale).abs() > 1e-4;
        self.monitor = m.id;
        self.monitor_size = (m.w, m.h);
        self.monitor_scale = m.scale;
        self.pos = next_pos;
        self.scale = scale;
        self.logical_size = (w, h);
        self.px_size = (px_w, px_h);
        (changed, moved && !resized)
    }
}

pub struct SettingsWindow {
    pub hwnd: isize,
    pub monitor: isize,
    pub pos: (i32, i32),
    pub scale: f32,
    pub ctx: Ctx,
    pub page: Page,
    pub host_blur: bool,
    monitor_size: (i32, i32),
    monitor_scale: f32,
    px_size: (i32, i32),
    gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    _root: ContainerVisual,
    panels: ContainerVisual,
    style: GlassStyle,
    lens: Lens,
    surface: Surface,
    menu: Option<Surface>,
    tip: Option<Surface>,
    picker: Option<Surface>,
    leaving: Vec<Surface>,
    dark: Option<bool>,
}

impl SettingsWindow {
    pub fn new(gfx: &Rc<Gfx>, st: &State, motion: Motion, m: &Monitor, page: Page, saved_pos: Option<(i32, i32)>) -> Result<Self> {
        let (scale, w, h, px_w, px_h) = window_size(st.cfg.general.size, m.w, m.h, m.scale);
        let pos = initial_pos(saved_pos, (px_w, px_h), m);
        let title = format!("{} — {}", smooth_core::APP, tr("Settings"));
        let (hwnd, host) = win::settings_window(&title, pos.0, pos.1, px_w, px_h, st.pal.dark)?;
        Self::inside(gfx, st, motion, m, page, hwnd, host, pos, (scale, w, h, px_w, px_h)).inspect_err(|_| {
            win::destroy(hwnd);
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn inside(
        gfx: &Rc<Gfx>,
        st: &State,
        motion: Motion,
        m: &Monitor,
        page: Page,
        hwnd: isize,
        host: bool,
        pos: (i32, i32),
        (scale, w, h, px_w, px_h): (f32, f32, f32, i32, i32),
    ) -> Result<Self> {
        let c = &gfx.compositor;
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(smooth_platform::util::hwnd(hwnd), false)? };
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        target.SetRoot(&root)?;

        let panels = c.CreateContainerVisual()?;
        panels.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        root.Children()?.InsertAtTop(&panels)?;

        let host_blur = host && c.CreateHostBackdropBrush().is_ok();
        let style = Self::make_style(gfx, st, host_blur, scale)?;
        let lens = Lens::new(gfx)?;
        let ctx = Ctx { apps: 0, monitor: m.id, w, h };
        let cx = Cx { gfx, st, motion, ctx, scale, lens: &lens };
        let surface = Surface::new(&cx, &style, (px_w as f32, px_h as f32), &What::Settings(page), rect(0.0, 0.0, w, h), (0.5, 0.5))?;
        surface.glass.move_to(Self::window_shape((px_w, px_h), m.scale), None)?;
        surface.glass.show()?;
        root.Children()?.InsertAtBottom(&surface.glass.root)?;

        win::visible(hwnd, true);
        win::restore_and_focus(hwnd);

        Ok(Self {
            hwnd,
            monitor: m.id,
            pos,
            scale,
            ctx,
            page,
            host_blur,
            monitor_size: (m.w, m.h),
            monitor_scale: m.scale,
            px_size: (px_w, px_h),
            gfx: gfx.clone(),
            _target: target,
            _root: root,
            panels,
            style,
            lens,
            surface,
            menu: None,
            tip: None,
            picker: None,
            leaving: vec![],
            dark: Some(st.pal.dark),
        })
    }

    fn backdrop(st: &State, host_blur: bool) -> Backdrop {
        if !st.solid() && !st.saving() && host_blur && st.look.transparency {
            Backdrop::Live
        } else {
            Backdrop::Solid
        }
    }

    fn make_style(gfx: &Rc<Gfx>, st: &State, host_blur: bool, scale: f32) -> Result<GlassStyle> {
        let mut style = GlassStyle::new(gfx, Self::backdrop(st, host_blur), scale, (0.0, 0.0), (0.0, 0.0))?;
        style.flex = if st.cfg.look.style == smooth_core::config::MotionStyle::Fluid { 1.0 } else { 0.0 };
        Ok(style)
    }

    /// Fill the entire client rect and match Windows 11's native `DWMWCP_ROUND` corner radius.
    fn window_shape(px_size: (i32, i32), monitor_scale: f32) -> Shape {
        Shape {
            rect: rect(0.0, 0.0, px_size.0 as f32, px_size.1 as f32),
            radius: (DWM_ROUND_RADIUS * monitor_scale).round(),
        }
    }

    fn origin(&self) -> (i32, i32) {
        if smooth_platform::wins::minimized(self.hwnd) {
            return self.pos;
        }
        let mut r = RECT::default();
        if unsafe { GetWindowRect(smooth_platform::util::hwnd(self.hwnd), &mut r) }.is_ok() {
            (r.left, r.top)
        } else {
            self.pos
        }
    }

    pub fn refresh(&mut self, st: &State, motion: Motion, menu: Option<&Panel>, tip: Option<&Panel>, picker: Option<&Panel>, dirty: u32) -> Result<()> {
        let sh = self.gfx.shared.clone();
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let area = rect(0.0, 0.0, self.ctx.w, self.ctx.h);
        let what = What::Settings(self.page);

        let mut failed = Ok(());
        let mut note = |r: Result<()>| {
            if failed.is_ok() {
                failed = r;
            }
        };

        note(self.surface.update(&cx, &what, area, dirty, None));
        note(self.surface.glass.move_to(Self::window_shape(self.px_size, self.monitor_scale), None));

        let bounds = (self.ctx.w, self.ctx.h);
        let overlay_px = (self.px_size.0 as f32, self.px_size.1 as f32);
        let popup_rect = |p: &Panel, is_menu: bool| -> Rect {
            let s = views::size(st, &sh, self.ctx, &p.what);
            let at = if is_menu {
                (
                    if st.rtl { p.from.x - s.0 } else { p.from.x },
                    if p.from.y + s.1 > bounds.1 - POPUP_MARGIN { p.from.y - s.1 } else { p.from.y },
                )
            } else {
                let above_y = p.from.y - s.1 - POPUP_MARGIN;
                let y = if above_y >= POPUP_MARGIN { above_y } else { p.from.bottom() + POPUP_MARGIN };
                (p.from.cx() - s.0 / 2.0, y)
            };
            clamp_popup(at, s, bounds)
        };

        let slots = [
            (&mut self.menu, menu, true, (st.rtl as u8 as f32, 0.0)),
            (&mut self.tip, tip, false, (0.5, 1.0)),
            (&mut self.picker, picker, false, (0.5, 1.0)),
        ];
        for (slot, want, is_menu, anchor) in slots {
            match (slot.as_mut(), want) {
                (Some(s), Some(p)) => {
                    let r = popup_rect(p, is_menu);
                    let jump = matches!(p.what, What::Menu(_)) && s.what != p.what;
                    let quick = s.what == p.what;
                    note(s.update(&cx, &p.what, r, dirty, if jump { None } else { motion.follow().filter(|_| quick).or(motion.panel()) }));
                }
                (None, Some(p)) => {
                    let r = popup_rect(p, is_menu);
                    match Surface::new(&cx, &self.style, overlay_px, &p.what, r, anchor) {
                        Ok(s) => {
                            if let Err(e) = self.panels.Children().and_then(|c| c.InsertAtTop(&s.glass.root)) {
                                note(Err(e));
                                continue;
                            }
                            let at = if is_menu { (p.from.x, p.from.y) } else { (r.cx(), r.cy()) };
                            note(s.glass.pop_in((at.0 * self.scale, at.1 * self.scale), motion.popover(), motion.panel()));
                            *slot = Some(s);
                        }
                        Err(e) => note(Err(e)),
                    }
                }
                (Some(_), None) => {
                    let s = slot.take().unwrap();
                    note(s.glass.pop_out(motion.popover().mul_f32(0.8), motion.retreat()));
                    self.leaving.push(s);
                }
                (None, None) => {}
            }
        }
        failed
    }

    pub fn restyle(&mut self, st: &State, motion: Motion) -> Result<()> {
        let (scale, w, h, px_w, px_h) = window_size(st.cfg.general.size, self.monitor_size.0, self.monitor_size.1, self.monitor_scale);
        let resized = (scale - self.scale).abs() > 1e-4 || (px_w, px_h) != self.px_size;
        if resized {
            self.scale = scale;
            self.ctx.w = w;
            self.ctx.h = h;
            self.px_size = (px_w, px_h);
            if !smooth_platform::wins::minimized(self.hwnd) {
                win::place(self.hwnd, self.pos.0, self.pos.1, px_w, px_h);
            }
            self.surface.rect = rect(0.0, 0.0, w, h);
            for s in std::iter::once(&mut self.surface).chain([&mut self.menu, &mut self.tip, &mut self.picker].into_iter().flatten()) {
                s.glass.resize_overlay(px_w as f32, px_h as f32)?;
            }
        }
        self.restyle_inner(st, motion, resized)
    }

    fn restyle_inner(&mut self, st: &State, motion: Motion, resized: bool) -> Result<()> {
        win::set_dark_frame(self.hwnd, st.pal.dark);
        self.style = Self::make_style(&self.gfx, st, self.host_blur, self.scale)?;
        let turned = self.dark.replace(st.pal.dark).is_some_and(|was| was != st.pal.dark);
        self.style.fade = if turned { motion.content_in() * 2 } else { Duration::ZERO };

        let mut done = Ok(());
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        done = done.and(self.surface.redo(&cx, &self.style));
        if resized {
            done = done.and(self.surface.glass.move_to(Self::window_shape(self.px_size, self.monitor_scale), None));
        }
        let bounds = (self.ctx.w, self.ctx.h);
        for s in [&mut self.menu, &mut self.tip, &mut self.picker].into_iter().flatten() {
            if resized {
                s.rect = clamp_popup((s.rect.x, s.rect.y), (s.rect.w, s.rect.h), bounds);
                let shape = Shape { rect: px(s.rect, self.scale), radius: views::radius(st, &s.what, (s.rect.w, s.rect.h)) * self.scale };
                done = done.and(s.glass.move_to(shape, None));
            }
            done = done.and(s.redo(&cx, &self.style));
        }
        for s in &self.leaving {
            let _ = s.glass.style(&self.style, &st.pal);
        }
        self.style.fade = Duration::ZERO;
        done
    }

    pub fn dpi_changed(&mut self, st: &State, motion: Motion, dpi: u32, suggested: (i32, i32, i32, i32)) -> Result<()> {
        let iconic = smooth_platform::wins::minimized(self.hwnd);
        let mut rect_now = RECT::default();
        let live_rect = (!iconic && unsafe { GetWindowRect(smooth_platform::util::hwnd(self.hwnd), &mut rect_now) }.is_ok()).then_some(rect_now);
        let live_pos = live_rect.map(|r| (r.left, r.top));
        let live_size = live_rect.map(|r| (r.right - r.left, r.bottom - r.top));

        let monitor_scale = (dpi as f32 / 96.0).max(0.5);
        let mon = smooth_platform::wins::monitor_of(self.hwnd);
        if mon != 0 {
            self.monitor = mon;
            self.ctx.monitor = mon;
            if let Some(m) = smooth_platform::util::monitors().into_iter().find(|m| m.id == mon) {
                self.monitor_size = (m.w, m.h);
            }
        }
        self.monitor_scale = monitor_scale;
        let (scale, w, h, px_w, px_h) = window_size(st.cfg.general.size, self.monitor_size.0, self.monitor_size.1, self.monitor_scale);
        self.pos = dpi_changed_origin(live_pos, iconic, self.pos, suggested);
        let size_changed = live_size.map_or((px_w, px_h) != self.px_size, |s| s != (px_w, px_h));
        self.scale = scale;
        self.ctx.w = w;
        self.ctx.h = h;
        self.px_size = (px_w, px_h);
        if !iconic && size_changed {
            win::place(self.hwnd, self.pos.0, self.pos.1, px_w, px_h);
        }
        self.surface.rect = rect(0.0, 0.0, w, h);
        for s in std::iter::once(&mut self.surface).chain([&mut self.menu, &mut self.tip, &mut self.picker].into_iter().flatten()) {
            s.glass.resize_overlay(px_w as f32, px_h as f32)?;
        }
        self.restyle_inner(st, motion, true)
    }

    pub fn sync_monitor(&mut self, st: &State, motion: Motion, m: &Monitor) -> Result<()> {
        let mut next = MonitorSync {
            monitor: self.monitor,
            monitor_size: self.monitor_size,
            monitor_scale: self.monitor_scale,
            pos: self.pos,
            scale: self.scale,
            logical_size: (self.ctx.w, self.ctx.h),
            px_size: self.px_size,
        };
        let (changed, place_without_resize) = next.sync_monitor(st.cfg.general.size, m);
        if !changed {
            return Ok(());
        }
        self.monitor = next.monitor;
        self.ctx.monitor = next.monitor;
        self.monitor_size = next.monitor_size;
        self.monitor_scale = next.monitor_scale;
        self.pos = next.pos;
        if place_without_resize && !smooth_platform::wins::minimized(self.hwnd) {
            win::place(self.hwnd, self.pos.0, self.pos.1, self.px_size.0, self.px_size.1);
        }
        self.restyle(st, motion)
    }

    pub fn moved(&mut self, x: i32, y: i32) {
        self.pos = (x, y);
        let mon = smooth_platform::wins::monitor_of(self.hwnd);
        if mon != 0 && mon != self.monitor {
            self.monitor = mon;
            self.ctx.monitor = mon;
            if let Some(m) = smooth_platform::util::monitors().into_iter().find(|m| m.id == mon) {
                self.monitor_size = (m.w, m.h);
                self.monitor_scale = m.scale;
            }
        }
    }

    pub fn tick(&mut self) -> Option<Instant> {
        let now = Instant::now();
        let mut next: Option<Instant> = None;
        let mut soon = |t: Option<Instant>| {
            if let Some(t) = t {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        };
        for s in std::iter::once(&mut self.surface).chain([&mut self.menu, &mut self.tip, &mut self.picker].into_iter().flatten()) {
            soon(s.tick(now));
        }
        let panels = &self.panels;
        self.leaving.retain_mut(|s| {
            soon(s.tick(now));
            let keep = s.glass.leaving();
            if !keep {
                let _ = panels.Children().and_then(|c| c.Remove(&s.glass.root));
            }
            keep
        });
        next
    }

    pub fn desktop_point(&self, sx: i32, sy: i32) -> (f32, f32) {
        let (ox, oy) = self.origin();
        ((sx - ox) as f32 / self.scale, (sy - oy) as f32 / self.scale)
    }

    #[allow(dead_code)]
    pub fn on_desktop(&self, (x, y): (f32, f32), r: Rect) -> (i32, i32, Rect) {
        let (ox, oy) = self.origin();
        let px_x = ox + (x * self.scale).round() as i32;
        let px_y = oy + (y * self.scale).round() as i32;
        let r_px = px(r, self.scale).offset(ox as f32, oy as f32);
        (px_x, px_y, r_px)
    }

    pub fn hit(&self, _st: &State, x: f32, y: f32) -> Option<(Slot, Option<Place>)> {
        for slot in [Slot::Menu, Slot::Sheet] {
            let Some(f) = self.surface(slot) else { continue };
            let Some((lx, ly)) = f.local(x, y) else { continue };
            return Some((slot, f.page.hit(lx, ly)));
        }
        None
    }

    pub fn spot(&self, slot: Slot, place: Place) -> Option<(&Spot, Rect)> {
        let f = self.surface(slot)?;
        Some((f.page.spot(place)?, f.page.place(place)?.offset(f.rect.x, f.rect.y)))
    }

    pub fn edge(&self, slot: Slot, x: f32, y: f32) -> Option<f32> {
        let f = self.surface(slot)?;
        f.page.edge(x - f.rect.x, y - f.rect.y)
    }

    pub fn surface(&self, slot: Slot) -> Option<&Surface> {
        match slot {
            Slot::Menu => self.menu.as_ref(),
            Slot::Sheet => Some(&self.surface),
            _ => None,
        }
    }

    pub fn surface_mut(&mut self, slot: Slot) -> Option<&mut Surface> {
        match slot {
            Slot::Menu => self.menu.as_mut(),
            Slot::Sheet => Some(&mut self.surface),
            _ => None,
        }
    }

    pub fn with(&mut self, st: &State, motion: Motion, slot: Slot, f: impl FnOnce(&Cx, &mut Surface) -> Result<()>) -> Result<()> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let Some(surface) = (match slot {
            Slot::Menu => self.menu.as_mut(),
            Slot::Sheet => Some(&mut self.surface),
            _ => None,
        }) else {
            return Ok(());
        };
        f(&cx, surface)
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        crate::uia::forget(self.hwnd);
        win::destroy(self.hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::rect;
    use smooth_platform::util::Monitor;

    fn mon(x: i32, y: i32, w: i32, h: i32, scale: f32) -> Monitor {
        Monitor { id: 1, name: "DISPLAY1".into(), x, y, w, h, scale, primary: true }
    }

    #[test]
    fn settings_window_size_clamps_to_monitor_work_area() {
        // Normal 1920x1080 @ 100% monitor, 100% UI size: full W x H.
        let (s1, w1, h1, pw1, ph1) = window_size(100.0, 1920, 1080, 1.0);
        assert_eq!(s1, 1.0);
        assert_eq!((w1, h1), (crate::views::settings::W, crate::views::settings::H));
        assert_eq!((pw1, ph1), (920, 660));

        // 2560x1440 @ 125% monitor, 100% UI size: fits full W x H scaled by 1.25.
        let (s2, w2, h2, pw2, ph2) = window_size(100.0, 2560, 1440, 1.25);
        assert_eq!(s2, 1.25);
        assert_eq!((w2, h2), (crate::views::settings::W, crate::views::settings::H));
        assert_eq!((pw2, ph2), ((920.0f32 * 1.25).round() as i32, (660.0f32 * 1.25).round() as i32));

        // Small 800x600 @ 100% monitor: clamps width to 800 - 24 and height to 600 - 90.
        let (s3, w3, h3, pw3, ph3) = window_size(100.0, 800, 600, 1.0);
        assert_eq!(s3, 1.0);
        assert_eq!((w3, h3), (776.0, 510.0));
        assert_eq!((pw3, ph3), (776, 510));

        // Tiny monitor enforces 320.0 minimum logical dimensions.
        let (_, w4, h4, pw4, ph4) = window_size(100.0, 300, 300, 1.0);
        assert_eq!((w4, h4), (320.0, 320.0));
        assert_eq!((pw4, ph4), (320, 320));
    }

    #[test]
    fn settings_initial_pos_centers_or_clamps_saved_position() {
        let m = mon(0, 0, 1920, 1080, 1.0);
        // Unsaved centers on monitor.
        assert_eq!(initial_pos(None, (920, 660), &m), (500, 210));
        // Saved in-bounds is preserved.
        assert_eq!(initial_pos(Some((240, 180)), (920, 660), &m), (240, 180));
        // Saved off-screen (e.g. unplugged monitor to the left/bottom) clamps back onto monitor bounds.
        assert_eq!(initial_pos(Some((-1920, 900)), (920, 660), &m), (0, 420));
        assert_eq!(initial_pos(Some((2500, -100)), (920, 660), &m), (1000, 0));

        // Negative-origin secondary monitor centers and clamps relative to monitor origin.
        let left = mon(-1920, 100, 1920, 1080, 1.0);
        assert_eq!(initial_pos(None, (920, 660), &left), (-1420, 310));
        assert_eq!(initial_pos(Some((500, 2000)), (920, 660), &left), (-920, 520));
    }

    #[test]
    fn settings_popup_clamps_inside_window_bounds() {
        let bounds = (920.0, 660.0);
        // In-bounds popup stays put.
        assert_eq!(clamp_popup((120.0, 140.0), (220.0, 180.0), bounds), rect(120.0, 140.0, 220.0, 180.0));
        // Near bottom/right edge clamps inside (8..bounds.0-8, 8..bounds.1-8).
        let r = clamp_popup((820.0, 560.0), (220.0, 200.0), bounds);
        assert_eq!(r, rect(692.0, 452.0, 220.0, 200.0));
        assert!(r.x >= 8.0 && r.right() <= bounds.0 - 8.0);
        assert!(r.y >= 8.0 && r.bottom() <= bounds.1 - 8.0);
        // Negative origin clamps to top-left margin.
        assert_eq!(clamp_popup((-20.0, -10.0), (160.0, 120.0), bounds), rect(8.0, 8.0, 160.0, 120.0));
        // Oversized popup clamps its size to bounds - 16.0.
        assert_eq!(clamp_popup((50.0, 50.0), (1200.0, 900.0), bounds), rect(8.0, 8.0, 904.0, 644.0));
    }

    #[test]
    fn dpi_changed_origin_preserves_live_drop_position() {
        let stale_suggested = (800, 200, 1150, 825);
        // Live drop position wins over stale mid-drag suggested origin.
        assert_eq!(dpi_changed_origin(Some((1420, 310)), false, (400, 150), stale_suggested), (1420, 310));
        // Missing live rect falls back to saved position, never stale suggested origin.
        assert_eq!(dpi_changed_origin(None, false, (400, 150), stale_suggested), (400, 150));
        // Minimized window ignores iconic (-32000, -32000) rect and preserves saved position.
        assert_eq!(dpi_changed_origin(Some((-32000, -32000)), true, (400, 150), stale_suggested), (400, 150));
    }

    #[test]
    fn sync_monitor_updates_size_and_scale_when_same_monitor_shrinks() {
        let mut state = MonitorSync {
            monitor: 1,
            monitor_size: (1920, 1080),
            monitor_scale: 1.0,
            pos: (950, 400),
            scale: 1.0,
            logical_size: (views::settings::W, views::settings::H),
            px_size: (920, 660),
        };
        // Same monitor id (1) shrinks from 1920x1080 @ 100% to 800x600 @ 125%.
        let shrunk = mon(0, 0, 800, 600, 1.25);
        let (changed, place_without_resize) = state.sync_monitor(100.0, &shrunk);
        assert!(changed);
        assert!(!place_without_resize);
        assert_eq!(state.monitor, 1);
        assert_eq!(state.monitor_size, (800, 600));
        assert_eq!(state.monitor_scale, 1.25);
        let (exp_scale, exp_w, exp_h, exp_pw, exp_ph) = window_size(100.0, 800, 600, 1.25);
        assert_eq!(state.scale, exp_scale);
        assert_eq!(state.logical_size, (exp_w, exp_h));
        assert_eq!(state.px_size, (exp_pw, exp_ph));
        assert_eq!(state.pos, initial_pos(Some((950, 400)), (exp_pw, exp_ph), &shrunk));
    }
}
