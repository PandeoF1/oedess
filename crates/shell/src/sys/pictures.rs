//! Icons and wallpapers are read away from the interface: the shell may take its time to answer, a frame may not.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_FAIL, FreeLibrary, HANDLE, HWND, LPARAM, MAX_PATH, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, CreateSemaphoreW, ReleaseSemaphore};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, HRESULT, PCWSTR, Result};

use oedess_core::icon;

use super::{apps, prism, suite, wide};
use crate::gfx::icons::SIDE;
use crate::gfx::image::{self, Fit, Image};
use crate::model::Program;

#[derive(Clone)]
pub enum Job {
    Icon {
        key: String,
        target: String,
    },
    /// What is inside a file, or its icon if that cannot be shown.
    Inside {
        key: String,
        target: String,
    },
    /// A picture for the monitors with these handles.
    Wallpaper {
        source: Source,
        screens: Vec<isize>,
    },
    /// The list of installed programs, with or without the instances of Prism Launcher.
    Programs(bool),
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
    Icon {
        key: String,
        px: Vec<u8>,
    },
    Wallpaper {
        image: Image,
        screens: Vec<isize>,
    },
    Programs(Vec<Program>),
    ProgramIcon {
        target: String,
        px: Vec<u8>,
    },
    /// Neither the shell nor the file itself has a picture for this key.
    Missing {
        key: String,
        why: String,
    },
}

/// Asking the shell for icons makes it load what other programs plug into it: cloud drives, archivers, version control. They
/// weigh megabytes and never leave. So a second copy of oedess asks, and takes all of it away when it ends.
pub struct Loader {
    tx: Sender<Done>,
    pub rx: Receiver<Done>,
    window: isize,
    message: u32,
    clerk: Option<Clerk>,
}

/// What was asked and not answered yet.
type Pending = Arc<Mutex<Vec<Job>>>;

struct Clerk {
    ask: ChildStdin,
    pending: Pending,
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
            c.pending.lock().unwrap().extend(shell.iter().cloned());
            if c.ask.write_all(lines.as_bytes()).is_ok() {
                return;
            }
            // Asked again below, not by the thread that listened to this one.
            c.pending.lock().unwrap().retain(|p| !shell.iter().any(|j| line(j) == line(p)));
            self.clerk = None;
        }
        self.here(shell);
    }

    /// Lets the second process go, once it is done with what it was asked.
    pub fn rest(&mut self) {
        self.clerk = None;
    }

    fn hire(&self) -> Option<Clerk> {
        let (child, ask) = start_clerk()?;
        let pending = Pending::default();
        let (send, left) = (self.sender(), pending.clone());
        std::thread::spawn(move || {
            listen(child, &left, &send);
            // Something it loaded made it crash or hang. Ask again one by one, so that only the culprit goes without.
            let left = std::mem::take(&mut *left.lock().unwrap());
            for j in left.into_iter().filter(|j| !matches!(j, Job::ProgramIcon(_))) {
                let alone = Pending::new(Mutex::new(vec![j.clone()]));
                if let Some((child, mut ask)) = start_clerk() {
                    let _ = ask.write_all(line(&j).as_bytes());
                    drop(ask);
                    listen(child, &alone, &send);
                }
                if let (false, Job::Icon { key, .. } | Job::Inside { key, .. }) = (alone.lock().unwrap().is_empty(), j) {
                    send(Done::Missing { key, why: "the shell did not survive the question".into() });
                }
            }
        });
        Some(Clerk { ask, pending })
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

fn start_clerk() -> Option<(Child, ChildStdin)> {
    use std::os::windows::process::CommandExt;
    let mut child = Command::new(std::env::current_exe().ok()?)
        .arg("--clerk")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .ok()?;
    let ask = child.stdin.take()?;
    Some((child, ask))
}

/// Passes the answers of a clerk on until it ends.
fn listen(mut child: Child, pending: &Pending, send: &impl Fn(Done) -> bool) {
    if let Some(mut out) = child.stdout.take() {
        while let Some(d) = receive(&mut out) {
            pending.lock().unwrap().retain(|j| match (&d, j) {
                (Done::Icon { key, .. } | Done::Missing { key, .. }, Job::Icon { key: k, .. } | Job::Inside { key: k, .. }) => key != k,
                (Done::ProgramIcon { target, .. } | Done::Missing { key: target, .. }, Job::ProgramIcon(t)) => target != t,
                (Done::Programs(_), Job::Programs(_)) => false,
                _ => true,
            });
            if !send(d) {
                break;
            }
        }
    }
    let _ = child.wait();
}

fn perform(j: Job) -> Option<Done> {
    let found = |r: Result<Vec<u8>>, key: String, done: fn(String, Vec<u8>) -> Done| match r {
        Ok(px) => done(key, px),
        Err(e) => Done::Missing { key, why: e.to_string() },
    };
    match j {
        Job::Icon { key, target } => Some(found(icon(&target), key, |key, px| Done::Icon { key, px })),
        Job::Inside { key, target } => {
            let px = inside(&target).or_else(|_| icon(&target));
            Some(found(px, key, |key, px| Done::Icon { key, px }))
        }
        Job::Wallpaper { source: s, screens } => {
            let image = s.path.and_then(|p| image::load(&p, s.screen, s.size, s.fit, s.background).ok());
            Some(Done::Wallpaper { image: image.unwrap_or_else(|| plain(s.size, s.background)), screens })
        }
        Job::Programs(games) => {
            let mut all = apps::installed();
            // After the others: they are looked for by name, not leafed through.
            all.extend(if games { prism::programs() } else { vec![] });
            Some(Done::Programs(all))
        }
        Job::ProgramIcon(target) => Some(found(icon(&target), target, |target, px| Done::ProgramIcon { target, px })),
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
///
/// Extensions of the shell are COM objects that call each other across threads. Every thread here must therefore handle
/// messages while it waits, this one included: a thread that merely sleeps blocks the others for good.
pub fn clerk() {
    const PATIENCE: Duration = Duration::from_secs(8);
    type Busy = Vec<Option<Instant>>;
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 4));
    let Ok(bell) = (unsafe { CreateSemaphoreW(None, 0, 1 << 20, None) }) else { return };
    let bell = bell.0 as isize;
    let pile = Arc::new(Mutex::new(Pile::default()));
    let busy: Arc<Mutex<Busy>> = Arc::new(Mutex::new(vec![None; threads]));
    let workers: Vec<_> = (0..threads)
        .map(|n| {
            let (pile, busy) = (pile.clone(), busy.clone());
            std::thread::spawn(move || {
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                loop {
                    let (job, over) = {
                        let mut p = pile.lock().unwrap();
                        (p.next(), p.over)
                    };
                    let Some(j) = job else {
                        if over {
                            break;
                        }
                        wait(Some(bell), u32::MAX);
                        continue;
                    };
                    busy.lock().unwrap()[n] = Some(Instant::now());
                    let d = perform(j);
                    busy.lock().unwrap()[n] = None;
                    if d.is_some_and(|d| send(&mut std::io::stdout().lock(), &d).is_err()) {
                        // oedess is gone.
                        std::process::exit(0);
                    }
                }
            })
        })
        .collect();
    std::thread::spawn(move || {
        let ring = |n| drop(unsafe { ReleaseSemaphore(HANDLE(bell as _), n, None) });
        for l in std::io::stdin().lines().map_while(|l| l.ok()) {
            pile.lock().unwrap().add(&l);
            ring(1);
        }
        pile.lock().unwrap().close();
        ring(threads as i32);
    });
    while !workers.iter().all(|w| w.is_finished()) {
        wait(None, 50);
        if busy.lock().unwrap().iter().flatten().any(|since| since.elapsed() > PATIENCE) {
            // One request hangs. The parent asks again for all that is missing.
            std::process::exit(1);
        }
    }
    // Without the farewells: extensions are known to crash on the way out.
    std::process::exit(0);
}

/// Waits for `bell`, or `ms`, while handling messages.
fn wait(bell: Option<isize>, ms: u32) {
    let bell = bell.map(|b| [HANDLE(b as _)]);
    unsafe {
        MsgWaitForMultipleObjectsEx(bell.as_ref().map(|b| &b[..]), ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&m);
        }
    }
}

// Neither names nor paths can hold a tab or a line break on Windows.
fn line(j: &Job) -> String {
    match j {
        Job::Icon { key, target } => format!("icon\t{key}\t{target}\n"),
        Job::Inside { key, target } => format!("inside\t{key}\t{target}\n"),
        Job::ProgramIcon(target) => format!("program\t{target}\n"),
        Job::Programs(games) => format!("programs\t{games}\n"),
        Job::Wallpaper { .. } => String::new(),
    }
}

fn job(line: &str) -> Option<Job> {
    let mut p = line.split('\t');
    match (p.next()?, p.next(), p.next()) {
        ("icon", Some(k), Some(t)) => Some(Job::Icon { key: k.into(), target: t.into() }),
        ("inside", Some(k), Some(t)) => Some(Job::Inside { key: k.into(), target: t.into() }),
        ("program", Some(t), None) => Some(Job::ProgramIcon(t.into())),
        ("programs", Some(games), None) => Some(Job::Programs(games == "true")),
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
            list = all.iter().map(|p| format!("{}\t{}\t{}\t{}\n", p.name, p.target, p.key, p.folded)).collect();
            (b'l', "", list.as_bytes())
        }
        Done::Missing { key, why } => (b'x', key.as_str(), why.as_bytes()),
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
        b'x' => Some(Done::Missing { key: name, why: String::from_utf8_lossy(&data).into_owned() }),
        b'l' => {
            let program = |l: &str| {
                let mut p = l.split('\t').map(str::to_owned);
                Some(Program { name: p.next()?, target: p.next()?, key: p.next()?, folded: p.next()? })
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
fn icon(target: &str) -> Result<Vec<u8>> {
    if let Some(id) = prism::id_of(target) {
        return prism::icon(id).ok_or_else(|| Error::from(E_FAIL));
    }
    if let Some(k) = suite::of(target) {
        // One of the pictures in our own executable.
        let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        return from_file(&exe, k.icon() as i32 - 1).ok_or_else(|| Error::from(E_FAIL));
    }
    match from_shell(target) {
        // Now and then the shell answers with the picture of any program at all, although this one has its own.
        Ok(px) if apps::faceless(target) => Ok(apps::icon_places(target).iter().find_map(|(file, i)| from_file(file, *i)).unwrap_or(px)),
        Ok(px) => Ok(px),
        // The shell may be confused by an extension; the file still holds its icon.
        Err(e) => from_file(target, 0).ok_or(e),
    }
}

/// What Windows shows of a picture, a film or a document. It keeps them: the second time costs nothing.
fn inside(target: &str) -> Result<Vec<u8>> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&wide(target), None)?;
        let side = SIDE as i32;
        let bmp = f.GetImage(SIZE { cx: side, cy: side }, SIIGBF_THUMBNAILONLY)?;
        let r = whole(bmp);
        let _ = DeleteObject(bmp.into());
        r.ok_or_else(|| Error::from(E_FAIL))
    }
}

const E_PENDING: HRESULT = HRESULT(0x8000000Au32 as i32);

fn from_shell(target: &str) -> Result<Vec<u8>> {
    // For tests: an extension of the shell that takes the process down when it meets this file.
    if std::env::var("OEDESS_FAULT").is_ok_and(|f| target.to_lowercase().contains(&f)) {
        std::process::abort();
    }
    let at = |f: &IShellItemImageFactory, side: i32, flags| unsafe {
        let mut tries = 0;
        let bmp = loop {
            match f.GetImage(SIZE { cx: side, cy: side }, flags) {
                // Being prepared, for example downloaded.
                Err(e) if e.code() == E_PENDING && tries < 20 => {
                    tries += 1;
                    wait(None, 100);
                }
                r => break r?,
            }
        };
        let r = from_bitmap(bmp);
        let _ = DeleteObject(bmp.into());
        r.ok_or_else(|| Error::from(E_FAIL))
    };
    let f: IShellItemImageFactory = unsafe { SHCreateItemFromParsingName(&wide(target), None)? };
    // Ask for the largest size: scaling 256 down beats scaling 48 up.
    let px = at(&f, 256, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)?;
    if adrift(&px) { at(&f, 48, SIIGBF_ICONONLY).or(Ok(px)) } else { Ok(px) }
}

fn from_file(path: &str, index: i32) -> Option<Vec<u8>> {
    let mut name = [0u16; MAX_PATH as usize];
    let w: Vec<u16> = path.encode_utf16().collect();
    name.get_mut(..w.len()).filter(|n| n.len() < MAX_PATH as usize)?.copy_from_slice(&w);
    let mut found = [HICON::default()];
    unsafe {
        let n = PrivateExtractIconsW(&name, index, 256, 256, Some(&mut found), None, 0);
        if n == 0 || n == u32::MAX || found[0].is_invalid() {
            return None;
        }
        let px = from_hicon(found[0], 256, false);
        let _ = DestroyIcon(found[0]);
        px
    }
}

/// The icon a window shows in its corner and on the taskbar.
pub fn of_window(h: HWND) -> Option<Vec<u8>> {
    let ask = |kind: u32| unsafe {
        let mut r = 0usize;
        SendMessageTimeoutW(h, WM_GETICON, WPARAM(kind as usize), LPARAM(0), SMTO_ABORTIFHUNG | SMTO_BLOCK, 60, Some(&mut r));
        (r != 0).then_some(HICON(r as _))
    };
    let class = || {
        let r = unsafe { GetClassLongPtrW(h, GCLP_HICON) };
        (r != 0).then_some(HICON(r as _))
    };
    of_icon(ask(ICON_BIG).or_else(class).or_else(|| ask(ICON_SMALL2))?, false)
}

/// Pixels of an icon at the size it was drawn for: asked for another one, Windows skips or repeats pixels. The handle stays
/// owned by its application. `exact`: for one that is shown at that very size.
pub fn of_icon(icon: HICON, exact: bool) -> Option<Vec<u8>> {
    let mut i = ICONINFO::default();
    let mut b = BITMAP::default();
    unsafe {
        GetIconInfo(icon, &mut i).ok()?;
        let of = if i.hbmColor.is_invalid() { i.hbmMask } else { i.hbmColor };
        GetObjectW(of.into(), size_of::<BITMAP>() as i32, Some((&mut b as *mut BITMAP).cast()));
        let _ = DeleteObject(i.hbmMask.into());
        let _ = DeleteObject(i.hbmColor.into());
    }
    from_hicon(icon, b.bmWidth.clamp(16, 256), exact)
}

/// The same icon in the size it was drawn largest, when it comes from the file of a program: only the small one was sent.
pub fn from_origin(icon: HICON) -> Option<Vec<u8>> {
    unsafe {
        let mut i = ICONINFOEXW { cbSize: size_of::<ICONINFOEXW>() as u32, ..Default::default() };
        if !GetIconInfoExW(icon, &mut i).as_bool() {
            return None;
        }
        let _ = DeleteObject(i.hbmMask.into());
        let _ = DeleteObject(i.hbmColor.into());
        if i.szModName[0] == 0 || i.wResID == 0 && i.szResName[0] == 0 {
            return None;
        }
        let name = if i.wResID != 0 { PCWSTR(i.wResID as usize as _) } else { PCWSTR(i.szResName.as_ptr()) };
        let file = LoadLibraryExW(PCWSTR(i.szModName.as_ptr()), None, LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE).ok()?;
        let px = || {
            // The list of its sizes: six bytes, then fourteen for each, the width first. 0 stands for 256.
            let found = FindResourceW(Some(file), name, RT_GROUP_ICON);
            let size = SizeofResource(Some(file), found) as usize;
            let list = LockResource(LoadResource(Some(file), found).ok()?).cast::<u8>();
            if found.is_invalid() || list.is_null() {
                return None;
            }
            let list = std::slice::from_raw_parts(list, size);
            let side = list.get(6..)?.chunks_exact(14).map(|e| if e[0] == 0 { 256 } else { e[0] as i32 }).max().filter(|s| *s >= 32)?;
            let large = HICON(LoadImageW(Some(file.into()), name, IMAGE_ICON, side, side, LR_DEFAULTCOLOR).ok()?.0);
            let px = from_hicon(large, side, false);
            let _ = DestroyIcon(large);
            px
        };
        let px = px();
        let _ = FreeLibrary(file);
        px
    }
}

/// `px` again from the large picture of its program, when it is the same one drawn small, or the symbol on it in white:
/// notification icons often are, and come with too few pixels to be pretty.
pub fn finer(px: &[u8], exe: &str) -> Option<Vec<u8>> {
    let large = from_file(exe, 0)?;
    if icon::same(px, &large, SIDE) { Some(large) } else { icon::symbol(px, &large, SIDE) }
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

/// All of a picture, whatever its shape, in the middle of a square.
unsafe fn whole(bmp: HBITMAP) -> Option<Vec<u8>> {
    unsafe {
        let mut b = BITMAP::default();
        if GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some((&mut b as *mut BITMAP).cast())) == 0 {
            return None;
        }
        let (w, h) = (b.bmWidth, b.bmHeight.abs());
        let side = SIDE as i32;
        if w == 0 || h == 0 || w > side || h > side {
            return from_bitmap(bmp);
        }
        let mut px = vec![0u8; (w * h * 4) as usize];
        let mut info = header(w, h);
        let dc = GetDC(None);
        let n = GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let px = (n == h).then(|| fix_alpha(px))?;
        let mut out = vec![0u8; SIDE * SIDE * 4];
        let (w, h) = (w as usize, h as usize);
        let (x, y) = ((SIDE - w) / 2, (SIDE - h) / 2);
        for (i, row) in px.chunks_exact(w * 4).enumerate() {
            let at = ((y + i) * SIDE + x) * 4;
            out[at..at + w * 4].copy_from_slice(row);
        }
        Some(out)
    }
}

/// The handle stays owned by its application.
fn from_hicon(icon: HICON, side: i32, exact: bool) -> Option<Vec<u8>> {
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
            ok.then(|| {
                let (px, side) = (fix_alpha(px), side as usize);
                // Enlarged without smoothing here, those shown at their own size come out exactly as drawn.
                if exact && side <= 32 && SIDE.is_multiple_of(side) { repeat(&px, side) } else { resize(&px, side, side) }
            })
        });
        let _ = DeleteDC(dc);
        out
    }
}

fn repeat(px: &[u8], side: usize) -> Vec<u8> {
    let k = SIDE / side;
    let at = |i: usize| ((i / SIDE / k) * side + i % SIDE / k) * 4;
    (0..SIDE * SIDE).flat_map(|i| px[at(i)..at(i) + 4].iter().copied()).collect()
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

    /// Draws the icons of the programs of this very computer, in the looks of one colour. They are nobody else's business: the sheet
    /// goes where `OEDESS_SHEET` says, and nowhere else.
    #[test]
    #[ignore = "looks at the programs of this computer"]
    fn a_sheet_of_real_icons() {
        use crate::gfx::draw::Target;
        use crate::gfx::image::{read_back, save_png};
        use crate::paint::{Env, Painter};
        use crate::ui::{BODY, Fades, Input};
        use oedess_core::color::Color;
        use oedess_core::config::{Config, IconLook};
        use oedess_core::geom::Rect;
        use oedess_core::style::{System, Theme};
        let Some(to) = std::env::var_os("OEDESS_SHEET") else { return };
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let wanted: Vec<String> = std::env::var("OEDESS_NAMES").unwrap_or_default().split(',').map(|n| n.to_lowercase()).collect();
        let all = super::apps::installed();
        let named = |n: &String| all.iter().find(|p| p.name.to_lowercase().starts_with(n.as_str()));
        let chosen: Vec<_> =
            wanted.iter().filter(|n| !n.is_empty()).filter_map(named).chain(all.iter().step_by(all.len() / 40 + 1)).take(56).collect();
        let mut p = Painter::new("Segoe UI", 1.0).unwrap();
        let icons: Vec<_> = chosen.iter().map(|c| super::icon(&c.target).ok().and_then(|px| p.icons.insert(&p.gfx, &px).ok())).collect();
        let (cell, across) = (92.0, 14);
        let looks = [(IconLook::Mono, true), (IconLook::Mono, false), (IconLook::Tinted, true)];
        let rows = icons.len().div_ceil(across);
        let size = (cell * across as f32, cell * (rows * looks.len()) as f32);
        let tex = p.gfx.texture(size.0 as u32, size.1 as u32, None, true).unwrap();
        for (n, (look, dark)) in looks.into_iter().enumerate() {
            let mut c = Config::default();
            c.dock.icons = Some(look);
            c.appearance = if dark { oedess_core::config::Appearance::Dark } else { oedess_core::config::Appearance::Light };
            let theme = Theme::resolve(&c, &System { accent: Color::hex(0x3d8bff), ..Default::default() });
            let rtv = tex.rtv.clone().unwrap();
            let target = Target { rtv: &rtv, size, origin: (0.0, 0.0), scale: 1.0, clear: n == 0, backdrop: [0.0; 4] };
            let (input, mut fades) = (Input::default(), Fades::default());
            let env = Env {
                backdrop: None,
                theme: &theme,
                lang: oedess_core::text::Lang::En,
                input: &input,
                fades: &mut fades,
                dt: 0.0,
                still: true,
                lamp: false,
                picture: 0.0,
            };
            p.paint(&target, env, |ui| {
                let top = n as f32 * rows as f32 * cell;
                let ground = Rect::new(0.0, top, size.0, rows as f32 * cell);
                ui.d.gradient(
                    ground,
                    0.0,
                    Color::hex(if dark { 0x101a6a } else { 0xb9cfe8 }),
                    Color::hex(if dark { 0x2d56d8 } else { 0xe9eef6 }),
                );
                for (i, icon) in icons.iter().enumerate() {
                    let r = Rect::new((i % across) as f32 * cell + 14.0, top + (i / across) as f32 * cell + 8.0, 60.0, 60.0);
                    crate::views::dock::draw_icon(ui, *icon, crate::gfx::glyphs::Glyph::App, r);
                    let line = Rect::new(r.x - 12.0, r.bottom() + 1.0, 84.0, 16.0);
                    ui.d.text(&chosen[i].name, BODY, line, crate::gfx::draw::Align::Center, theme.text);
                }
            })
            .unwrap();
        }
        save_png(&read_back(&p.gfx, &tex.tex).unwrap(), std::path::Path::new(&to)).unwrap();
    }

    #[test]
    fn repeating_pixels_changes_none() {
        let px: Vec<u8> = (0..16 * 16u32).flat_map(|i| [i as u8, (i / 16) as u8, 7, 255]).collect();
        let big = repeat(&px, 16);
        assert_eq!(big.len(), SIDE * SIDE * 4);
        let at = |x: usize, y: usize| &big[(y * SIDE + x) * 4..][..4];
        assert_eq!((at(0, 0), at(7, 7), at(8, 0), at(127, 127)), (&px[..4], &px[..4], &px[4..8], &px[255 * 4..]));
    }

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
        let p = Program { name: "Éditeur".into(), target: "shell:AppsFolder\\x!y".into(), key: "x".into(), folded: "editeur".into() };
        let mut wire = Vec::new();
        send(&mut wire, &Done::Programs(vec![p])).unwrap();
        send(&mut wire, &Done::Icon { key: "a".into(), px: vec![7; SIDE * SIDE * 4] }).unwrap();
        let mut from = wire.as_slice();
        let Some(Done::Programs(l)) = receive(&mut from) else { panic!() };
        assert_eq!(
            (l[0].name.as_str(), l[0].target.as_str(), l[0].key.as_str(), l[0].folded.as_str()),
            ("Éditeur", "shell:AppsFolder\\x!y", "x", "editeur")
        );
        assert!(matches!(receive(&mut from), Some(Done::Icon { key, px }) if key == "a" && px[9] == 7));
        assert!(receive(&mut from).is_none());
        assert!(receive(&mut [b'i', 255, 255, 255, 255].as_slice()).is_none());
    }

    #[test]
    fn requests_survive_it_too() {
        let same = |j: Job| line(&j) == line(&job(line(&j).trim_end()).unwrap());
        assert!(same(Job::Programs(true)) && same(Job::Programs(false)) && same(Job::ProgramIcon("a b".into())));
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
