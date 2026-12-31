//! Telling phones from the other things that keep files at the end of a cable.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Phone,
    Other,
}

/// Memory sticks and card readers are listed along with phones, and are disks already.
pub fn is_drive(id: &str) -> bool {
    id.to_ascii_lowercase().contains("wpdbusenum")
}

/// `kind` is what the device says of itself: 0 nothing in particular, 1 a camera, 2 a player, 3 a phone, 4 a video camera, 5 an
/// organiser, 6 a voice recorder. Android answers anything but the truth, and an iPhone is a camera.
pub fn kind(kind: u32, maker: &str, model: &str) -> Kind {
    let apple = maker.to_lowercase().contains("apple") || model.starts_with("iP");
    match kind {
        0 | 2 | 3 => Kind::Phone,
        1 if apple => Kind::Phone,
        _ => Kind::Other,
    }
}

/// The name its owner gave it, or its model. One that is only a number, `SM-S928B`, says more with its maker in front.
pub fn name(own: &str, maker: &str, model: &str) -> String {
    let (own, maker, model) = (own.trim(), maker.trim(), model.trim());
    match (own, maker, model) {
        ("", _, "") => maker.to_owned(),
        ("", "", _) => model.to_owned(),
        ("", ..) if model.contains(' ') => model.to_owned(),
        ("", ..) => format!("{maker} {model}"),
        _ => own.to_owned(),
    }
}

/// Whether it takes in more than it uses. Phones answer that they run on their battery whatever the cable gives them: what they are
/// asked is their level, out of a hundred. `before`: the level at the last look, and what was thought then.
pub fn charges(level: Option<u8>, before: Option<(Option<u8>, bool)>) -> bool {
    match (level, before) {
        (Some(100), _) => false,
        (Some(now), Some((Some(then), _))) if now != then => now > then,
        (Some(_), Some((Some(_), thought))) => thought,
        // At the end of a cable, until proven otherwise.
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stick_is_no_phone() {
        assert!(is_drive(r"\\?\swd#wpdbusenum#_??_usbstor#disk&ven_kingston#{6ac27878-a6fa-4155-ba85-f98f491d4f33}"));
        assert!(!is_drive(r"\\?\usb#vid_18d1&pid_4ee1#1234#{6ac27878-a6fa-4155-ba85-f98f491d4f33}"));
    }

    #[test]
    fn a_cable_charges_until_the_level_falls() {
        assert!(charges(Some(51), None) && charges(None, None) && !charges(Some(100), None));
        assert!(charges(Some(52), Some((Some(51), false))) && !charges(Some(50), Some((Some(51), true))));
        // The same level says nothing new.
        assert!(charges(Some(51), Some((Some(51), true))) && !charges(Some(51), Some((Some(51), false))));
        assert!(!charges(Some(100), Some((Some(99), true))));
    }

    #[test]
    fn an_iphone_is_not_a_camera_after_all() {
        assert_eq!(kind(1, "Apple Inc.", "Apple iPhone"), Kind::Phone);
        assert_eq!(kind(1, "Canon", "EOS R6"), Kind::Other);
        assert_eq!((kind(0, "Google", "Pixel 9"), kind(2, "samsung", "SM-S928B")), (Kind::Phone, Kind::Phone));
    }

    #[test]
    fn the_name_of_its_owner_comes_first() {
        assert_eq!(name("My phone", "Google", "Pixel 9"), "My phone");
        assert_eq!(name("", "Google", "Pixel 9"), "Pixel 9");
        assert_eq!(name("", "samsung", "SM-S928B"), "samsung SM-S928B");
        assert_eq!(name(" ", "Nothing", "Nothing Phone (2)"), "Nothing Phone (2)");
        assert_eq!((name("", "Google", ""), name("", "", "Pixel")), ("Google".into(), "Pixel".into()));
    }
}
