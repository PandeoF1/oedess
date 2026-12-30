//! The content of a folder: in which order, and in which words.

use std::cmp::Ordering;

use crate::calendar::Date;
use crate::search::fold;
use crate::text::{Lang, bytes};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub name: String,
    pub folder: bool,
    pub size: u64,
    /// Seconds since 1970, in the time of here.
    pub modified: i64,
    pub hidden: bool,
}

impl Item {
    /// What comes after the last dot, in lower case. Empty for a folder.
    pub fn kind(&self) -> String {
        if self.folder {
            return String::new();
        }
        self.name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()).map(|(_, e)| e.to_lowercase()).unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sort {
    #[default]
    Name,
    Modified,
    Kind,
    Size,
}

/// The way people count: `photo 9` comes before `photo 10`.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (x, y): (Vec<char>, Vec<char>) = (fold(a).chars().collect(), fold(b).chars().collect());
    let (mut i, mut j) = (0, 0);
    while i < x.len() && j < y.len() {
        if x[i].is_ascii_digit() && y[j].is_ascii_digit() {
            let number = |s: &[char], from: usize| {
                let end = s[from..].iter().position(|c| !c.is_ascii_digit()).map_or(s.len(), |n| from + n);
                let start = s[from..end].iter().position(|c| *c != '0').map_or(end, |n| from + n);
                (start, end)
            };
            let ((a, b), (c, d)) = (number(&x, i), number(&y, j));
            let o = (b - a).cmp(&(d - c)).then_with(|| x[a..b].cmp(&y[c..d]));
            if o.is_ne() {
                return o;
            }
            (i, j) = (b, d);
        } else {
            let o = x[i].cmp(&y[j]);
            if o.is_ne() {
                return o;
            }
            (i, j) = (i + 1, j + 1);
        }
    }
    (x.len() - i).cmp(&(y.len() - j)).then_with(|| a.cmp(b))
}

/// Folders first, whatever the order.
pub fn order(a: &Item, b: &Item, by: Sort, down: bool) -> Ordering {
    let o = match by {
        Sort::Name => Ordering::Equal,
        Sort::Modified => a.modified.cmp(&b.modified),
        Sort::Kind => a.kind().cmp(&b.kind()),
        Sort::Size => a.size.cmp(&b.size),
    };
    let o = o.then_with(|| natural(&a.name, &b.name));
    b.folder.cmp(&a.folder).then(if down { o.reverse() } else { o })
}

pub fn sort(all: &mut [Item], by: Sort, down: bool) {
    all.sort_by(|a, b| order(a, b, by, down));
}

/// `today at 14:05`, `yesterday`, then the date.
pub fn when(seconds: i64, today: Date, l: Lang) -> String {
    if seconds <= 0 {
        return String::new();
    }
    let (day, rest) = (seconds.div_euclid(86400), seconds.rem_euclid(86400));
    let time = format!("{:02}:{:02}", rest / 3600, rest % 3600 / 60);
    let epoch = Date::new(1970, 1, 1).number();
    let d = Date::from_number(epoch + day);
    match (today.number() - epoch - day, l) {
        (0, Lang::En) => format!("Today, {time}"),
        (0, Lang::Fr) => format!("Aujourd’hui, {time}"),
        (1, Lang::En) => format!("Yesterday, {time}"),
        (1, Lang::Fr) => format!("Hier, {time}"),
        (_, Lang::En) => format!("{:04}-{:02}-{:02}  {time}", d.year, d.month, d.day),
        (_, Lang::Fr) => format!("{:02}/{:02}/{:04}  {time}", d.day, d.month, d.year),
    }
}

/// How much of what: `3 of 120 items, 4 MB`.
pub fn summary(all: usize, picked: usize, size: u64, l: Lang) -> String {
    let items = |n: usize| match l {
        Lang::En => format!("{n} item{}", if n == 1 { "" } else { "s" }),
        Lang::Fr => format!("{n} élément{}", if n < 2 { "" } else { "s" }),
    };
    if picked == 0 {
        return items(all);
    }
    let head = match l {
        Lang::En => format!("{picked} of {} selected", items(all)),
        Lang::Fr => format!("{picked} sur {} sélectionné{}", items(all), if picked < 2 { "" } else { "s" }),
    };
    if size == 0 { head } else { format!("{head}, {}", bytes(size, l)) }
}

/// The steps that lead to a folder: what to show, and where each one is.
pub fn steps(path: &str) -> Vec<(String, String)> {
    let (root, rest) = match path.strip_prefix("\\\\") {
        // A server and what it shares are one step.
        Some(p) => {
            let end = p.match_indices('\\').nth(1).map_or(p.len(), |(i, _)| i);
            path.split_at(end + 2)
        }
        None => path.split_at(path.find('\\').map_or(path.len(), |i| i + 1)),
    };
    if root.is_empty() {
        return vec![];
    }
    let mut at = root.to_owned();
    let mut out = vec![(root.trim_end_matches('\\').trim_start_matches('\\').to_owned(), at.clone())];
    for name in rest.split('\\').filter(|n| !n.is_empty()) {
        if !at.ends_with('\\') {
            at.push('\\');
        }
        at.push_str(name);
        out.push((name.to_owned(), at.clone()));
    }
    out
}

/// The folder that contains this one.
pub fn above(path: &str) -> Option<String> {
    let s = steps(path);
    s.len().checked_sub(2).map(|i| s[i].1.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(by: Sort, down: bool) -> Vec<String> {
        let item = |name: &str, folder, size, modified| Item { name: name.into(), folder, size, modified, hidden: false };
        let mut all = vec![
            item("photo 10.jpg", false, 5, 1),
            item("Zoo", true, 0, 9),
            item("photo 9.png", false, 7, 3),
            item("École", true, 0, 2),
            item("a.txt", false, 6, 2),
        ];
        sort(&mut all, by, down);
        all.into_iter().map(|i| i.name).collect()
    }

    #[test]
    fn folders_come_first_and_numbers_count() {
        assert_eq!(names(Sort::Name, false), ["École", "Zoo", "a.txt", "photo 9.png", "photo 10.jpg"]);
        assert_eq!(names(Sort::Name, true), ["Zoo", "École", "photo 10.jpg", "photo 9.png", "a.txt"]);
        assert_eq!(names(Sort::Size, true)[2..], ["photo 9.png", "a.txt", "photo 10.jpg"]);
        assert_eq!(names(Sort::Modified, false)[2..], ["photo 10.jpg", "a.txt", "photo 9.png"]);
        assert_eq!(names(Sort::Kind, false)[2..], ["photo 10.jpg", "photo 9.png", "a.txt"]);
    }

    #[test]
    fn the_natural_order_is_an_order() {
        let all = ["a", "A", "a1", "a01", "a10", "a2b", "a2", "", "1", "01", "b", "é", "e", "a 1"];
        for a in all {
            assert_eq!(natural(a, a), Ordering::Equal);
            for b in all {
                assert_eq!(natural(a, b), natural(b, a).reverse(), "{a} {b}");
                for c in all {
                    if natural(a, b).is_lt() && natural(b, c).is_lt() {
                        assert!(natural(a, c).is_lt(), "{a} {b} {c}");
                    }
                }
            }
        }
    }

    #[test]
    fn dates_say_today() {
        let today = Date::new(2026, 3, 1);
        let at = |d: i64| (today.number() - Date::new(1970, 1, 1).number() + d) * 86400 + 14 * 3600 + 300;
        assert_eq!(when(at(0), today, Lang::En), "Today, 14:05");
        assert_eq!(when(at(-1), today, Lang::Fr), "Hier, 14:05");
        assert_eq!(when(at(-2), today, Lang::Fr), "27/02/2026  14:05");
        assert_eq!(when(0, today, Lang::En), "");
    }

    #[test]
    fn a_path_is_a_series_of_steps() {
        let s = |p| steps(p).into_iter().map(|(n, p)| format!("{n}={p}")).collect::<Vec<_>>();
        assert_eq!(s("C:\\Users\\me"), ["C:=C:\\", "Users=C:\\Users", "me=C:\\Users\\me"]);
        assert_eq!(s("C:\\"), ["C:=C:\\"]);
        assert_eq!(s("\\\\nas\\films\\new"), ["nas\\films=\\\\nas\\films", "new=\\\\nas\\films\\new"]);
        assert_eq!(above("C:\\Users"), Some("C:\\".into()));
        assert_eq!((above("C:\\"), above("\\\\nas\\films"), above("")), (None, None, None));
    }

    #[test]
    fn extensions_are_in_lower_case() {
        let kind = |n: &str| Item { name: n.into(), ..Default::default() }.kind();
        assert_eq!([kind("A.JPG"), kind("x.tar.gz"), kind(".gitignore"), kind("none")], ["jpg", "gz", "", ""]);
    }

    #[test]
    fn words_agree() {
        assert_eq!(summary(1, 0, 0, Lang::En), "1 item");
        assert_eq!(summary(0, 0, 0, Lang::Fr), "0 élément");
        assert!(summary(12, 2, 2048, Lang::Fr).starts_with("2 sur 12 éléments sélectionnés, "));
    }
}
