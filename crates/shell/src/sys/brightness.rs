//! Screen brightness: through the driver for a laptop's own panel, over the video cable for everything else.
//!
//! Both are slow (tens of milliseconds) and belong on the helper thread.

use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::{VARIANT, VariantToUInt32};
use windows::Win32::System::Wmi::*;
use windows::core::{BSTR, PCWSTR, Result, w};

use super::from_wide;

pub enum Screen {
    /// Handle of the monitor, and its lowest and highest values.
    Cable(HANDLE, u32, u32),
    /// WMI connection, and the path of the object that sets the brightness.
    Panel(IWbemServices, BSTR),
}

impl Screen {
    pub fn open(monitor: isize) -> Option<(Self, f32)> {
        unsafe { panel(monitor).or_else(|| cable(monitor)) }
    }

    pub fn set(&self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        match self {
            Self::Cable(m, low, high) => unsafe {
                SetMonitorBrightness(*m, low + ((high - low) as f32 * v).round() as u32);
            },
            Self::Panel(wmi, path) => drop(unsafe { set_panel(wmi, path, (v * 100.0).round() as u8) }),
        }
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        if let Self::Cable(m, ..) = self {
            let _ = unsafe { DestroyPhysicalMonitor(*m) };
        }
    }
}

unsafe fn cable(monitor: isize) -> Option<(Screen, f32)> {
    unsafe {
        let mut m = [PHYSICAL_MONITOR::default()];
        GetPhysicalMonitorsFromHMONITOR(HMONITOR(monitor as _), &mut m).ok()?;
        let (mut low, mut now, mut high) = (0, 0, 0);
        let handle = m[0].hPhysicalMonitor;
        let ok = GetMonitorBrightness(handle, &mut low, &mut now, &mut high) != 0 && high > low;
        let s = Screen::Cable(handle, low, high);
        ok.then(|| (s, (now.saturating_sub(low)) as f32 / (high - low) as f32))
    }
}

/// `DISPLAY\LEN40BA\4&2e3...`: how the driver names the panel shown on `monitor`.
unsafe fn instance(monitor: isize) -> Option<String> {
    unsafe {
        let mut i = MONITORINFOEXW::default();
        i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        GetMonitorInfoW(HMONITOR(monitor as _), (&mut i as *mut MONITORINFOEXW).cast()).ok().ok()?;
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // 1 = as an interface name: `\\?\DISPLAY#LEN40BA#4&2e3...#{guid}`
        EnumDisplayDevicesW(PCWSTR(i.szDevice.as_ptr()), 0, &mut d, 1).ok().ok()?;
        let id = from_wide(&d.DeviceID);
        let mut parts = id.trim_start_matches("\\\\?\\").split('#');
        Some(format!("{}\\{}\\{}", parts.next()?, parts.next()?, parts.next()?).to_uppercase())
    }
}

unsafe fn panel(monitor: isize) -> Option<(Screen, f32)> {
    unsafe {
        let mine = instance(monitor)?;
        let wmi = connect().ok()?;
        let of = |class: &str| -> Option<IWbemClassObject> {
            let q = BSTR::from(format!("SELECT * FROM {class}"));
            let all = wmi.ExecQuery(&BSTR::from("WQL"), &q, WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None).ok()?;
            loop {
                let (mut row, mut n) = ([None], 0);
                if all.Next(2000, &mut row, &mut n).is_err() || n == 0 {
                    return None;
                }
                let o = row[0].take()?;
                if get(&o, w!("InstanceName")).is_some_and(|v| v.to_string().to_uppercase().starts_with(&mine)) {
                    return Some(o);
                }
            }
        };
        let now = VariantToUInt32(&get(&of("WmiMonitorBrightness")?, w!("CurrentBrightness"))?).ok()?;
        let path = get(&of("WmiMonitorBrightnessMethods")?, w!("__PATH"))?.to_string();
        Some((Screen::Panel(wmi, path.into()), now as f32 / 100.0))
    }
}

unsafe fn get(o: &IWbemClassObject, name: PCWSTR) -> Option<VARIANT> {
    unsafe {
        let mut v = VARIANT::default();
        o.Get(name, 0, &mut v, None, None).ok()?;
        Some(v)
    }
}

unsafe fn connect() -> Result<IWbemServices> {
    unsafe {
        let l: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let none = BSTR::new();
        let s = l.ConnectServer(&BSTR::from("ROOT\\WMI"), &none, &none, &none, 0, &none, None)?;
        CoSetProxyBlanket(
            &s,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        Ok(s)
    }
}

unsafe fn set_panel(wmi: &IWbemServices, path: &BSTR, percent: u8) -> Result<()> {
    unsafe {
        let (mut class, mut signature) = (None, None);
        wmi.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), WBEM_FLAG_RETURN_WBEM_COMPLETE, None, Some(&mut class), None)?;
        let class: IWbemClassObject = class.ok_or_else(windows::core::Error::empty)?;
        class.GetMethod(w!("WmiSetBrightness"), 0, &mut signature, std::ptr::null_mut())?;
        let args = signature.ok_or_else(windows::core::Error::empty)?.SpawnInstance(0)?;
        args.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
        args.Put(w!("Brightness"), 0, &VARIANT::from(percent), 0)?;
        wmi.ExecMethod(path, &BSTR::from("WmiSetBrightness"), Default::default(), None, &args, None, None)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn asking_about_a_monitor_that_does_not_exist_is_harmless() {
        assert!(super::Screen::open(0).is_none());
    }
}
