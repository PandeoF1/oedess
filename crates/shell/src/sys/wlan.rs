//! Wi-Fi networks in range. The library is loaded by hand: it does not exist on every edition of Windows.

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, HANDLE, HMODULE};
use windows::Win32::NetworkManagement::WiFi::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{GUID, HSTRING, s, w};

use super::from_wide;
use crate::model::Network;

type Void = core::ffi::c_void;
type Open = unsafe extern "system" fn(u32, *const Void, *mut u32, *mut HANDLE) -> u32;
type Close = unsafe extern "system" fn(HANDLE, *const Void) -> u32;
type Enum = unsafe extern "system" fn(HANDLE, *const Void, *mut *mut WLAN_INTERFACE_INFO_LIST) -> u32;
type Scan = unsafe extern "system" fn(HANDLE, *const GUID, *const Void, *const Void, *const Void) -> u32;
type List = unsafe extern "system" fn(HANDLE, *const GUID, u32, *const Void, *mut *mut WLAN_AVAILABLE_NETWORK_LIST) -> u32;
type Connect = unsafe extern "system" fn(HANDLE, *const GUID, *const WLAN_CONNECTION_PARAMETERS, *const Void) -> u32;
type Free = unsafe extern "system" fn(*const Void);

pub struct Wlan {
    dll: HMODULE,
    handle: HANDLE,
    interface: GUID,
}

pub enum Listing {
    Networks(Vec<Network>),
    /// Since Windows 11 24H2, the names of the networks around count as a location.
    Denied,
}

impl Wlan {
    /// `None` without a Wi-Fi adapter.
    pub fn open() -> Option<Self> {
        unsafe {
            let dll = LoadLibraryExW(w!("wlanapi.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let open: Open = std::mem::transmute(GetProcAddress(dll, s!("WlanOpenHandle"))?);
            let list: Enum = std::mem::transmute(GetProcAddress(dll, s!("WlanEnumInterfaces"))?);
            let (mut version, mut handle) = (0, HANDLE::default());
            if open(2, std::ptr::null(), &mut version, &mut handle) != 0 {
                return None;
            }
            let mut me = Self { dll, handle, interface: GUID::zeroed() };
            let mut l = std::ptr::null_mut();
            if list(handle, std::ptr::null(), &mut l) != 0 || l.is_null() {
                return None;
            }
            let found = ((*l).dwNumberOfItems > 0).then(|| (*l).InterfaceInfo[0].InterfaceGuid);
            me.free(l.cast());
            me.interface = found?;
            Some(me)
        }
    }

    unsafe fn free(&self, p: *const Void) {
        unsafe {
            if let Some(f) = GetProcAddress(self.dll, s!("WlanFreeMemory")) {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, Free>(f)(p);
            }
        }
    }

    /// Asks the adapter to look around. The answer shows up in [`Wlan::list`] a few seconds later.
    pub fn scan(&self) {
        unsafe {
            if let Some(f) = GetProcAddress(self.dll, s!("WlanScan")) {
                let null = std::ptr::null();
                std::mem::transmute::<unsafe extern "system" fn() -> isize, Scan>(f)(self.handle, &self.interface, null, null, null);
            }
        }
    }

    pub fn list(&self) -> Listing {
        unsafe {
            let Some(f) = GetProcAddress(self.dll, s!("WlanGetAvailableNetworkList")) else { return Listing::Networks(Vec::new()) };
            let f: List = std::mem::transmute(f);
            let mut l = std::ptr::null_mut();
            let r = f(self.handle, &self.interface, 0, std::ptr::null(), &mut l);
            if r == ERROR_ACCESS_DENIED.0 {
                return Listing::Denied;
            }
            if r != 0 || l.is_null() {
                return Listing::Networks(Vec::new());
            }
            let items = std::slice::from_raw_parts((*l).Network.as_ptr(), (*l).dwNumberOfItems as usize);
            let mut out: Vec<Network> = Vec::new();
            for n in items {
                let raw = &n.dot11Ssid.ucSSID[..(n.dot11Ssid.uSSIDLength as usize).min(32)];
                let name = String::from_utf8_lossy(raw).into_owned();
                if name.trim().is_empty() {
                    continue;
                }
                let new = Network {
                    bars: bars(n.wlanSignalQuality),
                    secured: n.bSecurityEnabled.as_bool(),
                    connected: n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                    known: !from_wide(&n.strProfileName).is_empty(),
                    name,
                };
                // One line per name: the same network often appears once per band and once per saved profile.
                match out.iter_mut().find(|o| o.name == new.name) {
                    Some(o) => (o.connected, o.known, o.bars) = (o.connected | new.connected, o.known | new.known, o.bars.max(new.bars)),
                    None => out.push(new),
                }
            }
            self.free(l.cast());
            out.sort_by_key(|n| (!n.connected, !n.known, std::cmp::Reverse(n.bars)));
            Listing::Networks(out)
        }
    }

    /// Joins a network through the profile Windows keeps under its name.
    pub fn connect(&self, name: &str) {
        unsafe {
            let Some(f) = GetProcAddress(self.dll, s!("WlanConnect")) else { return };
            let f: Connect = std::mem::transmute(f);
            let profile = HSTRING::from(name);
            let p = WLAN_CONNECTION_PARAMETERS {
                wlanConnectionMode: wlan_connection_mode_profile,
                strProfile: windows::core::PCWSTR(profile.as_ptr()),
                dot11BssType: dot11_BSS_type_any,
                ..Default::default()
            };
            f(self.handle, &self.interface, &p, std::ptr::null());
        }
    }
}

impl Drop for Wlan {
    fn drop(&mut self) {
        unsafe {
            if let Some(f) = GetProcAddress(self.dll, s!("WlanCloseHandle")) {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, Close>(f)(self.handle, std::ptr::null());
            }
        }
    }
}

fn bars(quality: u32) -> u8 {
    match quality {
        66.. => 3,
        33.. => 2,
        _ => 1,
    }
}
