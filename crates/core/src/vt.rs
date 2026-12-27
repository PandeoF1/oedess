//! The screen of a terminal: what programs write to it, turned into rows of characters.
//!
//! Understands what Windows' own pseudo console sends, which is what xterm understands, short of the exotic parts. Knows
//! nothing of windows or processes: bytes come in, answers go out.

use std::collections::VecDeque;

pub const BOLD: u32 = 1 << 26;
pub const DIM: u32 = 1 << 27;
pub const ITALIC: u32 = 1 << 28;
pub const UNDERLINE: u32 = 1 << 29;
pub const INVERSE: u32 = 1 << 30;
pub const STRIKE: u32 = 1 << 31;
/// In the background: the character takes two cells, or is the second of them.
pub const WIDE: u32 = 1 << 26;
pub const TAIL: u32 = 1 << 27;

const COLOUR: u32 = (1 << 26) - 1;
const INDEXED: u32 = 1 << 24;
const DIRECT: u32 = 2 << 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    /// Whatever the theme says.
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

/// Twelve bytes: there may be hundreds of thousands of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub c: char,
    /// Colour, then the style in the upper bits.
    fg: u32,
    bg: u32,
}

const BLANK: Cell = Cell { c: ' ', fg: 0, bg: 0 };

fn paint(v: u32) -> Paint {
    match v & (3 << 24) {
        INDEXED => Paint::Indexed(v as u8),
        DIRECT => Paint::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8),
        _ => Paint::Default,
    }
}

impl Cell {
    pub fn has(&self, style: u32) -> bool {
        self.fg & style != 0
    }

    pub fn wide(&self) -> bool {
        self.bg & WIDE != 0
    }

    /// The second half of the character before.
    pub fn tail(&self) -> bool {
        self.bg & TAIL != 0
    }

    pub fn ink(&self) -> Paint {
        paint(self.fg)
    }

    pub fn ground(&self) -> Paint {
        paint(self.bg)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub cells: Vec<Cell>,
    /// The line goes on in the next row: it was too long, nobody ended it.
    pub wrapped: bool,
}

impl Row {
    fn new(cols: usize, with: Cell) -> Self {
        Self { cells: vec![with; cols], wrapped: false }
    }

    /// Without the emptiness at its end.
    fn trimmed(mut self) -> Self {
        let n = self.cells.iter().rposition(|c| *c != BLANK).map_or(0, |i| i + 1);
        self.cells.truncate(n);
        self.cells.shrink_to_fit();
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mouse {
    #[default]
    None,
    /// Presses and releases.
    Clicks,
    /// Moves too, while a button is down.
    Drags,
    /// Every move.
    All,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Caret {
    #[default]
    Block,
    Underline,
    Bar,
}

/// What programs asked of the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Modes {
    pub cursor: bool,
    pub caret: Caret,
    /// The arrows send other codes.
    pub app_cursor: bool,
    /// Pasted text is announced.
    pub bracketed: bool,
    pub mouse: Mouse,
    /// Positions in digits. Without it, nothing beyond column 223.
    pub sgr_mouse: bool,
    pub focus: bool,
    wrap: bool,
    insert: bool,
    origin: bool,
}

impl Default for Modes {
    fn default() -> Self {
        Self {
            cursor: true,
            caret: Caret::Block,
            app_cursor: false,
            bracketed: false,
            mouse: Mouse::None,
            sgr_mouse: false,
            focus: false,
            wrap: true,
            insert: false,
            origin: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pen {
    x: usize,
    y: usize,
    /// The last column has been written: the next character goes to the next row.
    full: bool,
    fg: u32,
    bg: u32,
}

#[derive(Default)]
enum State {
    #[default]
    Ground,
    Escape,
    /// After `ESC (` and its like: one more byte, of no interest.
    Charset,
    Csi,
    Osc,
    /// Inside a string that means nothing to us, or an `Osc` about to end.
    Skip,
}

pub struct Term {
    cols: usize,
    rows: usize,
    screen: Vec<Row>,
    /// The ordinary screen, while a program uses the other one.
    main: Option<(Vec<Row>, Pen)>,
    history: VecDeque<Row>,
    keep: usize,
    /// How many rows the history has forgotten: rows keep their number for life.
    gone: usize,
    pen: Pen,
    saved: Pen,
    /// Rows that scroll, the last one included.
    region: (usize, usize),
    pub modes: Modes,
    pub title: String,
    /// What to send back to the program.
    pub replies: Vec<u8>,
    pub bell: bool,

    state: State,
    params: Vec<u16>,
    /// Whether each parameter was attached to the one before by a colon.
    joined: Vec<bool>,
    private: u8,
    middle: u8,
    text: Vec<u8>,
    escaped: bool,
    pending: [u8; 4],
    held: usize,
}

impl Term {
    pub fn new(cols: usize, rows: usize, keep: usize) -> Self {
        let (cols, rows) = (cols.max(2), rows.max(1));
        Self {
            cols,
            rows,
            screen: vec![Row::new(cols, BLANK); rows],
            main: None,
            history: VecDeque::new(),
            keep,
            gone: 0,
            pen: Pen::default(),
            saved: Pen::default(),
            region: (0, rows - 1),
            modes: Modes::default(),
            title: String::new(),
            replies: Vec::new(),
            bell: false,
            state: State::Ground,
            params: Vec::new(),
            joined: Vec::new(),
            private: 0,
            middle: 0,
            text: Vec::new(),
            escaped: false,
            pending: [0; 4],
            held: 0,
        }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.cols, self.rows)
    }

    /// A program has the screen for itself: an editor, a pager.
    pub fn alternate(&self) -> bool {
        self.main.is_some()
    }

    /// Column and row of the cursor on the screen.
    pub fn cursor(&self) -> (usize, usize) {
        (self.pen.x, self.pen.y)
    }

    /// Number of the first row that is still known, and of the one after the last.
    pub fn span(&self) -> (usize, usize) {
        (self.gone, self.gone + self.history.len() + self.rows)
    }

    /// Number of the first row of the screen.
    pub fn top(&self) -> usize {
        self.gone + self.history.len()
    }

    pub fn row(&self, n: usize) -> Option<&Row> {
        let i = n.checked_sub(self.gone)?;
        if i < self.history.len() { self.history.get(i) } else { self.screen.get(i - self.history.len()) }
    }

    /// What is written from one place to the other, both included. Places are a row number and a column.
    pub fn copy(&self, from: (usize, usize), to: (usize, usize)) -> String {
        let (from, to) = if from <= to { (from, to) } else { (to, from) };
        let mut out = String::new();
        for n in from.0..=to.0 {
            let Some(row) = self.row(n) else { continue };
            let a = if n == from.0 { from.1 } else { 0 };
            let b = if n == to.0 { to.1 + 1 } else { usize::MAX };
            let cells = &row.cells[a.min(row.cells.len())..b.min(row.cells.len())];
            let line: String = cells.iter().filter(|c| !c.tail()).map(|c| c.c).collect();
            out.push_str(if row.wrapped { &line } else { line.trim_end() });
            if n < to.0 && !row.wrapped {
                out.push('\n');
            }
        }
        out
    }

    /// First and last column of the word at this place.
    pub fn word(&self, (n, x): (usize, usize)) -> (usize, usize) {
        let part = |c: &Cell| c.tail() || !(c.c.is_whitespace() || "\"'`()[]{}<>|,;│".contains(c.c));
        let Some(cells) = self.row(n).map(|r| &r.cells).filter(|c| c.get(x).is_some_and(part)) else { return (x, x) };
        let a = cells[..x].iter().rposition(|c| !part(c)).map_or(0, |i| i + 1);
        let b = cells[x..].iter().position(|c| !part(c)).map_or(cells.len(), |i| x + i) - 1;
        (a, b)
    }

    pub fn clear_history(&mut self) {
        self.gone += self.history.len();
        self.history = VecDeque::new();
    }

    // -- size

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let (cols, rows) = (cols.max(2), rows.max(1));
        if (cols, rows) == (self.cols, self.rows) {
            return;
        }
        match self.main.take() {
            Some((main, pen)) => {
                // The program that has the screen draws it again.
                let mut alt = std::mem::replace(&mut self.screen, main);
                let mine = std::mem::replace(&mut self.pen, pen);
                self.reflow(cols, rows);
                alt.resize(rows, Row::new(cols, BLANK));
                alt.iter_mut().for_each(|r| r.cells.resize(cols, BLANK));
                let main = std::mem::replace(&mut self.screen, alt);
                self.main = Some((main, std::mem::replace(&mut self.pen, mine)));
            }
            None => self.reflow(cols, rows),
        }
        (self.cols, self.rows, self.region) = (cols, rows, (0, rows - 1));
        for p in [&mut self.pen, &mut self.saved] {
            (p.x, p.y, p.full) = (p.x.min(cols - 1), p.y.min(rows - 1), p.full && p.x == cols - 1);
        }
    }

    /// Cuts every line again for this width.
    fn reflow(&mut self, cols: usize, rows: usize) {
        let top = self.history.len();
        let at = (top + self.pen.y, self.pen.x + self.pen.full as usize);
        let same = cols == self.cols;
        let old: Vec<Row> = self.history.drain(..).chain(self.screen.drain(..)).collect();
        let mut out: Vec<Row> = Vec::with_capacity(old.len());
        let (mut new_top, mut new_at) = (0, (0, 0));
        let mut line: Vec<Cell> = Vec::new();
        // Where the cursor and the top of the screen are within the line being put together.
        let (mut cursor, mut head) = (None, None);
        for (n, r) in old.into_iter().enumerate() {
            if same {
                if n == top {
                    new_top = out.len();
                }
                if n == at.0 {
                    new_at = (out.len(), at.1);
                }
                out.push(r);
                continue;
            }
            if n == top {
                head = Some(line.len());
            }
            if n == at.0 {
                cursor = Some(line.len() + at.1);
            }
            let wrapped = r.wrapped;
            line.extend(if wrapped { r } else { r.trimmed() }.cells);
            if wrapped {
                continue;
            }
            let first = out.len();
            let mut from = 0;
            loop {
                let mut to = (from + cols).min(line.len());
                if to < line.len() && line[to].tail() {
                    to -= 1;
                }
                let more = to < line.len();
                let inside = |p: usize| p >= from && (p < to || !more);
                if head.is_some_and(inside) {
                    new_top = out.len();
                    head = None;
                }
                if let Some(p) = cursor.filter(|p| inside(*p)) {
                    new_at = (out.len(), p - from);
                    cursor = None;
                }
                out.push(Row { cells: line[from..to].to_vec(), wrapped: more });
                from = to;
                if !more {
                    break;
                }
            }
            debug_assert!(out.len() > first);
            line.clear();
        }
        let last = out.iter().rposition(|r| r.cells.iter().any(|c| *c != BLANK)).unwrap_or(0).max(new_at.0);
        let new_top = new_top.max((last + 1).saturating_sub(rows)).min(new_at.0);
        out.truncate(new_top + rows);
        self.screen = out.split_off(new_top);
        self.screen.resize(rows, Row::default());
        self.screen.iter_mut().for_each(|r| r.cells.resize(cols, BLANK));
        self.history = out.into_iter().map(Row::trimmed).collect();
        self.forget();
        (self.pen.y, self.pen.x, self.pen.full) = (new_at.0 - new_top, new_at.1.min(cols - 1), new_at.1 >= cols);
    }

    fn forget(&mut self) {
        let extra = self.history.len().saturating_sub(self.keep);
        self.history.drain(..extra);
        self.gone += extra;
    }

    // -- writing

    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            match self.state {
                State::Ground => self.ground(b),
                State::Escape => self.escape(b),
                State::Charset => self.state = State::Ground,
                State::Csi => self.csi(b),
                State::Osc | State::Skip => self.string(b),
            }
        }
    }

    fn ground(&mut self, b: u8) {
        if self.held > 0 {
            if b & 0xc0 == 0x80 {
                self.pending[self.held] = b;
                self.held += 1;
                let want = match self.pending[0] {
                    0xf0.. => 4,
                    0xe0.. => 3,
                    _ => 2,
                };
                if self.held == want {
                    let c = std::str::from_utf8(&self.pending[..want]).ok().and_then(|s| s.chars().next());
                    self.held = 0;
                    self.put(c.unwrap_or('\u{fffd}'));
                }
                return;
            }
            self.held = 0;
            self.put('\u{fffd}');
        }
        match b {
            0x20..=0x7e => self.put(b as char),
            0xc2..=0xf4 => (self.pending[0], self.held) = (b, 1),
            0x80.. => self.put('\u{fffd}'),
            0x1b => self.state = State::Escape,
            b'\r' => (self.pen.x, self.pen.full) = (0, false),
            b'\n' | 0x0b | 0x0c => self.line_feed(),
            0x08 => (self.pen.x, self.pen.full) = (self.pen.x.saturating_sub(1), false),
            b'\t' => (self.pen.x, self.pen.full) = (((self.pen.x / 8 + 1) * 8).min(self.cols - 1), false),
            0x07 => self.bell = true,
            _ => {}
        }
    }

    fn blank(&self) -> Cell {
        Cell { bg: self.pen.bg, ..BLANK }
    }

    fn put(&mut self, c: char) {
        let w = width(c);
        if w == 0 {
            return;
        }
        if self.pen.full || self.pen.x + w > self.cols {
            if self.modes.wrap {
                self.screen[self.pen.y].wrapped = true;
                self.pen.x = 0;
                self.line_feed();
            } else {
                self.pen.x = self.cols - w;
            }
        }
        let (x, y) = (self.pen.x, self.pen.y);
        if self.modes.insert {
            self.shift_right(w);
        }
        let row = &mut self.screen[y].cells;
        // Half of a wide character means nothing.
        if row[x].tail() && x > 0 {
            row[x - 1] = BLANK;
        }
        if row[x + w - 1].wide() && x + w < self.cols {
            row[x + w] = BLANK;
        }
        row[x] = Cell { c, fg: self.pen.fg, bg: self.pen.bg | if w == 2 { WIDE } else { 0 } };
        if w == 2 {
            row[x + 1] = Cell { c: ' ', fg: self.pen.fg, bg: self.pen.bg | TAIL };
        }
        self.pen.full = x + w >= self.cols;
        self.pen.x = (x + w).min(self.cols - 1);
    }

    fn line_feed(&mut self) {
        self.pen.full = false;
        if self.pen.y == self.region.1 {
            self.scroll_up(self.region.0, 1, true);
        } else if self.pen.y + 1 < self.rows {
            self.pen.y += 1;
        }
    }

    /// Rows from `top` to the end of the region move up. `keep`: those that leave the screen are remembered.
    fn scroll_up(&mut self, top: usize, n: usize, keep: bool) {
        let bottom = self.region.1;
        for _ in 0..n.min(bottom + 1 - top) {
            let row = self.screen.remove(top);
            self.screen.insert(bottom, Row::new(self.cols, self.blank()));
            if keep && top == 0 && self.main.is_none() {
                self.history.push_back(row.trimmed());
                self.forget();
            }
        }
    }

    fn scroll_down(&mut self, top: usize, n: usize) {
        let bottom = self.region.1;
        for _ in 0..n.min(bottom + 1 - top) {
            self.screen.remove(bottom);
            self.screen.insert(top, Row::new(self.cols, self.blank()));
        }
    }

    fn shift_right(&mut self, n: usize) {
        let (x, blank, cols) = (self.pen.x, self.blank(), self.cols);
        let cells = &mut self.screen[self.pen.y].cells;
        let n = n.min(cols - x);
        cells.truncate(cols - n);
        cells.splice(x..x, std::iter::repeat_n(blank, n));
    }

    fn escape(&mut self, b: u8) {
        self.state = State::Ground;
        match b {
            b'[' => {
                self.state = State::Csi;
                self.params.clear();
                self.joined.clear();
                (self.private, self.middle) = (0, 0);
            }
            b']' => {
                self.state = State::Osc;
                self.text.clear();
                self.escaped = false;
            }
            b'P' | b'X' | b'^' | b'_' => {
                self.state = State::Skip;
                self.escaped = false;
            }
            b'(' | b')' | b'*' | b'+' | b'#' | b' ' | b'%' => self.state = State::Charset,
            b'7' => self.saved = self.pen,
            b'8' => self.recall(),
            b'D' => self.line_feed(),
            b'E' => {
                self.pen.x = 0;
                self.line_feed();
            }
            b'M' if self.pen.y == self.region.0 => self.scroll_down(self.region.0, 1),
            b'M' => self.pen.y = self.pen.y.saturating_sub(1),
            b'c' => self.reset(),
            _ => {}
        }
    }

    fn recall(&mut self) {
        self.pen = self.saved;
        self.pen.x = self.pen.x.min(self.cols - 1);
        self.pen.y = self.pen.y.min(self.rows - 1);
    }

    fn reset(&mut self) {
        (self.main, self.pen, self.saved) = (None, Pen::default(), Pen::default());
        (self.modes, self.region) = (Modes::default(), (0, self.rows - 1));
        self.screen = vec![Row::new(self.cols, BLANK); self.rows];
    }

    fn string(&mut self, b: u8) {
        let ends = b == 0x07 || self.escaped && b == b'\\';
        if ends {
            if matches!(self.state, State::Osc) {
                self.osc();
            }
            self.text = Vec::new();
            self.state = State::Ground;
        } else if self.escaped || b == 0x18 || b == 0x1a {
            // Something else begins: the end never came.
            self.state = State::Ground;
            if self.escaped {
                self.escape(b);
            }
        } else if b == 0x1b {
            self.escaped = true;
            return;
        } else if matches!(self.state, State::Osc) && self.text.len() < 4096 {
            self.text.push(b);
        }
        self.escaped = false;
    }

    fn osc(&mut self) {
        let text = String::from_utf8_lossy(&self.text);
        if let Some((b"0" | b"2", title)) = text.split_once(';').map(|(k, t)| (k.as_bytes(), t)) {
            self.title = title.chars().filter(|c| !c.is_control()).take(256).collect();
        }
    }

    // -- control sequences

    fn csi(&mut self, b: u8) {
        match b {
            b'0'..=b'9' => {
                if self.params.is_empty() {
                    self.next_param(false);
                }
                let p = self.params.last_mut().unwrap();
                *p = p.saturating_mul(10).saturating_add((b - b'0') as u16);
            }
            b';' | b':' => {
                if self.params.is_empty() {
                    self.next_param(false);
                }
                self.next_param(b == b':');
            }
            b'<'..=b'?' => self.private = b,
            0x20..=0x2f => self.middle = b,
            0x40..=0x7e => {
                self.state = State::Ground;
                self.command(b);
            }
            0x1b => self.state = State::Escape,
            0x18 | 0x1a => self.state = State::Ground,
            // Control characters keep their meaning in the middle of a sequence.
            0x00..=0x1f => {
                self.ground(b);
                self.state = State::Csi;
            }
            _ => self.state = State::Ground,
        }
    }

    fn next_param(&mut self, joined: bool) {
        // Nothing sensible has more, and the rest of the sequence must not end up on the screen.
        if self.params.len() < 32 {
            self.params.push(0);
            self.joined.push(joined);
        }
    }

    /// A parameter that counts: absent and zero both mean one.
    fn count(&self, i: usize) -> usize {
        self.params.get(i).map_or(1, |p| (*p).max(1) as usize)
    }

    fn command(&mut self, b: u8) {
        let (n, kind) = (self.count(0), self.params.first().copied().unwrap_or(0));
        let (w, h) = (self.cols, self.rows);
        match (self.private, self.middle, b) {
            (b'?', 0, b'h' | b'l') => {
                for i in 0..self.params.len() {
                    self.mode(self.params[i], b == b'h');
                }
            }
            (0, 0, b'h' | b'l') if kind == 4 => self.modes.insert = b == b'h',
            // Who are you: a VT220 with colours. The pseudo console waits for this before it shows anything.
            (0, 0, b'c') => self.replies.extend(b"\x1b[?62;22c"),
            (b'>', 0, b'c') => self.replies.extend(b"\x1b[>0;10;1c"),
            (0, 0, b'n') if kind == 5 => self.replies.extend(b"\x1b[0n"),
            (0, 0, b'n') if kind == 6 => {
                let at = format!("\x1b[{};{}R", self.pen.y + 1, self.pen.x + 1);
                self.replies.extend(at.bytes());
            }
            (0, b' ', b'q') => {
                self.modes.caret = match kind {
                    3 | 4 => Caret::Underline,
                    5 | 6 => Caret::Bar,
                    _ => Caret::Block,
                }
            }
            (0, b'!', b'p') => (self.modes, self.region) = (Modes::default(), (0, h - 1)),
            (0, 0, b'm') => self.style(),
            (0, 0, b'A') => {
                self.go(self.pen.x, self.pen.y.saturating_sub(n).max(if self.pen.y >= self.region.0 { self.region.0 } else { 0 }))
            }
            (0, 0, b'B' | b'e') => {
                self.go(self.pen.x, (self.pen.y + n).min(if self.pen.y <= self.region.1 { self.region.1 } else { h - 1 }))
            }
            (0, 0, b'C' | b'a') => self.go(self.pen.x + n, self.pen.y),
            (0, 0, b'D') => self.go(self.pen.x.saturating_sub(n), self.pen.y),
            (0, 0, b'E') => self.go(0, self.pen.y + n),
            (0, 0, b'F') => self.go(0, self.pen.y.saturating_sub(n)),
            (0, 0, b'G' | b'`') => self.go(n - 1, self.pen.y),
            (0, 0, b'd') => self.go(self.pen.x, self.line(n)),
            (0, 0, b'H' | b'f') => self.go(self.count(1) - 1, self.line(n)),
            (0, 0, b'J') => {
                let (x, y) = (self.pen.x, self.pen.y);
                match kind {
                    0 => {
                        self.erase(y, x, w);
                        (y + 1..h).for_each(|y| self.erase(y, 0, w));
                    }
                    1 => {
                        (0..y).for_each(|y| self.erase(y, 0, w));
                        self.erase(y, 0, x + 1);
                    }
                    2 => (0..h).for_each(|y| self.erase(y, 0, w)),
                    3 => self.clear_history(),
                    _ => {}
                }
            }
            (0, 0, b'K') => {
                let (x, y) = (self.pen.x, self.pen.y);
                let (a, b) = [(x, w), (0, x + 1), (0, w)][kind.min(2) as usize];
                self.erase(y, a, b);
            }
            (0, 0, b'X') => self.erase(self.pen.y, self.pen.x, (self.pen.x + n).min(w)),
            (0, 0, b'@') => self.shift_right(n),
            (0, 0, b'P') => {
                let (x, blank) = (self.pen.x, self.blank());
                let cells = &mut self.screen[self.pen.y].cells;
                cells.drain(x..(x + n).min(w));
                cells.resize(w, blank);
            }
            (0, 0, b'L' | b'M') if (self.region.0..=self.region.1).contains(&self.pen.y) => {
                // Taken out of the middle: it does not belong in the history.
                let y = self.pen.y;
                match b {
                    b'L' => self.scroll_down(y, n),
                    _ => self.scroll_up(y, n, false),
                }
            }
            (0, 0, b'S') => self.scroll_up(self.region.0, n, true),
            (0, 0, b'T') => self.scroll_down(self.region.0, n),
            (0, 0, b'r') => {
                let (a, b) = (n - 1, self.params.get(1).map_or(h, |p| if *p == 0 { h } else { *p as usize }).min(h));
                if a + 1 < b {
                    self.region = (a, b - 1);
                    self.go(0, self.line(1));
                }
            }
            (0, 0, b's') => self.saved = self.pen,
            (0, 0, b'u') => self.recall(),
            (0, 0, b'b') => {
                let c = self.screen[self.pen.y].cells[self.pen.x.saturating_sub(!self.pen.full as usize)].c;
                (0..n.min(w)).for_each(|_| self.put(c));
            }
            _ => {}
        }
    }

    fn line(&self, n: usize) -> usize {
        if self.modes.origin { (self.region.0 + n - 1).min(self.region.1) } else { n - 1 }
    }

    fn go(&mut self, x: usize, y: usize) {
        (self.pen.x, self.pen.y, self.pen.full) = (x.min(self.cols - 1), y.min(self.rows - 1), false);
    }

    fn erase(&mut self, y: usize, from: usize, to: usize) {
        let blank = self.blank();
        let row = &mut self.screen[y];
        row.cells[from..to].fill(blank);
        if to == self.cols {
            row.wrapped = false;
        }
        self.pen.full = false;
    }

    fn mode(&mut self, n: u16, on: bool) {
        let m = &mut self.modes;
        match n {
            1 => m.app_cursor = on,
            6 => {
                m.origin = on;
                self.go(0, self.line(1));
            }
            7 => m.wrap = on,
            25 => m.cursor = on,
            1000 => m.mouse = if on { Mouse::Clicks } else { Mouse::None },
            1002 => m.mouse = if on { Mouse::Drags } else { Mouse::None },
            1003 => m.mouse = if on { Mouse::All } else { Mouse::None },
            1004 => m.focus = on,
            1006 => m.sgr_mouse = on,
            2004 => m.bracketed = on,
            47 | 1047 | 1049 => self.alternate_screen(on),
            _ => {}
        }
    }

    fn alternate_screen(&mut self, on: bool) {
        match (on, self.main.is_some()) {
            (true, false) => {
                let blank = vec![Row::new(self.cols, BLANK); self.rows];
                self.main = Some((std::mem::replace(&mut self.screen, blank), self.pen));
            }
            (false, true) => {
                if let Some((s, p)) = self.main.take() {
                    (self.screen, self.pen) = (s, p);
                }
            }
            _ => return,
        }
        self.region = (0, self.rows - 1);
    }

    fn style(&mut self) {
        if self.params.is_empty() {
            self.params.push(0);
            self.joined.push(false);
        }
        let mut i = 0;
        while let Some(&p) = self.params.get(i) {
            // What hangs from this one by colons: `4:3` is a curly underline, not an underline and italics.
            let own = 1 + self.joined[i + 1..].iter().take_while(|j| **j).count();
            let first = self.params.get(i + 1).copied();
            let mut used = own;
            let (fg, bg) = (&mut self.pen.fg, &mut self.pen.bg);
            match p {
                0 => (*fg, *bg) = (0, 0),
                1 => *fg |= BOLD,
                2 => *fg |= DIM,
                3 => *fg |= ITALIC,
                4 if own > 1 && first == Some(0) => *fg &= !UNDERLINE,
                4 | 21 => *fg |= UNDERLINE,
                7 => *fg |= INVERSE,
                9 => *fg |= STRIKE,
                22 => *fg &= !(BOLD | DIM),
                23 => *fg &= !ITALIC,
                24 => *fg &= !UNDERLINE,
                27 => *fg &= !INVERSE,
                29 => *fg &= !STRIKE,
                30..=37 => *fg = *fg & !COLOUR | INDEXED | (p - 30) as u32,
                39 => *fg &= !COLOUR,
                40..=47 => *bg = INDEXED | (p - 40) as u32,
                49 => *bg = 0,
                90..=97 => *fg = *fg & !COLOUR | INDEXED | (p - 82) as u32,
                100..=107 => *bg = INDEXED | (p - 92) as u32,
                38 | 48 | 58 => {
                    let rest = &self.params[i + 1..];
                    let colour = match rest {
                        [5, n, ..] => {
                            used = used.max(3);
                            Some(INDEXED | (*n as u32 & 0xff))
                        }
                        // With colons there is a place for a colour space before the three numbers.
                        [2, _, r, g, b, ..] if own >= 6 => Some(direct((*r, *g, *b))),
                        [2, r, g, b, ..] => {
                            used = used.max(5);
                            Some(direct((*r, *g, *b)))
                        }
                        _ => None,
                    };
                    match (p, colour) {
                        (38, Some(c)) => *fg = *fg & !COLOUR | c,
                        (48, Some(c)) => *bg = c,
                        _ => {}
                    }
                }
                _ => {}
            }
            i += used;
        }
    }
}

fn direct((r, g, b): (u16, u16, u16)) -> u32 {
    let v = |c: u16| c.min(255) as u32;
    DIRECT | v(r) << 16 | v(g) << 8 | v(b)
}

/// How many cells a character takes.
pub fn width(c: char) -> usize {
    const NONE: &[(u32, u32)] = &[
        (0x0300, 0x036f),
        (0x0483, 0x0489),
        (0x0591, 0x05bd),
        (0x0610, 0x061a),
        (0x064b, 0x065f),
        (0x1ab0, 0x1aff),
        (0x1dc0, 0x1dff),
        (0x200b, 0x200f),
        (0x202a, 0x202e),
        (0x2060, 0x2064),
        (0x20d0, 0x20ff),
        (0xfe00, 0xfe0f),
        (0xfe20, 0xfe2f),
        (0xfeff, 0xfeff),
        (0x1f3fb, 0x1f3ff),
        (0xe0000, 0xe01ef),
    ];
    const TWO: &[(u32, u32)] = &[
        (0x1100, 0x115f),
        (0x231a, 0x231b),
        (0x23e9, 0x23ec),
        (0x23f0, 0x23f0),
        (0x23f3, 0x23f3),
        (0x25fd, 0x25fe),
        (0x2614, 0x2615),
        (0x2648, 0x2653),
        (0x267f, 0x267f),
        (0x2693, 0x2693),
        (0x26a1, 0x26a1),
        (0x26aa, 0x26ab),
        (0x26bd, 0x26be),
        (0x26c4, 0x26c5),
        (0x26ce, 0x26ce),
        (0x26d4, 0x26d4),
        (0x26ea, 0x26ea),
        (0x26f2, 0x26f3),
        (0x26f5, 0x26f5),
        (0x26fa, 0x26fa),
        (0x26fd, 0x26fd),
        (0x2705, 0x2705),
        (0x270a, 0x270b),
        (0x2728, 0x2728),
        (0x274c, 0x274c),
        (0x274e, 0x274e),
        (0x2753, 0x2755),
        (0x2757, 0x2757),
        (0x2795, 0x2797),
        (0x27b0, 0x27b0),
        (0x27bf, 0x27bf),
        (0x2b1b, 0x2b1c),
        (0x2b50, 0x2b50),
        (0x2b55, 0x2b55),
        (0x2e80, 0x303e),
        (0x3041, 0x33ff),
        (0x3400, 0x4dbf),
        (0x4e00, 0xa4cf),
        (0xa960, 0xa97f),
        (0xac00, 0xd7a3),
        (0xf900, 0xfaff),
        (0xfe30, 0xfe6f),
        (0xff00, 0xff60),
        (0xffe0, 0xffe6),
        (0x1f004, 0x1f004),
        (0x1f0cf, 0x1f0cf),
        (0x1f18e, 0x1f18e),
        (0x1f191, 0x1f19a),
        (0x1f200, 0x1f320),
        (0x1f32d, 0x1f335),
        (0x1f337, 0x1f37c),
        (0x1f37e, 0x1f393),
        (0x1f3a0, 0x1f3ca),
        (0x1f3cf, 0x1f3d3),
        (0x1f3e0, 0x1f3f0),
        (0x1f3f4, 0x1f3f4),
        (0x1f3f8, 0x1f43e),
        (0x1f440, 0x1f440),
        (0x1f442, 0x1f4fc),
        (0x1f4ff, 0x1f53d),
        (0x1f54b, 0x1f567),
        (0x1f57a, 0x1f57a),
        (0x1f595, 0x1f596),
        (0x1f5a4, 0x1f5a4),
        (0x1f5fb, 0x1f64f),
        (0x1f680, 0x1f6c5),
        (0x1f6cc, 0x1f6cc),
        (0x1f6d0, 0x1f6d2),
        (0x1f6d5, 0x1f6d7),
        (0x1f6dc, 0x1f6df),
        (0x1f6eb, 0x1f6ec),
        (0x1f6f4, 0x1f6fc),
        (0x1f7e0, 0x1f7eb),
        (0x1f90c, 0x1f93a),
        (0x1f93c, 0x1f945),
        (0x1f947, 0x1f9ff),
        (0x1fa70, 0x1faff),
        (0x20000, 0x3fffd),
    ];
    let v = c as u32;
    if v < 0x300 {
        return 1;
    }
    let within = |t: &[(u32, u32)]| {
        t.binary_search_by(|(a, b)| {
            if v < *a {
                std::cmp::Ordering::Greater
            } else if v > *b {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
    };
    if within(NONE) {
        0
    } else if within(TWO) {
        2
    } else {
        1
    }
}

/// The bytes a key sends. `mods`: 1 for Shift, 2 for Alt, 4 for Control.
pub fn key(k: Key, mods: u8, modes: &Modes) -> Vec<u8> {
    let letter = |c: char| match (mods, modes.app_cursor) {
        (0, true) => format!("\x1bO{c}"),
        (0, false) => format!("\x1b[{c}"),
        _ => format!("\x1b[1;{}{c}", mods + 1),
    };
    let number = |n: u8| if mods == 0 { format!("\x1b[{n}~") } else { format!("\x1b[{n};{}~", mods + 1) };
    match k {
        Key::Up => letter('A'),
        Key::Down => letter('B'),
        Key::Right => letter('C'),
        Key::Left => letter('D'),
        Key::End => letter('F'),
        Key::Home => letter('H'),
        Key::Insert => number(2),
        Key::Delete => number(3),
        Key::PageUp => number(5),
        Key::PageDown => number(6),
        Key::BackTab => "\x1b[Z".into(),
        Key::F(n @ 1..=4) if mods == 0 => format!("\x1bO{}", (b'O' + n) as char),
        Key::F(n @ 1..=4) => format!("\x1b[1;{}{}", mods + 1, (b'O' + n) as char),
        Key::F(n) => number([15, 17, 18, 19, 20, 21, 23, 24][(n as usize - 5).min(7)]),
    }
    .into_bytes()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    Insert,
    Delete,
    PageUp,
    PageDown,
    BackTab,
    F(u8),
}

/// What a move of the mouse, a click or a turn of the wheel sends. `button`: 0 to 2, 3 for none, 64 and 65 for the wheel. The
/// place counts from 0.
pub fn mouse(button: u8, down: bool, moved: bool, mods: u8, (x, y): (usize, usize), modes: &Modes) -> Vec<u8> {
    let code = button + if moved { 32 } else { 0 } + (mods & 1) * 4 + (mods >> 1 & 1) * 8 + (mods >> 2 & 1) * 16;
    if modes.sgr_mouse {
        return format!("\x1b[<{code};{};{}{}", x + 1, y + 1, if down { 'M' } else { 'm' }).into_bytes();
    }
    let at = |v: usize| (v + 33).min(255) as u8;
    vec![0x1b, b'[', b'M', 32 + if down { code } else { code | 3 }, at(x), at(y)]
}

/// Text as it is typed when it comes from the clipboard. Nothing in it may pass for a command to the terminal.
pub fn pasted(text: &str, modes: &Modes) -> Vec<u8> {
    let clean: String =
        text.replace("\r\n", "\r").replace('\n', "\r").chars().filter(|c| !c.is_control() || matches!(c, '\r' | '\t')).collect();
    if modes.bracketed { format!("\x1b[200~{clean}\x1b[201~") } else { clean }.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(cols: usize, rows: usize, s: &str) -> Term {
        let mut t = Term::new(cols, rows, 100);
        t.feed(s.as_bytes());
        t
    }

    fn lines(t: &Term) -> Vec<String> {
        let (a, b) = t.span();
        let text = |n| t.row(n).unwrap().cells.iter().filter(|c| !c.tail()).map(|c| c.c).collect::<String>();
        let mut all: Vec<String> = (a..b).map(|n| text(n).trim_end().to_owned()).collect();
        while all.last().is_some_and(String::is_empty) {
            all.pop();
        }
        all
    }

    #[test]
    fn text_wraps_and_scrolls_into_the_history() {
        let t = term(5, 2, "abcdefg\r\nhi\r\njk");
        assert_eq!(lines(&t), ["abcde", "fg", "hi", "jk"]);
        assert_eq!((t.top(), t.cursor()), (2, (2, 1)));
        assert!(t.row(0).unwrap().wrapped && !t.row(1).unwrap().wrapped);
    }

    #[test]
    fn the_last_column_waits_for_the_next_character() {
        let t = term(5, 2, "abcde\r\nx");
        assert_eq!(lines(&t), ["abcde", "x"]);
    }

    #[test]
    fn the_history_has_an_end_and_rows_keep_their_number() {
        let mut t = Term::new(4, 1, 3);
        (0..10).for_each(|i| t.feed(format!("{i}\r\n").as_bytes()));
        assert_eq!((t.span(), t.top()), ((7, 11), 10));
        assert_eq!(t.row(7).unwrap().cells[0].c, '7');
        assert!(t.row(6).is_none());
    }

    #[test]
    fn characters_come_in_pieces() {
        let mut t = Term::new(10, 1, 0);
        "é日x".bytes().for_each(|b| t.feed(&[b]));
        assert_eq!(lines(&t), ["é日x"]);
        assert_eq!(t.cursor(), (4, 0));
        t.feed(b"\xff\xc3x");
        assert_eq!(lines(&t), ["é日x\u{fffd}\u{fffd}x"]);
    }

    #[test]
    fn a_wide_character_never_stays_in_half() {
        assert_eq!(lines(&term(6, 1, "日本\x1b[2Gx")), [" x本"]);
        assert_eq!(lines(&term(6, 1, "日本\x1b[1Gx")), ["x 本"]);
        assert_eq!(lines(&term(3, 2, "ab日")), ["ab", "日"]);
    }

    #[test]
    fn colours_and_styles() {
        let t = term(9, 1, "\x1b[1;31ma\x1b[38;5;200;48;2;1;2;3mb\x1b[0mc\x1b[38:2::9:8:7md\x1b[4:3me\x1b[24;97mf\x1b[m");
        let c = |i: usize| t.row(0).unwrap().cells[i];
        assert!(c(0).has(BOLD) && c(0).ink() == Paint::Indexed(1));
        assert!(c(1).has(BOLD) && c(1).ink() == Paint::Indexed(200) && c(1).ground() == Paint::Rgb(1, 2, 3));
        assert_eq!((c(2).ink(), c(2).ground(), c(2).has(BOLD)), (Paint::Default, Paint::Default, false));
        assert_eq!(c(3).ink(), Paint::Rgb(9, 8, 7));
        assert!(c(4).has(UNDERLINE) && !c(4).has(ITALIC));
        assert!(!c(5).has(UNDERLINE) && c(5).ink() == Paint::Indexed(15));
    }

    #[test]
    fn erasing_inserting_and_deleting() {
        assert_eq!(lines(&term(6, 1, "abcdef\x1b[3G\x1b[2P")), ["abef"]);
        assert_eq!(lines(&term(6, 1, "abcdef\x1b[3G\x1b[2@")), ["ab  cd"]);
        assert_eq!(lines(&term(6, 1, "abcdef\x1b[3G\x1b[2X")), ["ab  ef"]);
        assert_eq!(lines(&term(6, 1, "abcdef\x1b[3G\x1b[K")), ["ab"]);
        assert_eq!(lines(&term(3, 3, "a\r\nb\r\nc\x1b[2;1H\x1b[L")), ["a", "", "b"]);
        // Nothing of a deleted line belongs in the history.
        let t = term(3, 3, "a\r\nb\r\nc\x1b[1;1H\x1b[M");
        assert_eq!((lines(&t), t.top()), (vec!["b".to_owned(), "c".into()], 0));
        assert_eq!(lines(&term(3, 2, "a\r\nb\x1b[2J\x1b[Hc")), ["c"]);
    }

    #[test]
    fn only_the_region_scrolls() {
        let t = term(3, 4, "a\r\nb\r\nc\r\nd\x1b[2;3r\x1b[3;1H\nx");
        assert_eq!((lines(&t), t.top()), (vec!["a".to_owned(), "c".into(), "x".into(), "d".into()], 0));
    }

    #[test]
    fn an_editor_gives_the_screen_back() {
        let mut t = term(5, 2, "sh\x1b[?1049h\x1b[Hvim\r\n\n\n\n");
        assert!(t.alternate() && t.top() == 0);
        t.resize(8, 3);
        t.feed(b"\x1b[?1049l!");
        assert_eq!((lines(&t), t.alternate()), (vec!["sh!".to_owned()], false));
    }

    #[test]
    fn lines_are_cut_again_when_the_width_changes() {
        let mut t = term(6, 3, "hello world\r\nxy");
        assert_eq!(lines(&t), ["hello", "world", "xy"]);
        t.resize(20, 3);
        assert_eq!(lines(&t), ["hello world", "xy"]);
        assert_eq!(t.cursor(), (2, 1));
        t.resize(4, 3);
        assert_eq!(lines(&t), ["hell", "o wo", "rld", "xy"]);
        assert_eq!((t.top(), t.cursor()), (1, (2, 2)));
        t.resize(20, 5);
        assert_eq!(lines(&t), ["hello world", "xy"]);
    }

    #[test]
    fn emptiness_goes_first_when_the_height_shrinks() {
        let mut t = term(5, 6, "a\r\nb");
        t.resize(5, 2);
        assert_eq!((lines(&t), t.top(), t.cursor()), (vec!["a".to_owned(), "b".into()], 0, (1, 1)));
        t.resize(5, 1);
        assert_eq!((t.top(), t.cursor()), (1, (1, 0)));
        t.resize(5, 4);
        assert_eq!((t.top(), t.cursor()), (1, (1, 0)));
    }

    #[test]
    fn questions_are_answered() {
        let t = term(9, 3, "ab\x1b[c\x1b[6n");
        assert_eq!(t.replies, b"\x1b[?62;22c\x1b[1;3R");
    }

    #[test]
    fn strings_end_and_titles_are_plain_text() {
        let t = term(9, 1, "\x1b]0;a title\x07x\x1b]2;other\x1b\\y\x1bPjunk\x1b\\z\x1b]8;;http://a\x1b\\w");
        assert_eq!((lines(&t), t.title.as_str()), (vec!["xyzw".to_owned()], "other"));
        // One that never ends does not swallow the next command.
        assert_eq!(lines(&term(9, 1, "ab\x1b]0;x\x1b[1Gz")), ["zb"]);
    }

    #[test]
    fn selections_join_wrapped_lines() {
        let t = term(5, 4, "abcdefg\r\nhi  \r\njk");
        assert_eq!(t.copy((0, 1), (3, 0)), "bcdefg\nhi\nj");
        assert_eq!(t.copy((3, 0), (0, 1)), "bcdefg\nhi\nj");
        assert_eq!(term(20, 1, "see (C:\\a-b.txt) now").word((0, 8)), (5, 14));
    }

    #[test]
    fn keys_and_mouse_speak_xterm() {
        let mut m = Modes::default();
        assert_eq!(key(Key::Up, 0, &m), b"\x1b[A");
        assert_eq!(key(Key::Left, 4, &m), b"\x1b[1;5D");
        assert_eq!(key(Key::F(1), 0, &m), b"\x1bOP");
        assert_eq!(key(Key::F(12), 0, &m), b"\x1b[24~");
        assert_eq!(key(Key::Delete, 1, &m), b"\x1b[3;2~");
        m.app_cursor = true;
        assert_eq!(key(Key::Up, 0, &m), b"\x1bOA");
        assert_eq!(mouse(0, true, false, 0, (2, 1), &m), b"\x1b[M #\"");
        m.sgr_mouse = true;
        assert_eq!(mouse(0, false, false, 4, (2, 1), &m), b"\x1b[<16;3;2m");
    }

    #[test]
    fn what_is_pasted_cannot_give_orders() {
        let mut m = Modes::default();
        assert_eq!(pasted("a\r\nb\nc\x1b[201~\x03", &m), b"a\rb\rc[201~");
        m.bracketed = true;
        assert_eq!(pasted("a", &m), b"\x1b[200~a\x1b[201~");
    }

    #[test]
    fn nothing_sent_can_bring_it_down() {
        // Every command with parameters that make no sense, at every size, after every other.
        let mut seed = 7u32;
        let mut next = |n: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) % n
        };
        let mut t = Term::new(7, 4, 10);
        for i in 0..60_000 {
            let finals = b"ABCDEFGHJKLMPSTXabcdefghlmnqrsu@`";
            match next(8) {
                0 => t.feed("日é\u{301}🙂".as_bytes()),
                1 => t.feed(&[next(256) as u8]),
                2 => t.feed(b"some text that is long\r\n"),
                3 => t.feed(format!("\x1b[?{}{}", [1049, 6, 7, 25][next(4) as usize], ['h', 'l'][next(2) as usize]).as_bytes()),
                4 if i % 50 == 0 => t.resize(1 + next(12) as usize, 1 + next(8) as usize),
                _ => t.feed(format!("\x1b[{};{}{}", next(12), next(70000), finals[next(finals.len() as u32) as usize] as char).as_bytes()),
            }
            t.replies.clear();
            let (c, r) = t.size();
            assert!(t.cursor().0 < c && t.cursor().1 < r && t.screen.len() == r && t.screen.iter().all(|x| x.cells.len() == c));
        }
    }
}
