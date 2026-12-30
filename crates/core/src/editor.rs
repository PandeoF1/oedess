//! A text of several lines being written: enough for the settings of a server.

use crate::field::Go;
use crate::vt::width;

/// A line, and a place in it, in bytes.
pub type Spot = (usize, usize);

/// How far a tab goes at most.
const TAB: usize = 4;
/// How many steps can be taken back.
const STEPS: usize = 500;

struct Step {
    at: Spot,
    out: String,
    put: String,
    /// Where the caret was.
    caret: Spot,
    /// No two are the same: the one that was the last when the text was saved tells whether it still is what was saved.
    serial: u64,
}

pub struct Editor {
    lines: Vec<String>,
    /// Lines end as in Windows, all of them. When only some do, what is odd about the others is kept as it is.
    crlf: bool,
    pub caret: Spot,
    mark: Option<Spot>,
    /// The column the caret came from, on its way through shorter lines.
    column: Option<usize>,
    done: Vec<Step>,
    undone: Vec<Step>,
    serial: u64,
    saved: u64,
}

fn fits(line: &str, at: usize) -> usize {
    let mut at = at.min(line.len());
    while !line.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// How wide a character is that starts at this column.
pub fn advance(c: char, column: usize) -> usize {
    if c == '\t' { TAB - column % TAB } else { width(c) }
}

/// Which characters belong together.
fn class(c: char) -> u8 {
    if c.is_whitespace() { 0 } else { 1 + (c.is_alphanumeric() || c == '_') as u8 }
}

impl Editor {
    pub fn new(text: &str) -> Self {
        let ends = text.matches('\n').count();
        let crlf = ends > 0 && text.matches("\r\n").count() == ends;
        let lines = text.split('\n').map(|l| if crlf { l.strip_suffix('\r').unwrap_or(l) } else { l }.to_owned()).collect();
        Self { lines, crlf, caret: (0, 0), mark: None, column: None, done: vec![], undone: vec![], serial: 0, saved: 0 }
    }

    pub fn text(&self) -> String {
        self.lines.join(if self.crlf { "\r\n" } else { "\n" })
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    fn now(&self) -> u64 {
        self.done.last().map_or(0, |s| s.serial)
    }

    /// It is not what was saved.
    pub fn changed(&self) -> bool {
        self.now() != self.saved
    }

    /// To say later that this is what has been saved, whatever is typed meanwhile.
    pub fn version(&self) -> u64 {
        self.now()
    }

    pub fn keep(&mut self, version: u64) {
        self.saved = version;
    }

    pub fn selection(&self) -> Option<(Spot, Spot)> {
        self.mark.filter(|m| *m != self.caret).map(|m| (m.min(self.caret), m.max(self.caret)))
    }

    pub fn selected(&self) -> String {
        self.selection().map_or(String::new(), |(a, b)| self.between(a, b))
    }

    fn between(&self, a: Spot, b: Spot) -> String {
        if a.0 == b.0 {
            return self.lines[a.0][a.1..b.1].to_owned();
        }
        let mut out = self.lines[a.0][a.1..].to_owned();
        for l in &self.lines[a.0 + 1..b.0] {
            out.push('\n');
            out.push_str(l);
        }
        out.push('\n');
        out + &self.lines[b.0][..b.1]
    }

    /// Everything that changes the text goes through here. Returns where what was put ends.
    fn swap(&mut self, a: Spot, b: Spot, put: &str) -> Spot {
        let tail = self.lines[b.0][b.1..].to_owned();
        let mut new: Vec<String> = put.split('\n').map(str::to_owned).collect();
        let last = new.len() - 1;
        let end = (a.0 + last, new[last].len() + if last == 0 { a.1 } else { 0 });
        new[0].insert_str(0, &self.lines[a.0][..a.1]);
        new[last].push_str(&tail);
        self.lines.splice(a.0..=b.0, new);
        end
    }

    fn replace(&mut self, a: Spot, b: Spot, put: &str) {
        let (out, caret) = (self.between(a, b), self.caret);
        let end = self.swap(a, b, put);
        (self.caret, self.mark, self.column) = (end, None, None);
        self.undone.clear();
        // A word is taken back at once, not letter by letter.
        let saved = self.saved;
        let joins = |s: &Step| {
            let grows = s.at.0 == a.0 && !s.put.contains('\n') && s.at.1 + s.put.len() == a.1 && s.serial != saved;
            let mut letters = put.chars();
            let one = letters.next().filter(|_| letters.next().is_none());
            grows && !s.put.is_empty() && out.is_empty() && one.is_some_and(|c| class(c) != 0)
        };
        if let Some(s) = self.done.last_mut().filter(|s| joins(s)) {
            s.put.push_str(put);
            return;
        }
        self.serial += 1;
        self.done.push(Step { at: a, out, put: put.to_owned(), caret, serial: self.serial });
        if self.done.len() > STEPS {
            self.done.remove(0);
        }
    }

    /// What is selected goes, and this comes instead.
    pub fn insert(&mut self, s: &str) {
        let s = s.replace("\r\n", "\n");
        let s: String = s.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
        let (a, b) = self.selection().unwrap_or((self.caret, self.caret));
        if !s.is_empty() || a != b {
            self.replace(a, b, &s);
        }
    }

    /// Another line, that starts where this one does.
    pub fn enter(&mut self) {
        let (line, at) = self.selection().map_or(self.caret, |s| s.0);
        let blank: String = self.lines[line][..at].chars().take_while(|c| matches!(c, ' ' | '\t')).collect();
        self.insert(&format!("\n{blank}"));
    }

    /// Tab: the lines that are selected move aside, or a step is put where the caret is. `back`: they come back.
    pub fn indent(&mut self, back: bool) {
        let step = if self.lines.iter().any(|l| l.starts_with('\t')) { "\t" } else { "  " };
        let sel = self.selection();
        if !back && sel.is_none_or(|(a, b)| a.0 == b.0) {
            return self.insert(step);
        }
        let (a, b) = sel.unwrap_or((self.caret, self.caret));
        // A line of which nothing is selected yet is not one of them.
        let last = if b.1 == 0 && b.0 > a.0 { b.0 - 1 } else { b.0 };
        let moved: Vec<String> = self.lines[a.0..=last]
            .iter()
            .map(|l| match back {
                true => l.strip_prefix('\t').or(l.strip_prefix("  ")).or(l.strip_prefix(' ')).unwrap_or(l).to_owned(),
                false if l.is_empty() => String::new(),
                false => format!("{step}{l}"),
            })
            .collect();
        if moved == self.lines[a.0..=last] {
            return;
        }
        let end = self.lines[last].len();
        self.replace((a.0, 0), (last, end), &moved.join("\n"));
        if sel.is_some() {
            self.mark = Some((a.0, 0));
            if last < b.0 {
                self.caret = b;
            }
        }
    }

    pub fn backspace(&mut self, word: bool) {
        let to = self.caret;
        let from = if word { self.word_before() } else { self.before() };
        let (a, b) = self.selection().unwrap_or((from, to));
        if a != b {
            self.replace(a, b, "");
        }
    }

    pub fn delete(&mut self, word: bool) {
        let from = self.caret;
        let to = if word { self.word_after() } else { self.after() };
        let (a, b) = self.selection().unwrap_or((from, to));
        if a != b {
            self.replace(a, b, "");
        }
    }

    pub fn undo(&mut self) {
        let Some(s) = self.done.pop() else { return };
        let end = self.end_of(s.at, &s.put);
        self.swap(s.at, end, &s.out);
        (self.caret, self.mark, self.column) = (s.caret, None, None);
        self.undone.push(s);
    }

    pub fn redo(&mut self) {
        let Some(s) = self.undone.pop() else { return };
        let end = self.end_of(s.at, &s.out);
        self.caret = self.swap(s.at, end, &s.put);
        (self.mark, self.column) = (None, None);
        self.done.push(s);
    }

    fn end_of(&self, at: Spot, s: &str) -> Spot {
        match s.rsplit_once('\n') {
            Some((_, last)) => (at.0 + s.matches('\n').count(), last.len()),
            None => (at.0, at.1 + s.len()),
        }
    }

    // -- the caret

    fn before(&self) -> Spot {
        let (l, x) = self.caret;
        match self.lines[l][..x].chars().next_back() {
            Some(c) => (l, x - c.len_utf8()),
            None if l > 0 => (l - 1, self.lines[l - 1].len()),
            None => (0, 0),
        }
    }

    fn after(&self) -> Spot {
        let (l, x) = self.caret;
        match self.lines[l][x..].chars().next() {
            Some(c) => (l, x + c.len_utf8()),
            None if l + 1 < self.lines.len() => (l + 1, 0),
            None => (l, x),
        }
    }

    fn word_before(&self) -> Spot {
        let (l, x) = self.caret;
        let text = self.lines[l][..x].trim_end();
        let Some(k) = text.chars().next_back().map(class) else {
            // Nothing but blanks up to here.
            return if x > 0 { (l, 0) } else { self.before() };
        };
        (l, text.trim_end_matches(|c| class(c) == k).len())
    }

    fn word_after(&self) -> Spot {
        let (l, x) = self.caret;
        let text = &self.lines[l][x..];
        let Some(k) = text.chars().next().map(class) else { return self.after() };
        let rest = text.trim_start_matches(|c| class(c) == k).trim_start();
        (l, self.lines[l].len() - rest.len())
    }

    /// The caret goes there, `extend`: with the end of the selection.
    pub fn put(&mut self, to: Spot, extend: bool) {
        let line = to.0.min(self.lines.len() - 1);
        self.mark = if extend { self.mark.or(Some(self.caret)) } else { None };
        (self.caret, self.column) = ((line, fits(&self.lines[line], to.1)), None);
    }

    /// `far`: by a word, or to the end of the text.
    pub fn go(&mut self, to: Go, far: bool, extend: bool) {
        let (l, _) = self.caret;
        let sel = self.selection().filter(|_| !extend && !far);
        let to = match (to, sel) {
            // Out of the selection, on the side one goes to.
            (Go::Left, Some((a, _))) => a,
            (Go::Right, Some((_, b))) => b,
            (Go::Left, _) => {
                if far {
                    self.word_before()
                } else {
                    self.before()
                }
            }
            (Go::Right, _) => {
                if far {
                    self.word_after()
                } else {
                    self.after()
                }
            }
            (Go::Start, _) if far => (0, 0),
            (Go::End, _) if far => (self.lines.len() - 1, usize::MAX),
            (Go::Start, _) => {
                // To what is written first, then to the edge.
                let blank = self.lines[l].len() - self.lines[l].trim_start().len();
                (l, if self.caret.1 == blank { 0 } else { blank })
            }
            (Go::End, _) => (l, usize::MAX),
        };
        self.put(to, extend);
    }

    pub fn rows(&mut self, by: isize, extend: bool) {
        let column = self.column.unwrap_or_else(|| self.column_of(self.caret));
        let line = self.caret.0.saturating_add_signed(by).min(self.lines.len() - 1);
        // From the first line up, and from the last one down, there is only the end left.
        let to = match line == self.caret.0 {
            true if by < 0 => (0, 0),
            true => (line, usize::MAX),
            false => self.spot(line, column),
        };
        self.put(to, extend);
        self.column = Some(column);
    }

    pub fn select_all(&mut self) {
        let last = self.lines.len() - 1;
        (self.mark, self.caret) = (Some((0, 0)), (last, self.lines[last].len()));
    }

    /// The word there, or whatever else stands together.
    pub fn select_word(&mut self, (l, x): Spot) {
        let line = &self.lines[l];
        let Some(k) = line[x..].chars().next().or_else(|| line[..x].chars().next_back()).map(class) else { return };
        let from = line[..x].trim_end_matches(|c| class(c) == k).len();
        let to = line.len() - line[x..].trim_start_matches(|c| class(c) == k).len();
        (self.mark, self.caret, self.column) = (Some((l, from)), (l, to), None);
    }

    pub fn select_line(&mut self, l: usize) {
        let to = if l + 1 < self.lines.len() { (l + 1, 0) } else { (l, self.lines[l].len()) };
        (self.mark, self.caret, self.column) = (Some((l, 0)), to, None);
    }

    pub fn column_of(&self, (l, x): Spot) -> usize {
        self.lines[l][..x].chars().fold(0, |n, c| n + advance(c, n))
    }

    /// The place in a line that is closest to a column.
    pub fn spot(&self, line: usize, column: usize) -> Spot {
        let line = line.min(self.lines.len() - 1);
        let mut n = 0;
        for (x, c) in self.lines[line].char_indices() {
            let w = advance(c, n);
            if n + w > column {
                return (line, if (column - n) * 2 > w { x + c.len_utf8() } else { x });
            }
            n += w;
        }
        (line, self.lines[line].len())
    }

    /// Selects the next place this is written, whatever the case, and comes back to the start after the end. `here`: the one the
    /// caret is on will do. Returns whether there is one.
    pub fn find(&mut self, what: &str, back: bool, here: bool) -> bool {
        // Letter by letter, for places to stay true in lines whose capitals are of another length.
        let low = |c: char| c.to_lowercase().next().unwrap_or(c);
        let what: Vec<char> = what.chars().map(low).collect();
        if what.is_empty() {
            return false;
        }
        let hits = |line: &str| -> Vec<(usize, usize)> {
            let all: Vec<(usize, char)> = line.char_indices().map(|(i, c)| (i, low(c))).collect();
            let end = |n: usize| all.get(n).map_or(line.len(), |a| a.0);
            let fits = |n: &usize| all[*n..*n + what.len()].iter().map(|a| &a.1).eq(&what);
            (0..(all.len() + 1).saturating_sub(what.len())).filter(fits).map(|n| (all[n].0, end(n + what.len()))).collect()
        };
        let (from, to) = self.selection().unwrap_or((self.caret, self.caret));
        let n = self.lines.len();
        // The line of the caret twice: what comes after it, and at last what came before.
        for step in 0..=n {
            let l = if back { (from.0 + n - step % n) % n } else { (from.0 + step) % n };
            let ok = |a: usize| match (step, back) {
                (0, true) => a < from.1,
                (0, false) if here => a >= from.1,
                (0, false) => a >= to.1.max(from.1 + (from == to) as usize) || l != from.0,
                _ => true,
            };
            let mut all = hits(&self.lines[l]).into_iter().filter(|h| ok(h.0));
            if let Some((a, b)) = if back { all.next_back() } else { all.next() } {
                (self.mark, self.caret, self.column) = (Some((l, a)), (l, b), None);
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(e: &mut Editor, s: &str) {
        s.chars().for_each(|c| e.insert(c.encode_utf8(&mut [0; 4])));
    }

    #[test]
    fn a_text_comes_out_as_it_went_in() {
        for t in ["", "a", "a\n", "a\r\nb\r\n", "a\nb\r\nc", "\n\n", "é\t\u{feff}x\r"] {
            assert_eq!(Editor::new(t).text(), t, "{t:?}");
        }
        let mut e = Editor::new("a\r\nb\r\n");
        e.go(Go::End, true, false);
        e.insert("c\nd");
        assert_eq!(e.text(), "a\r\nb\r\nc\r\nd");
    }

    #[test]
    fn everything_can_be_taken_back() {
        let mut e = Editor::new("one\ntwo\nthree");
        e.put((1, 1), false);
        typed(&mut e, "abc de");
        e.enter();
        e.put((0, 1), false);
        e.put((3, 2), true);
        e.insert("X\nY");
        e.backspace(false);
        e.delete(true);
        e.select_all();
        e.indent(false);
        e.backspace(false);
        assert_eq!(e.text(), "");
        let end = e.text();
        let mut n = 0;
        while !e.done.is_empty() {
            e.undo();
            n += 1;
        }
        assert_eq!(e.text(), "one\ntwo\nthree");
        assert!(!e.changed() && n < 12, "{n}");
        (0..n).for_each(|_| e.redo());
        assert_eq!(e.text(), end);
    }

    #[test]
    fn it_knows_whether_it_was_saved() {
        let mut e = Editor::new("a");
        typed(&mut e, "bc");
        assert!(e.changed());
        let sent = e.version();
        e.keep(sent);
        assert!(!e.changed());
        // Another letter of the same word is another step.
        typed(&mut e, "d");
        assert!(e.changed());
        e.undo();
        assert!(!e.changed());
        e.undo();
        assert!(e.changed());
        // What was typed while it was on its way is not saved.
        e.redo();
        let sent = e.version();
        typed(&mut e, "z");
        e.keep(sent);
        assert!(e.changed());
    }

    #[test]
    fn the_caret_goes_where_one_expects() {
        let mut e = Editor::new("  max-players=20\nx\n\tlong enough line");
        e.go(Go::Start, false, false);
        assert_eq!(e.caret, (0, 2));
        e.go(Go::Start, false, false);
        assert_eq!(e.caret, (0, 0));
        e.go(Go::End, false, false);
        assert_eq!(e.caret, (0, 16));
        // Through a short line, and back in the same column.
        e.rows(1, false);
        assert_eq!(e.caret, (1, 1));
        e.rows(1, false);
        assert_eq!(e.column_of(e.caret), 16);
        e.rows(5, false);
        assert_eq!(e.caret, (2, 17));
        e.go(Go::Left, true, false);
        assert_eq!(e.caret, (2, 13));
        e.go(Go::Right, false, false);
        e.go(Go::Start, true, true);
        assert_eq!(e.selected().lines().count(), 3);
        e.go(Go::Right, false, false);
        assert_eq!((e.caret, e.selection()), ((2, 14), None));
        e.select_word((0, 4));
        assert_eq!(e.selected(), "max");
    }

    #[test]
    fn letters_of_several_bytes_stay_whole() {
        let mut e = Editor::new("é漢a");
        e.put((0, 1), false);
        assert_eq!(e.caret, (0, 0));
        e.go(Go::Right, false, false);
        e.go(Go::Right, false, false);
        assert_eq!((e.caret.1, e.column_of(e.caret)), (5, 3));
        e.backspace(false);
        assert_eq!(e.text(), "éa");
        assert_eq!(e.spot(0, 99), (0, 3));
    }

    #[test]
    fn lines_move_aside_together() {
        let mut e = Editor::new("a:\nb\n\nc");
        e.put((1, 0), false);
        e.put((3, 1), true);
        e.indent(false);
        assert_eq!(e.text(), "a:\n  b\n\n  c");
        e.indent(true);
        assert_eq!(e.text(), "a:\nb\n\nc");
    }

    #[test]
    fn words_are_found_all_around() {
        let mut e = Editor::new("Port=1\nport=2 PORT\nend");
        let mut at = vec![];
        for _ in 0..4 {
            assert!(e.find("port", false, at.is_empty()));
            at.push(e.selection().unwrap().0);
        }
        assert_eq!(at, [(0, 0), (1, 0), (1, 7), (0, 0)]);
        assert!(e.find("port", true, false));
        assert_eq!(e.selection().unwrap().0, (1, 7));
        assert!(!e.find("nowhere", false, false) && !e.find("", false, false));
    }
}
