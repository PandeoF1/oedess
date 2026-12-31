//! What is paired over Bluetooth: names, batteries, and a way to call what makes a sound, or to let it go.

use windows::Win32::Devices::Bluetooth::{BLUETOOTH_FIND_RADIO_PARAMS, BluetoothFindFirstRadio, BluetoothFindRadioClose};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::*;
use windows::Win32::Foundation::{CloseHandle, DEVPROPKEY, HANDLE, PROPERTYKEY};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR, Result, w};
use windows_core::interface;

use super::{from_wide, wide};
use crate::model::{Device, DeviceKind};

const STATE: GUID = GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29);
const CONNECTED: DEVPROPKEY = DEVPROPKEY { fmtid: STATE, pid: 15 };
const PAIRED: DEVPROPKEY = DEVPROPKEY { fmtid: STATE, pid: 17 };
/// What it is, as it says itself. Only the older of the two kinds of Bluetooth has it.
const CLASS: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x2bd67d8b_8beb_48d5_87e0_6cda3428040a), pid: 10 };
const LEVEL: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5), pid: 2 };

/// The whole that a part belongs to: a headset is one thing for us, and half a dozen for Windows.
const WHOLE: GUID = GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c);

/// Sound over Bluetooth, for its driver: 0 calls the device, 1 lets it go.
const SOUND: GUID = GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d);

#[repr(C)]
struct Property {
    set: GUID,
    id: u32,
    flags: u32,
}

#[interface("28f54685-06fd-11d2-b27a-00a0c9223196")]
unsafe trait IKsControl: IUnknown {
    unsafe fn property(&self, p: *const Property, size: u32, data: *mut u8, room: u32, got: *mut u32) -> HRESULT;
}

/// Every device that Windows knows from this source, there or not.
fn ids(from: PCWSTR) -> Vec<String> {
    let mut n = 0;
    let mut all = Vec::new();
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut n, from, CM_GETIDLIST_FILTER_ENUMERATOR) == CR_SUCCESS {
            all.resize(n as usize + 1, 0u16);
            if CM_Get_Device_ID_ListW(from, &mut all, CM_GETIDLIST_FILTER_ENUMERATOR) != CR_SUCCESS {
                all.clear();
            }
        }
    }
    all.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

fn node(id: &str) -> Option<u32> {
    let mut node = 0;
    (unsafe { CM_Locate_DevNodeW(&mut node, &wide(id), CM_LOCATE_DEVNODE_PHANTOM) } == CR_SUCCESS).then_some(node)
}

fn bytes(node: u32, key: &DEVPROPKEY) -> Option<([u8; 400], usize)> {
    let mut b = [0u8; 400];
    let (mut kind, mut size) = (DEVPROPTYPE::default(), b.len() as u32);
    let r = unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, Some(b.as_mut_ptr()), &mut size, 0) };
    (r == CR_SUCCESS).then_some((b, size as usize))
}

fn text(node: u32, key: &DEVPROPKEY) -> Option<String> {
    let (b, n) = bytes(node, key)?;
    let units: Vec<u16> = b[..n].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Some(from_wide(&units)).filter(|s| !s.trim().is_empty())
}

fn flag(node: u32, key: &DEVPROPKEY) -> Option<bool> {
    bytes(node, key).filter(|b| b.1 == 1).map(|b| b.0[0] != 0)
}

fn guid(node: u32, key: &DEVPROPKEY) -> Option<GUID> {
    let (b, _) = bytes(node, key).filter(|b| b.1 == 16)?;
    Some(GUID::from_u128(u128::from_be_bytes([
        b[3], b[2], b[1], b[0], b[5], b[4], b[7], b[6], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15],
    ])))
}

/// Of what is paired. The battery of a headset is told by one of its parts.
pub fn list() -> Vec<Device> {
    let whole = DEVPROPKEY { fmtid: WHOLE, pid: 2 };
    let mut all: Vec<(GUID, Device)> = Vec::new();
    let mut levels: Vec<(GUID, u8)> = Vec::new();
    for id in ids(w!("BTHENUM")).into_iter().chain(ids(w!("BTHLE"))) {
        let Some(n) = node(&id) else { continue };
        let Some(own) = guid(n, &whole) else { continue };
        let level = bytes(n, &LEVEL).filter(|b| b.1 == 1 && b.0[0] <= 100).map(|b| b.0[0]);
        levels.extend(level.map(|l| (own, l)));
        if !id.to_uppercase().contains("\\DEV_") || flag(n, &PAIRED) == Some(false) {
            continue;
        }
        let Some(name) = text(n, &DEVPKEY_Device_FriendlyName) else { continue };
        // Those of the newer kind do not say: a controller, a mouse or a keyboard, which is mostly in their name.
        let class = bytes(n, &CLASS).filter(|b| b.1 == 4).map(|b| u32::from_le_bytes([b.0[0], b.0[1], b.0[2], b.0[3]]));
        let on = flag(n, &CONNECTED).unwrap_or(false);
        let kind = class.map_or_else(|| named(&name), kind_of);
        let one = Device {
            id: format!("{own:?}"),
            radio: oedess_core::pads::address(&id).filter(|_| class.is_some()),
            name,
            kind,
            on,
            level: None,
            waits: false,
        };
        // Some speak both kinds of Bluetooth.
        match all.iter_mut().find(|o| o.0 == own) {
            Some((_, o)) => (o.on, o.radio) = (o.on || one.on, o.radio.or(one.radio)),
            None => all.push((own, one)),
        }
    }
    for (own, d) in &mut all {
        // Of one that has left, it is what it was then.
        d.level = levels.iter().filter(|l| l.0 == *own && d.on).map(|l| l.1).min();
    }
    let mut all: Vec<Device> = all.into_iter().map(|d| d.1).collect();
    all.sort_by_key(|d| (!d.on, !d.kind.sounds(), d.name.to_lowercase()));
    all
}

/// Its class, as the Bluetooth standard numbers them.
fn kind_of(class: u32) -> DeviceKind {
    let minor = class >> 2 & 0x3f;
    match class >> 8 & 0x1f {
        2 => DeviceKind::Phone,
        4 if matches!(minor, 5 | 7 | 10) => DeviceKind::Speaker,
        4 => DeviceKind::Headphones,
        5 if minor & 0xf == 1 || minor & 0xf == 2 => DeviceKind::Pad,
        5 if minor & 0x10 != 0 => DeviceKind::Keyboard,
        5 if minor & 0x20 != 0 => DeviceKind::Mouse,
        _ => DeviceKind::Other,
    }
}

fn named(name: &str) -> DeviceKind {
    let n = oedess_core::search::fold(name);
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    match () {
        _ if has(&["controller", "gamepad", "manette", "dualsense", "dualshock"]) => DeviceKind::Pad,
        _ if has(&["keyboard", "clavier", "keys"]) => DeviceKind::Keyboard,
        _ if has(&["mouse", "souris", "mx master", "mx anywhere"]) => DeviceKind::Mouse,
        _ if has(&["buds", "airpods", "headphones", "headset", "casque"]) => DeviceKind::Headphones,
        _ => DeviceKind::Other,
    }
}

/// Calls a device, or lets it go. Returns whether there was somebody to ask: what comes of it shows in the next list.
pub fn link(d: &Device, on: bool) -> bool {
    let asked = sound(&d.id, on).unwrap_or(0) > 0;
    asked || !on && hang_up(d.radio)
}

/// Through the driver of its sound, which is how the settings of Windows do it.
fn sound(whole: &str, on: bool) -> Result<u32> {
    let mut asked = 0;
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let ends = devices.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATEMASK_ALL))?;
        for i in 0..ends.GetCount()? {
            let Ok(end) = ends.Item(i) else { continue };
            let own = end.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&PROPERTYKEY { fmtid: WHOLE, pid: 2 }));
            let own = own.ok().and_then(|v| {
                let v = &v.Anonymous.Anonymous;
                // VT_CLSID
                (v.vt.0 == 72 && !v.Anonymous.puuid.is_null()).then(|| format!("{:?}", *v.Anonymous.puuid))
            });
            if own.as_deref() != Some(whole) {
                continue;
            }
            let part = || -> Result<IKsControl> {
                let to = end.Activate::<IDeviceTopology>(CLSCTX_ALL, None)?.GetConnector(0)?.GetDeviceIdConnectedTo()?;
                let filter = devices.GetDevice(to);
                CoTaskMemFree(Some(to.0 as _));
                filter?.Activate(CLSCTX_ALL, None)
            };
            let Ok(control) = part() else { continue };
            // KSPROPERTY_TYPE_GET
            let p = Property { set: SOUND, id: !on as u32, flags: 1 };
            let mut got = 0;
            asked += control.property(&p, size_of::<Property>() as u32, std::ptr::null_mut(), 0, &mut got).is_ok() as u32;
        }
    }
    Ok(asked)
}

/// Whatever else it is. It may well call again by itself, as keyboards do as soon as one types.
pub fn hang_up(address: Option<u64>) -> bool {
    let Some(address) = address else { return false };
    let (mut radio, mut done) = (HANDLE::default(), false);
    let how = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
    unsafe {
        if let Ok(f) = BluetoothFindFirstRadio(&how, &mut radio) {
            // IOCTL_BTH_DISCONNECT_DEVICE
            done = DeviceIoControl(radio, 0x41000c, Some((&raw const address).cast()), 8, None, 0, None, None).is_ok();
            let _ = CloseHandle(radio);
            let _ = BluetoothFindRadioClose(f);
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_says_what_it_is() {
        assert_eq!(kind_of(0x240418), DeviceKind::Headphones);
        assert_eq!(kind_of(0x240404), DeviceKind::Headphones);
        assert_eq!(kind_of(0x240414), DeviceKind::Speaker);
        assert_eq!(kind_of(0x5a020c), DeviceKind::Phone);
        assert_eq!(kind_of(0x002540), DeviceKind::Keyboard);
        assert_eq!(kind_of(0x002580), DeviceKind::Mouse);
        assert_eq!(kind_of(0x002508), DeviceKind::Pad);
        assert_eq!(kind_of(0), DeviceKind::Other);
        assert_eq!(
            [named("Xbox Wireless Controller"), named("MX Keys"), named("Thing")],
            [DeviceKind::Pad, DeviceKind::Keyboard, DeviceKind::Other]
        );
    }

    /// `cargo test bluetooth -- --ignored --nocapture`. Says nothing of whose they are.
    #[test]
    #[ignore]
    fn what_is_paired_here() {
        let from = std::time::Instant::now();
        let all = list();
        println!("{} in {:?}", all.len(), from.elapsed());
        for d in all {
            println!("{:?}, on: {}, battery: {:?}, address: {}", d.kind, d.on, d.level, d.radio.is_some());
        }
    }
}
