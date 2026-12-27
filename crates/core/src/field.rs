//! One line of text being written, with its caret and what is selected.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub text: String,
    /// In bytes, like the other end of the selection.
    pub caret: usize,
    pub mark: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Go {
    Left,
    Right,
    Start,
    End,
}

/// Longer than any name, and than the private address of a calendar.
const MOST: usize = 600;

impl Field {
    /// With its first `selected` bytes selected: what is typed takes their place.
    pub fn new(text: impl Into<String>, selected: usize) -> Self {
        let text = text.into();
        let caret = if text.is_char_boundary(selected) && selected > 0 { selected } else { text.len() };
        Self { mark: (selected > 0).then_some(0), caret, text }
    }

    pub fn selection(&self) -> Option<(usize, usize)> {
        self.mark.filter(|m| *m != self.caret).map(|m| (m.min(self.caret), m.max(self.caret)))
    }

    pub fn selected(&self) -> &str {
        self.selection().map_or("", |(a, b)| &self.text[a..b])
    }

    pub fn select_all(&mut self) {
        (self.mark, self.caret) = (Some(0), self.text.len());
    }

    /// Takes the selection out. Returns whether there was one.
    pub fn cut(&mut self) -> bool {
        let Some((a, b)) = self.selection() else {
            self.mark = None;
            return false;
        };
        self.text.replace_range(a..b, "");
        (self.caret, self.mark) = (a, None);
        true
    }

    pub fn insert(&mut self, s: &str) {
        self.cut();
        for c in s.chars().filter(|c| !c.is_control()) {
            if self.text.len() + c.len_utf8() > MOST {
                break;
            }
            self.text.insert(self.caret, c);
            self.caret += c.len_utf8();
        }
    }

    fn before(&self) -> usize {
        self.text[..self.caret].char_indices().next_back().map_or(0, |c| c.0)
    }

    fn after(&self) -> usize {
        self.text[self.caret..].chars().next().map_or(self.caret, |c| self.caret + c.len_utf8())
    }

    pub fn backspace(&mut self) {
        if !self.cut() {
            let at = self.before();
            self.text.replace_range(at..self.caret, "");
            self.caret = at;
        }
    }

    /// The word before the caret.
    pub fn backspace_word(&mut self) {
        if !self.cut() {
            let at = self.text[..self.caret].trim_end().rfind(' ').map_or(0, |i| i + 1);
            self.text.replace_range(at..self.caret, "");
            self.caret = at;
        }
    }

    pub fn delete(&mut self) {
        if !self.cut() {
            let to = self.after();
            self.text.replace_range(self.caret..to, "");
        }
    }

    /// `extend`: what is passed over is selected.
    pub fn go(&mut self, to: Go, extend: bool) {
        let old = self.selection();
        if extend {
            self.mark.get_or_insert(self.caret);
        } else {
            self.mark = None;
        }
        self.caret = match (to, old) {
            (Go::Left, Some((a, _))) if !extend => a,
            (Go::Right, Some((_, b))) if !extend => b,
            (Go::Left, _) => self.before(),
            (Go::Right, _) => self.after(),
            (Go::Start, _) => 0,
            (Go::End, _) => self.text.len(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_takes_the_place_of_the_selection() {
        // The name of a file is selected without its extension.
        let mut f = Field::new("été.txt", 5);
        assert_eq!(f.selected(), "été");
        f.insert("hi\nver");
        assert_eq!((f.text.as_str(), f.caret, f.selection()), ("hiver.txt", 5, None));
        f.select_all();
        f.backspace();
        assert_eq!(f, Field::default());
    }

    #[test]
    fn the_caret_walks_over_whole_letters() {
        let mut f = Field::new("aé", 0);
        f.go(Go::Left, false);
        assert_eq!(f.caret, 1);
        f.go(Go::Left, true);
        assert_eq!(f.selected(), "a");
        f.go(Go::Right, false);
        assert_eq!((f.caret, f.mark), (1, None));
        f.delete();
        f.delete();
        assert_eq!(f.text, "a");
        f.go(Go::Start, false);
        f.backspace();
        f.insert("b c");
        f.backspace_word();
        assert_eq!(f.text, "b a");
        f.go(Go::End, true);
        assert_eq!(f.selected(), "a");
    }
}
