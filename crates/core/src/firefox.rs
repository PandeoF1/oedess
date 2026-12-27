//! The glass theme of `extras/firefox`: what is written in a profile of Firefox to put it on, and to take it off without
//! touching what the user has there.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    On,
    /// Taken off, but Firefox has not started since: it still remembers our settings.
    Leaving,
}

/// What `extras/firefox/user.js` sets, and what Firefox does by itself.
const PREFS: [(&str, &str, &str); 4] = [
    ("toolkit.legacyUserProfileCustomizations.stylesheets", "true", "false"),
    ("widget.windows.mica", "true", "false"),
    ("widget.windows.mica.popups", "1", "2"),
    ("widget.windows.mica.toplevel-backdrop", "2", "0"),
];

const ON: &str = "// oedess glass: on";
const LEAVING: &str = "// oedess glass: leaving";
const END: &str = "// oedess glass: end";
const WAS: &str = " // was ";
/// Firefox does not write down what is like its own.
const DEFAULT: &str = "default";

/// The folders of the profiles each copy of Firefox opens by itself, as `profiles.ini` gives them.
pub fn profiles(ini: &str) -> Vec<String> {
    let mut all: Vec<(&str, Vec<(&str, &str)>)> = Vec::new();
    for line in ini.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            all.push((name, Vec::new()));
        } else if let (Some(section), Some(pair)) = (all.last_mut(), line.split_once('=')) {
            section.1.push(pair);
        }
    }
    let get = |s: &[(&str, &str)], key: &str| s.iter().find(|p| p.0 == key).map(|p| p.1.to_owned()).filter(|v| !v.is_empty());
    let of = |kind: &'static str| all.iter().filter(move |s| s.0.starts_with(kind)).map(|s| &s.1);
    let mut found: Vec<String> = of("Install").filter_map(|s| get(s, "Default")).collect();
    if found.is_empty() {
        found = of("Profile").filter(|s| get(s, "Default").as_deref() == Some("1")).filter_map(|s| get(s, "Path")).collect();
    }
    found.sort();
    found.dedup();
    found
}

/// Where such a folder is, next to `profiles.ini` unless the user chose another place.
pub fn place(root: &str, profile: &str) -> String {
    let absolute = profile.starts_with(['/', '\\']) || profile.as_bytes().get(1) == Some(&b':');
    if absolute { profile.to_owned() } else { format!("{root}\\{}", profile.replace('/', "\\")) }
}

/// Our lines: where they start and stop, end of line included.
fn block(user: &str) -> Option<(usize, usize)> {
    let start = [ON, LEAVING].iter().find_map(|m| user.find(m))?;
    let end = start + user[start..].find(END)? + END.len();
    let rest = &user[end..];
    Some((start, end + if rest.starts_with("\r\n") { 2 } else { usize::from(rest.starts_with('\n')) }))
}

pub fn state(user: &str) -> State {
    match block(user) {
        Some((at, _)) if user[at..].starts_with(ON) => State::On,
        Some(_) => State::Leaving,
        None => State::Off,
    }
}

/// What a file of settings says of this one. The last line wins, as in Firefox.
fn value<'a>(text: &'a str, pref: &str) -> Option<&'a str> {
    text.lines().rev().find_map(|l| {
        let l = l.trim().strip_prefix("user_pref(")?.trim_start().strip_prefix('"')?.strip_prefix(pref)?.strip_prefix('"')?;
        Some(l.trim_start().strip_prefix(',')?.split_once(")")?.0.trim())
    })
}

/// How each setting was before us: from our own lines if they are there, since Firefox has copied them by now.
fn before(user: &str, prefs: &str) -> [String; 4] {
    let ours = block(user).map(|(a, b)| &user[a..b]);
    PREFS.map(|(name, _, own)| {
        let was = match ours {
            Some(o) => o.lines().find(|l| l.contains(&format!("\"{name}\""))).and_then(|l| l.split_once(WAS)).map(|l| l.1.trim()),
            None => value(user, name).or_else(|| value(prefs, name)),
        };
        was.filter(|w| *w != own).unwrap_or(DEFAULT).to_owned()
    })
}

fn without(user: &str) -> String {
    block(user).map_or_else(|| user.to_owned(), |(a, b)| format!("{}{}", &user[..a], &user[b..]))
}

fn with(user: &str, head: &str, lines: impl Iterator<Item = String>) -> String {
    let mut s = without(user);
    if !s.is_empty() && !s.ends_with('\n') {
        s.push('\n');
    }
    s + head + "\n" + &lines.collect::<String>() + END + "\n"
}

/// `user.js` with the theme on. `prefs` is what Firefox wrote itself, in `prefs.js`.
pub fn put_on(user: &str, prefs: &str) -> String {
    let was = before(user, prefs);
    with(user, ON, PREFS.iter().zip(was).map(|((name, ours, _), was)| format!("user_pref(\"{name}\", {ours});{WAS}{was}\n")))
}

/// `user.js` with the theme off. Without our lines Firefox would keep the settings it has copied: they say how it was.
pub fn take_off(user: &str) -> String {
    if state(user) != State::On {
        return user.to_owned();
    }
    let was = before(user, "");
    let line = |((name, _, own), was): (&(&str, &str, &str), String)| {
        let v = if was == DEFAULT { own } else { was.as_str() };
        format!("user_pref(\"{name}\", {v});{WAS}{was}\n")
    };
    with(user, LEAVING, PREFS.iter().zip(was).map(line))
}

/// `user.js` as it was before us, once Firefox has started again and nothing of ours is left in what it remembers.
pub fn settled(user: &str, prefs: &str) -> Option<String> {
    let was = (state(user) == State::Leaving).then(|| before(user, prefs))?;
    let clean = PREFS.iter().zip(&was).all(|((name, _, own), was)| match value(prefs, name) {
        Some(v) => v == was || (was == DEFAULT && v == *own),
        None => was == DEFAULT,
    });
    clean.then(|| without(user))
}

fn import(sheet: &str) -> String {
    format!("@import url(\"oedess/{sheet}\");")
}

/// A style sheet of the user that loads ours first: nothing may stand before an import but another.
pub fn linked(css: &str, sheet: &str) -> String {
    let line = import(sheet);
    if css.contains(&line) {
        return css.to_owned();
    }
    let head = if css.trim_start_matches('\u{feff}').starts_with("@charset") { css.find(';').map_or(0, |i| i + 1) } else { 0 };
    let (charset, rest) = css.split_at(head);
    if head > 0 { format!("{charset}\n{line}{rest}") } else { format!("{line}\n{}", rest.trim_start_matches('\u{feff}')) }
}

/// The same sheet without ours. Nothing left in it: it was only there for us.
pub fn unlinked(css: &str, sheet: &str) -> String {
    let line = import(sheet);
    css.split_inclusive('\n').filter(|l| l.trim() != line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const REMEMBERED: &str = "user_pref(\"toolkit.legacyUserProfileCustomizations.stylesheets\", true);
user_pref(\"widget.windows.mica\", true);\nuser_pref(\"widget.windows.mica.popups\", 1);
user_pref(\"widget.windows.mica.toplevel-backdrop\", 2);\n";

    #[test]
    fn every_copy_of_firefox_has_its_profile() {
        let ini = "[General]\r\nVersion=2\r\n\r\n[Profile0]\r\nPath=Profiles/a.default\r\nDefault=1\r\n\r\n\
                   [Install1]\r\nDefault=Profiles/b.release\r\nLocked=1\r\n\r\n[Install2]\r\nDefault=D:\\fox\r\n\r\n\
                   [BackgroundTasksProfiles]\r\nMozillaBackgroundTask-1=x\r\n";
        assert_eq!(profiles(ini), ["D:\\fox", "Profiles/b.release"]);
        assert_eq!(profiles("[Profile1]\nPath=Profiles/b\n[Profile0]\nPath=Profiles/a\nDefault=1\n"), ["Profiles/a"]);
        assert!(profiles("").is_empty());
        assert_eq!(place("C:\\F", "Profiles/a"), "C:\\F\\Profiles\\a");
        assert_eq!(place("C:\\F", "D:\\fox"), "D:\\fox");
    }

    #[test]
    fn the_settings_are_those_of_the_theme() {
        let theme = include_str!("../../../extras/firefox/user.js");
        assert_eq!(theme.lines().filter(|l| l.starts_with("user_pref(")).count(), PREFS.len());
        assert!(PREFS.iter().all(|(name, ours, _)| value(theme, name) == Some(ours)));
    }

    #[test]
    fn it_comes_and_goes_without_a_trace() {
        for mine in ["", "// mine\nuser_pref(\"browser.tabs.warnOnClose\", false);\n"] {
            let on = put_on(mine, "");
            assert_eq!((state(mine), state(&on)), (State::Off, State::On));
            assert!(on.starts_with(mine) && PREFS.iter().all(|(n, ours, _)| value(&on, n) == Some(ours)));
            // Again, now that Firefox has copied it.
            assert_eq!(put_on(&on, REMEMBERED), on);
            let off = take_off(&on);
            assert_eq!(state(&off), State::Leaving);
            assert!(PREFS.iter().all(|(n, _, own)| value(&off, n) == Some(own)));
            assert_eq!(settled(&off, REMEMBERED), None);
            assert_eq!(settled(&off, "").as_deref(), Some(mine));
            assert_eq!(put_on(&off, REMEMBERED), on);
        }
        assert_eq!(settled("", ""), None);
    }

    #[test]
    fn what_the_user_had_set_comes_back() {
        // Their own style sheets, and the other blur.
        let prefs = "user_pref(\"toolkit.legacyUserProfileCustomizations.stylesheets\", true);\n";
        let mine = "user_pref(\"widget.windows.mica.toplevel-backdrop\", 3);";
        let off = take_off(&put_on(mine, prefs));
        assert_eq!(value(&off, PREFS[0].0), Some("true"));
        assert_eq!(value(&off, PREFS[1].0), Some("false"));
        assert_eq!(value(&off, PREFS[3].0), Some("3"));
        assert_eq!(settled(&off, REMEMBERED), None);
        let back = format!("{prefs}{mine}\n");
        assert_eq!(settled(&off, &back).unwrap().trim(), mine);
    }

    #[test]
    fn a_sheet_of_the_user_stays_theirs() {
        let line = "@import url(\"oedess/userChrome.css\");";
        for css in ["", "#nav-bar { color: red }\n", "@charset \"utf-8\";\n#a {}\n"] {
            let on = linked(css, "userChrome.css");
            assert!(on.contains(line) && !on[..on.find(line).unwrap()].contains('{'));
            assert_eq!(linked(&on, "userChrome.css"), on);
            assert_eq!(unlinked(&on, "userChrome.css"), css);
        }
        assert!(linked("@charset \"utf-8\";\n#a {}\n", "x.css").starts_with("@charset"));
    }
}
