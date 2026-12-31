//! Phones at the end of a cable: what they are called, their battery and their room, as they tell Windows themselves.

use std::sync::mpsc::{Receiver, channel};

use oedess_core::phone::{self, Kind};
use windows::Win32::Devices::PortableDevices::*;
use windows::Win32::Foundation::{GENERIC_READ, HWND, LPARAM, PROPERTYKEY, WPARAM};
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::{HKEY, HKEY_CLASSES_ROOT, KEY_READ, RegCloseKey, RegOpenKeyExW};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL};
use windows::core::{GUID, PCWSTR, PWSTR, Result, w};

use super::wide;
use crate::model::Phone;

/// What `oedess --run` is told to open: this and the name of a phone, then nothing or `PHOTOS`.
pub const SCHEME: &str = "phone:";
pub const PHOTOS: &str = "photos";

/// Whether Phone Link is there to be opened.
pub fn has_link() -> bool {
    let mut key = HKEY::default();
    unsafe {
        let there = RegOpenKeyExW(HKEY_CLASSES_ROOT, w!("ms-phone"), None, KEY_READ, &mut key).is_ok();
        if there {
            let _ = RegCloseKey(key);
        }
        there
    }
}

/// Shows it in the Explorer. Its place there comes from an extension of the shell: only called in a process that ends right after.
pub fn open(id: &str, photos: bool) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let place = find(id, photos)?;
        let list = SHGetIDListFromObject(&place)?;
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_IDLIST | SEE_MASK_NOASYNC,
            lpIDList: list.cast(),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        let done = ShellExecuteExW(&mut i);
        CoTaskMemFree(Some(list.cast()));
        done
    }
}

/// The phone itself, or the folder cameras write to, wherever it keeps its files. Without one, the phone.
unsafe fn find(id: &str, photos: bool) -> Result<IShellItem> {
    unsafe {
        // Under This PC.
        let path = wide(format!("::{{20D04FE0-3AEA-1069-A2D8-08002B30309D}}\\{id}"));
        let whole: IShellItem = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None)?;
        if !photos {
            return Ok(whole);
        }
        let camera = |i: &IShellItem| i.GetDisplayName(SIGDN_NORMALDISPLAY).is_ok_and(|n| taken(n).eq_ignore_ascii_case("DCIM"));
        let found = inside(&whole).iter().flat_map(|storage| inside(storage)).find(camera);
        Ok(found.unwrap_or(whole))
    }
}

unsafe fn inside(of: &IShellItem) -> Vec<IShellItem> {
    unsafe {
        let Ok(e) = of.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return Vec::new() };
        let mut all = Vec::new();
        loop {
            let mut one = [None];
            if e.Next(&mut one, None).is_err() {
                return all;
            }
            let [Some(i)] = one else { return all };
            all.push(i);
        }
    }
}

/// Asks away from the interface: a phone that sleeps takes its time. `message` is posted to `window` once it has answered.
pub fn ask(window: HWND, message: u32) -> Receiver<Vec<Phone>> {
    let (tx, rx) = channel();
    let window = window.0 as isize;
    std::thread::spawn(move || {
        let _ = tx.send(list());
        let _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
    });
    rx
}

fn list() -> Vec<Phone> {
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return Vec::new();
        }
        let all = ids().unwrap_or_default().into_iter().filter_map(|id| read(&id)).collect();
        CoUninitialize();
        all
    }
}

fn ids() -> Result<Vec<String>> {
    unsafe {
        let m: IPortableDeviceManager = CoCreateInstance(&PortableDeviceManager, None, CLSCTX_INPROC_SERVER)?;
        let mut n = 0;
        m.GetDevices(std::ptr::null_mut(), &mut n)?;
        let mut all = vec![PWSTR::null(); n as usize];
        if n > 0 {
            m.GetDevices(all.as_mut_ptr(), &mut n)?;
        }
        Ok(all.into_iter().take(n as usize).filter(|p| !p.is_null()).map(taken).filter(|id| !phone::is_drive(id)).collect())
    }
}

/// Text that was given to us, and has to be given back.
fn taken(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        s
    }
}

fn read(id: &str) -> Option<Phone> {
    unsafe {
        let who: IPortableDeviceValues = CoCreateInstance(&PortableDeviceValues, None, CLSCTX_INPROC_SERVER).ok()?;
        // To look, not to touch: others can use it at the same time.
        who.SetUnsignedIntegerValue(&WPD_CLIENT_DESIRED_ACCESS, GENERIC_READ.0).ok()?;
        let device: IPortableDevice = CoCreateInstance(&PortableDeviceFTM, None, CLSCTX_INPROC_SERVER).ok()?;
        device.Open(PCWSTR(wide(id).as_ptr()), &who).ok()?;
        let phone = known(id, &device);
        let _ = device.Close();
        phone
    }
}

unsafe fn known(id: &str, device: &IPortableDevice) -> Option<Phone> {
    unsafe {
        let content = device.Content().ok()?;
        let properties = content.Properties().ok()?;
        let of = |object: PCWSTR| properties.GetValues(object, None).ok();
        let v = of(WPD_DEVICE_OBJECT_ID)?;
        let text = |v: &IPortableDeviceValues, k: &PROPERTYKEY| v.GetStringValue(k).ok().map(taken).unwrap_or_default();
        let (maker, model, own) = (text(&v, &WPD_DEVICE_MANUFACTURER), text(&v, &WPD_DEVICE_MODEL), text(&v, &WPD_DEVICE_FRIENDLY_NAME));
        let kind = v.GetUnsignedIntegerValue(&WPD_DEVICE_TYPE).unwrap_or(0);
        if phone::kind(kind, &maker, &model) != Kind::Phone {
            return None;
        }
        let battery = v.GetUnsignedIntegerValue(&WPD_DEVICE_POWER_LEVEL).ok().filter(|l| (1..=100).contains(l)).map(|l| l as u8);
        let mut room = (0, 0);
        for object in children(&content, WPD_DEVICE_OBJECT_ID) {
            let Some(s) = of(PCWSTR(wide(&object).as_ptr())) else { continue };
            if s.GetGuidValue(&WPD_FUNCTIONAL_OBJECT_CATEGORY).unwrap_or(GUID::zeroed()) != WPD_FUNCTIONAL_CATEGORY_STORAGE {
                continue;
            }
            let number = |k| s.GetUnsignedLargeIntegerValue(k).unwrap_or(0);
            let (whole, free) = (number(&WPD_STORAGE_CAPACITY), number(&WPD_STORAGE_FREE_SPACE_IN_BYTES));
            room = (room.0 + whole.saturating_sub(free), room.1 + whole);
        }
        let (name, charging) = (phone::name(&own, &maker, &model), phone::charges(battery, None));
        Some(Phone { id: id.to_owned(), name, battery, charging, room: (room.1 > 0).then_some(room) })
    }
}

unsafe fn children(content: &IPortableDeviceContent, of: PCWSTR) -> Vec<String> {
    unsafe {
        let Ok(e) = content.EnumObjects(0, of, None) else { return Vec::new() };
        let (mut some, mut n) = ([PWSTR::null(); 16], 0);
        let _ = e.Next(&mut some, &mut n);
        some.into_iter().take(n as usize).filter(|p| !p.is_null()).map(taken).collect()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "needs a phone at the end of a cable"]
    fn a_phone_tells_its_name() {
        let t = std::time::Instant::now();
        let all = super::list();
        println!("{} phones in {:?}", all.len(), t.elapsed());
        all.iter().for_each(|p| println!("{:?} battery {:?} room {:?} id of {} letters", p.name, p.battery, p.room, p.id.len()));
        assert!(!all.is_empty());
        unsafe {
            let _ = super::CoInitializeEx(None, super::COINIT_APARTMENTTHREADED);
            for photos in [false, true] {
                let place = super::find(&all[0].id, photos).unwrap();
                println!("opens {:?}", place.GetDisplayName(super::SIGDN_NORMALDISPLAY).map(super::taken));
            }
        }
    }
}
