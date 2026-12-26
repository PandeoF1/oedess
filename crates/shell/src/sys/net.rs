//! Network and battery status.

use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, AF_UNSPEC, SOCKADDR, SOCKADDR_IN};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::model::{Battery, Link};

/// The adapter that leads somewhere: up, with a gateway, lowest metric.
fn best<T>(f: impl Fn(&IP_ADAPTER_ADDRESSES_LH) -> T) -> Option<T> {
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
            let (mut found, mut metric) = (None, u32::MAX);
            let mut p = first.cast_const();
            while let Some(a) = p.as_ref() {
                if a.OperStatus == IfOperStatusUp && !a.FirstGatewayAddress.is_null() && a.Ipv4Metric < metric {
                    metric = a.Ipv4Metric;
                    found = Some(f(a));
                }
                p = a.Next;
            }
            return found;
        }
        None
    }
}

pub fn link() -> Link {
    match best(|a| a.IfType == IF_TYPE_IEEE80211) {
        None => Link::Offline,
        Some(false) => Link::Ethernet,
        Some(true) => Link::Wifi(super::helper::profile().and_then(|p| p.1).map_or(3, |bars| bars.div_ceil(2).clamp(1, 3))),
    }
}

pub struct Details {
    pub adapter: String,
    pub address: String,
    /// Bytes since the adapter came up.
    pub received: u64,
    pub sent: u64,
}

pub fn details() -> Option<Details> {
    best(|a| unsafe {
        let mut address = String::new();
        let mut u = a.FirstUnicastAddress.cast_const();
        while let Some(x) = u.as_ref() {
            // The first IPv4 address: that is the one people get asked for.
            if let Some(s) = x.Address.lpSockaddr.as_ref().filter(|s| s.sa_family == AF_INET && address.is_empty()) {
                let v4 = &*(s as *const SOCKADDR).cast::<SOCKADDR_IN>();
                address = std::net::Ipv4Addr::from(v4.sin_addr.S_un.S_addr.to_ne_bytes()).to_string();
            }
            u = x.Next;
        }
        let mut row = MIB_IF_ROW2 { InterfaceLuid: a.Luid, ..Default::default() };
        let counted = GetIfEntry2(&mut row).is_ok();
        let (received, sent) = if counted { (row.InOctets, row.OutOctets) } else { (0, 0) };
        Details { adapter: a.Description.to_string().unwrap_or_default(), address, received, sent }
    })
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
        battery: (!none).then_some(Battery {
            level: s.BatteryLifePercent as f32 / 100.0,
            charging: s.BatteryFlag & 8 != 0,
            plugged: s.ACLineStatus == 1,
            left: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime / 60),
            saver: s.SystemStatusFlag == 1,
        }),
        saver: s.SystemStatusFlag == 1,
    }
}
