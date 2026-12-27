//! Game controllers that are plugged in or paired, and how long their batteries will last.

use windows::Win32::UI::Input::XboxController::*;

use crate::model::{Charge, Pad};

/// Asking about an empty seat takes Windows a few milliseconds: only when something was plugged or unplugged.
pub fn list() -> Vec<Pad> {
    (0..XUSER_MAX_COUNT).filter_map(pad).collect()
}

fn pad(seat: u32) -> Option<Pad> {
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
    Some(Pad { seat: seat as u8 + 1, charge })
}
