//! Which of the versions on GitHub is worth having, and which of its files.

use crate::json::Json;

/// Major, minor, patch.
pub type Version = (u32, u32, u32);

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    /// Where the files are.
    pub url: String,
    /// What they must amount to, SHA-256 in lower case.
    pub digest: String,
    pub size: u64,
    /// The page that says what is new.
    pub page: String,
}

/// How this copy came to be here, which says what replaces it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Copy {
    Installed,
    /// A program somewhere, out of an archive.
    Portable,
}

impl Copy {
    fn ending(self) -> &'static str {
        match self {
            Self::Installed => "-setup.exe",
            Self::Portable => "-portable.zip",
        }
    }
}

/// `v0.4.1` or `0.4.1`. Anything else is not one of ours.
pub fn version(s: &str) -> Option<Version> {
    let mut n = s.strip_prefix('v').unwrap_or(s).split('.').map(|p| p.parse().ok());
    let v = (n.next()??, n.next()??, n.next()??);
    n.next().is_none().then_some(v)
}

pub fn name((a, b, c): Version) -> String {
    format!("{a}.{b}.{c}")
}

/// The latest version in the list GitHub gives, if it is newer than this one and has what it takes to replace it.
///
/// Early versions are all marked as previews. Whoever has one gets the next; from 1.0 on, only finished ones count.
pub fn newer(list: &Json, now: Version, copy: Copy) -> Option<Release> {
    let Json::List(all) = list else { return None };
    let is = |r: &Json, key: &str| r.get(key) == Some(&Json::Bool(true));
    let mut found: Option<Release> = None;
    for r in all.iter().filter(|r| !is(r, "draft") && (now.0 == 0 || !is(r, "prerelease"))) {
        let Some(v) = r.get("tag_name").and_then(Json::text).and_then(version) else { continue };
        if v <= now || found.as_ref().is_some_and(|f| f.version >= v) {
            continue;
        }
        let Some(Json::List(files)) = r.get("assets") else { continue };
        let file = files.iter().find(|a| a.get("name").and_then(Json::text).is_some_and(|n| n.ends_with(copy.ending())));
        // Half a version is no version: its files may still be on their way.
        found = file.and_then(|a| release(v, r, a)).or(found);
    }
    found
}

fn release(version: Version, r: &Json, a: &Json) -> Option<Release> {
    let text = |o: &Json, key: &str| o.get(key).and_then(Json::text).map(str::to_owned);
    let digest = text(a, "digest")?.strip_prefix("sha256:")?.to_ascii_lowercase();
    // Nothing from elsewhere, whatever the answer says.
    let url = text(a, "browser_download_url").filter(|u| u.starts_with("https://github.com/PandeoF1/oedess/releases/download/"))?;
    let page = text(r, "html_url").filter(|u| u.starts_with("https://github.com/PandeoF1/oedess/"))?;
    let size = a.get("size")?.number()? as u64;
    (digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())).then_some(Release { version, url, digest, size, page })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(v: &str, end: &str, digest: &str) -> String {
        format!(
            r#"{{"name":"oedess-{v}{end}","size":4023807,"digest":"sha256:{digest}","browser_download_url":"https://github.com/PandeoF1/oedess/releases/download/v{v}/oedess-{v}{end}"}}"#
        )
    }

    fn entry(v: &str, flags: &str, assets: &[String]) -> String {
        let page = format!("https://github.com/PandeoF1/oedess/releases/tag/v{v}");
        format!(r#"{{"tag_name":"v{v}","html_url":"{page}",{flags},"assets":[{}]}}"#, assets.join(","))
    }

    fn list(all: &[String]) -> Json {
        Json::parse(&format!("[{}]", all.join(","))).unwrap()
    }

    const EARLY: &str = r#""draft":false,"prerelease":true"#;
    const DONE: &str = r#""draft":false,"prerelease":false"#;

    #[test]
    fn versions_are_numbers_not_words() {
        assert_eq!((version("v0.10.2"), version("1.0.0")), (Some((0, 10, 2)), Some((1, 0, 0))));
        assert!(version("v0.10") < version("v0.9.9") && version("0.10.0") > version("0.9.9"));
        for s in ["", "v1", "1.2", "1.2.3.4", "1.2.x", "nightly", "1.-2.3"] {
            assert_eq!(version(s), None, "{s}");
        }
        assert_eq!(name((0, 4, 1)), "0.4.1");
    }

    #[test]
    fn the_latest_one_wins_wherever_it_is_in_the_list() {
        let d = "ab".repeat(32);
        let all = ["0.3.9", "0.10.0", "0.4.0"].map(|v| entry(v, EARLY, &[asset(v, "-portable.zip", &d), asset(v, "-setup.exe", &d)]));
        let r = newer(&list(&all), (0, 4, 0), Copy::Installed).unwrap();
        assert_eq!((r.version, r.size, r.digest.as_str()), ((0, 10, 0), 4_023_807, d.as_str()));
        assert!(r.url.ends_with("oedess-0.10.0-setup.exe") && r.page.ends_with("/v0.10.0"));
        assert!(newer(&list(&all), (0, 4, 0), Copy::Portable).unwrap().url.ends_with("-portable.zip"));
        assert_eq!(newer(&list(&all), (0, 10, 0), Copy::Installed), None);
    }

    #[test]
    fn finished_versions_are_not_replaced_by_previews() {
        let d = "0".repeat(64);
        let all = [entry("1.2.0", EARLY, &[asset("1.2.0", "-setup.exe", &d)]), entry("1.1.0", DONE, &[asset("1.1.0", "-setup.exe", &d)])];
        assert_eq!(newer(&list(&all), (1, 0, 0), Copy::Installed).unwrap().version, (1, 1, 0));
        assert_eq!(newer(&list(&all), (0, 9, 0), Copy::Installed).unwrap().version, (1, 2, 0));
    }

    #[test]
    fn what_cannot_be_checked_or_comes_from_elsewhere_is_left_alone() {
        let d = "c".repeat(64);
        let no_digest = asset("0.5.0", "-setup.exe", "short");
        let elsewhere = asset("0.5.0", "-setup.exe", &d).replace("github.com/PandeoF1", "github.com/somebody");
        for files in [vec![], vec![no_digest], vec![elsewhere], vec![asset("0.5.0", "-portable.zip", &d)]] {
            // The one before it is still better than nothing.
            let all = [entry("0.4.1", EARLY, &[asset("0.4.1", "-setup.exe", &d)]), entry("0.5.0", EARLY, &files)];
            assert_eq!(newer(&list(&all), (0, 4, 0), Copy::Installed).unwrap().version, (0, 4, 1), "{files:?}");
        }
        let draft = entry("0.6.0", r#""draft":true,"prerelease":false"#, &[asset("0.6.0", "-setup.exe", &d)]);
        assert_eq!(newer(&list(&[draft]), (0, 4, 0), Copy::Installed), None);
        for odd in ["{}", "null", "[]", "[1, {}]", r#"[{"tag_name":"v9.9.9"}]"#] {
            assert_eq!(newer(&Json::parse(odd).unwrap(), (0, 4, 0), Copy::Installed), None);
        }
    }
}
