//! Windows that are nothing but a swap chain in the desktop's composition tree.
//!
//! There is no window bitmap: what we draw goes straight to the compositor, which keeps it on screen for free until the
//! next change. Under the swap chain sit the system's own blur visuals, shown only while another window is behind us.
//!
//! The window procedure does no work. It turns messages into [`Event`]s that the application handles once the call stack
//! has unwound, so no Windows callback ever finds our state half-updated.

use std::cell::RefCell;
use std::collections::VecDeque;

use oedess_core::geom::Rect;
use oedess_core::motion::Spring;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionStretch, Compositor, ContainerVisual, RectangleClip, SpriteVisual};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::{ID3D11RenderTargetView, ID3D11Texture2D};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, RGN_OR, SetWindowRgn, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::{ICompositorDesktopInterop, ICompositorInterop};
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, DragQueryPoint, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, Interface, Result, w};
use windows_numerics::{Vector2, Vector3};

use crate::access;
use crate::gfx::draw::{Pane, Target};
use crate::gfx::{Backdrop, Gfx, Texture};
use crate::model::Action;
use crate::paint::{Env, Painter};
use crate::ui::{Fades, Input, Node, Ui};

pub const WM_ACCESS: u32 = WM_APP + 2;
/// Messages of the controller window, forwarded as they are.
pub const WM_LOADED: u32 = WM_APP + 3;
pub const WM_AUDIO: u32 = WM_APP + 4;
pub const WM_NETWORK: u32 = WM_APP + 5;
pub const WM_TRAY: u32 = WM_APP + 6;
pub const WM_LIVE: u32 = WM_APP + 7;
/// The user is taking a screenshot.
pub const WM_SHOT: u32 = WM_APP + 10;
/// The keyboard layout may have changed.
pub const WM_LAYOUT: u32 = WM_APP + 11;
/// What is playing has changed.
pub const WM_PLAYER: u32 = WM_APP + 12;
pub const WM_WEATHER: u32 = WM_APP + 13;
/// The calendar of the user has been read, or not.
pub const WM_AGENDA: u32 = WM_APP + 14;
/// A black screen has been clicked: which window.
pub const WM_DAWN: u32 = WM_APP + 16;
/// Monitors have been turned off or on.
pub const WM_TURNED: u32 = WM_APP + 17;
/// Windows was asked whether we may read the temperature of the processor.
pub const WM_HEAT: u32 = WM_APP + 18;
/// A key of Alt+Tab. See `winkey::Turn`.
pub const WM_SWITCH: u32 = WM_APP + 15;
pub const WM_WINEVENT: u32 = WM_APP + 8;
pub const WM_HELPER: u32 = WM_APP + 9;

pub enum Event {
    /// Pointer position in pixels, relative to the window.
    Move(isize, i32, i32),
    Leave(isize),
    Down(isize, bool),
    Up(isize, bool),
    Wheel(isize, f32),
    Key(isize, u16),
    /// A character typed, accents and dead keys already combined.
    Char(isize, char),
    Blur(isize),
    Access(isize, access::Request),
    /// Files let go of over the window, at this point.
    Files(isize, (i32, i32), Vec<String>),
    Dpi,
    /// Anything else, for the controller.
    Message(u32, usize, isize),
}

thread_local!(static QUEUE: RefCell<VecDeque<Event>> = RefCell::default());

pub fn next_event() -> Option<Event> {
    QUEUE.with_borrow_mut(VecDeque::pop_front)
}

pub fn push(e: Event) {
    QUEUE.with_borrow_mut(|q| {
        // Only the latest position matters.
        if let (Event::Move(h, ..), Some(Event::Move(l, ..))) = (&e, q.back())
            && h == l
        {
            q.pop_back();
        }
        q.push_back(e)
    });
}

pub struct Composition {
    pub compositor: Compositor,
    _queue: windows::System::DispatcherQueueController,
}

impl Composition {
    pub fn new() -> Result<Self> {
        let queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_NONE,
            })?
        };
        Ok(Self { compositor: Compositor::new()?, _queue: queue })
    }
}

/// Registers the classes and creates the invisible window that receives system-wide messages.
pub fn controller() -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        for (name, proc) in [(w!("oedess"), surface_proc as WindowProc), (w!("oedess.controller"), controller_proc)] {
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                // The logo, placed in the executable by build.rs.
                hIcon: LoadIconW(Some(instance), windows::core::PCWSTR(1 as _)).unwrap_or_default(),
                lpszClassName: name,
                ..Default::default()
            };
            RegisterClassW(&class);
        }
        // Top-level, not message-only: broadcasts such as WM_SETTINGCHANGE skip message-only windows.
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("oedess.controller"),
            w!("oedess"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        // When we run as administrator, ordinary programs may only send us what we agree to receive.
        for m in [RegisterWindowMessageW(w!("TaskbarCreated")), crate::OPEN_SETTINGS, WM_CLOSE] {
            let _ = ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, None);
        }
        Ok(h)
    }
}

type WindowProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

unsafe extern "system" fn controller_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_SETTINGCHANGE
        | WM_DISPLAYCHANGE
        | WM_DWMCOLORIZATIONCOLORCHANGED
        | WM_POWERBROADCAST
        | WM_DEVICECHANGE
        | WM_HOTKEY
        | WM_CLOSE
        | WM_APP..=0xFFFF => {
            push(Event::Message(m, wp.0, lp.0));
            LRESULT(1)
        }
        WM_ENDSESSION if wp.0 != 0 => {
            push(Event::Message(WM_CLOSE, 0, 0));
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, m, wp, lp) },
    }
}

unsafe extern "system" fn surface_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let id = h.0 as isize;
    let at = || ((lp.0 & 0xffff) as i16 as i32, (lp.0 >> 16 & 0xffff) as i16 as i32);
    unsafe {
        match m {
            WM_MOUSEMOVE => {
                let mut t =
                    TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, ..Default::default() };
                let _ = TrackMouseEvent(&mut t);
                push(Event::Move(id, at().0, at().1));
            }
            WM_MOUSELEAVE => push(Event::Leave(id)),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                SetCapture(h);
                push(Event::Move(id, at().0, at().1));
                push(Event::Down(id, m == WM_RBUTTONDOWN));
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                push(Event::Move(id, at().0, at().1));
                push(Event::Up(id, m == WM_RBUTTONUP));
                let _ = ReleaseCapture();
            }
            WM_MOUSEWHEEL => push(Event::Wheel(id, (wp.0 >> 16) as i16 as f32 / 120.0)),
            WM_KEYDOWN | WM_SYSKEYDOWN if wp.0 != 0x12 && wp.0 != 0x73 => push(Event::Key(id, wp.0 as u16)),
            WM_CHAR => {
                if let Some(c) = char::from_u32(wp.0 as u32) {
                    push(Event::Char(id, c));
                }
            }
            WM_MOUSEACTIVATE if GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0 => {
                return LRESULT(MA_NOACTIVATE as isize);
            }
            WM_ACTIVATE => {
                let on = wp.0 & 0xffff != 0;
                access::focus_changed(h, on);
                if !on {
                    push(Event::Blur(id));
                }
            }
            // Clicking the desktop gives it the keyboard, and must not bring it over the windows. See `raise`.
            WM_WINDOWPOSCHANGING => {
                let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
                let desktop = (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0;
                let p = &mut *(lp.0 as *mut WINDOWPOS);
                if ex & (desktop | WS_EX_TOPMOST.0) == desktop && !p.flags.contains(SWP_NOZORDER) && p.hwndInsertAfter != HWND_TOPMOST {
                    p.hwndInsertAfter = HWND_BOTTOM;
                }
            }
            WM_NCHITTEST => {
                // See `Surface::let_through`.
                let mut r = RECT::default();
                let _ = GetWindowRect(h, &mut r);
                let through = at().1 - r.top < GetWindowLongPtrW(h, GWLP_USERDATA) as i32;
                return LRESULT(if through { HTTRANSPARENT as isize } else { HTCLIENT as isize });
            }
            WM_GETOBJECT => {
                if let Some(r) = access::object(h, wp, lp) {
                    return r;
                }
                return DefWindowProcW(h, m, wp, lp);
            }
            WM_DROPFILES => {
                let drop = HDROP(wp.0 as _);
                let mut p = POINT::default();
                let _ = DragQueryPoint(drop, &mut p);
                let file = |i| {
                    let mut b = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                    DragQueryFileW(drop, i, Some(&mut b));
                    crate::sys::from_wide(&b)
                };
                push(Event::Files(id, (p.x, p.y), (0..DragQueryFileW(drop, u32::MAX, None)).map(file).collect()));
                DragFinish(drop);
            }
            WM_ACCESS => push(Event::Access(id, *Box::from_raw(lp.0 as *mut access::Request))),
            WM_DPICHANGED => push(Event::Dpi),
            WM_CLOSE => push(Event::Key(id, 0x1b)),
            WM_PAINT => {
                let _ = ValidateRect(Some(h), None);
            }
            WM_ERASEBKGND => return LRESULT(1),
            // Appbar notifications.
            WM_APP..=0xBFFF => push(Event::Message(m, wp.0, lp.0)),
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        LRESULT(0)
    }
}

/// What kind of window to make.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    /// Dock and menu bar: above everything, never takes the focus from the application in front.
    Fixture,
    /// Menus and panels: above everything, takes the focus and goes away when it loses it.
    Popup,
    /// An ordinary window.
    Window,
    /// On the desktop, below every window.
    Desktop,
    /// The same with nothing to show, on the other monitors: only there to be clicked, and weighs nothing.
    Bare,
}

/// Where something is, and how to draw it. See `Surface::paint_over`.
pub type Over<'a> = (Rect, &'a mut dyn FnMut(&mut Ui));

struct Blur {
    visual: SpriteVisual,
    clip: RectangleClip,
}

pub struct Surface {
    pub hwnd: HWND,
    /// Position and size on the screen, pixels.
    pub pos: (i32, i32),
    pub px: (u32, u32),
    pub scale: f32,
    pub input: Input,
    pub nodes: Vec<Node>,
    fades: Fades,
    pub dirty: bool,
    pub moving: bool,
    /// 1 = refracted picture, 0 = the system blurs what is behind.
    pub picture: Spring,
    /// That picture is the live one, not the wallpaper.
    pub live: bool,
    swap: IDXGISwapChain1,
    rtv: Option<ID3D11RenderTargetView>,
    comp: Compositor,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    content: SpriteVisual,
    blurs: Vec<Blur>,
    panes: Vec<Pane>,
    region: Option<[i32; 4]>,
    pieces: Option<Vec<[i32; 4]>>,
    shown: bool,
    /// See `Level::Bare`.
    bare: bool,
    /// What was drawn first, and that over the backdrop: only while something is drawn on top. See `paint_over`.
    under: Option<(Texture, Backdrop)>,
}

impl Surface {
    /// `at` is in pixels.
    pub fn new(gfx: &Gfx, comp: &Composition, title: &str, level: Level, at: [i32; 4], scale: f32) -> Result<Self> {
        unsafe {
            let ex = WS_EX_NOREDIRECTIONBITMAP
                | match level {
                    Level::Fixture => WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    Level::Popup => WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                    Level::Window => WS_EX_APPWINDOW,
                    Level::Desktop | Level::Bare => WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                };
            let [x, y, w, h] = at;
            let (w, h) = (w.max(1), h.max(1));
            let instance = GetModuleHandleW(None)?.into();
            let hwnd = CreateWindowExW(ex, w!("oedess"), &HSTRING::from(title), WS_POPUP, x, y, w, h, None, None, Some(instance), None)?;
            let on = BOOL(1);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&on as *const BOOL).cast(), 4);
            access::attach(hwnd, title);

            let bare = level == Level::Bare;
            let swap = if bare { swap_chain(gfx, 1, 1)? } else { swap_chain(gfx, w as u32, h as u32)? };
            let compositor = comp.compositor.clone();
            let target = compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)?;
            let root = compositor.CreateContainerVisual()?;
            root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
            target.SetRoot(&root)?;
            let content = compositor.CreateSpriteVisual()?;
            root.Children()?.InsertAtTop(&content)?;
            let mut me = Self {
                hwnd,
                pos: (x, y),
                px: (w as u32, h as u32),
                scale,
                input: Input::default(),
                nodes: Vec::new(),
                fades: Fades::default(),
                dirty: true,
                moving: false,
                picture: Spring::smooth(1.0),
                live: false,
                swap,
                rtv: None,
                comp: compositor,
                _target: target,
                root,
                content,
                blurs: Vec::new(),
                panes: Vec::new(),
                region: None,
                pieces: None,
                shown: false,
                bare,
                under: None,
            };
            me.bind()?;
            Ok(me)
        }
    }

    /// Where the control behind `action` is on the desktop, in pixels: left, top, right, bottom.
    pub fn place_of(&self, action: &Action) -> Option<[i32; 4]> {
        let r = self.nodes.iter().find(|n| n.action.as_ref() == Some(action))?.rect;
        let at = |v: f32, o: i32| (v * self.scale).round() as i32 + o;
        let (x, y) = self.pos;
        Some([at(r.x, x), at(r.y, y), at(r.right(), x), at(r.bottom(), y)])
    }

    /// Size in device-independent pixels.
    pub fn size(&self) -> (f32, f32) {
        (self.px.0 as f32 / self.scale, self.px.1 as f32 / self.scale)
    }

    fn bind(&mut self) -> Result<()> {
        unsafe {
            let interop: ICompositorInterop = self.comp.cast()?;
            let surface = interop.CreateCompositionSurfaceForSwapChain(&self.swap)?;
            let brush = self.comp.CreateSurfaceBrushWithSurface(&surface)?;
            brush.SetStretch(CompositionStretch::None)?;
            brush.SetHorizontalAlignmentRatio(0.0)?;
            brush.SetVerticalAlignmentRatio(0.0)?;
            self.content.SetBrush(&brush)?;
            self.content.SetSize(Vector2 { X: self.px.0 as f32, Y: self.px.1 as f32 })
        }
    }

    /// Moves and resizes, in pixels. Does nothing when already there.
    pub fn place(&mut self, [x, y, w, h]: [i32; 4]) -> Result<()> {
        let px = (w.max(1) as u32, h.max(1) as u32);
        if (self.pos, self.px) == ((x, y), px) {
            return Ok(());
        }
        unsafe {
            if px != self.px && !self.bare {
                (self.rtv, self.under) = (None, None);
                self.swap.ResizeBuffers(0, px.0, px.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                self.content.SetSize(Vector2 { X: px.0 as f32, Y: px.1 as f32 })?;
            }
            SetWindowPos(self.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE)?;
        }
        (self.pos, self.px, self.dirty) = ((x, y), px, true);
        Ok(())
    }

    /// Limits the window to `r` (device-independent pixels): clicks elsewhere reach what is behind.
    pub fn clip(&mut self, r: Rect) {
        let r = r.scale(self.scale);
        let r = [r.x.floor() as i32, r.y.floor() as i32, r.right().ceil() as i32, r.bottom().ceil() as i32];
        if self.region != Some(r) {
            self.region = Some(r);
            // The system owns the region from here on.
            unsafe { SetWindowRgn(self.hwnd, Some(CreateRectRgn(r[0], r[1], r[2], r[3])), false) };
        }
    }

    /// Limits the window to several rectangles at once.
    pub fn clip_all(&mut self, all: &[Rect]) {
        let of = |r: &Rect| {
            let r = r.scale(self.scale);
            [r.x.floor() as i32, r.y.floor() as i32, r.right().ceil() as i32, r.bottom().ceil() as i32]
        };
        let all: Vec<[i32; 4]> = all.iter().map(of).collect();
        if self.pieces.as_ref() == Some(&all) {
            return;
        }
        unsafe {
            let whole = CreateRectRgn(0, 0, 0, 0);
            for r in &all {
                let part = CreateRectRgn(r[0], r[1], r[2], r[3]);
                CombineRgn(Some(whole), Some(whole), Some(part), RGN_OR);
                let _ = DeleteObject(part.into());
            }
            SetWindowRgn(self.hwnd, Some(whole), false);
        }
        self.pieces = Some(all);
    }

    /// The first `rows` pixels belong to the surface underneath, as far as the mouse is concerned: the room a menu needs for its
    /// shadow lies over the bar it hangs from.
    pub fn let_through(&self, rows: i32) {
        unsafe { SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, rows.max(0) as isize) };
    }

    pub fn accept_files(&self) {
        unsafe { DragAcceptFiles(self.hwnd, true) };
    }

    /// Puts a surface above everything, others that claim to be there included, or under every window.
    pub fn raise(&self, on: bool) {
        let after = if on { HWND_TOPMOST } else { HWND_BOTTOM };
        let _ = unsafe { SetWindowPos(self.hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    }

    pub fn show(&mut self, activate: bool) {
        self.shown = true;
        unsafe {
            let _ = ShowWindow(self.hwnd, if activate { SW_SHOW } else { SW_SHOWNA });
            if activate {
                let _ = SetForegroundWindow(self.hwnd);
            }
        }
    }

    /// Leaves the window out of screenshots and recordings, and out of our own.
    pub fn exclude_from_capture(&self, on: bool) {
        let _ = unsafe { SetWindowDisplayAffinity(self.hwnd, if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) };
    }

    pub fn hide(&mut self) {
        self.shown = false;
        let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    /// See `Level::Bare`.
    pub fn bare(&self) -> bool {
        self.bare
    }

    pub fn shown(&self) -> bool {
        self.shown
    }

    pub fn screen_rect(&self) -> RECT {
        RECT { left: self.pos.0, top: self.pos.1, right: self.pos.0 + self.px.0 as i32, bottom: self.pos.1 + self.px.1 as i32 }
    }

    /// Draws one frame. `screen` is the monitor rectangle the backdrop covers.
    pub fn paint(&mut self, p: &mut Painter, screen: RECT, env: SurfaceEnv, view: impl FnMut(&mut Ui)) -> Result<()> {
        self.under = None;
        self.paint_over(p, screen, env, view, None)
    }

    /// The same, then something more whose glass sees all of that. `over`: where it is, and how to draw it.
    pub fn paint_over(
        &mut self,
        p: &mut Painter,
        screen: RECT,
        env: SurfaceEnv,
        view: impl FnMut(&mut Ui),
        over: Option<Over>,
    ) -> Result<()> {
        self.dirty = false;
        if self.bare {
            return Ok(());
        }
        let fading = if env.still {
            self.picture.jump(self.picture.target);
            false
        } else {
            self.picture.step(env.dt)
        };
        let rtv = match &self.rtv {
            Some(r) => r.clone(),
            None => unsafe {
                let back: ID3D11Texture2D = self.swap.GetBuffer(0)?;
                let mut r = None;
                p.gfx.device.CreateRenderTargetView(&back, None, Some(&mut r))?;
                self.rtv.insert(r.unwrap()).clone()
            },
        };
        let (sw, sh) = ((screen.right - screen.left) as f32, (screen.bottom - screen.top) as f32);
        let mut target = Target {
            rtv: &rtv,
            size: (self.px.0 as f32, self.px.1 as f32),
            origin: (0.0, 0.0),
            scale: self.scale,
            clear: true,
            backdrop: [(self.pos.0 - screen.left) as f32 / sw, (self.pos.1 - screen.top) as f32 / sh, 1.0 / sw, 1.0 / sh],
        };
        let e = Env {
            backdrop: env.backdrop,
            theme: env.theme,
            lang: env.lang,
            input: &self.input,
            fades: &mut self.fades,
            dt: env.dt,
            still: env.still,
            picture: self.picture.value.clamp(0.0, 1.0),
        };
        let mut f = p.paint(&target, e, view)?;
        if let (Some((r, draw)), Some(below)) = (over, env.backdrop) {
            if self.under.is_none() {
                self.under = Some((p.gfx.texture(self.px.0, self.px.1, None, false)?, Backdrop::like(&p.gfx, below)?));
            }
            let (copy, both) = self.under.as_ref().unwrap();
            let (w, h) = self.size();
            // As far as the glass looks, and its blur.
            let r = r.inset(-60.0);
            let area = Rect::new(r.x / w, r.y / h, r.w / w, r.h / h);
            unsafe {
                let back: ID3D11Texture2D = self.swap.GetBuffer(0)?;
                p.gfx.ctx.CopyResource(&copy.tex, &back);
            }
            both.compose(&p.gfx, below, copy, env.theme.dock.frost, area)?;
            target.clear = false;
            let e = Env {
                backdrop: Some(both),
                theme: env.theme,
                lang: env.lang,
                input: &self.input,
                fades: &mut self.fades,
                dt: 0.0,
                still: env.still,
                picture: 1.0,
            };
            let more = p.paint(&target, e, draw)?;
            f.nodes.extend(more.nodes);
            f.moving |= more.moving;
        }
        self.moving = f.moving || fading;
        self.blur_behind(f.panes)?;
        unsafe { self.swap.Present(0, DXGI_PRESENT(0)).ok()? };
        if self.nodes.len() != f.nodes.len() || !self.moving {
            access::update(self.hwnd, &f.nodes, self.input.focus, self.scale);
        }
        self.nodes = f.nodes;
        Ok(())
    }

    /// Places the system's blur under the glass. Hidden visuals cost the compositor nothing.
    fn blur_behind(&mut self, panes: Vec<Pane>) -> Result<()> {
        if panes == self.panes {
            return Ok(());
        }
        while self.blurs.len() < panes.len() {
            let visual = self.comp.CreateSpriteVisual()?;
            visual.SetBrush(&self.comp.CreateHostBackdropBrush()?)?;
            let clip = self.comp.CreateRectangleClip()?;
            visual.SetClip(&clip)?;
            self.root.Children()?.InsertAtBottom(&visual)?;
            self.blurs.push(Blur { visual, clip });
        }
        for (i, b) in self.blurs.iter().enumerate() {
            let Some(p) = panes.get(i) else {
                b.visual.SetIsVisible(false)?;
                continue;
            };
            let [x, y, w, h] = p.rect;
            b.visual.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
            b.visual.SetSize(Vector2 { X: w, Y: h })?;
            b.visual.SetOpacity(p.opacity.clamp(0.0, 1.0))?;
            b.visual.SetIsVisible(p.opacity > 0.004)?;
            let r = Vector2 { X: p.radius, Y: p.radius };
            b.clip.SetRight(w)?;
            b.clip.SetBottom(h)?;
            b.clip.SetTopLeftRadius(r)?;
            b.clip.SetTopRightRadius(r)?;
            b.clip.SetBottomLeftRadius(r)?;
            b.clip.SetBottomRightRadius(r)?;
        }
        self.panes = panes;
        Ok(())
    }
}

pub struct SurfaceEnv<'a> {
    pub backdrop: Option<&'a Backdrop>,
    pub theme: &'a oedess_core::style::Theme,
    pub lang: oedess_core::text::Lang,
    pub dt: f32,
    pub still: bool,
}

impl Drop for Surface {
    fn drop(&mut self) {
        access::detach(self.hwnd);
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

fn swap_chain(gfx: &Gfx, w: u32, h: u32) -> Result<IDXGISwapChain1> {
    unsafe {
        let device: IDXGIDevice = gfx.device.cast()?;
        let factory: IDXGIFactory2 = device.GetAdapter()?.GetParent()?;
        factory.CreateSwapChainForComposition(
            &gfx.device,
            &DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            },
            None,
        )
    }
}
