//! What stands behind one of our ordinary windows: the picture of each window there, over the wallpaper.
//!
//! `live.rs` copies the whole screen, and has to hide our own windows from every capture to do so. A terminal cannot vanish from
//! the screen its user is sharing: here, Windows hands over the pictures of the other windows, one by one, and ours stays
//! visible. Over the bare wallpaper nothing is captured at all.
//!
//! Windows draws into two pictures per window and waits until we take one: not looking is all it takes to slow it down.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use oedess_core::geom::Rect;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{E_INVALIDARG, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, PCWSTR, Result, factory, w};

use crate::gfx::{Backdrop, Gfx, Texture};
use crate::screen::overlap;

/// Something may have changed behind a window: which one. `lp` is 1 when the windows there have to be listed again.
pub const WM_BEHIND: u32 = WM_APP + 33;
/// Set on those of our windows that are windows like any other.
pub const WINDOW: PCWSTR = w!("oedess.window");
/// Set on what lies on the desktop: widgets, and maybe files.
pub const DESKTOP: PCWSTR = w!("oedess.desktop");
/// Past so many windows, whatever is still to be seen is left out.
const DEEP: usize = 5;
/// The same for a whole monitor, while a window is being carried over it.
const DEEP_AND_WIDE: usize = 9;
/// Some windows never show anything, whatever Windows says about them. They are not waited for any longer than this.
const PATIENCE: Duration = Duration::from_millis(400);
const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

pub struct Behind {
    device: IDirect3DDevice,
    /// The nearest first.
    layers: Vec<Layer>,
    /// The part of the desktop that `picture` holds.
    pub area: RECT,
    /// The part whose windows are in `layers`.
    pub looked: RECT,
    pub picture: Option<Backdrop>,
    /// The wallpaper shows somewhere.
    pub open: bool,
    /// It looks further than it shows: it is about to be there.
    pub wide: bool,
    /// What shows between the windows is not the wallpaper we know, but something that moves. Windows blurs that better than we would.
    pub film: bool,
    /// Another window hides ours: nothing is worth looking at.
    pub resting: bool,
    /// The picture is not the one of what we know by now.
    stale: bool,
    pending: Arc<AtomicBool>,
    tell: (isize, usize),
    /// Windows that had nothing to show.
    mute: Vec<isize>,
}

/// One window.
struct Layer {
    hwnd: HWND,
    at: RECT,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    size: SizeInt32,
    since: Instant,
    /// The latest picture. Kept, so that it can be looked at again from another place.
    frame: Option<(Direct3D11CaptureFrame, Texture)>,
    moves: HWINEVENTHOOK,
}

thread_local! {
    /// One of the windows we look at has moved.
    static MOVED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a window behind one of ours has moved since the last time this was asked.
pub fn moved() -> bool {
    MOVED.take()
}

unsafe extern "system" fn on_move(_: HWINEVENTHOOK, _: u32, _: HWND, object: i32, child: i32, _: u32, _: u32) {
    // The caret and the pointer report here too.
    if object == OBJID_WINDOW.0 && child == 0 {
        MOVED.set(true);
    }
}

/// Without the invisible border that resizable windows have: what a capture holds.
fn bounds(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    let size = size_of::<RECT>() as u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size) }.ok()?;
    (r.right > r.left && r.bottom > r.top).then_some(r)
}

pub fn holds(a: &RECT, b: &RECT) -> bool {
    a.left <= b.left && a.top <= b.top && a.right >= b.right && a.bottom >= b.bottom
}

#[derive(PartialEq)]
enum What {
    /// Something one sees, and whether it hides what is below: a panel of ours has a shadow around it, and corners.
    Window(RECT, bool),
    /// From here on there is only the wallpaper.
    Desktop,
    Nothing,
}

fn ours(h: HWND) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid == std::process::id()
}

fn what(h: HWND) -> What {
    unsafe {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
            return What::Nothing;
        }
        let mut whole = true;
        let mut class = [0u16; 24];
        let n = GetClassNameW(h, &mut class).max(0) as usize;
        match String::from_utf16_lossy(&class[..n]).as_str() {
            "Progman" | "WorkerW" => return What::Desktop,
            "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" => return What::Nothing,
            // Not the dock and its kind, which hide from captures as they please: only what is a window like any other.
            // What lies on the desktop is one for the others. Whoever drew it has better than a capture: see `Screen::scene`.
            "oedess" if GetPropW(h, WINDOW).is_invalid() && (GetPropW(h, DESKTOP).is_invalid() || ours(h)) => return What::Nothing,
            "oedess" => whole = false,
            _ => {}
        }
        // Overlays of recorders and graphics drivers cover everything and show nothing.
        if GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 {
            return What::Nothing;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        // Windows that hide from captures would be black.
        let mut hides = 0u32;
        let _ = GetWindowDisplayAffinity(h, &mut hides);
        if cloaked != 0 || hides != 0 {
            return What::Nothing;
        }
        bounds(h).map_or(What::Nothing, |r| What::Window(r, whole))
    }
}

impl Behind {
    /// `tell` hears `WM_BEHIND`, with this number.
    pub fn new(gfx: &Gfx, tell: HWND, id: usize) -> Result<Self> {
        let dxgi: IDXGIDevice = gfx.device.cast()?;
        Ok(Self {
            device: unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?,
            layers: Vec::new(),
            area: RECT::default(),
            looked: RECT::default(),
            picture: None,
            open: true,
            film: false,
            wide: false,
            resting: false,
            stale: true,
            pending: Arc::default(),
            tell: (tell.0 as isize, id),
            mute: Vec::new(),
        })
    }

    /// Lists the windows behind `me` again, that shows `area` of the desktop. `own` is the window itself. `first`: as if it were before
    /// all others, where it is about to be.
    pub fn look(&mut self, me: HWND, own: RECT, area: RECT, first: bool) -> Result<()> {
        (self.resting, self.looked) = (false, area);
        unsafe {
            let mut above = GetWindow(me, GW_HWNDPREV).ok().filter(|_| !first);
            while let Some(h) = above {
                // Those that let something through, as what appears while a window is being moved, do not hide it.
                if let What::Window(r, true) = what(h)
                    && holds(&r, &own)
                    && GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED.0 == 0
                {
                    self.resting = true;
                    self.layers.clear();
                    self.stale = true;
                    return Ok(());
                }
                above = GetWindow(h, GW_HWNDPREV).ok();
            }
            let old = &self.layers;
            self.mute.retain(|h| IsWindow(Some(HWND(*h as _))).as_bool());
            // Unless a picture has come that we were too busy to take: it may be theirs, and we are asked again right after that.
            if !self.pending.load(Ordering::Acquire) {
                self.mute.extend(old.iter().filter(|l| l.frame.is_none() && l.since.elapsed() >= PATIENCE).map(|l| l.hwnd.0 as isize));
            }
            let mut found: Vec<(HWND, RECT)> = Vec::new();
            // What hides everything below, as far as it goes.
            let mut hide: Vec<RECT> = Vec::new();
            self.open = true;
            let mut below = if first { GetTopWindow(None) } else { GetWindow(me, GW_HWNDNEXT) }.ok();
            while let Some(h) = below {
                // Those that are always on top stay there.
                if first && (h == me || GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0) {
                    below = GetWindow(h, GW_HWNDNEXT).ok();
                    continue;
                }
                match what(h) {
                    What::Desktop => break,
                    What::Window(r, whole) if overlap(&r, &area) && !self.mute.contains(&(h.0 as isize)) => {
                        let part = RECT {
                            left: r.left.max(area.left),
                            top: r.top.max(area.top),
                            right: r.right.min(area.right),
                            bottom: r.bottom.min(area.bottom),
                        };
                        if hide.iter().any(|a| holds(a, &part)) {
                            below = GetWindow(h, GW_HWNDNEXT).ok();
                            continue;
                        }
                        if whole {
                            hide.push(r);
                        }
                        found.push((h, r));
                        if whole && holds(&r, &area) {
                            self.open = false;
                            break;
                        }
                        if found.len() == if self.wide { DEEP_AND_WIDE } else { DEEP } {
                            break;
                        }
                    }
                    _ => {}
                }
                below = GetWindow(h, GW_HWNDNEXT).ok();
            }
            let film = self.open && crate::sys::wallpaper::films().iter().any(|r| overlap(r, &area));
            self.stale |= self.film != film;
            self.film = film;
            let mut old = std::mem::take(&mut self.layers);
            if old.len() != found.len() || old.iter().zip(&found).any(|(a, b)| (a.hwnd, a.at) != *b) {
                self.stale = true;
            }
            for (h, at) in found {
                match old.iter().position(|l| l.hwnd == h) {
                    Some(i) => {
                        let mut l = old.swap_remove(i);
                        l.at = at;
                        self.layers.push(l);
                    }
                    // Some windows cannot be captured. One of them is not worth losing the others for.
                    None => match Layer::new(&self.device, h, at, &self.pending, self.tell) {
                        Ok(l) => self.layers.push(l),
                        Err(_) if GetWindow(h, GW_HWNDNEXT).is_err() => {}
                        Err(_) if !GetPropW(h, DESKTOP).is_invalid() => self.mute.push(h.0 as isize),
                        // Nor for giving up on all of them.
                        Err(e) if e.code() == E_INVALIDARG => self.mute.push(h.0 as isize),
                        Err(e) => return Err(e),
                    },
                }
            }
        }
        Ok(())
    }

    /// Takes the pictures that have come. Returns whether they change what we see.
    pub fn take(&mut self, gfx: &Gfx) -> bool {
        self.pending.store(false, Ordering::Release);
        for l in &mut self.layers {
            self.stale |= l.take(gfx, &self.device, &self.area).unwrap_or(false);
        }
        self.stale
    }

    /// There is something to show: one window at least, or nothing but the wallpaper. The others may still be on their way.
    pub fn some(&self) -> bool {
        self.layers.is_empty() || self.layers.iter().any(|l| l.frame.is_some())
    }

    /// Every window there has shown itself.
    pub fn whole(&self) -> bool {
        self.layers.iter().all(|l| l.frame.is_some())
    }

    /// When to list the windows again because one of them shows nothing.
    pub fn doubt(&self) -> Option<Instant> {
        self.layers.iter().filter(|l| l.frame.is_none()).map(|l| l.since + PATIENCE).min()
    }

    /// The wallpaper has changed, or how it is to be blurred.
    pub fn again(&mut self) {
        self.stale = true;
    }

    /// Puts together what is behind `area`. `wall`: a picture of the wallpaper, and the place of the whole of it.
    pub fn compose(&mut self, gfx: &Gfx, wall: Option<(&Backdrop, RECT)>, area: RECT, short: u32, frost: f32) -> Result<()> {
        let (w, h) = ((area.right - area.left).max(1) as u32, (area.bottom - area.top).max(1) as u32);
        let same = self.picture.as_ref().is_some_and(|p| (p.sharp.w, p.sharp.h) == (w, h));
        if same && area == self.area && !self.stale {
            return Ok(());
        }
        if !same {
            self.picture = None;
            self.picture = Some(Backdrop::part(gfx, w, h, short)?);
        }
        (self.area, self.stale) = (area, false);
        let into = self.picture.as_ref().unwrap();
        let place = |r: &RECT| [r.left - area.left, r.top - area.top, r.right - r.left, r.bottom - r.top].map(|v| v as f32);
        // Stands in for whatever has not come yet. A neighbour is a fair guess, seen through frosted glass; the bare wallpaper would
        // be a flash of colour.
        let guess = self.layers.iter().find_map(|l| l.frame.as_ref()).map(|(_, t)| t);
        match (wall, guess) {
            (Some((b, at)), _) if self.open || guess.is_none() => gfx.put(&b.sharp, &into.sharp, place(&at), false)?,
            (_, Some(t)) if !holds(&self.looked, &area) => gfx.put(t, &into.sharp, place(&area), false)?,
            _ => {}
        }
        for l in self.layers.iter().rev() {
            if let Some((_, t)) = &l.frame {
                // Its picture may lag behind while it is being resized.
                let r = RECT { right: l.at.left + t.w as i32, bottom: l.at.top + t.h as i32, ..l.at };
                gfx.put(t, &into.sharp, place(&r), true)?;
            } else if let Some(t) = guess {
                gfx.put(t, &into.sharp, place(&l.at), true)?;
            }
        }
        into.blur(gfx, frost, Rect::new(0.0, 0.0, 1.0, 1.0))
    }
}

impl Layer {
    fn new(device: &IDirect3DDevice, hwnd: HWND, at: RECT, pending: &Arc<AtomicBool>, tell: (isize, usize)) -> Result<Self> {
        unsafe {
            let item: GraphicsCaptureItem = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(hwnd)?;
            let size = item.Size()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(device, FORMAT, 2, size)?;
            let pending = pending.clone();
            pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
                if !pending.swap(true, Ordering::AcqRel) {
                    let _ = PostMessageW(Some(HWND(tell.0 as _)), WM_BEHIND, WPARAM(tell.1), LPARAM(0));
                }
                Ok(())
            }))?;
            item.Closed(&TypedEventHandler::new(move |_, _| {
                let _ = PostMessageW(Some(HWND(tell.0 as _)), WM_BEHIND, WPARAM(tell.1), LPARAM(1));
                Ok(())
            }))?;
            let session = pool.CreateCaptureSession(&item)?;
            // A yellow frame around the windows of others is not an option.
            session.SetIsBorderRequired(false)?;
            session.SetIsCursorCaptureEnabled(false)?;
            // The latest versions of Windows can do less work: thirty pictures a second, and what has changed in each.
            let _ = session.SetMinUpdateInterval(TimeSpan { Duration: 330_000 });
            let _ = session.SetDirtyRegionMode(GraphicsCaptureDirtyRegionMode::ReportOnly);
            session.StartCapture()?;
            let mut pid = 0;
            let thread = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let e = EVENT_OBJECT_LOCATIONCHANGE;
            let moves = SetWinEventHook(e, e, None, Some(on_move), pid, thread, WINEVENT_OUTOFCONTEXT);
            Ok(Self { hwnd, at, pool, session, size, since: Instant::now(), frame: None, moves })
        }
    }

    /// Returns whether something has changed inside `area`.
    fn take(&mut self, gfx: &Gfx, device: &IDirect3DDevice, area: &RECT) -> Result<bool> {
        let mut changed = false;
        while let Ok(f) = self.pool.TryGetNextFrame() {
            let size = f.ContentSize()?;
            let first = self.frame.is_none();
            let access: IDirect3DDxgiInterfaceAccess = f.Surface()?.cast()?;
            let tex = gfx.view(unsafe { access.GetInterface::<ID3D11Texture2D>()? })?;
            changed |= first || self.concerns(&f, area);
            if let Some((old, _)) = self.frame.replace((f, tex)) {
                let _ = old.Close();
            }
            if size != self.size && size.Width > 0 && size.Height > 0 {
                self.size = size;
                self.pool.Recreate(device, FORMAT, 2, size)?;
                changed = true;
            }
        }
        Ok(changed)
    }

    /// A film in a corner of a window is nothing to us when we are over another.
    fn concerns(&self, f: &Direct3D11CaptureFrame, area: &RECT) -> bool {
        let Ok(all) = f.DirtyRegions() else { return true };
        if all.Size().unwrap_or(0) == 0 {
            return false;
        }
        all.into_iter().any(|r| {
            let (x, y) = (self.at.left + r.X, self.at.top + r.Y);
            overlap(&RECT { left: x, top: y, right: x + r.Width, bottom: y + r.Height }, area)
        })
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        let _ = unsafe { UnhookWinEvent(self.moves) };
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
