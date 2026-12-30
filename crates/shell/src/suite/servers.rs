//! The window of the servers: what it knows, and what it does when it is told to. There is only ever one.

#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use oedess_core::editor::Editor;
use oedess_core::listing::Sort;
use oedess_core::pterodactyl::{Kind as Nature, Said, State, Trouble, above, join, panel};
use oedess_core::vt::Term;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

use super::*;
use crate::sys::apps;
use crate::sys::pterodactyl::{Account, Ask, Console, Ear, LONGEST, News, Power, Tell, Told, Web, Work};
use crate::views::servers::{
    Carry, Door, Folder, Haul, Held, Layout, Line, Paper, Past, Servers, ServersView, Wish, Writing, grid, layout, reason, rows, screen,
    sheet,
};
use crate::views::terminal::inside;

/// The panel itself does not look at its machines more often than that.
const ROUND: Duration = Duration::from_secs(20);
const TOAST: Duration = Duration::from_secs(4);
/// How many commands are remembered. Only here: there may be passwords in them.
const COMMANDS: usize = 64;

/// A file that is to be carried: from the server, or to it.
struct Load {
    number: u32,
    server: String,
    folder: String,
    /// The file there, or the one here.
    file: String,
    up: bool,
}

pub(super) struct Board {
    pub m: Servers,
    tell: Tell,
    ear: Ear,
    web: Option<Web>,
    /// What was typed at the door, until it is known to be good.
    account: Option<Account>,
    console: Option<Console>,
    /// Of that line, and of whatever else is counted.
    number: u32,
    count: u32,
    /// Nothing has been written in the console yet.
    blank: bool,
    round_at: Option<Instant>,
    quiet_at: Option<Instant>,
    said: Vec<String>,
    said_at: Option<usize>,
    /// When the network was last measured, and what had gone by.
    flow: Option<(Instant, u64, u64)>,
    wheel: f32,
    /// Where a selection in the console starts.
    from: Option<(usize, usize)>,
    loads: VecDeque<Load>,
    stop: Option<Arc<AtomicBool>>,
    /// To be picked as soon as it is there.
    wanted: Option<String>,
    /// What to do once the changes to a file have been given up.
    after: Option<Wish>,
    /// Files that would take the place of others.
    over: Vec<String>,
}

impl Board {
    pub fn new(host: HWND) -> Self {
        let (tell, ear) = Tell::new(host, WM_SERVERS);
        let mut me = Self {
            m: Servers::default(),
            tell,
            ear,
            web: None,
            account: None,
            console: None,
            number: 0,
            count: 0,
            blank: true,
            round_at: None,
            quiet_at: None,
            said: vec![],
            said_at: None,
            flow: None,
            wheel: 0.0,
            from: None,
            loads: VecDeque::new(),
            stop: None,
            wanted: None,
            after: None,
            over: vec![],
        };
        match Account::load() {
            Some(a) => me.enter(a),
            None => me.m.writing = Some((Writing::Address, Field::default())),
        }
        me
    }

    pub fn title(&self) -> String {
        self.m.server().map_or_else(|| "Pterodactyl".into(), |s| s.name.clone())
    }

    /// Whether something would be lost with the window.
    pub fn busy(&self) -> bool {
        self.changed() || !self.loads.is_empty()
    }

    fn changed(&self) -> bool {
        self.m.paper.as_ref().and_then(|p| p.text.as_ref()).is_some_and(Editor::changed)
    }

    /// What is asked before that is done: a title, a hint, and the word for yes.
    pub fn question(&self, d: Doubt, l: Lang) -> (String, &'static str, &'static str) {
        let name = self.m.server().map_or("", |s| s.name.as_str());
        match d {
            Doubt::Kill => (S::PteroKillAsk.get(l).replace("{}", name), S::PteroKillHint.get(l), S::PteroKill.get(l)),
            Doubt::Delete => {
                let all = self.m.folder.chosen();
                let title = match &all[..] {
                    [one] => S::PteroDeleteOne.get(l).replace("{}", one),
                    _ => S::PteroDeleteAll.get(l).replace("{}", &all.len().to_string()),
                };
                (title, S::PteroDeleteHint.get(l), S::PteroDelete.get(l))
            }
            Doubt::Over => (S::PteroOver.get(l).replace("{}", &self.over.join(", ")), S::PteroOverHint.get(l), S::PteroReplace.get(l)),
            Doubt::Leave => (S::PteroLeaveAsk.get(l).into(), S::PteroLeaveHint.get(l), S::PteroLeave.get(l)),
            _ if self.changed() => (S::PteroUnsaved.get(l).into(), S::PteroUnsavedHint.get(l), S::PteroDrop.get(l)),
            _ => (S::PteroHauling.get(l).into(), S::PteroHaulingHint.get(l), S::CloseAnyway.get(l)),
        }
    }

    fn enter(&mut self, a: Account) {
        self.m.address = a.panel.trim_start_matches("https://").to_owned();
        self.m.racks = a.racks();
        let web = Web::new(a.clone(), self.tell.clone());
        web.ask(Ask::Servers);
        (self.web, self.account) = (Some(web), Some(a));
        (self.m.door, self.m.trouble, self.m.wrong, self.m.writing) = (Door::Asking, None, None, None);
    }

    fn ask(&self, a: Ask) {
        if let Some(w) = &self.web {
            w.ask(a);
        }
    }

    fn id(&self) -> Option<String> {
        self.m.server().map(|s| s.id.clone())
    }

    fn toast(&mut self, text: impl Into<String>) {
        (self.m.toast, self.quiet_at) = (Some(text.into()), Some(Instant::now() + TOAST));
    }

    fn choose(&mut self, n: usize, keep: usize) {
        let Some(s) = self.m.all.get(n).map(|s| s.id.clone()) else { return };
        self.number += 1;
        self.console = self.web.as_ref().map(|w| w.console(&s, self.number));
        let m = &mut self.m;
        (m.at, m.on, m.cut, m.first, m.picked, m.paper) = (Some(n), false, None, None, None, None);
        (m.rights, m.past, m.folder) = (Default::default(), Past::default(), Folder::new("/"));
        let (cols, rows) = m.term.size();
        m.term = clean(cols, rows, keep);
        (m.words, m.writing) = (String::new(), None);
        (self.blank, self.flow, self.from) = (true, None, None);
        self.ask(Ask::Rights(s));
        if self.m.files {
            self.go("/".into());
        }
        self.command();
    }

    /// Letters go to the console, unless there is something else to write.
    fn command(&mut self) {
        if self.m.door == Door::Open && !self.m.files && self.m.writing.is_none() {
            self.m.writing = Some((Writing::Command, Field::new(self.m.words.clone(), 0)));
        }
    }

    fn go(&mut self, path: String) {
        let Some(s) = self.id() else { return };
        let mut f = Folder::new(&path);
        (f.sort, f.down) = (self.m.folder.sort, self.m.folder.down);
        self.m.folder = f;
        self.m.writing = self.m.writing.take().filter(|w| !matches!(w.0, Writing::Name | Writing::Folder));
        self.ask(Ask::List(s, path));
    }

    fn again(&mut self) {
        if let Some(s) = self.id() {
            self.ask(Ask::List(s, self.m.folder.path.clone()));
        }
    }

    fn work(&mut self, w: Work) {
        if let Some(s) = self.id() {
            self.ask(Ask::Work(s, self.m.folder.path.clone(), w));
        }
    }

    /// Asks what each server uses. The one whose console is open says so itself.
    fn round(&mut self) {
        let own = self.id().filter(|_| self.m.on);
        let all: Vec<String> =
            self.m.all.iter().filter(|s| s.closed.is_none()).map(|s| s.id.clone()).filter(|s| Some(s) != own.as_ref()).collect();
        if !all.is_empty() {
            self.ask(Ask::Usage(all));
        }
    }

    fn feed(&mut self, prelude: &str, line: &str) {
        let start = if std::mem::take(&mut self.blank) { "" } else { "\r\n" };
        let line = line.trim_end_matches(['\r', '\n']).replace('\n', "\r\n");
        let before = self.m.term.span().0;
        self.m.term.feed(format!("{start}{prelude}{line}\x1b[m").as_bytes());
        // No program is there to put things back: nobody may take the screen, or hide what was there.
        if self.m.term.alternate() {
            self.m.term.feed(b"\x1b[?1049l");
        }
        self.m.term.feed(b"\x1b[?25l");
        self.m.term.replies.clear();
        // What was picked or looked at has scrolled out of what is known.
        let gone = self.m.term.span().0;
        if gone != before && self.m.picked.is_some_and(|(a, b)| a.0.min(b.0) < gone) {
            self.m.picked = None;
        }
    }

    fn hears(&mut self, n: News, l: Lang) {
        // How a machine signs what it says.
        const SIGN: &str = "\x1b[1;33m[Pterodactyl]\x1b[m ";
        let Some(s) = self.id() else { return };
        match n {
            News::Lost(why) => (self.m.on, self.m.cut, self.flow) = (false, why, None),
            News::Said(Said::In) => {
                let (cols, rows) = self.m.term.size();
                // The last lines come again.
                self.m.term.clear_history();
                self.m.term.feed(b"\x1b[m\x1b[2J\x1b[H\x1b[?25l");
                debug_assert_eq!(self.m.term.size(), (cols, rows));
                (self.m.on, self.m.cut, self.blank) = (true, None, true);
                (self.m.first, self.m.picked) = (None, None);
            }
            News::Said(Said::State(state)) => {
                self.m.usage.entry(s).or_default().state = Some(state);
                let word = match state {
                    State::Offline => S::PteroNowOffline,
                    State::Starting => S::PteroNowStarting,
                    State::Running => S::PteroNowRunning,
                    State::Stopping => S::PteroNowStopping,
                };
                self.feed(SIGN, word.get(l));
            }
            News::Said(Said::Usage(mut u)) => {
                let old = self.m.usage.get(&s).copied().unwrap_or_default();
                u.state = u.state.or(old.state);
                let now = Instant::now();
                if let Some((t, down, up)) = self.flow {
                    let dt = now.duration_since(t).as_secs_f32().max(0.2);
                    // Less than before: it has started again.
                    self.m.past.add(&u, u.down.saturating_sub(down) as f32 / dt, u.up.saturating_sub(up) as f32 / dt);
                }
                self.flow = Some((now, u.down, u.up));
                self.m.usage.insert(s, u);
            }
            News::Said(Said::Line(t)) => self.feed("", &t),
            News::Said(Said::Machine(t)) => self.feed(SIGN, &t),
            News::Said(Said::Error(t)) => self.feed(&format!("{SIGN}\x1b[1;31m"), &t),
            News::Said(Said::Pass | Said::Refused(_)) => {}
        }
    }

    // -- files on their way

    fn load(&mut self, server: String, folder: String, file: String, up: bool, whole: u64) {
        self.count += 1;
        let name = file.rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
        self.m.hauls.push(Haul { number: self.count, name, up, so_far: 0, whole });
        self.loads.push_back(Load { number: self.count, server, folder, file, up });
        if self.stop.is_none() {
            self.carry();
        }
    }

    /// One after the other: they share the same line.
    fn carry(&mut self) {
        let (Some(l), Some(w)) = (self.loads.front(), &self.web) else { return self.stop = None };
        self.stop = Some(match l.up {
            true => w.send(l.number, &l.server, &l.folder, &l.file),
            false => w.fetch(l.number, &l.server, &l.file),
        });
    }

    fn hauled(&mut self, n: u32, r: std::result::Result<(), Trouble>, l: Lang) {
        let Some(at) = self.loads.iter().position(|l| l.number == n) else { return };
        let Some(load) = self.loads.remove(at) else { return };
        self.m.hauls.retain(|h| h.number != n);
        let stopped = self.stop.take().is_some_and(|s| s.load(Relaxed));
        match r {
            _ if stopped => {}
            Ok(()) if self.loads.is_empty() => self.toast(if load.up { S::PteroSent } else { S::PteroFetched }.get(l)),
            Ok(()) => {}
            Err(t) => self.toast(reason(&t, l)),
        }
        if load.up && self.id().as_ref() == Some(&load.server) && self.m.folder.path == load.folder {
            self.again();
        }
        self.carry();
    }

    fn send(&mut self, files: Vec<String>, l: Lang) {
        let Some(s) = self.id() else { return };
        for f in files {
            match std::fs::metadata(&f) {
                Ok(m) if m.is_file() => self.load(s.clone(), self.m.folder.path.clone(), f, true, m.len()),
                _ => self.toast(S::PteroNoFolders.get(l)),
            }
        }
    }
}

fn clean(cols: usize, rows: usize, keep: usize) -> Term {
    let mut t = Term::new(cols, rows, keep);
    // Nobody types there.
    t.feed(b"\x1b[?25l");
    t
}

fn name_of(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or_default().to_owned()
}

impl Suite {
    pub(super) fn servers_at(&self) -> Option<usize> {
        self.wins.iter().position(|w| matches!(w.tabs, Tabs::Servers(_)) && !w.closing)
    }

    pub(super) fn board(&mut self, i: usize) -> Option<&mut Board> {
        if let Tabs::Servers(b) = &mut self.wins.get_mut(i)?.tabs { Some(b) } else { None }
    }

    /// Whether there is one already, which then comes to the front.
    pub(super) fn servers_return(&mut self) -> bool {
        let Some(i) = self.servers_at() else { return false };
        let h = self.wins[i].s.hwnd;
        unsafe {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(h);
        }
        true
    }

    fn keep(&self) -> usize {
        (self.cfg.terminal.scrollback as usize).min(5000)
    }

    fn servers_layout(&mut self, i: usize) -> Layout {
        let size = self.wins[i].s.size();
        layout(size, self.board(i).is_some_and(|b| b.m.files))
    }

    /// Something has been said from outside.
    pub(super) fn servers_told(&mut self) {
        let (Some(i), lang, keep) = (self.servers_at(), self.lang, self.keep()) else { return };
        let title = self.board(i).map(|b| b.title());
        while let Some(t) = self.board(i).and_then(|b| b.ear.next()) {
            self.servers_hear(i, t, lang, keep);
        }
        self.wins[i].s.dirty = true;
        if self.board(i).map(|b| b.title()) != title {
            self.name(i);
        }
    }

    fn servers_hear(&mut self, i: usize, t: Told, l: Lang, keep: usize) {
        let Some(b) = self.board(i) else { return };
        let here = |b: &Board, s: &String| b.id().as_ref() == Some(s);
        match t {
            Told::Servers(Ok(all)) => {
                if b.m.door == Door::Asking {
                    // It works: only now is it worth keeping.
                    if b.account.take().is_some_and(|a| !a.save()) {
                        b.toast(S::PteroNotKept.get(l));
                    }
                    (b.m.door, b.m.key) = (Door::Open, String::new());
                }
                let id = b.id();
                b.m.all = all;
                b.m.racks.welcome(b.m.all.iter().map(|s| s.id.as_str()));
                match b.m.all.iter().position(|s| Some(&s.id) == id.as_ref()) {
                    Some(n) => b.m.at = Some(n),
                    None => {
                        (b.m.at, b.console) = (None, None);
                        // The one on top.
                        let first = b.m.lines().iter().find_map(|l| if let Line::Server(n, _) = l.0 { Some(n) } else { None });
                        b.choose(first.unwrap_or(0), keep);
                    }
                }
                b.round_at = Some(Instant::now());
            }
            Told::Servers(Err(t)) if b.m.door == Door::Asking => {
                (b.m.door, b.m.trouble, b.web, b.account) = (Door::Shut, Some(t), None, None);
            }
            Told::Servers(Err(t)) | Told::Failed(t) => b.toast(reason(&t, l)),
            Told::Rights(s, r) if here(b, &s) => {
                b.m.rights = r;
                if !b.m.rights.can("file.read") {
                    b.m.files = false;
                }
                b.command();
            }
            Told::Usage(s, u) if !(b.m.on && here(b, &s)) => drop(b.m.usage.insert(s, u)),
            Told::Line(n, news) if n == b.number => b.hears(news, l),
            Told::List(s, path, r) if here(b, &s) && path == b.m.folder.path => {
                let wanted = b.wanted.take();
                let f = &mut b.m.folder;
                let old = std::mem::take(&mut f.all);
                let names: Vec<String> = f.picked.iter().filter_map(|i| old.get(*i)).map(|e| e.item.name.clone()).collect();
                f.picked.clear();
                f.state = Some(match r {
                    Ok(all) => {
                        f.all = all;
                        f.arrange();
                        let is = |n: &String| wanted.as_ref().map_or_else(|| names.contains(n), |w| w == n);
                        f.picked = (0..f.all.len()).filter(|i| is(&f.all[*i].item.name)).collect();
                        if let (Some(n), Some(_)) = (f.picked.first().copied(), &wanted) {
                            (f.lead, f.anchor) = (n, n);
                        }
                        Ok(())
                    }
                    Err(t) => Err(t),
                });
                // The numbers mean other files now.
                b.m.writing = b.m.writing.take().filter(|w| w.0 != Writing::Name);
                if wanted.is_some() {
                    self.servers_follow(i);
                }
            }
            Told::Read(s, path, r) if here(b, &s) => {
                let Some(p) = b.m.paper.as_mut().filter(|p| p.path == path && p.text.is_none()) else { return };
                match r {
                    Ok(t) if !t.contains('\0') => p.text = Some(Editor::new(&t)),
                    r => {
                        b.m.paper = None;
                        let other = r.err().filter(|t| *t != Trouble::Strange(200));
                        b.toast(other.map_or(S::PteroNotText.get(l).to_owned(), |t| reason(&t, l)));
                    }
                }
            }
            Told::Written(s, path, n, r) if here(b, &s) => {
                let Some(p) = b.m.paper.as_mut().filter(|p| p.path == path) else { return };
                p.saving = false;
                match (r, &mut p.text) {
                    (Ok(()), Some(e)) => e.keep(n),
                    (Err(t), _) => b.toast(reason(&t, l)),
                    _ => {}
                }
            }
            Told::Worked(s, folder, w, r) if here(b, &s) => {
                match (r, w) {
                    (Err(t), _) => b.toast(reason(&t, l)),
                    (Ok(()), w) => {
                        if matches!(w, Work::Pack(_) | Work::Unpack(_)) {
                            b.toast(S::PteroDone.get(l));
                        }
                        if let Work::Folder(n) | Work::Rename(_, n) = w {
                            b.wanted = Some(n);
                        }
                    }
                }
                if folder == b.m.folder.path {
                    b.again();
                }
            }
            Told::Haul(n, so_far, whole) => {
                if let Some(h) = b.m.hauls.iter_mut().find(|h| h.number == n) {
                    (h.so_far, h.whole) = (so_far, if whole > 0 { whole } else { h.whole });
                }
            }
            Told::Hauled(n, r) => b.hauled(n, r, l),
            Told::Chosen(s, folder, files) if here(b, &s) && folder == b.m.folder.path => self.servers_send(i, files),
            _ => {}
        }
    }

    // -- time

    pub(super) fn servers_next(&self) -> Option<Instant> {
        self.wins.iter().find_map(|w| match &w.tabs {
            Tabs::Servers(b) => b.round_at.filter(|_| !w.hidden).into_iter().chain(b.quiet_at).min(),
            _ => None,
        })
    }

    pub(super) fn servers_timers(&mut self, now: Instant) {
        let Some(i) = self.servers_at() else { return };
        let (hidden, front) = (self.wins[i].hidden, self.wins[i].front);
        let Some(b) = self.board(i) else { return };
        if b.quiet_at.is_some_and(|t| t <= now) {
            (b.m.toast, b.quiet_at) = (None, None);
            self.wins[i].s.dirty = true;
        }
        let Some(b) = self.board(i) else { return };
        if !hidden && b.round_at.is_some_and(|t| t <= now) {
            b.round();
            // Panels count the questions of each client.
            let pause = ROUND.max(Duration::from_secs(b.m.all.len() as u64));
            b.round_at = Some(now + if front { pause } else { pause * 3 });
        }
    }

    /// Moves what moves, and gives the console the room it has.
    pub(super) fn servers_steps(&mut self, i: usize, dt: f32) {
        let (cell, still) = (self.cell, self.still);
        let (size, scale) = (self.wins[i].s.size(), self.wins[i].s.scale);
        let Some(b) = self.board(i) else { return };
        let m = &mut b.m;
        let l = layout(size, m.files);
        let ends = [m.list_depth(l.list), m.folder.depth(rows(&l))];
        for (s, most) in [&mut m.scroll, &mut m.folder.scroll].into_iter().zip(ends) {
            s.target = s.target.clamp(0.0, most);
            if still || (s.value - s.target).abs() < 0.4 {
                s.jump(s.target);
            } else {
                s.step(dt);
            }
        }
        if m.files {
            return;
        }
        let fits = grid(&l, cell, scale);
        if m.term.size() != fits {
            m.term.resize(fits.0, fits.1);
            (m.picked, m.first) = (None, None);
        }
    }

    pub(super) fn servers_move(&self, i: usize) -> bool {
        matches!(&self.wins[i].tabs, Tabs::Servers(b) if !b.m.scroll.settled() || !b.m.folder.scroll.settled())
    }

    // -- pointer

    fn servers_pick(&mut self, i: usize, n: usize, add: bool, range: bool) {
        let Some(b) = self.board(i) else { return };
        let f = &mut b.m.folder;
        if n >= f.all.len() {
            return;
        }
        if range {
            f.picked = (f.anchor.min(n)..=f.anchor.max(n)).collect();
        } else if add {
            if !f.picked.remove(&n) {
                f.picked.insert(n);
            }
            f.anchor = n;
        } else {
            f.picked = [n].into();
            f.anchor = n;
        }
        f.lead = n;
        self.servers_follow(i);
    }

    fn servers_follow(&mut self, i: usize) {
        let r = rows(&self.servers_layout(i));
        if let Some(b) = self.board(i) {
            b.m.folder.follow(r);
        }
        self.wins[i].touch();
    }

    /// Room for the text of the file that is open: where it is, its columns and its rows.
    fn servers_sheet(&mut self, i: usize) -> (Rect, usize, usize) {
        let (cell, scale, l) = (self.cell, self.wins[i].s.scale, self.servers_layout(i));
        let lines = self.board(i).and_then(|b| Some(b.m.paper.as_ref()?.text.as_ref()?.lines().len())).unwrap_or(1);
        let r = sheet(&l, lines, cell, scale);
        let (w, h) = cell_px(cell, scale);
        (r, ((r.w * scale / w) as usize).max(1), ((r.h * scale / h) as usize).max(1))
    }

    fn servers_spot(&mut self, i: usize, at: (f32, f32)) -> (usize, usize) {
        let (r, ..) = self.servers_sheet(i);
        let (cell, scale) = (self.cell, self.wins[i].s.scale);
        let (w, h) = cell_px(cell, scale);
        let Some(p) = self.board(i).and_then(|b| b.m.paper.as_ref()) else { return (0, 0) };
        let Some(e) = &p.text else { return (0, 0) };
        let line = (p.top.round() + ((at.1 - r.y) * scale / h).floor()).max(0.0) as usize;
        let column = p.left as f32 + (at.0 - r.x) * scale / w;
        if line >= e.lines().len() {
            return (e.lines().len() - 1, usize::MAX);
        }
        e.spot(line, column.max(0.0) as usize)
    }

    /// Brings the caret into sight.
    fn servers_caret(&mut self, i: usize) {
        let (_, cols, rows) = self.servers_sheet(i);
        self.wins[i].touch();
        let Some(p) = self.board(i).and_then(|b| b.m.paper.as_mut()) else { return };
        let Some(e) = &p.text else { return };
        let (line, column) = (e.caret.0 as f32, e.column_of(e.caret));
        p.top = p.top.round().clamp((line + 1.0 - rows as f32).max(0.0), line);
        p.left = p.left.clamp(
            (column + 4).saturating_sub(cols),
            column.saturating_sub(if p.left > 0 { 4 } else { 0 }).max((column + 4).saturating_sub(cols)),
        );
    }

    fn servers_cell(&mut self, i: usize, at: (f32, f32)) -> (i32, i32) {
        let r = inside(screen(&self.servers_layout(i)));
        let scale = self.wins[i].s.scale;
        let (w, h) = cell_px(self.cell, scale);
        (((at.0 - r.x) * scale / w).floor() as i32, ((at.1 - r.y) * scale / h).floor() as i32)
    }

    pub(super) fn servers_pressed(&mut self, i: usize, at: (f32, f32), right: bool) {
        let (clicks, l) = (self.wins[i].clicks.0, self.servers_layout(i));
        let node = self.wins[i].s.nodes.iter().rev().find(|n| n.rect.contains(at.0, at.1) && n.action.is_some());
        let hit = node.and_then(|n| n.action.clone());
        let Some(b) = self.board(i) else { return };
        // A click elsewhere ends what was being written there.
        if matches!(b.m.writing, Some((Writing::Name | Writing::Folder | Writing::Group(_), _))) {
            self.servers_written(i, true);
            return self.wins[i].down = None;
        }
        // The list of servers: something of it is taken along, or has a menu.
        let held = match &hit {
            Some(Action::Suite(Do::Servers(Wish::Choose(n)))) => b.m.all.get(*n).map(|s| Held::Server(s.id.clone())),
            Some(Action::Suite(Do::Servers(Wish::Fold(g)))) => Some(Held::Group(*g)),
            _ => None,
        };
        if right && b.m.door == Door::Open && (held.is_some() || hit.is_none() && l.list.contains(at.0, at.1)) {
            return self.servers_list_menu(i, at, held);
        }
        if let Some(what) = held {
            b.m.carry = Some(Carry { what, from: at, at, on: false });
            return self.wins[i].down = None;
        }
        let held = Mods::now();
        if let Some(Action::Suite(Do::Servers(Wish::Pick(n)))) = hit {
            let already = b.m.folder.picked.contains(&n);
            if right {
                if !already {
                    self.servers_pick(i, n, false, false);
                }
                return self.servers_menu(i, at);
            }
            if clicks == 2 && !held.ctrl && !held.shift {
                self.wins[i].s.input.pressed = None;
                return self.servers_act(i, Wish::Open);
            }
            // Several may be picked: which one stays is known when the button comes up.
            if !already || held.ctrl || held.shift {
                self.servers_pick(i, n, held.ctrl, held.shift);
            }
            return;
        }
        if hit.is_some() || b.m.door != Door::Open || !l.body.contains(at.0, at.1) {
            return self.wins[i].down = None;
        }
        if !b.m.files {
            if right {
                return self.servers_copy(i);
            }
            let cell = self.servers_cell(i, at);
            let Some(b) = self.board(i) else { return };
            let place = place(&b.m, cell);
            b.from = Some(place);
            b.m.picked = match clicks {
                1 => None,
                2 => {
                    let (x, y) = b.m.term.word(place);
                    Some(((place.0, x), (place.0, y)))
                }
                _ => Some(((place.0, 0), (place.0, b.m.term.size().0 - 1))),
            };
            return;
        }
        if b.m.paper.is_none() {
            if !held.ctrl && !held.shift {
                b.m.folder.picked.clear();
            }
            if right {
                self.servers_menu(i, at);
            }
            return self.wins[i].down = None;
        }
        if matches!(b.m.writing, Some((Writing::Find, _))) {
            b.m.writing = None;
        }
        if right {
            return;
        }
        let spot = self.servers_spot(i, at);
        if let Some(e) = self.servers_editor(i) {
            match clicks {
                1 => e.put(spot, held.shift),
                2 => e.select_word(spot),
                _ => e.select_line(spot.0),
            }
        }
    }

    fn servers_editor(&mut self, i: usize) -> Option<&mut Editor> {
        self.board(i)?.m.paper.as_mut()?.text.as_mut()
    }

    /// The new order is worth keeping.
    fn servers_arranged(&mut self, i: usize) {
        if let Some(b) = self.board(i)
            && let Some(a) = b.account.clone().or_else(Account::load)
        {
            a.arranged(&b.m.racks);
        }
        self.wins[i].touch();
    }

    /// Whoever has gone elsewhere holds nothing any more.
    pub(super) fn servers_let_go(&mut self, i: usize) {
        if let Some(b) = self.board(i) {
            b.m.carry = None;
        }
    }

    /// What is carried through the list follows the hand. Returns whether something is.
    fn servers_carries(&mut self, i: usize, at: (f32, f32)) -> bool {
        let list = self.servers_layout(i).list;
        let Some(b) = self.board(i) else { return false };
        let Some(c) = &mut b.m.carry else { return false };
        c.at = at;
        c.on |= (at.0 - c.from.0).hypot(at.1 - c.from.1) > 6.0;
        if c.on {
            // Near an end of the list, what is beyond comes into sight.
            if at.1 > list.bottom() - 24.0 {
                b.m.scroll.target += 14.0;
            } else if at.1 < list.y + 24.0 {
                b.m.scroll.target -= 14.0;
            }
            // No click any more.
            self.wins[i].s.input.pressed = None;
            self.wins[i].touch();
        }
        true
    }

    pub(super) fn servers_released(&mut self, i: usize) {
        let Some(l) = self.board(i).is_some_and(|b| b.m.carry.is_some()).then(|| self.servers_layout(i)) else { return };
        let Some(b) = self.board(i) else { return };
        // Let go far away from the list, it stays where it was.
        let Some(c) = b.m.carry.take().filter(|c| c.on && c.at.0 < l.side.right() + 40.0) else { return };
        let y = c.at.1 - l.list.y + b.m.scroll.value;
        match c.what {
            Held::Server(id) => {
                let to = b.m.spot_at(y).0;
                b.m.racks.put(&id, to);
            }
            Held::Group(g) => {
                let to = b.m.group_at(y).0;
                b.m.racks.shift(g, to);
            }
        }
        self.servers_arranged(i);
    }

    /// What can be done with a server or a group in the list, without a mouse to carry it.
    fn servers_list_menu(&mut self, i: usize, at: (f32, f32), of: Option<Held>) {
        let l = self.lang;
        let Some(b) = self.board(i) else { return };
        let r = &b.m.racks;
        let one = |s: S, w| Choice::new(s.get(l), "", Do::Servers(w));
        let mut v = vec![];
        match of {
            Some(Held::Server(id)) => {
                let Some((g, n)) = r.spot(&id) else { return };
                if n > 0 {
                    v.push(one(S::PteroUp, Wish::Put(id.clone(), (g, n - 1))));
                }
                if n + 1 < r.section(g).len() {
                    v.push(one(S::PteroDown, Wish::Put(id.clone(), (g, n + 2))));
                }
                v.push(Choice::rule());
                for (k, group) in r.groups.iter().enumerate().filter(|(k, _)| Some(*k) != g) {
                    let name = S::PteroInto.get(l).replace("{}", &group.name);
                    v.push(Choice::new(name, "", Do::Servers(Wish::Put(id.clone(), (Some(k), usize::MAX)))));
                }
                if g.is_some() {
                    v.push(one(S::PteroOutOf, Wish::Put(id.clone(), (None, usize::MAX))));
                }
                v.push(one(S::PteroNewGroup, Wish::NewGroup(Some(id))));
            }
            Some(Held::Group(g)) => {
                v.push(one(S::Rename, Wish::NameGroup(g)));
                if g > 0 {
                    v.push(one(S::PteroUp, Wish::Shift(g, g - 1)));
                }
                if g + 1 < r.groups.len() {
                    v.push(one(S::PteroDown, Wish::Shift(g, g + 2)));
                }
                v.push(Choice::rule());
                v.push(one(S::PteroUngroup, Wish::Ungroup(g)));
            }
            None => v.push(one(S::PteroNewGroup, Wish::NewGroup(None))),
        }
        if v[0].action.is_none() {
            v.remove(0);
        }
        self.servers_pop(i, at, v);
    }

    fn servers_pop(&mut self, i: usize, at: (f32, f32), choices: Vec<Choice>) {
        let w = &mut self.wins[i];
        (w.pop, w.down) = (Some(Pop { at, choices }), None);
        (w.s.input.focus, w.s.input.pressed) = (None, None);
    }

    pub(super) fn servers_moved(&mut self, i: usize, at: (f32, f32)) {
        if self.servers_carries(i, at) {
            return;
        }
        let w = &self.wins[i];
        let Some(from) = w.down.filter(|_| w.s.input.pressed.is_none() && w.clicks.0 == 1) else { return };
        if (from.0 - at.0).abs() + (from.1 - at.1).abs() < 3.0 {
            return;
        }
        if self.board(i).is_some_and(|b| b.m.files) {
            let spot = self.servers_spot(i, at);
            if let Some(e) = self.servers_editor(i) {
                e.put(spot, true);
                self.servers_caret(i);
            }
            return;
        }
        let cell = self.servers_cell(i, at);
        let Some(b) = self.board(i) else { return };
        let rows = b.m.term.size().1 as i32;
        if cell.1 < 0 || cell.1 >= rows {
            scroll(&mut b.m, if cell.1 < 0 { -1 } else { 1 });
        }
        let to = place(&b.m, cell);
        b.m.picked = Some((b.from.unwrap_or(to), to));
        self.wins[i].touch();
    }

    pub(super) fn servers_wheel(&mut self, i: usize, d: f32) {
        let (at, l) = (self.wins[i].pointer(), self.servers_layout(i));
        let (.., rows) = self.servers_sheet(i);
        self.wins[i].touch();
        let Some(b) = self.board(i) else { return };
        if b.m.door != Door::Open {
            return;
        }
        if l.side.contains(at.0, at.1) {
            b.m.scroll.target -= d * 90.0;
            return;
        }
        match (&mut b.m.paper, b.m.files) {
            (_, false) => {
                b.wheel += d * 3.0;
                let lines = b.wheel.trunc();
                b.wheel -= lines;
                scroll(&mut b.m, -lines as i32);
            }
            (Some(p), _) => {
                let most = p.text.as_ref().map_or(0, |e| e.lines().len()).saturating_sub(rows) as f32;
                p.top = (p.top - d * 3.0).clamp(0.0, most);
            }
            (None, _) => b.m.folder.scroll.target -= d * 90.0,
        }
    }

    fn servers_copy(&mut self, i: usize) {
        let h = self.wins[i].s.hwnd;
        let Some(b) = self.board(i) else { return };
        let Some((a, z)) = b.m.picked.take() else { return };
        let text = b.m.term.copy(a, z);
        if !text.is_empty() {
            clipboard::set_text(h, &text.replace('\n', "\r\n"));
            let l = self.lang;
            if let Some(b) = self.board(i) {
                b.toast(S::PteroCopied.get(l));
            }
        }
        self.wins[i].touch();
    }

    // -- keyboard

    /// Ends what is being written. `keep`: it is meant.
    fn servers_written(&mut self, i: usize, keep: bool) {
        let Some(b) = self.board(i) else { return };
        let Some((what, f)) = b.m.writing.take() else { return };
        // One step of a path, whatever is typed.
        let name = f.text.trim().replace('/', "");
        let fine = keep && !name.is_empty() && name != "." && name != "..";
        match what {
            Writing::Name if fine => {
                let old = b.m.folder.one().map(|e| e.item.name.clone());
                if let Some(old) = old.filter(|o| *o != name) {
                    b.work(Work::Rename(old, name));
                }
            }
            Writing::Folder if fine => b.work(Work::Folder(name)),
            Writing::Group(g) => {
                if keep {
                    b.m.racks.rename(g, &f.text);
                }
                b.command();
                self.servers_arranged(i);
            }
            _ => {}
        }
        self.wins[i].touch();
    }

    fn servers_say(&mut self, i: usize) {
        let l = self.lang;
        let Some(b) = self.board(i) else { return };
        let text = std::mem::take(&mut b.m.words);
        if let Some((Writing::Command, f)) = &mut b.m.writing {
            *f = Field::default();
        }
        b.said_at = None;
        let Some(s) = b.id().filter(|_| !text.trim().is_empty()) else { return };
        if b.m.usage.get(&s).is_some_and(|u| u.state == Some(State::Offline)) {
            b.m.words = text.clone();
            b.m.writing = Some((Writing::Command, Field::new(text, 0)));
            return b.toast(S::PteroAsleep.get(l));
        }
        if b.said.last() != Some(&text) {
            b.said.push(text.clone());
            if b.said.len() > COMMANDS {
                b.said.remove(0);
            }
        }
        b.m.first = None;
        b.ask(Ask::Command(s, text));
    }

    pub(super) fn servers_key(&mut self, i: usize, vk: VIRTUAL_KEY, m: Mods) {
        let shortcut = m.ctrl && !m.alt;
        self.wins[i].touch();
        let Some(b) = self.board(i) else { return };
        if vk == VK_ESCAPE && b.m.carry.take().is_some_and(|c| c.on) {
            return self.wins[i].swallow = true;
        }
        if shortcut && vk == VK_C && !b.m.files && b.m.picked.is_some() {
            self.wins[i].swallow = true;
            return self.servers_copy(i);
        }
        if b.m.writing.is_some() {
            return self.servers_field(i, vk, m);
        }
        if b.m.paper.is_some() && b.m.files {
            return self.servers_paper(i, vk, m);
        }
        if vk == VK_TAB {
            self.wins[i].swallow = true;
            return self.wander(i, m.shift, |r| r != Role::Text);
        }
        let focus = self.wins[i].s.input.clone();
        if matches!(vk, VK_RETURN | VK_SPACE)
            && let Some(n) = focus.focus.filter(|_| focus.keyboard)
            && let Some(Action::Suite(d)) = self.wins[i].s.nodes.iter().find(|x| x.id == n).and_then(|x| x.action.clone())
        {
            self.wins[i].swallow = true;
            return self.act(i, d);
        }
        let page = (rows(&self.servers_layout(i)).h / crate::views::servers::ROW) as i32 - 1;
        let Some(b) = self.board(i).filter(|b| b.m.files) else {
            if let Some(b) = self.board(i) {
                b.command();
            }
            return;
        };
        let step = match vk {
            VK_UP if !m.alt => Some(-1),
            VK_DOWN => Some(1),
            VK_PRIOR => Some(-page.max(1)),
            VK_NEXT => Some(page.max(1)),
            VK_HOME => Some(i32::MIN / 2),
            VK_END => Some(i32::MAX / 2),
            _ => None,
        };
        if let Some(by) = step {
            let f = &b.m.folder;
            if !f.all.is_empty() {
                // The first press shows where one is.
                let by = if f.picked.is_empty() && by.abs() == 1 { by.max(0) - by } else { by };
                let to = (f.lead as i32).saturating_add(by).clamp(0, f.all.len() as i32 - 1) as usize;
                self.servers_pick(i, to, false, m.shift);
            }
            return;
        }
        let w = match vk {
            VK_RETURN => Wish::Open,
            VK_BACK | VK_BROWSER_BACK => Wish::Go("..".into()),
            VK_UP | VK_LEFT if m.alt => Wish::Go("..".into()),
            VK_F2 => Wish::Rename,
            VK_F5 => Wish::Retry,
            VK_DELETE => Wish::Delete,
            VK_A if shortcut => {
                b.m.folder.picked = (0..b.m.folder.all.len()).collect();
                return self.wins[i].swallow = true;
            }
            VK_N if shortcut && m.shift => Wish::NewFolder,
            VK_ESCAPE => return b.m.folder.picked.clear(),
            _ => return,
        };
        self.wins[i].swallow = true;
        self.servers_act(i, w);
    }

    /// A key while a line is being written.
    fn servers_field(&mut self, i: usize, vk: VIRTUAL_KEY, m: Mods) {
        let Some(b) = self.board(i) else { return };
        let page = b.m.term.size().1 as i32 - 1;
        let Some((what, f)) = &mut b.m.writing else { return };
        let what = *what;
        let mut done = true;
        match (vk, what) {
            (VK_TAB, Writing::Address | Writing::Key) => {
                let next = if what == Writing::Address { Writing::Key } else { Writing::Address };
                self.servers_act(i, Wish::Write(next));
            }
            (VK_TAB, _) => {
                b.m.writing = None;
                self.wander(i, m.shift, |r| r != Role::Text);
            }
            (VK_RETURN, Writing::Address) => self.servers_act(i, Wish::Write(Writing::Key)),
            (VK_RETURN, Writing::Key) => self.servers_act(i, Wish::Enter),
            (VK_RETURN, Writing::Command) => self.servers_say(i),
            (VK_RETURN, Writing::Find) => self.servers_act(i, Wish::Find(m.shift)),
            (VK_RETURN, _) => self.servers_written(i, true),
            (VK_ESCAPE, Writing::Command) => {
                (*f, b.said_at, b.m.picked) = (Field::default(), None, None);
                b.m.words.clear();
            }
            (VK_ESCAPE, _) => self.servers_written(i, false),
            (VK_UP | VK_DOWN, Writing::Command) => {
                let n = b.said.len();
                let at = match (b.said_at, vk == VK_UP) {
                    (None, true) => n.checked_sub(1),
                    (Some(a), true) => Some(a.saturating_sub(1)),
                    (Some(a), false) => Some(a + 1).filter(|a| *a < n),
                    (None, false) => return,
                };
                b.said_at = at;
                let text = at.map(|a| b.said[a].clone()).unwrap_or_default();
                (*f, b.m.words) = (Field::new(text.clone(), 0), text);
            }
            (VK_PRIOR, Writing::Command) => scroll(&mut b.m, -page),
            (VK_NEXT, Writing::Command) => scroll(&mut b.m, page),
            _ => {
                done = edit(f, vk, m);
                self.servers_wrote(i);
                // The letter that may follow is not one of these.
                done &= matches!(vk, VK_BACK | VK_DELETE);
            }
        }
        self.wins[i].swallow = done;
    }

    /// The line that is written is what the window knows.
    fn servers_wrote(&mut self, i: usize) {
        self.wins[i].touch();
        let Some(b) = self.board(i) else { return };
        let Some((what, f)) = &b.m.writing else { return };
        let text = f.text.clone();
        match what {
            Writing::Address => b.m.address = text,
            Writing::Key => b.m.key = text.trim().to_owned(),
            Writing::Command => b.m.words = text,
            Writing::Find => {
                if let Some(p) = &mut b.m.paper {
                    p.lost = !text.is_empty() && !p.text.as_mut().is_some_and(|e| e.find(&text, false, true));
                }
                self.servers_caret(i);
            }
            _ => {}
        }
    }

    /// A key while a file is being written.
    fn servers_paper(&mut self, i: usize, vk: VIRTUAL_KEY, m: Mods) {
        let h = self.wins[i].s.hwnd;
        let (.., rows) = self.servers_sheet(i);
        let may = self.board(i).is_some_and(|b| b.m.rights.can("file.update"));
        let shortcut = m.ctrl && !m.alt;
        let wish = match vk {
            VK_S if shortcut => Some(Wish::Save),
            VK_F if shortcut => Some(Wish::Write(Writing::Find)),
            VK_F3 => Some(Wish::Find(m.shift)),
            VK_ESCAPE => Some(Wish::Shut),
            VK_W if shortcut => Some(Wish::Shut),
            _ => None,
        };
        if let Some(w) = wish {
            self.wins[i].swallow = true;
            return self.servers_act(i, w);
        }
        let Some(e) = self.servers_editor(i) else { return };
        match vk {
            VK_LEFT => e.go(Go::Left, m.ctrl, m.shift),
            VK_RIGHT => e.go(Go::Right, m.ctrl, m.shift),
            VK_HOME => e.go(Go::Start, m.ctrl, m.shift),
            VK_END => e.go(Go::End, m.ctrl, m.shift),
            VK_UP => e.rows(-1, m.shift),
            VK_DOWN => e.rows(1, m.shift),
            VK_PRIOR => e.rows(1 - rows as isize, m.shift),
            VK_NEXT => e.rows(rows as isize - 1, m.shift),
            VK_A if shortcut => e.select_all(),
            VK_C | VK_X if shortcut => {
                let text = e.selected();
                if !text.is_empty() {
                    clipboard::set_text(h, &text.replace('\n', "\r\n"));
                    if vk == VK_X && may {
                        e.insert("");
                    }
                }
            }
            _ if !may => return,
            VK_RETURN => e.enter(),
            VK_TAB if !m.ctrl => e.indent(m.shift),
            VK_BACK => e.backspace(m.ctrl),
            VK_DELETE => e.delete(m.ctrl),
            VK_Z if shortcut && m.shift => e.redo(),
            VK_Z if shortcut => e.undo(),
            VK_Y if shortcut => e.redo(),
            VK_V if shortcut => {
                if let Some(t) = clipboard::text() {
                    e.insert(&t);
                }
            }
            _ => return,
        }
        self.wins[i].swallow = true;
        self.servers_caret(i);
    }

    pub(super) fn servers_typed(&mut self, i: usize, c: char) {
        let h = self.wins[i].s.hwnd;
        let Some(b) = self.board(i) else { return };
        if b.m.writing.is_none() {
            if b.m.files {
                let may = b.m.rights.can("file.update");
                if let Some(e) = self.servers_editor(i).filter(|_| may && !c.is_control()) {
                    e.insert(c.encode_utf8(&mut [0; 4]));
                    self.servers_caret(i);
                }
                return;
            }
            if c.is_control() || b.m.door != Door::Open || !b.m.may_speak() {
                return;
            }
            b.command();
        }
        let Some((_, f)) = self.board(i).and_then(|b| b.m.writing.as_mut()) else { return };
        write(f, c, h);
        self.servers_wrote(i);
    }

    // -- actions

    /// What can be done with what is picked, or with the folder itself.
    fn servers_menu(&mut self, i: usize, at: (f32, f32)) {
        let l = self.lang;
        let Some(b) = self.board(i) else { return };
        let (f, r) = (&b.m.folder, &b.m.rights);
        let one = |s: S, hint, w| Choice::new(s.get(l), hint, Do::Servers(w));
        let mut v = vec![];
        if f.picked.is_empty() {
            if r.can("file.create") {
                v.push(one(S::PteroSend, "", Wish::Send));
                v.push(one(S::NewFolder, "Ctrl Shift N", Wish::NewFolder));
                v.push(Choice::rule());
            }
            v.push(one(S::Refresh, "F5", Wish::Retry));
        } else {
            let only = f.one();
            if only.is_some() {
                v.push(one(S::OpenTrash, "Enter", Wish::Open));
            }
            let whole = f.picked.iter().filter_map(|n| f.all.get(*n)).all(|e| !e.item.folder);
            if whole && r.can("file.read-content") {
                v.push(one(S::PteroFetch, "", Wish::Fetch));
            }
            v.push(Choice::rule());
            if only.is_some() && r.can("file.update") {
                v.push(one(S::Rename, "F2", Wish::Rename));
            }
            if only.is_some_and(|e| !e.item.folder) && r.can("file.create") {
                v.push(one(S::PteroDuplicate, "", Wish::Duplicate));
            }
            if r.can("file.archive") {
                v.push(one(S::PteroPack, "", Wish::Pack));
            }
            if only.is_some_and(|e| e.kind == Nature::Archive) && r.can("file.create") {
                v.push(one(S::PteroUnpack, "", Wish::Unpack));
            }
            if r.can("file.delete") {
                v.push(Choice::rule());
                v.push(one(S::PteroDelete, "Del", Wish::Delete));
            }
            // Nothing between two groups of which one is empty.
            v.dedup_by(|a, b| a.action.is_none() && b.action.is_none());
        }
        self.servers_pop(i, at, v);
    }

    /// These files go into the folder in sight. Those that are there already are asked about.
    pub(super) fn servers_send(&mut self, i: usize, files: Vec<String>) {
        let l = self.lang;
        let Some(b) = self.board(i) else { return };
        if !b.m.files || b.m.paper.is_some() || !b.m.rights.can("file.create") || files.is_empty() {
            return;
        }
        let there = |f: &String| b.m.folder.all.iter().any(|e| e.item.name == name_of(f));
        let (over, new): (Vec<String>, Vec<String>) = files.into_iter().partition(there);
        b.send(new, l);
        b.over = over.iter().map(|f| name_of(f)).collect();
        if !over.is_empty() {
            self.wins[i].clip = over.join("\n");
            self.doubt(i, Doubt::Over);
        }
        self.wins[i].touch();
    }

    /// It is meant: see `Doubt`.
    pub(super) fn servers_sure(&mut self, i: usize, d: Doubt) {
        let (l, host) = (self.lang, self.host);
        let clip = if d == Doubt::Over { std::mem::take(&mut self.wins[i].clip) } else { String::new() };
        let Some(b) = self.board(i) else { return };
        match d {
            Doubt::Kill => {
                if let Some(s) = b.id() {
                    b.ask(Ask::Power(s, Power::Kill));
                }
            }
            Doubt::Delete => {
                let all = b.m.folder.chosen();
                b.m.folder.picked.clear();
                b.work(Work::Delete(all));
            }
            Doubt::Over => b.send(clip.lines().map(str::to_owned).collect(), l),
            Doubt::Drop => {
                b.m.paper = None;
                if let Some(w) = b.after.take() {
                    self.servers_act(i, w);
                }
            }
            Doubt::Leave => {
                Account::forget();
                b.loads.clear();
                if let Some(s) = b.stop.take() {
                    s.store(true, Relaxed);
                }
                (b.web, b.console, b.account, b.round_at) = (None, None, None, None);
                // What is still on its way is about somebody else.
                b.number += 1;
                (b.tell, b.ear) = Tell::new(host, WM_SERVERS);
                b.said.clear();
                let address = std::mem::take(&mut b.m.address);
                b.m = Servers { address, writing: Some((Writing::Key, Field::default())), ..Servers::default() };
                self.name(i);
            }
            _ => {}
        }
        self.wins[i].touch();
    }

    pub(super) fn servers_act(&mut self, i: usize, w: Wish) {
        let (l, h, keep) = (self.lang, self.wins[i].s.hwnd, self.keep());
        let list = self.servers_layout(i).list;
        self.wins[i].touch();
        let Some(b) = self.board(i) else { return };
        // It would take the file that is being written away.
        if b.changed() && matches!(w, Wish::Choose(_) | Wish::Shut | Wish::Leave) {
            b.after = Some(w);
            return self.doubt(i, Doubt::Drop);
        }
        if !matches!(w, Wish::Find(_) | Wish::Save | Wish::Pick(_) | Wish::Latest | Wish::Copy(_) | Wish::Power(_)) {
            self.servers_written(i, !matches!(w, Wish::Go(_)));
        }
        let Some(b) = self.board(i) else { return };
        let chosen = b.m.folder.chosen();
        match w {
            Wish::Write(what) => {
                let text = match what {
                    Writing::Address => b.m.address.clone(),
                    Writing::Key => b.m.key.clone(),
                    Writing::Command => b.m.words.clone(),
                    Writing::Find => b.m.paper.as_ref().and_then(|p| p.text.as_ref()).map(Editor::selected).unwrap_or_default(),
                    _ => return,
                };
                // What is selected over several lines is not a word to look for.
                let text = if what == Writing::Find && text.contains('\n') { String::new() } else { text };
                let all = if what == Writing::Command { 0 } else { text.len() };
                b.m.writing = Some((what, Field::new(text, all)));
            }
            Wish::Keys => match panel(&b.m.address) {
                Some(p) => apps::open(&format!("{p}/account/api")),
                None => b.m.wrong = Some(S::PteroBadAddress),
            },
            Wish::Enter if b.m.door == Door::Shut => {
                let Some(p) = panel(&b.m.address) else { return b.m.wrong = Some(S::PteroBadAddress) };
                // Not typed again when only the line was cut.
                let known = Account::load().filter(|a| a.panel == p && b.m.key.is_empty());
                if b.m.key.starts_with("ptla_") {
                    return b.m.wrong = Some(S::PteroAdminKey);
                }
                match known.or_else(|| Account::new(p, &b.m.key)) {
                    Some(a) => b.enter(a),
                    None => b.m.wrong = Some(S::PteroNoKey),
                }
            }
            Wish::Leave => self.doubt(i, Doubt::Leave),
            Wish::Choose(n) if Some(n) != b.m.at => {
                b.choose(n, keep);
                self.name(i);
            }
            Wish::Fold(_) | Wish::NewGroup(_) | Wish::NameGroup(_) | Wish::Ungroup(_) | Wish::Put(..) | Wish::Shift(..) => {
                let r = &mut b.m.racks;
                let mut named = None;
                match w {
                    Wish::Fold(g) => {
                        if let Some(g) = r.groups.get_mut(g) {
                            g.folded = !g.folded;
                        }
                    }
                    Wish::NewGroup(id) => {
                        let g = r.add(S::PteroNewGroup.get(l));
                        if let Some(id) = id {
                            r.put(&id, (Some(g), 0));
                        }
                        named = Some(g);
                    }
                    Wish::NameGroup(g) => named = Some(g),
                    Wish::Ungroup(g) => r.remove(g),
                    Wish::Put(id, to) => r.put(&id, to),
                    Wish::Shift(g, to) => r.shift(g, to),
                    _ => {}
                }
                b.command();
                if let Some(g) = named.filter(|g| *g < b.m.racks.groups.len()) {
                    let name = b.m.racks.groups[g].name.clone();
                    let all = name.len();
                    b.m.writing = Some((Writing::Group(g), Field::new(name, all)));
                    // It may be further down than one can see.
                    let y = b.m.lines().iter().find(|x| x.0 == Line::Group(g)).map_or(0.0, |x| x.1);
                    b.m.scroll.target = b.m.scroll.target.clamp((y + 90.0 - list.h).max(0.0).min(y), y);
                }
                self.servers_arranged(i);
            }
            Wish::Files(on) if on != b.m.files => {
                b.m.files = on;
                if on && b.m.folder.state.is_none() {
                    b.go(b.m.folder.path.clone());
                }
                b.command();
            }
            Wish::Power(Power::Kill) => self.doubt(i, Doubt::Kill),
            Wish::Power(p) => {
                if let Some(s) = b.id().filter(|_| b.m.may(p)) {
                    b.ask(Ask::Power(s, p));
                }
            }
            Wish::Copy(text) => {
                clipboard::set_text(h, &text);
                if let Some(b) = self.board(i) {
                    b.toast(S::PteroCopied.get(l));
                }
            }
            Wish::Retry => {
                b.ask(Ask::Servers);
                b.again();
            }
            Wish::Latest => b.m.first = None,

            Wish::Go(to) if to == ".." => {
                let from = name_of(&b.m.folder.path);
                if let Some(up) = above(&b.m.folder.path) {
                    b.go(up);
                    b.wanted = Some(from);
                }
            }
            Wish::Go(to) => b.go(to),
            // The hand comes up: of several, only this one stays.
            Wish::Pick(n) => {
                let held = Mods::now();
                if !held.ctrl && !held.shift {
                    self.servers_pick(i, n, false, false);
                }
            }
            Wish::Open => {
                let Some(e) = b.m.folder.one().cloned() else { return };
                let path = join(&b.m.folder.path, &e.item.name);
                match e.kind {
                    Nature::Folder => b.go(path),
                    Nature::Text if e.item.size <= LONGEST && b.m.rights.can("file.read-content") => {
                        let Some(s) = b.id() else { return };
                        b.m.paper = Some(Paper {
                            path: path.clone(),
                            name: e.item.name,
                            text: None,
                            saving: false,
                            top: 0.0,
                            left: 0,
                            lost: false,
                        });
                        b.ask(Ask::Read(s, path));
                    }
                    _ => b.toast(S::PteroNotText.get(l)),
                }
            }
            Wish::Rename => {
                let Some(e) = b.m.folder.one().filter(|_| b.m.rights.can("file.update")) else { return };
                let name = &e.item.name;
                let stem = if e.item.folder { name.len() } else { name.rfind('.').filter(|n| *n > 0).unwrap_or(name.len()) };
                b.m.writing = Some((Writing::Name, Field::new(name.clone(), stem)));
            }
            Wish::NewFolder if b.m.rights.can("file.create") => b.m.writing = Some((Writing::Folder, Field::default())),
            Wish::Duplicate => {
                if let Some(e) = b.m.folder.one().cloned() {
                    b.work(Work::Copy(e.item.name));
                }
            }
            Wish::Fetch => {
                let Some(s) = b.id() else { return };
                let folder = b.m.folder.path.clone();
                let all: Vec<(String, u64)> =
                    b.m.folder
                        .picked
                        .iter()
                        .filter_map(|n| b.m.folder.all.get(*n))
                        .filter(|e| !e.item.folder)
                        .map(|e| (join(&folder, &e.item.name), e.item.size))
                        .collect();
                all.into_iter().for_each(|(f, size)| b.load(s.clone(), folder.clone(), f, false, size));
            }
            Wish::Send => {
                if let Some(s) = b.id() {
                    crate::sys::pterodactyl::choose(h, s, b.m.folder.path.clone(), b.tell.clone());
                }
            }
            Wish::Pack | Wish::Unpack if !chosen.is_empty() => {
                b.toast(S::PteroWorking.get(l));
                b.work(if w == Wish::Pack { Work::Pack(chosen) } else { Work::Unpack(chosen[0].clone()) });
            }
            Wish::Delete if !chosen.is_empty() && b.m.rights.can("file.delete") => self.doubt(i, Doubt::Delete),
            Wish::Sort(s) => {
                let f = &mut b.m.folder;
                // What is newest or largest is what one looks for.
                (f.down, f.sort) = (if f.sort == s { !f.down } else { matches!(s, Sort::Modified | Sort::Size) }, s);
                f.arrange();
                f.scroll.jump(0.0);
            }
            Wish::Stop(n) => match b.loads.front().is_some_and(|l| l.number == n) {
                true => {
                    if let Some(s) = &b.stop {
                        s.store(true, Relaxed);
                    }
                }
                false => {
                    b.loads.retain(|l| l.number != n);
                    b.m.hauls.retain(|h| h.number != n);
                }
            },
            Wish::More => {
                let at = self.wins[i].pointer();
                self.servers_menu(i, at);
            }

            Wish::Save => {
                let (Some(s), true) = (b.id(), b.m.rights.can("file.update")) else { return };
                let Some(p) = b.m.paper.as_mut().filter(|p| !p.saving) else { return };
                let Some(e) = p.text.as_ref().filter(|e| e.changed()) else { return };
                p.saving = true;
                let q = Ask::Write(s, p.path.clone(), e.text(), e.version());
                b.ask(q);
            }
            Wish::Shut => {
                b.m.paper = None;
                b.again();
            }
            Wish::Find(back) => {
                let what = match &b.m.writing {
                    Some((Writing::Find, f)) => f.text.clone(),
                    _ => b.m.paper.as_ref().and_then(|p| p.text.as_ref()).map(Editor::selected).unwrap_or_default(),
                };
                if let Some(p) = &mut b.m.paper {
                    p.lost = !what.is_empty() && !p.text.as_mut().is_some_and(|e| e.find(&what, back, false));
                }
                self.servers_caret(i);
            }
            _ => {}
        }
    }

    pub(super) fn servers_view<'a>(b: &'a Board, cell: (f32, f32), zoomed: bool, front: bool) -> ServersView<'a> {
        ServersView { m: &b.m, cell, zoomed, front, today: look::today(), local: crate::sys::places::local }
    }
}

fn place(m: &Servers, (x, y): (i32, i32)) -> (usize, usize) {
    let (cols, rows) = m.term.size();
    (m.row() + y.clamp(0, rows as i32 - 1) as usize, x.clamp(0, cols as i32 - 1) as usize)
}

fn scroll(m: &mut Servers, lines: i32) {
    let (from, top) = (m.term.span().0, m.term.top());
    let to = m.row().saturating_add_signed(lines as isize).clamp(from, top);
    m.first = (to < top).then_some(to);
}
