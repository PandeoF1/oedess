//! The glass theme of `extras/discord`: what is changed in the settings of Vencord, that loads it, to put it on and to take it off.

use crate::json::Json;

/// Its file, among the themes of Vencord.
pub const THEME: &str = "oedess-glass.theme.css";
const THEMES: &str = "enabledThemes";
/// What Windows draws behind the window.
const GROUND: &str = "windowsMaterial";
const OURS: &str = "acrylic";

/// No settings yet are empty ones. Anything else than an object is not to be written over.
fn read(settings: &str) -> Option<Vec<(String, Json)>> {
    if settings.trim().is_empty() {
        return Some(Vec::new());
    }
    match Json::parse(settings)? {
        Json::Object(o) => Some(o),
        _ => None,
    }
}

fn set(all: &mut Vec<(String, Json)>, key: &str, v: Json) {
    match all.iter_mut().find(|(k, _)| k == key) {
        Some(e) => e.1 = v,
        None => all.push((key.into(), v)),
    }
}

fn others(all: &[(String, Json)]) -> Vec<Json> {
    let themes = all.iter().find(|(k, _)| k == THEMES).map_or(&[][..], |(_, v)| v.list());
    themes.iter().filter(|t| t.text() != Some(THEME)).cloned().collect()
}

pub fn is_on(settings: &str) -> bool {
    Json::parse(settings).is_some_and(|s| s.get(THEMES).is_some_and(|t| t.list().iter().any(|t| t.text() == Some(THEME))))
}

/// What was behind the window, to be put back one day.
pub fn ground(settings: &str) -> String {
    Json::parse(settings).and_then(|s| s.get(GROUND)?.text().map(str::to_owned)).unwrap_or_else(|| "none".into())
}

/// The settings with the theme on. Nothing when they cannot be understood.
pub fn put_on(settings: &str) -> Option<String> {
    let mut all = read(settings)?;
    let mut themes = others(&all);
    themes.push(Json::Text(THEME.into()));
    set(&mut all, THEMES, Json::List(themes));
    set(&mut all, GROUND, Json::Text(OURS.into()));
    Some(Json::Object(all).to_string())
}

/// The settings with the theme off, and `before` behind the window unless the user has chosen something else since.
pub fn take_off(settings: &str, before: &str) -> Option<String> {
    let mut all = read(settings)?;
    let themes = others(&all);
    set(&mut all, THEMES, Json::List(themes));
    if ground(settings) == OURS {
        set(&mut all, GROUND, Json::Text(before.into()));
    }
    Some(Json::Object(all).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_of_the_user_stay() {
        let mine = r#"{"plugins":{"A":{"enabled":true,"n":1.5}},"enabledThemes":["mine.css"],"windowsMaterial":"mica"}"#;
        let on = put_on(mine).unwrap();
        assert!(is_on(&on) && !is_on(mine) && on.contains(r#""mine.css""#));
        assert_eq!((ground(mine).as_str(), ground(&on).as_str()), ("mica", "acrylic"));
        assert_eq!(put_on(&on).unwrap(), on);
        assert_eq!(take_off(&on, "mica").unwrap(), mine);
        // Chosen since.
        let other = on.replace("acrylic", "tabbed");
        assert_eq!(ground(&take_off(&other, "mica").unwrap()), "tabbed");
    }

    #[test]
    fn what_cannot_be_read_is_left_alone() {
        assert!(is_on(&put_on("").unwrap()));
        assert_eq!((put_on("[1]"), put_on("{\"a\":"), take_off("no", "none")), (None, None, None));
    }
}
