//! The glass theme of `extras/steaminrust`, for the client of Steam of the same name: its colors, and how it is chosen in the settings of
//! that client.

use crate::color::Color;

/// Our theme, for SteamInRust.
pub const ID: &str = "oedess-glass";
const THEME: &str = include_str!("../../../extras/steaminrust/theme.toml");
const LIGHT: &str = include_str!("../../../extras/steaminrust/light.toml");
/// What stands for the accent of the user in both.
const ACCENT: &str = "#3D8BFF";
const ON_ACCENT: &str = "on_accent = \"#FFFFFF\"";
/// First line of our copy: what was chosen before us.
const BEFORE: &str = "# before: ";

/// Where the settings start, in the file where the client keeps them, and where its first start is told.
const CHOSEN: &str = r#""prefs": "(skin:(id:\""#;
const STARTED: &str = "client_look_started:true";

fn css(c: Color) -> String {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", b(c.r), b(c.g), b(c.b))
}

pub fn theme(dark: bool, accent: Color, before: &str) -> String {
    let mut t = THEME.replace("\r\n", "\n");
    if !dark && let (Some(from), Some(to)) = (t.find("\n[tokens]\n"), t.find("\n[backgrounds]\n")) {
        t.replace_range(from + 1..to + 1, &LIGHT.replace("\r\n", "\n"));
    }
    let on = if accent.contrast(Color::WHITE) >= 3.0 { "#FFFFFF" } else { "#101216" };
    let t = t.replace(ON_ACCENT, &format!("on_accent = \"{on}\"")).replace(ACCENT, &css(accent));
    format!("{BEFORE}{before}\n{t}")
}

pub fn before(theme: &str) -> Option<&str> {
    theme.lines().next()?.strip_prefix(BEFORE).filter(|b| named(b))
}

fn named(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The theme in use, out of the settings of the client. Nothing when they are not written as expected.
pub fn chosen(settings: &str) -> Option<&str> {
    let (_, rest) = settings.split_once(CHOSEN)?;
    // The client moves to a look of its own the first time it starts, over whatever is chosen.
    let id = rest.split('\\').next()?;
    (named(id) && !rest.contains(CHOSEN) && rest.contains(STARTED)).then_some(id)
}

/// The settings with another theme in use, and nothing else changed.
pub fn choose(settings: &str, id: &str) -> Option<String> {
    let old = chosen(settings)?;
    named(id).then(|| settings.replacen(&format!("{CHOSEN}{old}\\"), &format!("{CHOSEN}{id}\\"), 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use toml_edit::{DocumentMut, Item};

    /// As the client writes them, with one of its values that looks like the start.
    const MINE: &str = r##"{
    "window": "(inner_size_points:Some((1280.0,800.0)))",
    "prefs": "(skin:(id:\"client\",accent:Some(\"#FF7A45\"),accent_2:None,radius:None,areas:None),zoom:1.1,ext_data:{\"a\":\"(skin:(id:\\\"x\\\"\"},client_look_started:true)",
}"##;

    #[test]
    fn only_the_theme_in_use_changes() {
        assert_eq!(chosen(MINE), Some("client"));
        let on = choose(MINE, ID).unwrap();
        assert_eq!((chosen(&on), on.len()), (Some(ID), MINE.len() + ID.len() - "client".len()));
        assert_eq!(choose(&on, "client").unwrap(), MINE);
    }

    #[test]
    fn what_is_not_understood_is_left_alone() {
        // Never started: it would choose for itself.
        let fresh = MINE.replace("started:true", "started:false");
        for s in ["", "{}", "(skin:(id:\"client\"", &fresh, &format!("{MINE}{MINE}")] {
            assert_eq!((chosen(s), choose(s, ID)), (None, None), "{s}");
        }
        assert_eq!(choose(MINE, "a\\\",b"), None);
    }

    #[test]
    fn the_theme_remembers_what_was_there() {
        let t = theme(true, Color::hex(0xff7a45), "client");
        assert_eq!(before(&t), Some("client"));
        assert_eq!((before("format = 1"), before("# before: a b\n")), (None, None));
        assert!(!t.contains(ACCENT) && t.contains("accent = \"#FF7A45\""));
    }

    /// Every colour is one the client knows, and the two themes only differ by those they start from.
    #[test]
    fn the_theme_is_well_formed() {
        let names = |dark| {
            let t: DocumentMut = theme(dark, Color::hex(0x3d8bff), "client").parse().unwrap();
            assert_eq!(t["id"].as_str(), Some(ID));
            assert_eq!(t["tokens"]["dark"].as_bool(), Some(dark));
            let tokens = t["tokens"].as_table().unwrap().clone();
            let color = |s: &str| Color::parse(s).is_some();
            let numbers = ["dark", "radius", "radius_small"];
            assert!(tokens.iter().filter(|(k, _)| !numbers.contains(k)).all(|(_, v)| v.as_str().is_some_and(color)));
            let known = |s: &str| {
                let s = s.split('@').next().unwrap();
                let s = s.strip_prefix("lighten(").or(s.strip_prefix("text_on(")).unwrap_or(s);
                let s = s.split([',', ')']).next().unwrap();
                tokens.contains_key(s) || ["white", "transparent"].contains(&s)
            };
            for (name, c) in t["components"].as_table().unwrap() {
                for state in ["normal", "hover", "pressed", "selected", "disabled"] {
                    for (k, v) in c.get(state).and_then(Item::as_inline_table).into_iter().flatten() {
                        assert!(v.as_str().is_some_and(known), "{name}.{state}.{k}: {v}");
                    }
                }
            }
            tokens.iter().map(|t| t.0.to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(names(true), names(false));
    }

    /// The client paints this over black when nobody asks Windows for more.
    #[test]
    fn text_is_readable_without_the_glass() {
        for dark in [true, false] {
            let t: DocumentMut = theme(dark, Color::WHITE, "client").parse().unwrap();
            let color = |k: &str| Color::parse(t["tokens"][k].as_str().unwrap()).unwrap();
            let bg = color("bg");
            let on = Color::BLACK.mix(bg.alpha(1.0), bg.a);
            assert!(color("text").contrast(on) >= 4.5 && color("text_dim").contrast(on) >= 3.0, "dark={dark}");
        }
    }
}
