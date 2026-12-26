//! Icons and wallpapers are read away from the interface: the shell may take its time to answer, a frame may not.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Condvar, Mutex};

use windows::Win32::Foundation::{HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY};
use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx, HICON, PostMessageW};

use oedess_core::search;

use super::wide;
use crate::gfx::icons::SIDE;
use crate::gfx::image::{self, Fit, Image};
use crate::model::Program;

pub enum Job {
    Icon {
        key: String,
        target: String,
    },
    /// A picture for the monitors with these handles.
    Wallpaper {
        source: Source,
        screens: Vec<isize>,
    },
    /// The list of installed programs.
    Programs,
    /// Icon of an entry of the launcher.
    ProgramIcon(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// `None` when the desktop is a plain colour.
    pub path: Option<PathBuf>,
    pub screen: (u32, u32),
    pub size: (u32, u32),
    pub fit: Fit,
    pub background: [u8; 3],
}

pub enum Done {
    Icon { key: String, px: Vec<u8> },
    Wallpaper { image: Image, screens: Vec<isize> },
    Programs(Vec<Program>),
    ProgramIcon { target: String, px: Vec<u8> },
}

/// Asking the shell for icons makes it load what other programs plug into it: cloud drives, archivers, version control. They
/// weigh megabytes and never leave. So a second copy of oedess asks, and takes all of it away when it ends.
pub struct Loader {
    tx: Sender<Done>,
    pub rx: Receiver<Done>,
    window: isize,
    message: u32,
    clerk: Option<ChildStdin>,
}

impl Loader {
    /// `message` is posted to `window` when results are waiting in `rx`.
    pub fn new(window: HWND, message: u32) -> Self {
        let (tx, rx) = channel();
        Self { tx, rx, window: window.0 as isize, message, clerk: None }
    }

    pub fn load(&mut self, jobs: Vec<Job>) {
        let (ours, shell): (Vec<Job>, Vec<Job>) = jobs.into_iter().partition(|j| matches!(j, Job::Wallpaper { .. }));
        self.here(ours);
        if shell.is_empty() {
            return;
        }
        let lines: String = shell.iter().map(line).chain(["\n".into()]).collect();
        // The clerk may have been killed, or taken down by what it loaded: a second one gets a chance.
        for _ in 0..2 {
            if self.clerk.is_none() {
                self.clerk = self.hire();
            }
            let Some(c) = &mut self.clerk else { break };
            if c.write_all(lines.as_bytes()).is_ok() {
                return;
            }
            self.clerk = None;
        }
        self.here(shell);
    }

    /// Lets the second process go, once it is done with what it was asked.
    pub fn rest(&mut self) {
        self.clerk = None;
    }

    fn hire(&self) -> Option<ChildStdin> {
        use std::os::windows::process::CommandExt;
        let mut child = Command::new(std::env::current_exe().ok()?)
            .arg("--clerk")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .ok()?;
        let (stdin, mut stdout) = (child.stdin.take()?, child.stdout.take()?);
        let send = self.sender();
        std::thread::spawn(move || {
            while let Some(d) = receive(&mut stdout) {
                if !send(d) {
                    break;
                }
            }
            let _ = child.wait();
        });
        Some(stdin)
    }

    fn sender(&self) -> impl Fn(Done) -> bool + Send + 'static {
        let (tx, window, message) = (self.tx.clone(), self.window, self.message);
        move |d| {
            let ok = tx.send(d).is_ok();
            let _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
            ok
        }
    }

    fn here(&self, jobs: Vec<Job>) {
        if jobs.is_empty() {
            return;
        }
        let send = self.sender();
        std::thread::spawn(move || {
            let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            jobs.into_iter().filter_map(perform).all(send);
            if com {
                unsafe { CoUninitialize() };
            }
        });
    }
}

fn perform(j: Job) -> Option<Done> {
    match j {
        Job::Icon { key, target } => icon(&target).map(|px| Done::Icon { key, px }),
        Job::Wallpaper { source: s, screens } => {
            let image = s.path.and_then(|p| image::load(&p, s.screen, s.size, s.fit, s.background).ok());
            Some(Done::Wallpaper { image: image.unwrap_or_else(|| plain(s.size, s.background)), screens })
        }
        Job::Programs => Some(Done::Programs(super::apps::installed())),
        Job::ProgramIcon(target) => icon(&target).map(|px| Done::ProgramIcon { target, px }),
    }
}

/// What the second process has left to do.
#[derive(Default)]
struct Pile {
    batches: Vec<VecDeque<Job>>,
    over: bool,
}

impl Pile {
    /// One line of the conversation. An empty one ends a batch.
    fn add(&mut self, line: &str) {
        if line.is_empty() {
            self.batches.push(VecDeque::new());
        } else if let Some(j) = job(line) {
            if self.batches.is_empty() {
                self.batches.push(VecDeque::new());
            }
            self.batches.last_mut().unwrap().push_back(j);
        }
    }

    /// The latest batch goes first: it is what is on the screen now.
    fn next(&mut self) -> Option<Job> {
        self.batches.iter_mut().rev().find_map(VecDeque::pop_front)
    }

    /// Nobody asks any more. The launcher has closed: its pictures are of no use, those of the dock are.
    fn close(&mut self) {
        self.over = true;
        self.batches.iter_mut().for_each(|b| b.retain(|j| matches!(j, Job::Icon { .. })));
    }
}

/// The second process: answers what it reads, and ends when nobody is left to ask.
pub fn clerk() {
    let pile = (Mutex::new(Pile::default()), Condvar::new());
    let work = || {
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let mut p = pile.0.lock().unwrap();
        loop {
            if let Some(j) = p.next() {
                drop(p);
                if let Some(d) = perform(j)
                    && send(&mut std::io::stdout().lock(), &d).is_err()
                {
                    // oedess is gone.
                    std::process::exit(0);
                }
                p = pile.0.lock().unwrap();
            } else if p.over {
                break;
            } else {
                p = pile.1.wait(p).unwrap();
            }
        }
        drop(p);
        if com {
            unsafe { CoUninitialize() };
        }
    };
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 4)) {
            s.spawn(work);
        }
        for l in std::io::stdin().lines().map_while(Result::ok) {
            pile.0.lock().unwrap().add(&l);
            pile.1.notify_one();
        }
        pile.0.lock().unwrap().close();
        pile.1.notify_all();
    });
}

// Neither names nor paths can hold a tab or a line break on Windows.
fn line(j: &Job) -> String {
    match j {
        Job::Icon { key, target } => format!("icon\t{key}\t{target}\n"),
        Job::ProgramIcon(target) => format!("program\t{target}\n"),
        Job::Programs => "programs\n".into(),
        Job::Wallpaper { .. } => String::new(),
    }
}

fn job(line: &str) -> Option<Job> {
    let mut p = line.split('\t');
    match (p.next()?, p.next(), p.next()) {
        ("icon", Some(k), Some(t)) => Some(Job::Icon { key: k.into(), target: t.into() }),
        ("program", Some(t), None) => Some(Job::ProgramIcon(t.into())),
        ("programs", None, None) => Some(Job::Programs),
        _ => None,
    }
}

/// An answer: a letter, then two pieces of data preceded by their length.
fn send(out: &mut impl Write, d: &Done) -> std::io::Result<()> {
    let list: String;
    let (kind, name, data) = match d {
        Done::Icon { key, px } => (b'i', key.as_str(), px.as_slice()),
        Done::ProgramIcon { target, px } => (b'p', target.as_str(), px.as_slice()),
        Done::Programs(all) => {
            list = all.iter().map(|p| format!("{}\t{}\n", p.name, p.target)).collect();
            (b'l', "", list.as_bytes())
        }
        Done::Wallpaper { .. } => return Ok(()),
    };
    out.write_all(&[kind])?;
    for piece in [name.as_bytes(), data] {
        out.write_all(&(piece.len() as u32).to_le_bytes())?;
        out.write_all(piece)?;
    }
    out.flush()
}

fn receive(from: &mut impl Read) -> Option<Done> {
    let mut kind = [0];
    from.read_exact(&mut kind).ok()?;
    let mut piece = || {
        let mut n = [0; 4];
        from.read_exact(&mut n).ok()?;
        let n = u32::from_le_bytes(n) as usize;
        let mut data = vec![0; if n <= 1 << 24 { n } else { return None }];
        from.read_exact(&mut data).ok()?;
        Some(data)
    };
    let (name, data) = (String::from_utf8(piece()?).ok()?, piece()?);
    let picture = data.len() == SIDE * SIDE * 4;
    match kind[0] {
        b'i' if picture => Some(Done::Icon { key: name, px: data }),
        b'p' if picture => Some(Done::ProgramIcon { target: name, px: data }),
        b'l' => {
            let program = |l: &str| {
                let (name, target) = l.split_once('\t')?;
                Some(Program { folded: search::fold(name), name: name.into(), target: target.into() })
            };
            Some(Done::Programs(String::from_utf8(data).ok()?.lines().filter_map(program).collect()))
        }
        _ => None,
    }
}

fn plain((w, h): (u32, u32), [r, g, b]: [u8; 3]) -> Image {
    Image { w, h, px: [b, g, r, 255].repeat((w * h) as usize) }
}

/// The best picture Windows has for a file, a shortcut or a packaged application.
fn icon(target: &str) -> Option<Vec<u8>> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&wide(target), None).ok()?;
        let at = |side: i32, flags| {
            let bmp = f.GetImage(SIZE { cx: side, cy: side }, flags).ok()?;
            let r = from_bitmap(bmp);
            let _ = DeleteObject(bmp.into());
            r
        };
        // Ask for the largest size: scaling 256 down beats scaling 48 up.
        let px = at(256, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)?;
        if adrift(&px) { at(48, SIIGBF_ICONONLY).or(Some(px)) } else { Some(px) }
    }
}

/// Old programs only have small icons. Asked for a large one, Windows leaves them in the middle of an empty square, with
/// sometimes a thin frame around it.
fn adrift(px: &[u8]) -> bool {
    let n = SIDE;
    let from_middle = |i: usize| (2 * i + 1).abs_diff(n);
    let ring = |x, y| (n * 3 / 8..n * 7 / 8).contains(&from_middle(x).max(from_middle(y)));
    let empty = |x: usize, y: usize| px[(y * n + x) * 4 + 3] < 24;
    (0..n).all(|y| (0..n).all(|x| !ring(x, y) || empty(x, y)))
}

unsafe fn from_bitmap(bmp: HBITMAP) -> Option<Vec<u8>> {
    unsafe {
        let mut b = BITMAP::default();
        if GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some((&mut b as *mut BITMAP).cast())) == 0 {
            return None;
        }
        let (w, h) = (b.bmWidth, b.bmHeight.abs());
        let mut px = vec![0u8; (w * h * 4) as usize];
        let mut info = header(w, h);
        let dc = GetDC(None);
        let n = GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        (n == h).then(|| resize(&fix_alpha(px), w as usize, h as usize))
    }
}

/// Pixels of a notification icon. The handle stays owned by its application.
pub fn from_hicon(icon: HICON, side: i32) -> Option<Vec<u8>> {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = header(side, side);
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok();
        let out = bmp.and_then(|bmp| {
            let old = SelectObject(dc, bmp.into());
            let ok = DrawIconEx(dc, 0, 0, icon, side, side, 0, None, DI_NORMAL).is_ok();
            let _ = GdiFlush();
            let px = std::slice::from_raw_parts(bits.cast::<u8>(), (side * side * 4) as usize).to_vec();
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            ok.then(|| resize(&fix_alpha(px), side as usize, side as usize))
        });
        let _ = DeleteDC(dc);
        out
    }
}

fn header(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Some old icons come without any alpha at all; others are not premultiplied.
fn fix_alpha(mut px: Vec<u8>) -> Vec<u8> {
    if px.chunks_exact(4).all(|p| p[3] == 0) {
        for p in px.chunks_exact_mut(4) {
            p[3] = if p[0] | p[1] | p[2] != 0 { 255 } else { 0 };
        }
    } else if px.chunks_exact(4).any(|p| p[..3].iter().any(|c| *c > p[3])) {
        for p in px.chunks_exact_mut(4) {
            for c in 0..3 {
                p[c] = (p[c] as u16 * p[3] as u16 / 255) as u8;
            }
        }
    }
    px
}

/// Area-weighted resampling to `SIDE` x `SIDE`, centred when the source is not square.
fn resize(src: &[u8], w: usize, h: usize) -> Vec<u8> {
    let side = w.max(h);
    let (ox, oy) = ((side - w) as f32 * 0.5, (side - h) as f32 * 0.5);
    let k = side as f32 / SIDE as f32;
    let at = |x: isize, y: isize, c: usize| {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize { 0.0 } else { src[(y as usize * w + x as usize) * 4 + c] as f32 }
    };
    let taps = (k.ceil() as usize).max(1);
    let mut out = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let mut sum = [0.0f32; 4];
            for j in 0..taps {
                for i in 0..taps {
                    // Bilinear samples spread evenly over the footprint of the output pixel.
                    let sx = (x as f32 + (i as f32 + 0.5) / taps as f32) * k - ox - 0.5;
                    let sy = (y as f32 + (j as f32 + 0.5) / taps as f32) * k - oy - 0.5;
                    let (fx, fy) = (sx - sx.floor(), sy - sy.floor());
                    let (ix, iy) = (sx.floor() as isize, sy.floor() as isize);
                    for (c, s) in sum.iter_mut().enumerate() {
                        let top = at(ix, iy, c) * (1.0 - fx) + at(ix + 1, iy, c) * fx;
                        let bottom = at(ix, iy + 1, c) * (1.0 - fx) + at(ix + 1, iy + 1, c) * fx;
                        *s += top * (1.0 - fy) + bottom * fy;
                    }
                }
            }
            out.extend(sum.map(|s| (s / (taps * taps) as f32 + 0.5) as u8));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resizing_keeps_flat_colours_and_centres() {
        for side in [16usize, 100, 128, 256] {
            let out = resize(&[10u8, 20, 30, 255].repeat(side * side), side, side);
            let mid = (SIDE / 2 * SIDE + SIDE / 2) * 4;
            assert_eq!(out.len(), SIDE * SIDE * 4);
            assert_eq!(&out[mid..mid + 4], &[10, 20, 30, 255], "{side}");
        }
        let wide = resize(&[255u8; 4].repeat(64 * 32), 64, 32);
        assert_eq!(wide[3], 0);
        assert_eq!(wide[(SIDE / 2 * SIDE) * 4 + 7], 255);
    }

    #[test]
    fn missing_alpha_is_rebuilt() {
        assert_eq!(fix_alpha(vec![1, 2, 3, 0, 0, 0, 0, 0]), [1, 2, 3, 255, 0, 0, 0, 0]);
        assert_eq!(fix_alpha(vec![200, 0, 0, 128]), [100, 0, 0, 128]);
    }

    #[test]
    fn small_icons_lost_in_a_large_square_are_noticed() {
        let n = SIDE;
        let square = |inner: usize, frame: bool| {
            let mut px = vec![0u8; n * n * 4];
            for (i, p) in px.chunks_exact_mut(4).enumerate() {
                let far = (2 * (i % n) + 1).abs_diff(n).max((2 * (i / n) + 1).abs_diff(n));
                if far < inner || frame && far + 2 >= n {
                    p.fill(255);
                }
            }
            px
        };
        assert!(adrift(&square(n / 5, false)) && adrift(&square(n / 5, true)));
        assert!(!adrift(&square(n * 3 / 4, false)) && !adrift(&square(n, false)));
    }

    #[test]
    fn answers_survive_the_trip_between_processes() {
        let p = Program { name: "Éditeur".into(), target: "shell:AppsFolder\\x!y".into(), folded: "editeur".into() };
        let mut wire = Vec::new();
        send(&mut wire, &Done::Programs(vec![p])).unwrap();
        send(&mut wire, &Done::Icon { key: "a".into(), px: vec![7; SIDE * SIDE * 4] }).unwrap();
        let mut from = wire.as_slice();
        let Some(Done::Programs(l)) = receive(&mut from) else { panic!() };
        assert_eq!((l[0].name.as_str(), l[0].target.as_str(), l[0].folded.as_str()), ("Éditeur", "shell:AppsFolder\\x!y", "editeur"));
        assert!(matches!(receive(&mut from), Some(Done::Icon { key, px }) if key == "a" && px[9] == 7));
        assert!(receive(&mut from).is_none());
        assert!(receive(&mut [b'i', 255, 255, 255, 255].as_slice()).is_none());
    }

    #[test]
    fn requests_survive_it_too() {
        let same = |j: Job| line(&j) == line(&job(line(&j).trim_end()).unwrap());
        assert!(same(Job::Programs) && same(Job::ProgramIcon("a b".into())));
        assert!(same(Job::Icon { key: "k".into(), target: "c:\\x y.exe".into() }));
        assert!(job("format\tc:").is_none());
    }

    #[test]
    fn the_latest_request_is_served_first_and_in_order() {
        let mut p = Pile::default();
        ["program\ta", "icon\tk\tb", "", "program\tc", "program\td", ""].iter().for_each(|l| p.add(l));
        let name = |j: Option<Job>| j.map(|j| line(&j).trim_end().rsplit('\t').next().unwrap().to_owned());
        assert_eq!(name(p.next()).as_deref(), Some("c"));
        assert_eq!(name(p.next()).as_deref(), Some("d"));
        p.close();
        assert_eq!((name(p.next()).as_deref(), name(p.next())), (Some("b"), None));
    }
}
