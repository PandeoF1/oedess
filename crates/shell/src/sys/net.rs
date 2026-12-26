//! Network and battery status.

use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::AF_UNSPEC;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::model::{Battery, Link};

/// The adapter that leads somewhere: up, with a gateway, lowest metric.
pub fn link() -> Link {
    unsafe {
        let mut size = 16 * 1024u32;
        for _ in 0..3 {
            let mut buf = vec![0u64; size as usize / 8 + 1];
            let first = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
            let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
            let r = GetAdaptersAddresses(AF_UNSPEC.0 as u32, flags, None, Some(first), &mut size);
            if r == ERROR_BUFFER_OVERFLOW.0 {
                continue;
            }
            if r != 0 {
                break;
            }
            let (mut best, mut metric) = (Link::Offline, u32::MAX);
            let mut p = first.cast_const();
            while let Some(a) = p.as_ref() {
                if a.OperStatus == IfOperStatusUp && !a.FirstGatewayAddress.is_null() && a.Ipv4Metric < metric {
                    metric = a.Ipv4Metric;
                    best = if a.IfType == IF_TYPE_IEEE80211 { Link::Wifi(wifi_signal().unwrap_or(3)) } else { Link::Ethernet };
                }
                p = a.Next;
            }
            return best;
        }
        Link::Offline
    }
}

/// Signal strength, 1..=3. The Wi-Fi library is loaded by hand: it does not exist on every edition of Windows.
fn wifi_signal() -> Option<u8> {
    use windows::Win32::NetworkManagement::WiFi::*;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    use windows::core::{GUID, s, w};
    type Open = unsafe extern "system" fn(u32, *const (), *mut u32, *mut HANDLE) -> u32;
    type Close = unsafe extern "system" fn(HANDLE, *const ()) -> u32;
    type Enum = unsafe extern "system" fn(HANDLE, *const (), *mut *mut WLAN_INTERFACE_INFO_LIST) -> u32;
    type Query =
        unsafe extern "system" fn(HANDLE, *const GUID, i32, *const (), *mut u32, *mut *mut WLAN_CONNECTION_ATTRIBUTES, *mut i32) -> u32;
    type Free = unsafe extern "system" fn(*const core::ffi::c_void);
    unsafe {
        let dll = LoadLibraryExW(w!("wlanapi.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let open: Open = std::mem::transmute(GetProcAddress(dll, s!("WlanOpenHandle"))?);
        let close: Close = std::mem::transmute(GetProcAddress(dll, s!("WlanCloseHandle"))?);
        let list: Enum = std::mem::transmute(GetProcAddress(dll, s!("WlanEnumInterfaces"))?);
        let query: Query = std::mem::transmute(GetProcAddress(dll, s!("WlanQueryInterface"))?);
        let free: Free = std::mem::transmute(GetProcAddress(dll, s!("WlanFreeMemory"))?);
        let (mut version, mut h) = (0, HANDLE::default());
        if open(2, std::ptr::null(), &mut version, &mut h) != 0 {
            return None;
        }
        let mut found = None;
        let mut l = std::ptr::null_mut();
        if list(h, std::ptr::null(), &mut l) == 0 && !l.is_null() {
            let items = std::slice::from_raw_parts((*l).InterfaceInfo.as_ptr(), (*l).dwNumberOfItems as usize);
            for i in items {
                let (mut size, mut c) = (0, std::ptr::null_mut());
                let op = wlan_intf_opcode_current_connection.0;
                if query(h, &i.InterfaceGuid, op, std::ptr::null(), &mut size, &mut c, std::ptr::null_mut()) == 0 && !c.is_null() {
                    let q = (*c).wlanAssociationAttributes.wlanSignalQuality;
                    found = Some(if q >= 66 {
                        3
                    } else if q >= 33 {
                        2
                    } else {
                        1
                    });
                    free(c.cast());
                }
            }
            free(l.cast());
        }
        close(h, std::ptr::null());
        found
    }
}

/// Posts `message` to `hwnd` whenever an address appears or goes away. Lives as long as the process.
pub fn watch(hwnd: HWND, message: u32) {
    unsafe extern "system" fn changed(ctx: *const core::ffi::c_void, _: *const MIB_UNICASTIPADDRESS_ROW, _: MIB_NOTIFICATION_TYPE) {
        // Handle in the low bits, message in the high ones: nothing to allocate, nothing to free.
        let v = ctx as usize;
        let _ = unsafe { PostMessageW(Some(HWND((v & 0xffff_ffff) as _)), (v >> 32) as u32, WPARAM(0), LPARAM(0)) };
    }
    let ctx = (hwnd.0 as usize & 0xffff_ffff) | (message as usize) << 32;
    let mut handle = HANDLE::default();
    unsafe {
        let _ = NotifyUnicastIpAddressChange(AF_UNSPEC, Some(changed), Some(ctx as *const _), false, &mut handle);
    }
}

pub struct Power {
    pub battery: Option<Battery>,
    /// The user asked Windows to spare the battery.
    pub saver: bool,
}

pub fn power() -> Power {
    let mut s = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut s) }.is_err() {
        return Power { battery: None, saver: false };
    }
    let none = s.BatteryFlag & 128 != 0 || s.BatteryFlag == 255 || s.BatteryLifePercent > 100;
    Power {
        battery: (!none).then_some(Battery { level: s.BatteryLifePercent as f32 / 100.0, charging: s.BatteryFlag & 8 != 0 }),
        saver: s.SystemStatusFlag == 1,
    }
}
