//! The glass theme of `extras/steaminrust`, for the client of Steam of the same name: its colors, its pictures, and how it is chosen
//! in the settings of that client.

use crate::color::Color;
use crate::style::calmed;

/// Our theme, for SteamInRust.
pub const ID: &str = "oedess-glass";
const THEME: &str = include_str!("../../../extras/steaminrust/theme.toml");
const LIGHT: &str = include_str!("../../../extras/steaminrust/light.toml");
/// What stands for the accent of the user in both.
const ACCENT: &str = "#3D8BFF";
const ON_ACCENT: &str = "on_accent = \"#FFFFFF\"";
/// First lines of our copy: what was chosen before us, and what the pictures were made of.
const BEFORE: &str = "# before: ";
const MADE: &str = "# made of: ";

/// The slices of the wallpaper, and where each ends, from the top of the window.
pub const SLICES: [(&str, f32); 3] = [("top.png", 0.06), ("tabs.png", 0.12), ("page.png", 1.0)];

/// Where the settings start, in the file where the client keeps them, and where its first start is told.
const CHOSEN: &str = r#""prefs": "(skin:(id:\""#;
const STARTED: &str = "client_look_started:true";

fn css(c: Color) -> String {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", b(c.r), b(c.g), b(c.b))
}

pub fn theme(dark: bool, accent: Color, before: &str, made: &str) -> String {
    let mut t = THEME.replace("\r\n", "\n");
    if !dark && let (Some(from), Some(to)) = (t.find("\n[tokens]\n"), t.find("\n[backgrounds]\n")) {
        t.replace_range(from + 1..to + 1, &LIGHT.replace("\r\n", "\n"));
    }
    let on = if accent.contrast(Color::WHITE) >= 3.0 { "#FFFFFF" } else { "#101216" };
    let t = t.replace(ON_ACCENT, &format!("on_accent = \"{on}\"")).replace(ACCENT, &css(accent));
    format!("{BEFORE}{before}\n{MADE}{made}\n{t}")
}

fn line<'a>(theme: &'a str, start: &str) -> Option<&'a str> {
    theme.lines().take(2).find_map(|l| l.strip_prefix(start))
}

pub fn before(theme: &str) -> Option<&str> {
    line(theme, BEFORE).filter(|b| named(b))
}

pub fn made(theme: &str) -> Option<&str> {
    line(theme, MADE)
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

/// What the pages of the client lie on: the wallpaper out of focus, calm enough to be written on. Blue, green, red, and one more.
pub fn ground(px: &mut [u8], w: usize, h: usize, dark: bool) {
    if w == 0 || h == 0 || px.len() < w * h * 4 {
        return;
    }
    let reach = (w / 24).max(1);
    let mut one = vec![0u8; w.max(h)];
    for _ in 0..3 {
        for c in 0..3 {
            (0..h).for_each(|y| soften(px, &mut one, y * w * 4 + c, 4, w, reach));
            (0..w).for_each(|x| soften(px, &mut one, x * 4 + c, w * 4, h, reach));
        }
    }
    let base = Color::hex(if dark { 0x14171c } else { 0xeef1f5 });
    for p in px.chunks_exact_mut(4) {
        let c = Color::rgba(p[2] as f32 / 255.0, p[1] as f32 / 255.0, p[0] as f32 / 255.0, 1.0);
        let luma = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
        let k = calmed(luma, dark) - luma;
        // Darker by as much of each color, lighter by as much white: the hue stays.
        let to = |v: f32| if dark { v * (1.0 + k / luma.max(0.001)) } else { v + (1.0 - v) * k / (1.0 - luma).max(0.001) };
        let c = Color::rgba(to(c.r), to(c.g), to(c.b), 1.0).mix(base, 0.3);
        (p[0], p[1], p[2]) = ((c.b * 255.0) as u8, (c.g * 255.0) as u8, (c.r * 255.0) as u8);
    }
}

/// The mean of the neighbours, along a row or a column.
fn soften(px: &mut [u8], one: &mut [u8], start: usize, step: usize, n: usize, reach: usize) {
    (0..n).for_each(|i| one[i] = px[start + i * step]);
    let at = |i: isize| one[i.clamp(0, n as isize - 1) as usize] as u32;
    let (r, all) = (reach as isize, 2 * reach as u32 + 1);
    let mut sum: u32 = (-r..=r).map(at).sum();
    for i in 0..n {
        px[start + i * step] = ((sum + all / 2) / all) as u8;
        sum = sum + at(i as isize + r + 1) - at(i as isize - r);
    }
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
        let t = theme(true, Color::hex(0xff7a45), "client", "12ab");
        assert_eq!((before(&t), made(&t)), (Some("client"), Some("12ab")));
        assert_eq!((before("format = 1"), before("# before: a b\n")), (None, None));
        assert!(!t.contains(ACCENT) && t.contains("accent = \"#FF7A45\""));
    }

    /// Every colour is one the client knows, and the two themes only differ by those they start from.
    #[test]
    fn the_theme_is_well_formed() {
        let names = |dark| {
            let t: DocumentMut = theme(dark, Color::hex(0x3d8bff), "client", "").parse().unwrap();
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
            let pictures: Vec<String> = SLICES.iter().map(|s| format!("images/{}", s.0)).collect();
            for (name, c) in t["components"].as_table().unwrap() {
                for state in ["normal", "hover", "pressed", "selected", "disabled"] {
                    for (k, v) in c.get(state).and_then(Item::as_inline_table).into_iter().flatten() {
                        match v.as_inline_table() {
                            Some(p) => assert!(pictures.iter().any(|i| Some(i.as_str()) == p["image"].as_str()), "{name}"),
                            None => assert!(v.as_str().is_some_and(known), "{name}.{state}.{k}: {v}"),
                        }
                    }
                }
            }
            tokens.iter().map(|t| t.0.to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(names(true), names(false));
    }

    #[test]
    fn text_is_readable_on_any_wallpaper() {
        for (dark, worst) in [(true, 255u8), (false, 0)] {
            let mut px = [worst; 32 * 32 * 4];
            ground(&mut px, 32, 32, dark);
            let v = px[0] as f32 / 255.0;
            let on = Color::rgba(v, px[1] as f32 / 255.0, px[2] as f32 / 255.0, 1.0);
            let t: DocumentMut = theme(dark, Color::WHITE, "client", "").parse().unwrap();
            let ink = |k: &str| Color::parse(t["tokens"][k].as_str().unwrap()).unwrap().contrast(on);
            assert!(ink("text") >= 4.5 && ink("text_dim") >= 3.0, "dark={dark}: {} {}", ink("text"), ink("text_dim"));
        }
    }

    #[test]
    fn the_ground_is_soft_and_keeps_its_colors() {
        let (w, h) = (96, 54);
        // Red on the left, blue on the right.
        let mut px: Vec<u8> = (0..w * h).flat_map(|i| if i % w < w / 2 { [0, 0, 220, 255] } else { [220, 0, 0, 255] }).collect();
        ground(&mut px, w, h, true);
        let row: Vec<_> = (0..w).map(|x| (px[x * 4], px[x * 4 + 2])).collect();
        assert!(row[2].1 > row[2].0 + 60 && row[w - 3].0 > row[w - 3].1 + 60);
        assert!(row.windows(2).all(|p| p[0].1.abs_diff(p[1].1) < 24), "{row:?}");
        ground(&mut [], 0, 0, true);
    }
}
