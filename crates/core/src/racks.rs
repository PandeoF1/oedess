//! The servers in the order somebody has put them in, some of them in groups. A panel knows nothing of it.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub name: String,
    pub folded: bool,
    pub all: Vec<String>,
}

/// Those that belong nowhere come first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Racks {
    pub loose: Vec<String>,
    pub groups: Vec<Group>,
}

/// In which group, if any, and where in it.
pub type Spot = (Option<usize>, usize);

impl Racks {
    pub fn read(text: &str) -> Self {
        let mut me = Self::default();
        for l in text.lines() {
            match l.split_once('\t') {
                Some((kind @ ("open" | "folded"), name)) => {
                    me.groups.push(Group { name: name.into(), folded: kind == "folded", all: vec![] });
                }
                Some(("server", id)) if !id.is_empty() && me.spot(id).is_none() => {
                    me.groups.last_mut().map_or(&mut me.loose, |g| &mut g.all).push(id.into());
                }
                _ => {}
            }
        }
        me
    }

    pub fn write(&self) -> String {
        let servers = |all: &[String]| all.iter().map(|id| format!("server\t{id}\n")).collect::<String>();
        let mut out = servers(&self.loose);
        for g in &self.groups {
            out += &format!("{}\t{}\n{}", if g.folded { "folded" } else { "open" }, plain(&g.name), servers(&g.all));
        }
        out
    }

    /// Those nobody has put anywhere yet go after the others. Those that are gone keep their place: they may come back.
    pub fn welcome<'a>(&mut self, all: impl Iterator<Item = &'a str>) {
        for id in all {
            if self.spot(id).is_none() {
                self.loose.push(id.into());
            }
        }
    }

    pub fn section(&self, g: Option<usize>) -> &[String] {
        match g {
            None => &self.loose,
            Some(g) => self.groups.get(g).map_or(&[], |g| &g.all),
        }
    }

    fn section_mut(&mut self, g: Option<usize>) -> Option<&mut Vec<String>> {
        match g {
            None => Some(&mut self.loose),
            Some(g) => self.groups.get_mut(g).map(|g| &mut g.all),
        }
    }

    pub fn spot(&self, id: &str) -> Option<Spot> {
        let mut all = std::iter::once(None).chain((0..self.groups.len()).map(Some));
        all.find_map(|g| Some((g, self.section(g).iter().position(|x| x == id)?)))
    }

    /// Puts a server before the one that is at `to` now, itself included in the count.
    pub fn put(&mut self, id: &str, (group, mut at): Spot) {
        let Some((from, was)) = self.spot(id) else { return };
        if group.is_some_and(|g| g >= self.groups.len()) {
            return;
        }
        if from == group && was < at {
            at -= 1;
        }
        self.section_mut(from).unwrap().remove(was);
        let to = self.section_mut(group).unwrap();
        to.insert(at.min(to.len()), id.into());
    }

    /// A new group, the last. Returns which one that is.
    pub fn add(&mut self, name: &str) -> usize {
        self.groups.push(Group { name: plain(name), ..Group::default() });
        self.groups.len() - 1
    }

    pub fn rename(&mut self, g: usize, name: &str) {
        let name = plain(name);
        if let Some(g) = self.groups.get_mut(g).filter(|_| !name.is_empty()) {
            g.name = name;
        }
    }

    /// The group goes, its servers stay.
    pub fn remove(&mut self, g: usize) {
        if g < self.groups.len() {
            let g = self.groups.remove(g);
            self.loose.extend(g.all);
        }
    }

    /// Puts a group before the one that is at `to` now.
    pub fn shift(&mut self, g: usize, to: usize) {
        if g < self.groups.len() {
            let own = self.groups.remove(g);
            self.groups.insert(if g < to { to - 1 } else { to }.min(self.groups.len()), own);
        }
    }
}

fn plain(name: &str) -> String {
    name.replace(char::is_control, " ").trim().chars().take(60).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some() -> Racks {
        Racks::read("server\ta\nserver\tb\nserver\tc\nopen\tGames\nserver\td\nserver\ta\nfolded\tOld ones\nserver\te\nodd\n")
    }

    #[test]
    fn it_is_kept_as_it_was() {
        let r = some();
        assert_eq!((r.loose.len(), r.groups[0].all.len(), r.groups[1].folded), (3, 1, true));
        assert_eq!(Racks::read(&r.write()), r);
        let mut r = r;
        r.rename(0, " two\nlines\t ");
        r.rename(1, "  ");
        assert_eq!((r.groups[0].name.as_str(), r.groups[1].name.as_str()), ("two lines", "Old ones"));
        assert_eq!(Racks::read(&r.write()), r);
    }

    #[test]
    fn a_server_goes_where_it_is_put() {
        let mut r = some();
        // Down by one, to the same place, then to the end.
        r.put("a", (None, 2));
        assert_eq!(r.loose, ["b", "a", "c"]);
        r.put("a", (None, 1));
        r.put("a", (None, 2));
        assert_eq!(r.loose, ["b", "a", "c"]);
        r.put("b", (None, 99));
        assert_eq!(r.loose, ["a", "c", "b"]);
        r.put("c", (Some(0), 0));
        r.put("e", (None, 0));
        assert_eq!(
            (r.section(Some(0)), r.section(None)),
            (&["c".to_owned(), "d".into()][..], &["e".to_owned(), "a".into(), "b".into()][..])
        );
        // Nowhere, or somebody unknown: nothing is lost.
        let was = r.clone();
        r.put("a", (Some(9), 0));
        r.put("zz", (None, 0));
        assert_eq!(r, was);
        assert_eq!(r.spot("d"), Some((Some(0), 1)));
    }

    #[test]
    fn groups_come_and_go() {
        let mut r = some();
        r.welcome(["a", "new", "d"].into_iter());
        assert_eq!(r.loose, ["a", "b", "c", "new"]);
        assert_eq!(r.add("Third"), 2);
        let names = |r: &Racks| r.groups.iter().map(|g| g.name.clone()).collect::<Vec<_>>();
        r.shift(2, 0);
        assert_eq!(names(&r), ["Third", "Games", "Old ones"]);
        r.shift(0, 3);
        r.shift(0, 1);
        assert_eq!(names(&r), ["Games", "Old ones", "Third"]);
        r.remove(0);
        assert_eq!((names(&r).len(), r.loose.last().unwrap().as_str()), (2, "d"));
    }
}
