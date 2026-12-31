//! Do not disturb. Windows has a switch for it and no documented way to press it: this is the object its own settings use. Whatever does
//! not answer as expected is taken for a Windows that no longer has it.

use std::ffi::c_void;

use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR, PWSTR};
use windows_core::interface;

use super::wide;

const SETTINGS: GUID = GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf);
const PROFILES: &str = "Microsoft.QuietHoursProfile.";
const OFF: &str = "Microsoft.QuietHoursProfile.Unrestricted";
/// What the switch of Windows 11 turns on: those that one has let through, and nobody else.
const ON: &str = "Microsoft.QuietHoursProfile.PriorityOnly";

/// Only its first two entries.
#[interface("6bff4732-81ec-4ffb-ae67-b6c1bc29631f")]
unsafe trait IQuietHoursSettings: IUnknown {
    unsafe fn profile(&self, name: *mut PWSTR) -> HRESULT;
    unsafe fn set_profile(&self, name: PCWSTR) -> HRESULT;
}

fn settings() -> Option<IQuietHoursSettings> {
    unsafe { CoCreateInstance(&SETTINGS, None::<&IUnknown>, CLSCTX_LOCAL_SERVER) }.ok()
}

/// `None`: this Windows does not say.
pub fn state() -> Option<bool> {
    let mut name = PWSTR::null();
    unsafe {
        settings()?.profile(&mut name).ok().ok()?;
        let said = (!name.is_null()).then(|| name.to_string().ok()).flatten();
        CoTaskMemFree(Some(name.0 as *const c_void));
        said.filter(|n| n.starts_with(PROFILES)).map(|n| n != OFF)
    }
}

/// Returns whether Windows did it.
pub fn set(on: bool) -> bool {
    let name = wide(if on { ON } else { OFF });
    // Never a word to an object that is not the one we know.
    state().is_some() && settings().is_some_and(|s| unsafe { s.set_profile(PCWSTR(name.as_ptr())) }.is_ok()) && state() == Some(on)
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    /// On a real desktop only: `cargo test quiet -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn windows_says_whether_it_is_quiet() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        println!("do not disturb: {:?}", super::state());
    }
}
