//! Game controllers that are plugged in or paired: their names, how long their batteries will last, and how to send them away.

use oedess_core::pads;
use windows::Win32::Devices::Bluetooth::{BLUETOOTH_FIND_RADIO_PARAMS, BluetoothFindFirstRadio, BluetoothFindRadioClose};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::*;
use windows::Win32::Foundation::{CloseHandle, DEVPROPKEY, HANDLE};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Input::XboxController::*;
use windows::Win32::UI::Input::*;
use windows::core::{PCSTR, w};

use super::{from_wide, wide};
use crate::model::{Charge, Pad};

/// One of them as the system lists its devices.
struct Device {
    vendor: u16,
    product: u16,
    name: String,
    radio: Option<u64>,
    /// Games see it through XInput.
    seated: bool,
}

/// Asking about an empty seat takes Windows a few milliseconds: only when something was plugged or unplugged.
pub fn list() -> Vec<Pad> {
    let mut devices = devices();
    let mut all: Vec<Pad> = Vec::new();
    for seat in 0..XUSER_MAX_COUNT {
        let Some((charge, ids)) = seated(seat) else { continue };
        let same = devices.iter().position(|d| d.seated && Some((d.vendor, d.product)) == ids);
        let device = same.or_else(|| devices.iter().position(|d| d.seated)).map(|i| devices.remove(i));
        // The seat knows the true model, where the device only shows that of its driver.
        let known = ids.and_then(|(v, p)| pads::name(v, p)).map(str::to_owned);
        let (name, radio) = device.map_or((None, None), |d| (Some(d.name).filter(|n| !n.is_empty()), d.radio));
        all.push(Pad { name: known.or(name).unwrap_or_default(), seat: Some(seat as u8 + 1), charge, radio });
    }
    let others = devices.into_iter().filter(|d| !d.seated);
    all.extend(others.map(|d| Pad { name: d.name, seat: None, charge: Charge::Unknown, radio: d.radio }));
    all
}

fn seated(seat: u32) -> Option<(Charge, Option<(u16, u16)>)> {
    let mut c = XINPUT_CAPABILITIES::default();
    if unsafe { XInputGetCapabilities(seat, XINPUT_FLAG(0), &mut c) } != 0 {
        return None;
    }
    let mut b = XINPUT_BATTERY_INFORMATION::default();
    let known = unsafe { XInputGetBatteryInformation(seat, BATTERY_DEVTYPE_GAMEPAD, &mut b) } == 0;
    let charge = match b.BatteryType {
        BATTERY_TYPE_WIRED if known => Charge::Wired,
        BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH if known => Charge::Level(b.BatteryLevel.0.min(3)),
        _ => Charge::Unknown,
    };
    Some((charge, ids(seat)))
}

/// A function of XInput that has a number but no name.
unsafe fn unnamed(number: usize) -> Option<unsafe extern "system" fn() -> isize> {
    unsafe {
        let dll = GetModuleHandleW(w!("xinput1_4.dll")).or_else(|_| LoadLibraryW(w!("xinput1_4.dll"))).ok()?;
        GetProcAddress(dll, PCSTR(number as _))
    }
}

/// Maker and model of the controller on this seat.
fn ids(seat: u32) -> Option<(u16, u16)> {
    #[repr(C)]
    #[derive(Default)]
    struct More {
        known: XINPUT_CAPABILITIES,
        vendor: u16,
        product: u16,
        revision: u16,
        reserved: u32,
    }
    type Ask = unsafe extern "system" fn(u32, u32, u32, *mut More) -> u32;
    unsafe {
        let ask = std::mem::transmute::<unsafe extern "system" fn() -> isize, Ask>(unnamed(108)?);
        let mut m = More::default();
        (ask(1, seat, 0, &mut m) == 0 && m.vendor != 0).then_some((m.vendor, m.product))
    }
}

fn devices() -> Vec<Device> {
    let size = size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut n = 0;
    let mut all = Vec::new();
    unsafe {
        GetRawInputDeviceList(None, &mut n, size);
        all.resize(n as usize + 4, RAWINPUTDEVICELIST::default());
        n = all.len() as u32;
        let n = GetRawInputDeviceList(Some(all.as_mut_ptr()), &mut n, size);
        all.truncate(if n == u32::MAX { 0 } else { n as usize });
    }
    let mut seen: Vec<String> = Vec::new();
    all.iter().filter(|d| d.dwType == RIM_TYPEHID).filter_map(|d| device(d.hDevice, &mut seen)).collect()
}

/// `None` for what is not a controller, or is one that has been met already.
fn device(h: HANDLE, seen: &mut Vec<String>) -> Option<Device> {
    let hid = unsafe {
        let mut i = RID_DEVICE_INFO { cbSize: size_of::<RID_DEVICE_INFO>() as u32, ..Default::default() };
        let mut size = i.cbSize;
        let n = GetRawInputDeviceInfoW(Some(h), RIDI_DEVICEINFO, Some((&raw mut i).cast()), &mut size);
        if n == u32::MAX {
            return None;
        }
        i.Anonymous.hid
    };
    // Generic desktop: joystick, gamepad.
    if hid.usUsagePage != 1 || !matches!(hid.usUsage, 4 | 5) {
        return None;
    }
    let mut path = [0u16; 400];
    let mut size = path.len() as u32;
    if unsafe { GetRawInputDeviceInfoW(Some(h), RIDI_DEVICENAME, Some(path.as_mut_ptr().cast()), &mut size) } == u32::MAX {
        return None;
    }
    let instance = pads::instance(&from_wide(&path))?;
    let (own, id, radio) = maker(&instance).unwrap_or_default();
    let key = if id.is_empty() { instance.clone() } else { id };
    if seen.contains(&key) {
        return None;
    }
    seen.push(key);
    let (vendor, product) = (hid.dwVendorId as u16, hid.dwProductId as u16);
    let name = if pads::vague(&own) { pads::name(vendor, product).map(str::to_owned).unwrap_or_default() } else { own };
    Some(Device { vendor, product, name, radio, seated: instance.to_uppercase().contains("IG_") })
}

fn text(node: u32, key: &DEVPROPKEY) -> Option<String> {
    let mut b = [0u16; 200];
    let (mut kind, mut size) = (DEVPROPTYPE::default(), size_of_val(&b) as u32);
    let r = unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, Some(b.as_mut_ptr().cast()), &mut size, 0) };
    (r == CR_SUCCESS && kind == DEVPROP_TYPE_STRING).then(|| from_wide(&b)).filter(|s| !s.is_empty())
}

/// Games talk to one part of a controller. This climbs to the whole of it: what it calls itself, its name in the system, and
/// its Bluetooth address.
fn maker(instance: &str) -> Option<(String, String, Option<u64>)> {
    let mut node = 0;
    unsafe {
        if CM_Locate_DevNodeW(&mut node, &wide(instance), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS {
            return None;
        }
        for _ in 0..6 {
            let mut up = 0;
            if CM_Get_Parent(&mut up, node, 0) != CR_SUCCESS {
                return None;
            }
            node = up;
            let mut b = [0u16; 220];
            if CM_Get_Device_IDW(node, &mut b, 0) != CR_SUCCESS {
                return None;
            }
            let id = from_wide(&b);
            let radio = pads::address(&id);
            let whole = id.to_uppercase().starts_with("USB\\VID_") && !id.contains("&MI_") && !id.contains("&IG_");
            if radio.is_some() || whole {
                let keys = [&DEVPKEY_Device_FriendlyName, &DEVPKEY_Device_BusReportedDeviceDesc];
                let name = keys.into_iter().filter_map(|k| text(node, k)).find(|n| !pads::vague(n));
                return Some((name.unwrap_or_default(), id, radio));
            }
        }
    }
    None
}

/// Makes it vibrate for a moment: that is how one tells which is which.
pub fn shake(p: &Pad) {
    let Some(seat) = p.seat else { return };
    std::thread::spawn(move || {
        let push = |force| unsafe {
            XInputSetState(seat as u32 - 1, &XINPUT_VIBRATION { wLeftMotorSpeed: force, wRightMotorSpeed: force });
        };
        for _ in 0..2 {
            push(30000);
            std::thread::sleep(std::time::Duration::from_millis(220));
            push(0);
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
    });
}

/// Switches it off, or at least hangs up. Returns whether Windows agreed.
pub fn disconnect(p: &Pad) -> bool {
    type Off = unsafe extern "system" fn(u32) -> u32;
    unsafe {
        if let Some(address) = p.radio {
            let (mut radio, mut done) = (HANDLE::default(), false);
            let how = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
            if let Ok(f) = BluetoothFindFirstRadio(&how, &mut radio) {
                // IOCTL_BTH_DISCONNECT_DEVICE
                done = DeviceIoControl(radio, 0x41000c, Some((&raw const address).cast()), 8, None, 0, None, None).is_ok();
                let _ = CloseHandle(radio);
                let _ = BluetoothFindRadioClose(f);
            }
            if done {
                return true;
            }
        }
        match (p.seat, unnamed(103)) {
            (Some(seat), Some(f)) => std::mem::transmute::<unsafe extern "system" fn() -> isize, Off>(f)(seat as u32 - 1) == 0,
            _ => false,
        }
    }
}
