//! What a terminal does with keys, the mouse, and what its program writes.

use std::time::Instant;

use oedess_core::text::S;
use oedess_core::vt::{self, Key, Mouse, Term};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

use super::*;
use crate::sys::pty::{self, Bell, Pty};
use crate::views::terminal::{Place, TerminalView, fits, inside};

pub(super) struct Session {
    pub id: usize,
    term: Term,
    /// None once the program has ended, or if it never started.
    pty: Option<Pty>,
    name: String,
    /// The first row in sight, when it is not the latest ones that are.
    first: Option<usize>,
    picked: Option<(Place, Place)>,
    /// A turn of the wheel that was not worth a line yet.
    wheel: f32,
    /// The cell the mouse was last told to be in.
    told: Option<(usize, usize)>,
    began: Instant,
    /// When it last wrote, and how many times in a row without a pause.
    wrote: (Instant, u32),
}

impl Session {
    pub fn title(&self) -> &str {
        // Shells announce the path of their own executable: their name says more.
        let t = self.term.title.trim();
        if t.is_empty() || t.to_lowercase().ends_with(".exe") { &self.name } else { t }
    }

    pub fn busy(&self) -> bool {
        self.pty.as_ref().is_some_and(Pty::busy)
    }

    fn first(&self) -> usize {
        self.first.map_or(self.term.top(), |f| f.clamp(self.term.span().0, self.term.top()))
    }

    pub fn view(&self, cell: (f32, f32), front: bool) -> TerminalView<'_> {
        TerminalView { term: &self.term, first: self.first(), picked: self.picked, cell, front: front && self.pty.is_some() }
    }

    fn write(&self, bytes: &[u8]) {
        if let Some(p) = &self.pty {
            p.write(bytes);
        }
    }

    fn scroll(&mut self, lines: i32) {
        let (from, top) = (self.term.span().0, self.term.top());
        let to = self.first().saturating_add_signed(lines as isize).clamp(from, top);
        self.first = (to < top).then_some(to);
    }

    fn copied(&self) -> Option<String> {
        let (a, b) = self.picked?;
        Some(self.term.copy(a, b)).filter(|t| !t.is_empty())
    }

    /// The place under a point of the window, within the screen.
    fn place(&self, (x, y): (i32, i32)) -> Place {
        let (cols, rows) = self.term.size();
        (self.first() + y.clamp(0, rows as i32 - 1) as usize, x.clamp(0, cols as i32 - 1) as usize)
    }
}

impl Suite {
    pub(super) fn know_shells(&mut self) {
        if self.shells.is_empty() {
            self.shells = pty::shells(&self.cfg.terminal.shell);
        }
    }

    fn grid(&self, i: usize) -> (usize, usize) {
        let w = &self.wins[i];
        fits(inside(w.body()), self.cell, w.s.scale)
    }

    pub(super) fn session(&mut self, i: usize, id: usize, folder: &str, shell: usize) -> Session {
        self.know_shells();
        let (cols, rows) = self.grid(i);
        let mut term = Term::new(cols, rows, self.cfg.terminal.scrollback as usize);
        let home = std::env::var("USERPROFILE").unwrap_or_default();
        let folder = if folder.is_empty() { &home } else { folder };
        let bell = Bell { window: self.host.0 as isize, message: WM_PTY, id };
        let chosen = self.shells.get(shell).cloned();
        let (name, command) = chosen.map_or((String::new(), String::new()), |s| (s.name, s.command));
        let pty = Pty::start(&command, folder, (cols, rows), bell)
            .inspect_err(|e| {
                let text = S::ShellFailed.get(self.lang).replace("{}", &command);
                term.feed(format!("{text}\r\n{}\r\n", e.message()).as_bytes());
            })
            .ok();
        Session {
            id,
            term,
            pty,
            name,
            first: None,
            picked: None,
            wheel: 0.0,
            told: None,
            began: Instant::now(),
            wrote: (Instant::now(), 0),
        }
    }

    fn session_mut(&mut self, i: usize) -> Option<&mut Session> {
        let w = &mut self.wins[i];
        match &mut w.tabs {
            Tabs::Terminal(v) => v.get_mut(w.at),
            Tabs::Files(_) | Tabs::Music(_) | Tabs::Servers(_) => None,
        }
    }

    /// Gives the terminal of this window the rows and columns that fit.
    pub(super) fn fit(&mut self, i: usize) {
        if self.wins[i].hidden || self.wins[i].tabs.kind() != Kind::Terminal {
            return;
        }
        let (cols, rows) = self.grid(i);
        let Some(s) = self.session_mut(i).filter(|s| s.term.size() != (cols, rows)) else { return };
        s.term.resize(cols, rows);
        (s.picked, s.first) = (None, None);
        if let Some(p) = &s.pty {
            p.resize(cols, rows);
        }
        self.wins[i].touch();
    }

    /// A program that writes without a pause wakes us for every line. Once per picture is enough: what it writes meanwhile
    /// waits. The first few times are answered at once, for what is typed to show without delay.
    pub(super) fn flooded(&mut self, id: usize) -> bool {
        let now = Instant::now();
        let found = self.wins.iter_mut().find_map(|w| match &mut w.tabs {
            Tabs::Terminal(v) => v.iter_mut().find(|s| s.id == id).map(|s| (s, w.hidden)),
            Tabs::Files(_) | Tabs::Music(_) | Tabs::Servers(_) => None,
        });
        let Some((s, hidden)) = found else { return false };
        let on = now - s.wrote.0 < Duration::from_millis(if hidden { 60 } else { 20 });
        s.wrote = (now, if on { s.wrote.1 + 1 } else { 0 });
        let flood = s.wrote.1 > 5;
        if flood {
            self.floods.push((id, now + if hidden { Duration::from_millis(50) } else { LAZY }));
        }
        flood
    }

    /// A program has written something, or has ended.
    pub(super) fn heard(&mut self, id: usize, ended: bool) {
        let mut buf = std::mem::take(&mut self.buf);
        let lang = self.lang;
        let mut gone = None;
        for (i, w) in self.wins.iter_mut().enumerate() {
            let Tabs::Terminal(v) = &mut w.tabs else { continue };
            let Some((n, s)) = v.iter_mut().enumerate().find(|(_, s)| s.id == id) else { continue };
            let Some(p) = &s.pty else { break };
            p.take(&mut buf);
            let (top, title) = (s.term.top(), s.term.title.clone());
            let before = s.term.cursor().1;
            s.term.feed(&buf);
            if !s.term.replies.is_empty() {
                let replies = std::mem::take(&mut s.term.replies);
                p.write(&replies);
            }
            if ended {
                let code = p.exit_code();
                // One that fails at once has something to say: its tab stays.
                if code == 0 || s.began.elapsed() > Duration::from_secs(2) && code != 0xc000_0142 {
                    gone = Some((i, n));
                } else {
                    let text = S::ShellEnded.get(lang).replace("{}", &code.to_string());
                    s.term.feed(format!("\r\n\x1b[2m{text}\x1b[m").as_bytes());
                }
                s.pty = None;
            }
            // What was picked has scrolled out of what is known.
            if s.picked.is_some_and(|(a, b)| a.0.min(b.0) < s.term.span().0) {
                s.picked = None;
            }
            if n == w.at && !buf.is_empty() || ended {
                // A character typed only changes the line of the cursor, as long as nothing else waits to be drawn.
                let small = buf.len() < 256 && !ended && top == s.term.top() && only_line(&buf);
                let alone = !w.s.dirty && small && s.first.is_none();
                let now = s.term.cursor().1;
                w.s.touched = alone.then(|| Self::band(w.s.scale, self.cell, before.min(now), before.max(now)));
                w.s.dirty = true;
            }
            if s.term.title != title {
                w.touch();
                self.name(i);
            }
            break;
        }
        // Kept for the next time, unless a flood has made it huge.
        if buf.capacity() > 256 << 10 {
            buf = Vec::new();
        }
        self.buf = buf;
        if let Some((i, n)) = gone {
            self.close_tab(i, n);
        }
    }

    /// Top and bottom of these rows, in pixels.
    fn band(scale: f32, cell: (f32, f32), from: usize, to: usize) -> (i32, i32) {
        let top = (inside(Rect::new(0.0, STRIP, 100.0, 100.0)).y * scale).round();
        let h = cell_px(cell, scale).1;
        ((top + from as f32 * h) as i32, (top + (to + 1) as f32 * h) as i32 + 1)
    }

    /// Text as if it had been typed.
    pub(super) fn send(&mut self, i: usize, text: &str) {
        if let Some(s) = self.session_mut(i) {
            (s.first, s.picked) = (None, None);
            s.write(text.as_bytes());
        }
        self.wins[i].quick = true;
    }

    pub(super) fn focus_told(&mut self, i: usize, on: bool) {
        if let Some(s) = self.session_mut(i).filter(|s| s.term.modes.focus) {
            s.write(if on { b"\x1b[I" } else { b"\x1b[O" });
        }
    }

    fn copy(&mut self, i: usize) -> bool {
        let h = self.wins[i].s.hwnd;
        let Some(s) = self.session_mut(i) else { return false };
        let Some(t) = s.copied() else { return false };
        clipboard::set_text(h, &t.replace('\n', "\r\n"));
        s.picked = None;
        self.wins[i].touch();
        true
    }

    fn paste(&mut self, i: usize) {
        let text = clipboard::text().or_else(|| Some(quoted(&clipboard::files()?.0)));
        let Some(text) = text.filter(|t| !t.is_empty()) else { return };
        // A program that asks to be told what is pasted does not run it line by line.
        let told = self.session_mut(i).is_some_and(|s| s.term.modes.bracketed);
        let several = !told && text.trim_end().contains(['\n', '\r']);
        self.wins[i].clip = text;
        if several {
            self.doubt(i, Doubt::Paste);
        } else {
            self.paste_for_good(i);
        }
    }

    pub(super) fn paste_for_good(&mut self, i: usize) {
        let text = std::mem::take(&mut self.wins[i].clip);
        if let Some(s) = self.session_mut(i) {
            s.first = None;
            s.write(&vt::pasted(&text, &s.term.modes));
        }
    }

    pub(super) fn terminal_landed(&mut self, i: usize, files: &[String]) {
        if let Some(s) = self.session_mut(i) {
            s.write(&vt::pasted(&quoted(files), &s.term.modes));
        }
    }

    fn zoom(&mut self, size: f32) {
        self.size = size.clamp(7.0, 40.0);
        if let Err(e) = self.set_font() {
            crate::log(&format!("windows: {e}"));
        }
        self.wins.iter_mut().for_each(Win::touch);
    }

    pub(super) fn terminal_key(&mut self, i: usize, vk: VIRTUAL_KEY, m: Mods) {
        let page = self.wins[i].tabs.len().min(1) as i32 * self.grid(i).1 as i32;
        let shortcut = m.ctrl && !m.alt;
        let done = match vk {
            VK_C if shortcut => self.copy(i) || m.shift,
            VK_V if shortcut => {
                self.paste(i);
                true
            }
            VK_INSERT if m.shift => {
                self.paste(i);
                true
            }
            VK_OEM_PLUS | VK_ADD if shortcut => {
                self.zoom(self.size + 1.0);
                true
            }
            VK_OEM_MINUS | VK_SUBTRACT if shortcut => {
                self.zoom(self.size - 1.0);
                true
            }
            VK_0 | VK_NUMPAD0 if shortcut => {
                self.zoom(self.cfg.terminal.size);
                true
            }
            VK_PRIOR | VK_NEXT if m.shift => {
                let by = if vk == VK_PRIOR { 1 - page } else { page - 1 };
                if let Some(s) = self.session_mut(i) {
                    s.scroll(by);
                }
                true
            }
            VK_RETURN if self.session_mut(i).is_some_and(|s| s.pty.is_none()) => {
                let at = self.wins[i].at;
                self.close_tab(i, at);
                return;
            }
            VK_MBUTTON => {
                // On a tab, the middle button closes it.
                let w = &self.wins[i];
                let at = w.pointer();
                let tab = w.s.nodes.iter().find(|n| n.rect.contains(at.0, at.1)).and_then(|n| n.action.clone());
                if let Some(Action::Suite(Do::Tab(n))) = tab {
                    self.act(i, Do::CloseTab(n));
                }
                true
            }
            _ => false,
        };
        if done {
            self.wins[i].swallow = true;
            self.wins[i].touch();
            return;
        }
        let key = match vk {
            VK_UP => Key::Up,
            VK_DOWN => Key::Down,
            VK_LEFT => Key::Left,
            VK_RIGHT => Key::Right,
            VK_HOME => Key::Home,
            VK_END => Key::End,
            VK_INSERT => Key::Insert,
            VK_DELETE => Key::Delete,
            VK_PRIOR => Key::PageUp,
            VK_NEXT => Key::PageDown,
            VK_TAB if m.shift => Key::BackTab,
            VIRTUAL_KEY(k @ 0x70..=0x7b) => Key::F((k - 0x6f) as u8),
            _ => return,
        };
        let w = &mut self.wins[i];
        w.swallow = key == Key::BackTab;
        w.quick = true;
        if let Some(s) = self.session_mut(i) {
            let moved = s.first.take().is_some() | s.picked.take().is_some();
            s.write(&vt::key(key, m.bits(), &s.term.modes));
            if moved {
                self.wins[i].touch();
            }
        }
    }

    pub(super) fn terminal_typed(&mut self, i: usize, c: char) {
        let held = Mods::now();
        // Terminals and Windows disagree about which of the two erases a word.
        let c = match c {
            '\u{8}' => '\u{7f}',
            '\u{7f}' if held.ctrl => '\u{8}',
            c => c,
        };
        let moved = self.session_mut(i).is_some_and(|s| s.first.is_some() || s.picked.is_some());
        self.send(i, c.encode_utf8(&mut [0; 4]));
        if moved {
            self.wins[i].touch();
        }
    }

    fn at(&self, i: usize, at: (f32, f32)) -> (i32, i32) {
        cell_at(at, self.wins[i].body(), self.cell, self.wins[i].s.scale)
    }

    /// Tells the program about the mouse, if it cares. Shift keeps it for us.
    fn report(&mut self, i: usize, at: (f32, f32), button: u8, down: bool, moved: bool) -> bool {
        let m = Mods::now();
        let at = self.at(i, at);
        let Some(s) = self.session_mut(i) else { return false };
        let mode = s.term.modes.mouse;
        if mode == Mouse::None || m.shift || s.first.is_some() || s.pty.is_none() {
            return false;
        }
        let (cols, rows) = s.term.size();
        let cell = (at.0.clamp(0, cols as i32 - 1) as usize, at.1.clamp(0, rows as i32 - 1) as usize);
        if moved && s.told.replace(cell) == Some(cell) {
            return true;
        }
        s.write(&vt::mouse(button, down, moved, m.bits(), cell, &s.term.modes));
        true
    }

    pub(super) fn terminal_pressed(&mut self, i: usize, at: (f32, f32), right: bool) {
        if at.1 < STRIP || self.report(i, at, if right { 2 } else { 0 }, true, false) {
            return;
        }
        if right {
            if !self.copy(i) {
                self.paste(i);
            }
            return;
        }
        let cell = self.at(i, at);
        let clicks = self.wins[i].clicks.0;
        let Some(s) = self.session_mut(i) else { return };
        let (n, x) = s.place(cell);
        s.picked = match clicks {
            1 => None,
            2 => {
                let (a, b) = s.term.word((n, x));
                Some(((n, a), (n, b)))
            }
            _ => Some(((n, 0), (n, s.term.size().0 - 1))),
        };
        s.told = Some((x, n));
    }

    pub(super) fn terminal_moved(&mut self, i: usize, at: (f32, f32)) {
        let Some(from) = self.wins[i].down.filter(|_| self.wins[i].s.input.pressed.is_none()) else {
            let all = self.session_mut(i).is_some_and(|s| s.term.modes.mouse == Mouse::All);
            if all && at.1 > STRIP {
                self.report(i, at, 3, true, true);
            }
            return;
        };
        let mode = self.session_mut(i).map_or(Mouse::None, |s| s.term.modes.mouse);
        if mode != Mouse::None && !Mods::now().shift {
            if mode != Mouse::Clicks {
                self.report(i, at, 0, true, true);
            }
            return;
        }
        if self.wins[i].clicks.0 > 1 || (from.0 - at.0).abs() + (from.1 - at.1).abs() < 3.0 {
            return;
        }
        let cell = self.at(i, at);
        let Some(s) = self.session_mut(i) else { return };
        let rows = s.term.size().1 as i32;
        if cell.1 < 0 || cell.1 >= rows {
            s.scroll(if cell.1 < 0 { -1 } else { 1 });
        }
        let to = s.place(cell);
        let start = s.picked.map_or(s.told.map_or(to, |(x, n)| (n, x)), |p| p.0);
        if s.picked != Some((start, to)) {
            s.picked = Some((start, to));
            self.wins[i].touch();
        }
    }

    pub(super) fn terminal_released(&mut self, i: usize, at: (f32, f32), right: bool, down: Option<(f32, f32)>) {
        if right || down.is_some_and(|d| d.1 > STRIP) {
            self.report(i, at, if right { 2 } else { 0 }, false, false);
        }
    }

    pub(super) fn terminal_wheel(&mut self, i: usize, d: f32) {
        if Mods::now().ctrl {
            return self.zoom(self.size + d.signum());
        }
        let at = self.wins[i].pointer();
        if self.report(i, at, if d > 0.0 { 64 } else { 65 }, true, false) {
            return;
        }
        let Some(s) = self.session_mut(i) else { return };
        s.wheel += d * 3.0;
        let lines = s.wheel.trunc();
        s.wheel -= lines;
        if s.term.alternate() {
            // A pager scrolls with the arrows.
            let k = vt::key(if lines > 0.0 { Key::Up } else { Key::Down }, 0, &s.term.modes);
            (0..lines.abs() as usize).for_each(|_| s.write(&k));
        } else if lines != 0.0 {
            s.scroll(-lines as i32);
            self.wins[i].touch();
        }
    }
}

/// Nothing in it moves away from the line of the cursor: the rest of the window has not changed.
fn only_line(b: &[u8]) -> bool {
    let mut at = 0;
    while at < b.len() {
        match b[at] {
            0x20.. | b'\r' | 0x08 => at += 1,
            0x1b if b.get(at + 1) == Some(&b'[') => {
                let Some(end) = b[at + 2..].iter().position(|c| (0x40..=0x7e).contains(c)) else { return false };
                if !matches!(b[at + 2 + end], b'm' | b'K' | b'C' | b'D' | b'X' | b'G' | b'@' | b'P' | b'h' | b'l')
                    || b[at + 2..at + 2 + end].starts_with(b"?1")
                {
                    return false;
                }
                at += end + 3;
            }
            _ => return false,
        }
    }
    true
}

/// Paths as a shell wants them.
fn quoted(files: &[String]) -> String {
    let one = |f: &String| if f.contains(' ') { format!("\"{f}\"") } else { f.clone() };
    files.iter().map(one).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_being_typed_is_told_from_the_rest() {
        assert!(only_line(b"\x1b[?25l\x1b[93mgit\x1b[m st\x1b[K\x1b[?25h"));
        for b in [&b"a\nb"[..], b"\x1b[2J", b"\x1b[5;1Hx", b"\x1b[?1049h", b"\x1b]0;x\x07", b"\x1b["] {
            assert!(!only_line(b), "{b:?}");
        }
    }
}
