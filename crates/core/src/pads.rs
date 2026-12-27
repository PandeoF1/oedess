//! Names of game controllers. What they say of themselves is often no more than "Controller".

/// The usual name of a model, from the numbers its maker gave it.
pub fn name(vendor: u16, product: u16) -> Option<&'static str> {
    Some(match (vendor, product) {
        (0x045e, 0x028e | 0x028f | 0x0719 | 0x0291 | 0x02a1) => "Xbox 360",
        (0x045e, 0x02d1 | 0x02dd | 0x0b0a) => "Xbox One",
        (0x045e, 0x02e0 | 0x02ea | 0x02fd | 0x0b20) => "Xbox One S",
        (0x045e, 0x02e3 | 0x0b00 | 0x0b05 | 0x0b22) => "Xbox Elite",
        (0x045e, 0x0b12 | 0x0b13) => "Xbox Series X|S",
        (0x054c, 0x0268) => "DualShock 3",
        (0x054c, 0x05c4 | 0x09cc | 0x0ba0) => "DualShock 4",
        (0x054c, 0x0ce6) => "DualSense",
        (0x054c, 0x0df2) => "DualSense Edge",
        (0x057e, 0x2006) => "Joy-Con (L)",
        (0x057e, 0x2007) => "Joy-Con (R)",
        (0x057e, 0x2009) => "Switch Pro Controller",
        (0x057e, 0x2069) => "Switch 2 Pro Controller",
        (0x28de, 0x1102 | 0x1142) => "Steam Controller",
        (0x18d1, 0x9400) => "Stadia Controller",
        _ => return None,
    })
}

/// Whether what a controller calls itself says nothing: its driver speaks, not its maker.
pub fn vague(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    let words = ["hid", "xinput", "usb input", "usb composite", "bluetooth low energy", "périphérique", "device"];
    n.is_empty() || n == "controller" || n == "wireless controller" || n == "gamepad" || words.iter().any(|w| n.contains(w))
}

/// The Bluetooth address in the name Windows gives a device: `BTHENUM\\DEV_AABBCCDDEEFF\\...`.
pub fn address(instance: &str) -> Option<u64> {
    let up = instance.to_ascii_uppercase();
    if !up.starts_with("BTHENUM\\DEV_") && !up.starts_with("BTHLE\\DEV_") {
        return None;
    }
    u64::from_str_radix(up.split_once("DEV_")?.1.get(..12)?, 16).ok()
}

/// The device behind an interface: `\\\\?\\HID#VID_045E&PID_02FF&IG_00#7&1a&0&0000#{...}` becomes `HID\\VID_045E&PID_02FF&IG_00\\7&1a&0&0000`.
pub fn instance(path: &str) -> Option<String> {
    let p = path.strip_prefix("\\\\?\\")?;
    Some(p.rsplit_once('#').filter(|(_, g)| g.starts_with('{')).map_or(p, |x| x.0).replace('#', "\\"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_are_found_behind_their_interfaces() {
        let p = r"\\?\HID#VID_045E&PID_02FF&IG_00#7&1a&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(instance(p).as_deref(), Some(r"HID\VID_045E&PID_02FF&IG_00\7&1a&0&0000"));
        assert_eq!(address(r"BTHENUM\DEV_A0B1C2D3E4F5\8&1"), Some(0xa0b1_c2d3_e4f5));
        assert_eq!(address(r"BTHLE\Dev_a0b1c2d3e4f5\8&1"), Some(0xa0b1_c2d3_e4f5));
        assert_eq!(address(r"USB\VID_045E&PID_0B12\3"), None);
    }

    #[test]
    fn names_that_say_nothing_are_known() {
        assert!(vague("Controller") && vague("HID-compliant game controller") && vague(""));
        assert!(!vague("Xbox Wireless Controller") && !vague("8BitDo Ultimate"));
        assert_eq!(name(0x054c, 0x0ce6), Some("DualSense"));
    }
}
