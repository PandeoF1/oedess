//! Monitors that go dark for a while: under a black window, or out of the desktop altogether.
//!
//! What is asked of Windows here is never written to its memory of the monitors: it all comes back with a restart, with
//! `--restore`, or with the guard if we die.

use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{
    BLACK_BRUSH, DISPLAY_DEVICEW, EnumDisplayDevicesW, GetMonitorInfoW, GetStockObject, HBRUSH, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, PCWSTR, Result, w};

use super::from_wide;
use crate::window::WM_DAWN;

/// `\\.\DISPLAY1`: what Windows calls the output a monitor is plugged into.
pub fn device(monitor: isize) -> String {
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let known = unsafe { GetMonitorInfoW(HMONITOR(monitor as _), (&mut i as *mut MONITORINFOEXW).cast()) }.as_bool();
    if known { from_wide(&i.szDevice) } else { String::new() }
}

/// What tells a monitor from the others, whatever the order Windows finds them in: its model and where it is plugged in.
pub fn identity(monitor: isize) -> String {
    let name = super::wide(device(monitor));
    let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
    if unsafe { EnumDisplayDevicesW(PCWSTR(name.as_ptr()), 0, &mut d, EDD_GET_DEVICE_INTERFACE_NAME) }.as_bool() {
        let id = from_wide(&d.DeviceID);
        // The end is the same for all monitors in the world.
        return id.rsplit_once('#').map_or(id.as_str(), |i| i.0).to_owned();
    }
    // Only in tests, which make their monitors up.
    format!("monitor {monitor}")
}

/// A black window over a whole monitor. A click on it asks for the light.
pub struct Night(HWND);

unsafe extern "system" fn night_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_SETCURSOR => {
                SetCursor(None);
                LRESULT(1)
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                let to = HWND(GetWindowLongPtrW(h, GWLP_USERDATA) as _);
                let _ = PostMessageW(Some(to), WM_DAWN, WPARAM(h.0 as usize), LPARAM(0));
                LRESULT(0)
            }
            // Not a way to close it by accident.
            WM_CLOSE => LRESULT(0),
            _ => DefWindowProcW(h, m, wp, lp),
        }
    }
}

impl Night {
    pub fn new(at: RECT, owner: HWND) -> Result<Self> {
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(night_proc),
                hInstance: instance,
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                lpszClassName: w!("oedess.night"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let h = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("oedess.night"),
                w!("Black screen"),
                WS_POPUP,
                at.left,
                at.top,
                at.right - at.left,
                at.bottom - at.top,
                None,
                None,
                Some(instance),
                None,
            )?;
            SetWindowLongPtrW(h, GWLP_USERDATA, owner.0 as isize);
            let me = Self(h);
            me.cover(at);
            Ok(me)
        }
    }

    pub fn is(&self, h: usize) -> bool {
        self.0.0 as usize == h
    }

    /// Over everything, again: others may also claim to be above all.
    pub fn cover(&self, at: RECT) {
        let (w, h) = (at.right - at.left, at.bottom - at.top);
        let _ = unsafe { SetWindowPos(self.0, Some(HWND_TOPMOST), at.left, at.top, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW) };
    }
}

impl Drop for Night {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// The monitors as Windows has them now: which output goes where, and how.
#[derive(Clone)]
pub struct Layout {
    paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    modes: Vec<DISPLAYCONFIG_MODE_INFO>,
}

impl Layout {
    pub fn read() -> Result<Self> {
        unsafe {
            let (mut p, mut m) = (0, 0);
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut p, &mut m).ok()?;
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); p as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); m as usize];
            QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut p, paths.as_mut_ptr(), &mut m, modes.as_mut_ptr(), None).ok()?;
            paths.truncate(p as usize);
            modes.truncate(m as usize);
            Ok(Self { paths, modes })
        }
    }

    /// The device of each path.
    fn devices(&self) -> Vec<String> {
        let name = |p: &DISPLAYCONFIG_PATH_INFO| {
            let mut n = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            n.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: size_of_val(&n) as u32,
                adapterId: p.sourceInfo.adapterId,
                id: p.sourceInfo.id,
            };
            if unsafe { DisplayConfigGetDeviceInfo(&mut n.header) } == 0 { from_wide(&n.viewGdiDeviceName) } else { String::new() }
        };
        self.paths.iter().map(name).collect()
    }

    /// The same without these outputs.
    pub fn without(&self, off: &[String]) -> Option<Self> {
        self.keep(self.devices().iter().map(|d| !off.contains(d)).collect())
    }

    /// Whoever remains needs a main monitor, which is the one at the origin.
    fn keep(&self, lit: Vec<bool>) -> Option<Self> {
        let mut new = self.clone();
        let mut lit = lit.into_iter();
        new.paths.retain(|_| lit.next() == Some(true));
        let source = |p: &DISPLAYCONFIG_PATH_INFO| unsafe { p.sourceInfo.Anonymous.modeInfoIdx } as usize;
        let place = |i: usize| new.modes.get(i).map(|m| unsafe { m.Anonymous.sourceMode.position });
        let places: Vec<POINTL> = new.paths.iter().filter_map(|p| place(source(p))).collect();
        let main = places.iter().find(|p| (p.x, p.y) == (0, 0)).or(places.first()).copied()?;
        for m in new.modes.iter_mut().filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE) {
            unsafe {
                m.Anonymous.sourceMode.position.x -= main.x;
                m.Anonymous.sourceMode.position.y -= main.y;
            }
        }
        Some(new)
    }

    /// Takes a second or two. For this session only.
    pub fn apply(&self) -> Result<()> {
        self.ask(SDC_APPLY)
    }

    fn ask(&self, what: SET_DISPLAY_CONFIG_FLAGS) -> Result<()> {
        let how = what | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES;
        let r = unsafe { SetDisplayConfig(Some(&self.paths), Some(&self.modes), how) };
        if r == 0 { Ok(()) } else { Err(Error::from(WIN32_ERROR(r as u32))) }
    }
}

/// Says that monitors are missing because of us.
fn note() -> Option<std::path::PathBuf> {
    Some(crate::log_file()?.with_file_name("screens-off"))
}

pub fn remember(off: bool) {
    let Some(p) = note() else { return };
    let _ = if off { std::fs::write(p, b"") } else { std::fs::remove_file(p) };
}

/// Gives back what a run that ended badly has left out: the monitors as Windows remembers them.
pub fn give_back() {
    if note().is_some_and(|p| p.is_file()) {
        unsafe { SetDisplayConfig(None, None, SDC_APPLY | SDC_USE_DATABASE_CURRENT) };
        remember(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(at: &[(i32, i32)]) -> Layout {
        let mut l = Layout { paths: Vec::new(), modes: Vec::new() };
        for (i, (x, y)) in at.iter().enumerate() {
            let mut p = DISPLAYCONFIG_PATH_INFO::default();
            p.sourceInfo.Anonymous.modeInfoIdx = i as u32;
            let mut m = DISPLAYCONFIG_MODE_INFO { infoType: DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE, ..Default::default() };
            m.Anonymous.sourceMode.position = POINTL { x: *x, y: *y };
            l.paths.push(p);
            l.modes.push(m);
        }
        l
    }

    fn places(l: &Layout) -> Vec<(i32, i32)> {
        let at =
            |p: &DISPLAYCONFIG_PATH_INFO| unsafe { l.modes[p.sourceInfo.Anonymous.modeInfoIdx as usize].Anonymous.sourceMode.position };
        l.paths.iter().map(at).map(|p| (p.x, p.y)).collect()
    }

    #[test]
    fn windows_would_accept_each_monitor_going_away() {
        // Nothing is changed: it only says whether it could be. A machine without a screen has nothing to say.
        let Ok(all) = Layout::read() else { return };
        let devices = all.devices();
        assert!(devices.iter().all(|d| d.starts_with("\\\\.\\DISPLAY")), "{devices:?}");
        for d in devices.iter().filter(|_| devices.len() > 1) {
            let next = all.without(std::slice::from_ref(d)).unwrap();
            assert_eq!(next.paths.len(), all.paths.len() - 1);
            next.ask(SDC_VALIDATE).unwrap_or_else(|e| panic!("without {d}: {e}"));
        }
        assert!(all.without(&devices).is_none());
    }

    #[test]
    fn there_is_always_a_main_monitor() {
        let all = layout(&[(0, 0), (3440, 0), (-1920, 512)]);
        assert_eq!(places(&all.keep(vec![true, false, true]).unwrap()), [(0, 0), (-1920, 512)]);
        assert_eq!(places(&all.keep(vec![false, true, true]).unwrap()), [(0, 0), (-5360, 512)]);
        assert!(all.keep(vec![false; 3]).is_none());
    }
}
