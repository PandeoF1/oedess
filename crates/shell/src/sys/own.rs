//! What this very process costs.

use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW, HMONITOR, MONITORINFOEXW};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2};
use windows::Win32::System::Threading::*;
use windows::core::PCWSTR;

#[derive(Clone, Copy, Default)]
pub struct Cost {
    /// Bytes nobody else can use: the figure of the task manager.
    pub memory: u64,
    /// The same with what has been put away on the disk.
    pub reserved: u64,
    /// Processor time spent so far, in units of 100 ns.
    pub spent: u64,
    pub handles: u32,
    pub drawing: u32,
    pub windows: u32,
    /// Seconds since it started.
    pub age: u64,
}

pub fn cost() -> Cost {
    let mut c = Cost::default();
    unsafe {
        let me: HANDLE = GetCurrentProcess();
        let mut m = PROCESS_MEMORY_COUNTERS_EX2::default();
        let size = size_of_val(&m) as u32;
        if GetProcessMemoryInfo(me, (&mut m as *mut PROCESS_MEMORY_COUNTERS_EX2).cast(), size).is_ok() {
            (c.memory, c.reserved) = (m.PrivateWorkingSetSize as u64, m.PrivateUsage as u64);
        }
        let mut t = [FILETIME::default(); 4];
        let [made, gone, kernel, user] = &mut t;
        if GetProcessTimes(me, made, gone, kernel, user).is_ok() {
            let of = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
            c.spent = of(t[2]) + of(t[3]);
            let now = windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime();
            c.age = of(now).saturating_sub(of(t[0])) / 10_000_000;
        }
        let _ = GetProcessHandleCount(me, &mut c.handles);
        c.drawing = GetGuiResources(me, GR_GDIOBJECTS);
        c.windows = GetGuiResources(me, GR_USEROBJECTS);
    }
    c
}

/// How often a monitor shows a new picture, in hertz.
pub fn rate(monitor: isize) -> Option<u32> {
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe {
        GetMonitorInfoW(HMONITOR(monitor as _), (&mut i as *mut MONITORINFOEXW).cast()).ok().ok()?;
        EnumDisplaySettingsW(PCWSTR(i.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut m).ok().ok()?;
    }
    // 0 and 1 stand for "the default of the hardware".
    Some(m.dmDisplayFrequency).filter(|f| *f > 1)
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_costs_something() {
        let c = super::cost();
        assert!(c.memory > 100_000 && c.reserved >= 100_000 && c.handles > 0);
        assert!(c.age < 24 * 3600);
    }
}
