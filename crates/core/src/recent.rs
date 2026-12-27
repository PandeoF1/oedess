//! The programs opened last, for the first page of the launcher.

/// How many are remembered: some of them may be gone, or among the favorites.
const KEPT: usize = 48;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent {
    /// What its windows go by.
    pub key: String,
    /// What was opened, if it was opened from here: several programs may share an executable. Else empty.
    pub target: String,
}

/// A window of this program has come to the front. Returns whether that changes the list.
pub fn used(list: &mut Vec<Recent>, key: &str) -> bool {
    let r = match list.iter().position(|r| r.key == key) {
        Some(0) => return false,
        Some(i) => list.remove(i),
        None => Recent { key: key.to_owned(), target: String::new() },
    };
    first(list, r);
    true
}

/// It was opened from here.
pub fn opened(list: &mut Vec<Recent>, key: &str, target: &str) {
    list.retain(|r| r.target != target && !(r.key == key && r.target.is_empty()));
    first(list, Recent { key: key.to_owned(), target: target.to_owned() });
}

fn first(list: &mut Vec<Recent>, r: Recent) {
    list.insert(0, r);
    list.truncate(KEPT);
}

/// One line each.
pub fn write(list: &[Recent]) -> String {
    list.iter().map(|r| format!("{}\t{}\n", r.key, r.target)).collect()
}

pub fn read(text: &str) -> Vec<Recent> {
    let line = |l: &str| {
        let (key, target) = l.split_once('\t')?;
        (!key.is_empty()).then(|| Recent { key: key.into(), target: target.into() })
    };
    text.lines().filter_map(line).take(KEPT).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(l: &[Recent]) -> Vec<&str> {
        l.iter().map(|r| r.key.as_str()).collect()
    }

    #[test]
    fn what_was_used_last_comes_first() {
        let mut l = Vec::new();
        assert!(used(&mut l, "a") && used(&mut l, "b") && used(&mut l, "a"));
        assert!(!used(&mut l, "a"));
        assert_eq!(keys(&l), ["a", "b"]);
        for i in 0..100 {
            used(&mut l, &i.to_string());
        }
        assert_eq!((l.len(), l[0].key.as_str()), (KEPT, "99"));
    }

    #[test]
    fn programs_that_share_an_executable_stay_apart() {
        let mut l = Vec::new();
        used(&mut l, "shell");
        opened(&mut l, "shell", "one");
        opened(&mut l, "shell", "two");
        used(&mut l, "x");
        // Its window comes: it is the one that was just opened.
        used(&mut l, "shell");
        let targets: Vec<_> = l.iter().map(|r| r.target.as_str()).collect();
        assert_eq!(targets, ["two", "", "one"]);
        opened(&mut l, "shell", "one");
        assert_eq!((l.len(), l[0].target.as_str()), (3, "one"));
    }

    #[test]
    fn the_list_survives_its_file() {
        let mut l = Vec::new();
        used(&mut l, r"c:\é\a.exe");
        opened(&mut l, "k", "shell:AppsFolder\\k");
        assert_eq!(read(&write(&l)), l);
        assert!(read("nothing\n\tx\n").is_empty());
    }
}
