//! Windows that are nothing but a swap chain in the desktop's composition tree.
//!
//! There is no window bitmap: what we draw goes straight to the compositor, which keeps it on screen for free until the
//! next change. Under the swap chain sit the system's own blur visuals, shown only while another window is behind us.
//!
//! The window procedure does no work. It turns messages into [`Event`]s that the application handles once the call stack
//! has unwound, so no Windows callback ever finds our state half-updated.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};

use oedess_core::geom::Rect;
use oedess_core::motion::Spring;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionStretch, Compositor, ContainerVisual, RectangleClip, SpriteVisual};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::{ID3D11RenderTargetView, ID3D11Texture2D};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CombineRgn, CreateRectRgn, DeleteObject, EndPaint, PAINTSTRUCT, RDW_NOINTERNALPAINT, RDW_VALIDATE, RGN_OR,
    RedrawWindow, SetWindowRgn,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::{ICompositorDesktopInterop, ICompositorInterop};
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, DragQueryPoint, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, Result, w};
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
/// Explorer has said where its icons are.
pub const WM_EXPLORER: u32 = WM_APP + 42;
/// GitHub has answered, or not.
pub const WM_UPDATE: u32 = WM_APP + 23;
/// The calendar of the user has been read, or not.
pub const WM_AGENDA: u32 = WM_APP + 14;
/// A black screen has been clicked: which window.
pub const WM_DAWN: u32 = WM_APP + 16;
/// Monitors have been turned off or on.
pub const WM_TURNED: u32 = WM_APP + 17;
/// Windows was asked whether we may read the temperature of the processor.
pub const WM_HEAT: u32 = WM_APP + 18;
/// The phones at the end of a cable have answered.
pub const WM_PHONE: u32 = WM_APP + 19;
pub const WM_MIC: u32 = WM_APP + 47;
pub const WM_FOUND: u32 = WM_APP + 48;
/// A notification has come or gone, or they have been read.
pub const WM_NOTICES: u32 = WM_APP + 40;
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
    /// The window has the keyboard.
    Focus(isize),
    /// A character typed while Alt was held.
    AltChar(isize, char),
    /// The window is asked to go.
    Close(isize),
    /// The system has moved or resized the window; whether it is out of sight.
    Placed(isize, bool),
    /// Files let go of over the window, at this point.
    Files(isize, (i32, i32), Vec<String>),
    Dpi,
    /// Anything else, for the controller.
    Message(u32, usize, isize),
}

// The last frame of any window, for the tests to look at.
#[cfg(test)]
thread_local!(pub static SEEN: RefCell<Option<crate::gfx::image::Image>> = const { RefCell::new(None) });

thread_local!(static QUEUE: RefCell<VecDeque<Event>> = RefCell::default());

pub fn next_event() -> Option<Event> {
    QUEUE.with_borrow_mut(VecDeque::pop_front)
}

thread_local!(static PUMP: Cell<Option<fn()>> = const { Cell::new(None) });
thread_local!(static MODAL: Cell<bool> = const { Cell::new(false) });
thread_local!(static TITLES: RefCell<HashMap<isize, Title>> = RefCell::default());

/// The part of an ordinary window that moves it, in pixels: how high it is, and what in it is there to be clicked.
#[derive(Default)]
struct Title {
    height: i32,
    holes: Vec<[i32; 4]>,
}

/// What to run after each message while the system has a loop of its own, because a window is being moved or resized: ours is
/// stuck until then.
pub fn on_message(f: fn()) {
    PUMP.set(Some(f));
}

pub fn pump() {
    if let Some(f) = PUMP.get().filter(|_| MODAL.get()) {
        f();
    }
}

pub fn modal() -> bool {
    MODAL.get()
}

/// Waits for the compositor, not for a guess. When there is no screen to wait for it answers at once, over and over: then a
/// guess is better than a processor at full speed.
pub fn next_frame() {
    thread_local!(static HASTY: Cell<u32> = const { Cell::new(0) });
    let asked = std::time::Instant::now();
    let there = unsafe { DwmFlush() }.is_ok();
    let hasty = if there && asked.elapsed().as_micros() > 300 { 0 } else { HASTY.get() + 1 };
    HASTY.set(hasty);
    if hasty > 3 {
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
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
            register(name, proc)?;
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

/// Nothing is drawn when Windows asks: the compositor has the picture. But it has to hear that it was done, in full. One that only
/// says that everything is valid, `ValidateRect`, is asked again and again when the window is a transparent one.
fn painted(h: HWND) {
    unsafe {
        let mut p = PAINTSTRUCT::default();
        if !BeginPaint(h, &mut p).is_invalid() {
            let _ = EndPaint(h, &p);
        }
        let _ = RedrawWindow(Some(h), None, None, RDW_VALIDATE | RDW_NOINTERNALPAINT);
    }
}

type WindowProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

unsafe fn register(name: PCWSTR, proc: WindowProc) -> Result<()> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            // The logo, placed in the executable by build.rs.
            hIcon: LoadIconW(Some(instance), PCWSTR(1 as _)).unwrap_or_default(),
            lpszClassName: name,
            ..Default::default()
        };
        RegisterClassW(&class);
        Ok(())
    }
}

/// The class of ordinary windows, and the invisible one that hears about the rest: other copies, threads, settings.
pub fn host() -> Result<HWND> {
    unsafe {
        register(w!("oedess.app"), app_proc)?;
        register(w!("oedess.suite"), host_proc)?;
        let instance = GetModuleHandleW(None)?.into();
        CreateWindowExW(WS_EX_TOOLWINDOW, w!("oedess.suite"), w!("oedess"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)
    }
}

/// What another copy of oedess asked for, in words.
pub const WM_ASKED: u32 = WM_APP + 21;
/// The settings have changed.
pub const WM_RELOAD: u32 = WM_APP + 22;
/// Our windows are shown in small, or no longer. See `sys::suite::Pose`.
pub const WM_POSE: u32 = WM_APP + 25;
/// Something has started, or ended, that moves in place of the wallpaper.
pub const WM_LOOK: u32 = WM_APP + 26;
/// One of our windows is about to come to the front. See `sys::suite::ready`.
pub const WM_READY: u32 = WM_APP + 27;

unsafe extern "system" fn host_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let r = match m {
        WM_COPYDATA => {
            let d = unsafe { &*(lp.0 as *const COPYDATASTRUCT) };
            // Anybody may send this: a kind of window and a folder, nothing that could be run.
            if d.dwData == WM_ASKED as usize && d.cbData % 2 == 0 && d.cbData < 1 << 16 && !d.lpData.is_null() {
                let mut text = vec![0u16; d.cbData as usize / 2];
                unsafe { std::ptr::copy_nonoverlapping(d.lpData.cast::<u8>(), text.as_mut_ptr().cast::<u8>(), d.cbData as usize) };
                push(Event::Message(WM_ASKED, Box::into_raw(Box::new(String::from_utf16_lossy(&text))) as usize, 0));
            }
            LRESULT(1)
        }
        WM_ASKED => LRESULT(0),
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED | WM_DEVICECHANGE | WM_APP..=0xBFFF => {
            push(Event::Message(m, wp.0, lp.0));
            LRESULT(1)
        }
        _ => return unsafe { DefWindowProcW(h, m, wp, lp) },
    };
    pump();
    r
}

/// How far the edges of a window can be caught, in pixels.
unsafe fn border(h: HWND) -> i32 {
    unsafe {
        let dpi = GetDpiForWindow(h);
        GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

thread_local!(static SIDEWAYS: Cell<bool> = const { Cell::new(false) });

/// The pointer is on something that goes left and right.
pub fn sideways(on: bool) {
    if SIDEWAYS.replace(on) != on {
        unsafe { SetCursor(LoadCursorW(None, if on { IDC_SIZEWE } else { IDC_ARROW }).ok()) };
    }
}

/// An ordinary window: the system moves, resizes, snaps and shades it, and we draw all of it, its title bar included.
unsafe extern "system" fn app_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let id = h.0 as isize;
    let r = unsafe {
        match m {
            // All of it is ours. Maximised, its edges hang over those of the screen.
            WM_NCCALCSIZE if wp.0 != 0 => {
                if IsZoomed(h).as_bool() {
                    let r = &mut (*(lp.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                    let b = border(h);
                    (r.left, r.top, r.right, r.bottom) = (r.left + b, r.top + b, r.right - b, r.bottom - b);
                }
                LRESULT(0)
            }
            WM_NCHITTEST => {
                let mut r = RECT::default();
                let _ = GetWindowRect(h, &mut r);
                let zoomed = IsZoomed(h).as_bool();
                let b = border(h);
                let (x, y) = ((lp.0 & 0xffff) as i16 as i32 - r.left, (lp.0 >> 16 & 0xffff) as i16 as i32 - r.top);
                let edge = |v: i32, size: i32| if zoomed { 1 } else { (v >= b) as i32 + (v >= size - b) as i32 };
                let hit = match (edge(x, r.right - r.left), edge(y, r.bottom - r.top)) {
                    (0, 0) => HTTOPLEFT,
                    (1, 0) => HTTOP,
                    (2, 0) => HTTOPRIGHT,
                    (0, 1) => HTLEFT,
                    (2, 1) => HTRIGHT,
                    (0, 2) => HTBOTTOMLEFT,
                    (1, 2) => HTBOTTOM,
                    (2, 2) => HTBOTTOMRIGHT,
                    _ => {
                        let (x, y) = if zoomed { (x - b, y - b) } else { (x, y) };
                        let inside = |r: &[i32; 4]| x >= r[0] && y >= r[1] && x < r[2] && y < r[3];
                        TITLES.with_borrow(|t| {
                            let free = t.get(&id).is_some_and(|t| y < t.height && !t.holes.iter().any(inside));
                            if free { HTCAPTION } else { HTCLIENT }
                        })
                    }
                };
                return LRESULT(hit as isize);
            }
            WM_GETMINMAXINFO => {
                let k = GetDpiForWindow(h).max(96) as i32;
                (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 520 * k / 96, y: 340 * k / 96 };
                LRESULT(0)
            }
            WM_SETCURSOR if SIDEWAYS.get() && lp.0 as u32 & 0xffff == HTCLIENT => {
                SetCursor(LoadCursorW(None, IDC_SIZEWE).ok());
                LRESULT(1)
            }
            WM_ENTERSIZEMOVE => {
                MODAL.set(true);
                LRESULT(0)
            }
            WM_EXITSIZEMOVE => {
                MODAL.set(false);
                push(Event::Placed(id, false));
                LRESULT(0)
            }
            WM_SIZE | WM_MOVE => {
                push(Event::Placed(id, IsIconic(h).as_bool()));
                // While one carries it: the compositor takes the place of a window at the start of a frame, and what is in it at the
                // end. Drawn right after that start, both come together. Drawn at any other time, its glass would be a frame late
                // now and then, and all light in it would tremble.
                if m == WM_MOVE && MODAL.get() {
                    let _ = DwmFlush();
                }
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                push(Event::Placed(id, false));
                LRESULT(0)
            }
            // Without a frame there is nothing for the system to paint when the focus changes.
            WM_NCACTIVATE => DefWindowProcW(h, m, wp, LPARAM(-1)),
            WM_ACTIVATE if wp.0 & 0xffff != 0 => {
                push(Event::Focus(id));
                surface_proc(h, m, wp, lp)
            }
            // The menu of the window.
            WM_SYSCHAR if wp.0 == 0x20 => DefWindowProcW(h, m, wp, lp),
            WM_SYSCHAR => {
                if let Some(c) = char::from_u32(wp.0 as u32) {
                    push(Event::AltChar(id, c));
                }
                LRESULT(0)
            }
            // Beyond the first 65536, a character comes in two halves.
            WM_CHAR if (0xd800..0xe000).contains(&wp.0) => {
                thread_local!(static HALF: Cell<u16> = const { Cell::new(0) });
                let v = wp.0 as u16;
                match char::decode_utf16([HALF.replace(v), v]).next() {
                    Some(Ok(c)) => push(Event::Char(id, c)),
                    _ => return LRESULT(0),
                }
                LRESULT(0)
            }
            WM_MBUTTONUP => {
                push(Event::Key(id, 0x04));
                LRESULT(0)
            }
            // Back and forward.
            WM_XBUTTONUP => {
                push(Event::Key(id, if wp.0 >> 16 == 1 { 0xa6 } else { 0xa7 }));
                LRESULT(1)
            }
            WM_CLOSE => {
                push(Event::Close(id));
                LRESULT(0)
            }
            _ => surface_proc(h, m, wp, lp),
        }
    };
    pump();
    r
}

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
            // Held down, they would press the same button over and over, or the one that comes in its place.
            WM_KEYDOWN if matches!(wp.0, 0x20 | 0x0d) && lp.0 >> 30 & 1 != 0 => {}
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
            // Windows, or another program, may move one of ours, or put it before others.
            WM_WINDOWPOSCHANGED if !GetPropW(h, crate::behind::WINDOW).is_invalid() => {
                push(Event::Placed(id, false));
                return DefWindowProcW(h, m, wp, lp);
            }
            WM_SETCURSOR if !GetPropW(h, HAND).is_invalid() => {
                SetCursor(LoadCursorW(None, IDC_HAND).ok());
                return LRESULT(1);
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
            WM_PAINT => painted(h),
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
    /// A window with a place of its own, that floats like a panel.
    Window,
    /// An ordinary window, that the system can resize, snap and maximise. See `app_proc`.
    App,
    /// On the desktop, below every window.
    Desktop,
    /// The same with nothing to show, on the other monitors: only there to be clicked, and weighs nothing.
    Bare,
    /// Over all windows, and clicks go through it. See `app/snow.rs`.
    Veil,
    /// Nothing to see there either, but something to take in hand.
    Net,
}

/// Marks the windows over which the pointer becomes a hand.
const HAND: PCWSTR = w!("oedess.hand");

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
    /// See `nap`.
    napping: bool,
    /// See `Level::Window`.
    ordinary: bool,
    /// See `Level::Desktop`.
    desk: bool,
    /// What it shows, for the glass above to look at: only while there is some. See `hold`.
    pub kept: Option<Texture>,
    keep: bool,
    /// What was drawn first, and that over the backdrop: only while something is drawn on top. See `paint_over`.
    under: Option<(Texture, Backdrop)>,
    /// The glass of an ordinary window, drawn once and copied from then on. See `paint_app`.
    ground: Option<Texture>,
    /// It has to be drawn again.
    pub stale: bool,
    /// Where something has changed since the last frame, when that is known: top and bottom, in pixels.
    pub touched: Option<(i32, i32)>,
}

impl Surface {
    /// `at` is in pixels.
    pub fn new(gfx: &Gfx, comp: &Composition, title: &str, level: Level, at: [i32; 4], scale: f32) -> Result<Self> {
        unsafe {
            let ex = WS_EX_NOREDIRECTIONBITMAP
                | match level {
                    Level::Fixture => WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    Level::Popup => WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                    Level::Window | Level::App => WS_EX_APPWINDOW,
                    Level::Desktop | Level::Bare => WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    Level::Net => WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    Level::Veil => WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                };
            let [x, y, w, h] = at;
            let (w, h) = (w.max(1), h.max(1));
            let instance = GetModuleHandleW(None)?.into();
            let app = level == Level::App;
            let (class, style) = if app { (w!("oedess.app"), WS_OVERLAPPEDWINDOW) } else { (w!("oedess"), WS_POPUP) };
            let hwnd = CreateWindowExW(ex, class, &HSTRING::from(title), style, x, y, w, h, None, None, Some(instance), None)?;
            if app {
                // Corners and shadow come from the system, which draws them anyway.
                let round = DWMWCP_ROUND;
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), 4);
                let none = DWMWA_COLOR_NONE;
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, (&raw const none).cast(), 4);
                let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cyBottomHeight: 1, ..Default::default() });
                SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED)?;
            }
            let on = BOOL(1);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&on as *const BOOL).cast(), 4);
            match level {
                // There is nothing to read there, and it covers what there is to read.
                Level::Veil => SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?,
                Level::Net => {
                    let _ = SetPropW(hwnd, HAND, Some(HANDLE(1 as _)));
                }
                _ => access::attach(hwnd, title),
            }

            let bare = matches!(level, Level::Bare | Level::Net);
            let ordinary = level == Level::Window;
            if ordinary {
                let _ = SetPropW(hwnd, crate::behind::WINDOW, Some(HANDLE(1 as _)));
            }
            let desk = level == Level::Desktop;
            if desk {
                let _ = SetPropW(hwnd, crate::behind::DESKTOP, Some(HANDLE(1 as _)));
            }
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
                ordinary,
                desk,
                napping: false,
                kept: None,
                keep: false,
                under: None,
                ground: None,
                stale: true,
                touched: None,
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

    /// See `Level::Bare`: gives one something to draw on for a while, then takes it back.
    pub fn wake(&mut self, gfx: &Gfx, on: bool) -> Result<()> {
        if self.bare != on {
            return Ok(());
        }
        let (w, h) = if on { self.px } else { (1, 1) };
        let swap = swap_chain(gfx, w, h)?;
        // From now on it is what the main one is, for the glass above it as well.
        self.exclude_from_capture(false);
        self.desk = on;
        unsafe {
            if on {
                let _ = SetPropW(self.hwnd, crate::behind::DESKTOP, Some(HANDLE(1 as _)));
            } else {
                let _ = RemovePropW(self.hwnd, crate::behind::DESKTOP);
            }
        }
        (self.rtv, self.under, self.kept) = (None, None, None);
        (self.swap, self.bare, self.dirty, self.moving, self.napping) = (swap, !on, on, false, false);
        self.bind()
    }

    /// Nobody can see it for a while: gives back its pictures, which are as large as the monitor for the widgets. The next frame
    /// takes them again. Says whether there was something to give.
    pub fn nap(&mut self) -> Result<bool> {
        if self.bare || self.napping {
            return Ok(false);
        }
        (self.rtv, self.under, self.kept) = (None, None, None);
        unsafe { self.swap.ResizeBuffers(0, 8, 8, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))? };
        (self.napping, self.dirty) = (true, true);
        Ok(true)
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
                if !self.napping {
                    self.swap.ResizeBuffers(0, px.0, px.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                }
                self.content.SetSize(Vector2 { X: px.0 as f32, Y: px.1 as f32 })?;
            }
            SetWindowPos(self.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE)?;
        }
        (self.pos, self.px, self.dirty) = ((x, y), px, true);
        Ok(())
    }

    /// Finds out where it is, if somebody else has moved it. Returns whether that is so.
    pub fn moved(&mut self) -> bool {
        let mut r = RECT::default();
        if unsafe { GetWindowRect(self.hwnd, &mut r) }.is_err() || (r.left, r.top) == self.pos {
            return false;
        }
        (self.pos, self.dirty) = ((r.left, r.top), true);
        true
    }

    /// The system has moved or resized an ordinary window: follows. Out of sight, it gives its memory back.
    pub fn follow(&mut self, hidden: bool) -> Result<()> {
        unsafe {
            let (mut r, mut at) = (RECT::default(), POINT::default());
            GetClientRect(self.hwnd, &mut r)?;
            let _ = ClientToScreen(self.hwnd, &mut at);
            let px = if hidden { (8, 8) } else { (r.right.max(8) as u32, r.bottom.max(8) as u32) };
            if px != self.px {
                (self.rtv, self.under, self.ground) = (None, None, None);
                self.swap.ResizeBuffers(0, px.0, px.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                self.content.SetSize(Vector2 { X: px.0 as f32, Y: px.1 as f32 })?;
                (self.dirty, self.stale) = (true, true);
            }
            // Glass shows another part of the picture elsewhere; the blur of the system follows by itself.
            if self.pos != (at.x, at.y) && self.picture.value > 0.0 {
                (self.dirty, self.stale) = (true, true);
            }
            self.dirty &= !hidden;
            (self.pos, self.px) = ((at.x, at.y), px);
            self.scale = GetDpiForWindow(self.hwnd).max(96) as f32 / 96.0;
        }
        Ok(())
    }

    /// The graphics card has been lost, and everything on it: starts again on another device.
    pub fn revive(&mut self, gfx: &Gfx) -> Result<()> {
        (self.rtv, self.under, self.ground) = (None, None, None);
        self.swap = swap_chain(gfx, self.px.0, self.px.1)?;
        self.napping = false;
        (self.dirty, self.stale) = (true, true);
        self.bind()
    }

    /// The first `height` device-independent pixels move the window, except where there is something to click.
    pub fn title(&self, height: f32) {
        let px = |v: f32| (v * self.scale).round() as i32;
        let holes = self.nodes.iter().filter(|n| n.rect.y < height && n.action.is_some());
        let holes = holes.map(|n| [px(n.rect.x), px(n.rect.y), px(n.rect.right()), px(n.rect.bottom())]).collect();
        TITLES.with_borrow_mut(|t| t.insert(self.hwnd.0 as isize, Title { height: px(height), holes }));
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
        // One that people move around and share is always there. See `app/panes.rs`.
        // What lies on the desktop never looks at the live picture: it can be in it.
        if self.ordinary || self.desk {
            return;
        }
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
        if std::mem::take(&mut self.napping) {
            unsafe { self.swap.ResizeBuffers(0, self.px.0, self.px.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))? };
        }
        let _t = crate::trace::span(|| format!("paint {}x{}", self.px.0, self.px.1));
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
            lamp: true,
            picture: self.picture.value.clamp(0.0, 1.0),
        };
        let mut f = p.paint(&target, e, view)?;
        if let (Some((r, draw)), Some(below)) = (over, env.backdrop) {
            if self.under.is_none() {
                self.under = Some((p.gfx.texture(self.px.0, self.px.1, None, false)?, Backdrop::like(&p.gfx, below)?));
            }
            let (copy, both) = self.under.as_ref().unwrap();
            let (w, h) = (sw / self.scale, sh / self.scale);
            // As far as the glass looks, and its blur.
            let r = r.inset(-60.0);
            let area = Rect::new(r.x / w, r.y / h, r.w / w, r.h / h);
            unsafe {
                let back: ID3D11Texture2D = self.swap.GetBuffer(0)?;
                p.gfx.ctx.CopyResource(&copy.tex, &back);
            }
            both.compose(&p.gfx, below, copy, (sw, sh), env.theme.dock.frost, area)?;
            target.clear = false;
            let e = Env {
                backdrop: Some(both),
                theme: env.theme,
                lang: env.lang,
                input: &self.input,
                fades: &mut self.fades,
                dt: 0.0,
                still: env.still,
                lamp: true,
                picture: 1.0,
            };
            let more = p.paint(&target, e, draw)?;
            f.nodes.extend(more.nodes);
            f.moving |= more.moving;
        }
        self.moving = f.moving || fading;
        if self.keep {
            if self.kept.is_none() {
                self.kept = Some(p.gfx.texture(self.px.0, self.px.1, None, false)?);
            }
            // Before it is presented: afterwards the buffer is that of an older frame.
            unsafe {
                let back: ID3D11Texture2D = self.swap.GetBuffer(0)?;
                p.gfx.ctx.CopyResource(&self.kept.as_ref().unwrap().tex, &back);
            }
        }
        self.blur_behind(f.panes)?;
        unsafe { self.swap.Present(0, DXGI_PRESENT(0)).ok()? };
        if self.nodes.len() != f.nodes.len() || !self.moving {
            access::update(self.hwnd, &f.nodes, self.input.focus, self.scale);
        }
        self.nodes = f.nodes;
        Ok(())
    }

    /// Whether to keep a copy of what it shows, from the next frame on.
    pub fn hold(&mut self, on: bool) {
        if self.keep != on {
            (self.keep, self.kept) = (on, None);
            self.dirty |= on;
        }
    }

    /// Draws an ordinary window. `ground`, its glass, is worth twenty reads of a picture per pixel, on a window that may fill the
    /// screen: it is drawn when the window or its place changes, not for each character that appears.
    pub fn paint_app(
        &mut self,
        p: &mut Painter,
        screen: RECT,
        env: SurfaceEnv,
        ground: impl FnMut(&mut Ui),
        view: impl FnMut(&mut Ui),
    ) -> Result<()> {
        self.dirty = false;
        let fading = !self.picture.settled();
        if env.still {
            self.picture.jump(self.picture.target);
        } else {
            self.picture.step(env.dt);
        }
        let back: ID3D11Texture2D = unsafe { self.swap.GetBuffer(0)? };
        let rtv = match &self.rtv {
            Some(r) => r.clone(),
            None => unsafe {
                let mut r = None;
                p.gfx.device.CreateRenderTargetView(&back, None, Some(&mut r))?;
                self.rtv.insert(r.unwrap()).clone()
            },
        };
        let (sw, sh) = ((screen.right - screen.left) as f32, (screen.bottom - screen.top) as f32);
        let fresh = self.ground.is_none();
        let tex = match self.ground.take() {
            Some(t) => t,
            None => p.gfx.texture(self.px.0, self.px.1, None, true)?,
        };
        let mut target = Target {
            rtv: tex.rtv.as_ref().unwrap(),
            size: (self.px.0 as f32, self.px.1 as f32),
            origin: (0.0, 0.0),
            scale: self.scale,
            clear: true,
            backdrop: [(self.pos.0 - screen.left) as f32 / sw, (self.pos.1 - screen.top) as f32 / sh, 1.0 / sw, 1.0 / sh],
        };
        let picture = self.picture.value.clamp(0.0, 1.0);
        let mut touched = self.touched.take();
        if std::mem::take(&mut self.stale) || fresh || fading {
            touched = None;
            let e = Env {
                backdrop: env.backdrop,
                theme: env.theme,
                lang: env.lang,
                input: &Input::default(),
                fades: &mut Fades::default(),
                dt: 0.0,
                still: true,
                lamp: false,
                picture,
            };
            let f = p.paint(&target, e, ground)?;
            self.blur_behind(f.panes)?;
        }
        unsafe { p.gfx.ctx.CopyResource(&back, &tex.tex) };
        (target.rtv, target.clear) = (&rtv, false);
        let e = Env {
            backdrop: env.backdrop,
            theme: env.theme,
            lang: env.lang,
            input: &self.input,
            fades: &mut self.fades,
            dt: env.dt,
            still: env.still,
            lamp: false,
            picture,
        };
        let f = p.paint(&target, e, view)?;
        #[cfg(test)]
        SEEN.with_borrow_mut(|s| *s = crate::gfx::image::read_back(&p.gfx, &back).ok());
        self.ground = Some(tex);
        self.moving = f.moving || !self.picture.settled();
        unsafe {
            // The compositor then only looks again at this part, and at what it blurs behind it.
            let part = touched.map(|(top, bottom)| RECT { left: 0, top, right: self.px.0 as i32, bottom: bottom.min(self.px.1 as i32) });
            let mut part = part.filter(|r| r.bottom > r.top && !self.moving);
            let how = DXGI_PRESENT_PARAMETERS {
                DirtyRectsCount: part.is_some() as u32,
                pDirtyRects: part.as_mut().map_or(std::ptr::null_mut(), |r| r),
                ..Default::default()
            };
            self.swap.Present1(0, DXGI_PRESENT(0), &how).ok()?;
        }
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
        TITLES.with_borrow_mut(|t| t.remove(&(self.hwnd.0 as isize)));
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
