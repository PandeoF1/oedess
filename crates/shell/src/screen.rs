//! One monitor, and what oedess shows on it.

use std::rc::Rc;
use std::time::Instant;

use oedess_core::config::{Edge, Visibility, Wide};
use oedess_core::geom::Rect;
use oedess_core::motion::Spring;
use oedess_core::style::Theme;
use oedess_core::tiling::is_wide;
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Result};

use crate::gfx::Backdrop;
use crate::live::Live;
use crate::sys::taskbar::Strip;
use crate::views::desk::DeskView;
use crate::views::dock::DockView;
use crate::window::Surface;

/// The two windows of the snow. See `app/snow.rs`.
pub struct Sheet {
    pub veil: Surface,
    pub net: Option<Surface>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub monitor: isize,
    pub rect: RECT,
    pub scale: f32,
    pub primary: bool,
}

/// Every monitor, the main one first, then from left to right.
pub fn places() -> Vec<Place> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        unsafe {
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(m, &mut i).as_bool() {
                let (mut x, mut y) = (96, 96);
                let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
                (*(out.0 as *mut Vec<Place>)).push(Place {
                    monitor: m.0 as isize,
                    rect: i.rcMonitor,
                    scale: x as f32 / 96.0,
                    primary: i.dwFlags & MONITORINFOF_PRIMARY != 0,
                });
            }
        }
        true.into()
    }
    if let Some(list) = std::env::var("OEDESS_SCREENS").ok().and_then(|v| pretend(&v)) {
        return list;
    }
    let mut out: Vec<Place> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut _ as isize)) };
    out.sort_by_key(|p| (!p.primary, p.rect.left, p.rect.top));
    out
}

/// For tests on a machine with a single monitor: `left,top,right,bottom,scale;...`, the main one first.
fn pretend(list: &str) -> Option<Vec<Place>> {
    let one = |(i, s): (usize, &str)| {
        let n: Vec<f32> = s.split(',').map(|n| n.trim().parse().ok()).collect::<Option<_>>()?;
        let [left, top, right, bottom, scale] = n[..] else { return None };
        let rect = RECT { left: left as i32, top: top as i32, right: right as i32, bottom: bottom as i32 };
        Some(Place { monitor: i as isize + 1, rect, scale, primary: i == 0 })
    };
    list.split(';').enumerate().map(one).collect()
}

/// Whether the pointer can leave monitor `i` through `edge` at (`x`, `y`), a point of the desktop, and reach another one.
pub fn leads_on(monitors: &[RECT], i: usize, edge: Edge, (x, y): (i32, i32)) -> bool {
    let r = monitors[i];
    let (x, y) = match edge {
        Edge::Bottom => (x, r.bottom),
        Edge::Left => (r.left - 1, y),
        Edge::Right => (r.right, y),
    };
    monitors.iter().any(|m| (m.left..m.right).contains(&x) && (m.top..m.bottom).contains(&y))
}

pub fn overlap(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

pub fn contains(a: &RECT, b: &RECT) -> bool {
    a.left <= b.left && a.top <= b.top && a.right >= b.right && a.bottom >= b.bottom
}

/// Strips come before the surfaces they belong to: they must be given back while the window still exists.
pub struct Screen {
    pub at: Place,
    /// See `displays::identity`.
    pub id: String,
    pub bar_strip: Option<Strip>,
    pub dock_strip: Option<Strip>,
    pub bar: Option<Surface>,
    /// See `BarView::solid`.
    pub bar_solid: Spring,
    pub dock: Option<Surface>,
    pub dock_view: DockView,
    /// The desktop: widgets and files.
    pub widgets: Option<Surface>,
    pub desk: DeskView,
    /// A window covers them entirely: no need to keep them up to date.
    pub widgets_covered: bool,
    pub widgets_raised: bool,
    /// What falls in front of it all, while it snows.
    pub sheet: Option<Sheet>,

    /// Shared between monitors that show the same picture the same way.
    pub wallpaper: Option<Rc<Backdrop>>,
    /// The same with the widgets on it, while there is glass above them.
    pub scene: Option<Backdrop>,
    pub live: Option<Live>,
    pub live_picture: Option<Backdrop>,
    /// Capture target that has not received its first picture yet.
    pub live_waiting: Option<Backdrop>,
    /// Places it is watching, in pixels of the desktop.
    pub live_areas: Vec<RECT>,
    /// Those that `live_picture` really holds.
    pub live_seen: Vec<RECT>,
    /// Since when it has had nothing to do.
    pub live_idle: Option<Instant>,
    /// It does not work here: do not try again before something changes.
    pub live_failed: bool,
    /// The screen cannot be copied for now. It is still being tried.
    pub live_held: bool,

    /// An application fills this monitor: stay out of its way.
    pub fullscreen: bool,
    /// Turned off by the user, under a black window.
    pub dark: bool,
    /// A window takes the place of the dock.
    pub crowded: bool,
    /// Shown over a full-screen application, because the user asked.
    pub called: bool,
    pub hide_at: Option<Instant>,
    /// The pointer is on the edge that brings the dock, and may only be on its way to the next monitor.
    pub call_at: Option<Instant>,
}

impl Screen {
    pub fn new(at: Place) -> Self {
        Self {
            at,
            id: String::new(),
            bar_strip: None,
            dock_strip: None,
            bar: None,
            bar_solid: Spring::new(0.0, 0.22, 1.0),
            dock: None,
            dock_view: DockView::default(),
            widgets: None,
            desk: DeskView::default(),
            widgets_covered: false,
            widgets_raised: false,
            wallpaper: None,
            live: None,
            scene: None,
            live_picture: None,
            live_waiting: None,
            live_areas: Vec::new(),
            live_seen: Vec::new(),
            live_idle: None,
            live_failed: false,
            live_held: false,
            sheet: None,
            fullscreen: false,
            dark: false,
            crowded: false,
            called: false,
            hide_at: None,
            call_at: None,
        }
    }

    pub fn size_px(&self) -> (i32, i32) {
        (self.at.rect.right - self.at.rect.left, self.at.rect.bottom - self.at.rect.top)
    }

    /// In device-independent pixels.
    pub fn size(&self) -> (f32, f32) {
        let (w, h) = self.size_px();
        (w as f32 / self.at.scale, h as f32 / self.at.scale)
    }

    pub fn px(&self, v: f32) -> i32 {
        (v * self.at.scale).round() as i32
    }

    pub fn is_wide(&self) -> bool {
        let (w, h) = self.size_px();
        is_wide(w, h)
    }

    /// Ends of the menu bar. On a very wide screen it may gather above the middle, as wide as an ordinary screen would be.
    pub fn zone(&self, wide: Wide) -> (f32, f32) {
        let (w, h) = self.size();
        if wide == Wide::Edges || !self.is_wide() {
            return (0.0, w);
        }
        let zone = h * 16.0 / 9.0;
        ((w - zone) * 0.5, (w + zone) * 0.5)
    }

    /// Height taken by the menu bar.
    pub fn bar_height(&self, t: &Theme) -> f32 {
        if self.bar.is_some() { t.bar_height + t.bar_margin } else { 0.0 }
    }

    /// What the bar and the dock leave of the monitor, in device-independent pixels.
    pub fn free_area(&self, t: &Theme) -> Rect {
        let (w, h) = self.size();
        let top = self.bar_height(t);
        let dock = if self.dock.is_some() { crate::app::dock_thickness(t) } else { 0.0 };
        let r = Rect::new(0.0, top, w, h - top);
        match t.dock_edge {
            Edge::Bottom => Rect { h: r.h - dock, ..r },
            Edge::Left => Rect { x: dock, w: r.w - dock, ..r },
            Edge::Right => Rect { w: r.w - dock, ..r },
        }
    }

    /// What a maximised window covers, in pixels of the desktop.
    pub fn work_area(&self) -> RECT {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let known = unsafe { GetMonitorInfoW(HMONITOR(self.at.monitor as _), &mut i) }.as_bool();
        if known { i.rcWork } else { self.at.rect }
    }

    /// Length of the edge the dock may use.
    pub fn dock_room(&self, t: &Theme) -> f32 {
        let (w, h) = self.size();
        if t.dock_edge == Edge::Bottom { w } else { h - self.bar_height(t) }
    }

    pub fn place_dock(&mut self, t: &Theme, count: usize) -> Result<()> {
        let room = self.dock_room(t);
        let (w, h) = self.dock_view.size(t, count.max(1), room);
        let (w, h, top) = (self.px(w), self.px(h), self.px(self.bar_height(t)));
        let r = self.at.rect;
        let (cx, cy) = (r.left + (r.right - r.left - w) / 2, r.top + top + (r.bottom - r.top - top - h) / 2);
        let Some(s) = self.dock.as_mut() else { return Ok(()) };
        s.scale = self.at.scale;
        s.place(match t.dock_edge {
            Edge::Bottom => [cx, r.bottom - h, w, h],
            Edge::Left => [r.left, cy, w, h],
            Edge::Right => [r.right - w, cy, w, h],
        })
    }

    /// Surfaces that stay on this monitor.
    pub fn fixtures(&mut self) -> impl Iterator<Item = &mut Surface> {
        self.bar.iter_mut().chain(&mut self.dock).chain(&mut self.widgets)
    }

    pub fn redraw_bar(&mut self) {
        self.bar.iter_mut().for_each(|s| s.dirty = true);
    }

    pub fn redraw_dock(&mut self) {
        self.dock.iter_mut().for_each(|s| s.dirty = true);
    }

    pub fn redraw_widgets(&mut self) {
        self.widgets.iter_mut().for_each(|s| s.dirty = true);
    }

    pub fn show_fixtures(&mut self) {
        let hide = self.dark || self.fullscreen && !self.called;
        for s in self.bar.iter_mut().chain(&mut self.dock) {
            match (hide, s.shown()) {
                (true, true) => {
                    // Hidden from under the pointer, it is not told that the pointer has left.
                    s.input = Default::default();
                    s.hide();
                }
                (false, false) => {
                    s.dirty = true;
                    s.show(false);
                    s.raise(true);
                }
                _ => {}
            }
        }
        if let Some(s) = self.widgets.as_mut().filter(|s| !s.shown()) {
            s.dirty = true;
            s.show(false);
            // Showing a window brings it to the front of its kind.
            s.raise(self.widgets_raised);
        }
    }

    /// Is the free part of the screen exactly what our strips leave?
    pub fn space_is_right(&self) -> bool {
        use windows::Win32::UI::Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT};
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = unsafe { GetMonitorInfoW(HMONITOR(self.at.monitor as _), &mut i) };
        let bar = self.bar_strip.as_ref().map_or(0, |s| s.thickness);
        let dock = |edge| self.dock_strip.as_ref().filter(|s| s.edge() == edge).map_or(0, |s| s.thickness);
        let (m, w) = (i.rcMonitor, i.rcWork);
        [w.top - m.top, m.bottom - w.bottom, w.left - m.left, m.right - w.right] == [bar, dock(ABE_BOTTOM), dock(ABE_LEFT), dock(ABE_RIGHT)]
    }

    /// What the desktop looks like, for the glass that floats over it.
    pub fn desktop(&self) -> Option<&Backdrop> {
        self.scene.as_ref().or(self.wallpaper.as_deref())
    }

    /// Without a picture of the whole, each piece of glass here looks at the windows behind it, as our windows do.
    pub fn alone(&self) -> bool {
        self.live_failed || self.live_held
    }

    pub fn stop_live(&mut self) {
        (self.live, self.live_picture, self.live_waiting, self.live_idle) = (None, None, None, None);
        self.live_areas.clear();
        self.live_seen.clear();
        self.live_held = false;
        self.fixtures().for_each(|s| s.live = false);
    }

    /// Games and players may also claim to be above everything. Windows then puts the last one that moved in front.
    pub fn to_front(&self) {
        self.bar.iter().chain(&self.dock).filter(|s| s.shown()).for_each(|s| s.raise(true));
    }

    /// Is this window our bar or our dock?
    pub fn holds(&self, h: isize) -> bool {
        self.bar.iter().chain(&self.dock).any(|s| s.hwnd.0 as isize == h)
    }

    /// Whether the dock is out of sight until it is called.
    pub fn hides(&self, v: Visibility) -> bool {
        v == Visibility::AutoHide || v == Visibility::Smart && self.crowded
    }

    /// Where the dock is when it is there, whether it is or not.
    pub fn dock_rect(&self) -> Option<RECT> {
        let d = self.dock.as_ref()?;
        let r = self.dock_view.rest_area(d.size()).scale(d.scale);
        let (left, top) = (d.pos.0 + r.x as i32, d.pos.1 + r.y as i32);
        (r.w > 0.0).then_some(RECT { left, top, right: left + r.w as i32, bottom: top + r.h as i32 })
    }

    /// The same with the drops beside it: whatever its glass covers.
    pub fn dock_glass(&self) -> Option<RECT> {
        let d = self.dock.as_ref()?;
        let r = self.dock_view.rest_glass(d.size()).scale(d.scale);
        let (left, top) = (d.pos.0 + r.x as i32, d.pos.1 + r.y as i32);
        (r.w > 0.0).then_some(RECT { left, top, right: left + r.w as i32, bottom: top + r.h as i32 })
    }

    /// Whether any of the dock is in sight, or about to be.
    pub fn dock_seen(&self) -> bool {
        let v = &self.dock_view.shown;
        self.dock.as_ref().is_some_and(Surface::shown) && (v.target > 0.0 || v.value > 0.02)
    }

    /// Whether windows leave none of the edge below the bar free.
    pub fn is_topped(&self, t: &Theme, windows: &[RECT]) -> bool {
        let (r, edge) = (self.at.rect, self.at.rect.top + self.px(self.bar_height(t)));
        let near = self.px(3.0);
        let touching = windows.iter().filter(|w| (w.top - edge).abs() <= near && w.bottom > edge + near);
        let width: i32 = touching.map(|w| (w.right.min(r.right) - w.left.max(r.left)).max(0)).sum();
        width >= (r.right - r.left) * 19 / 20
    }

    /// The dock slides away once the pointer has left it.
    pub fn hide_dock(&mut self, v: Visibility) {
        if self.hides(v) {
            self.dock_view.shown.target = 0.0;
            self.redraw_dock();
        }
    }

    /// The part of the monitor `r` covers, 0..=1 on both axes.
    pub fn share(&self, r: &RECT) -> Rect {
        let (w, h) = self.size_px();
        let (w, h) = (w as f32, h as f32);
        let at = self.at.rect;
        Rect::new((r.left - at.left) as f32 / w, (r.top - at.top) as f32 / h, (r.right - r.left) as f32 / w, (r.bottom - r.top) as f32 / h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pretend_monitors_are_read() {
        let p = pretend("0,0,1920,1080,1;-1280,0,0,1024,1.5").unwrap();
        assert_eq!((p.len(), p[0].primary, p[1].primary, p[1].rect.left, p[1].scale), (2, true, false, -1280, 1.5));
        assert!(pretend("0,0,1920").is_none());
    }

    #[test]
    fn some_edges_lead_to_another_monitor() {
        let m = |left, top, right, bottom| RECT { left, top, right, bottom };
        let all = [m(0, 0, 3440, 1440), m(3440, 0, 6000, 1440), m(-1920, 512, 0, 1592)];
        assert!(leads_on(&all, 0, Edge::Left, (0, 700)));
        // The monitor on the left starts lower.
        assert!(!leads_on(&all, 0, Edge::Left, (0, 300)));
        assert!(leads_on(&all, 1, Edge::Left, (3440, 300)));
        assert!(!leads_on(&all, 1, Edge::Right, (5999, 300)));
        assert!(!leads_on(&all, 2, Edge::Left, (-1920, 900)));
        assert!(!leads_on(&all, 0, Edge::Bottom, (100, 1439)));
    }

    #[test]
    fn a_wide_screen_can_gather_its_bar() {
        let rect = RECT { left: 0, top: 0, right: 3440, bottom: 1440 };
        let s = Screen::new(Place { monitor: 1, rect, scale: 1.0, primary: true });
        assert_eq!(s.zone(Wide::Edges), (0.0, 3440.0));
        assert_eq!(s.zone(Wide::Center), (440.0, 3000.0));
        let rect = RECT { right: 1920, bottom: 1080, ..rect };
        assert_eq!(Screen::new(Place { rect, ..s.at }).zone(Wide::Center), (0.0, 1920.0));
    }
}
