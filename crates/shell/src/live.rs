//! Live mode: refracts whatever is on screen, by duplicating the desktop.
//!
//! A thread sleeps until the compositor reports a change, ignores it unless pixels under our glass really are different,
//! and copies just those regions. A still desktop costs nothing; a video behind the dock costs one small copy per frame.
//!
//! It only runs while a window is behind a piece of our glass: over the wallpaper, a picture prepared once does as well. A game
//! that covers the screen is left alone unless something of ours is open over it.
//!
//! Our own windows must stay out of the picture, or the glass would refract itself. That is why they are excluded from
//! every capture meanwhile. `App::photograph` steps aside when a screenshot is being taken.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_ACCESSDENIED, HANDLE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{Interface, Result};

use crate::gfx::{Gfx, device_on};
use crate::screen::overlap;
use crate::window::WM_LIVE;

/// No need to look more often than this, however fast a game runs.
const PACE: Duration = Duration::from_millis(15);

#[derive(Default)]
struct Shared {
    /// Places seen through glass, relative to the monitor. None: rest.
    regions: Mutex<Vec<RECT>>,
    /// Rung when they change, and to stop.
    bell: Condvar,
    fresh: AtomicBool,
    /// How many times the regions have changed, and what that was when the latest picture was taken.
    asked: AtomicU32,
    served: AtomicU32,
    stop: AtomicBool,
    /// A change was announced and not handled yet.
    pending: AtomicBool,
    /// Where the picture has changed since somebody last asked, relative to the monitor.
    changed: Mutex<Vec<RECT>>,
}

/// All of a monitor, whatever its size.
const EVERYWHERE: RECT = RECT { left: 0, top: 0, right: 1 << 20, bottom: 1 << 20 };

pub struct Live(Arc<Shared>);

/// What `WM_LIVE` says in its second parameter. It cannot work here.
pub const FAILED: isize = 1;
/// The screen cannot be copied for now. The next picture says that it can again.
pub const HELD: isize = 2;

/// Handed from one thread to the other, and used by one at a time.
struct Parcel(IDXGIAdapter, HANDLE);
unsafe impl Send for Parcel {}

/// What the thread works with. It has a device of its own: waiting for the next frame holds the device's lock, and on a
/// shared one that would freeze the interface. The picture itself is a texture both devices can see.
struct Remote {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    into: ID3D11Texture2D,
    output: IDXGIOutput1,
    done: ID3D11Query,
}

impl Remote {
    /// Sends the copies off and waits for them, so that the picture is complete before anyone hears about it.
    unsafe fn finish(&self) {
        unsafe {
            self.ctx.End(&self.done);
            self.ctx.Flush();
            for _ in 0..200 {
                let mut over = 0i32;
                let size = size_of::<i32>() as u32;
                // Not ready is a success code, so the value tells.
                if self.ctx.GetData(&self.done, Some((&mut over as *mut i32).cast()), size, 0).is_err() || over != 0 {
                    break;
                }
                std::thread::sleep(Duration::from_micros(200));
            }
        }
    }
}

impl Live {
    /// Everything that takes time happens on the new thread. `window` hears about pictures, or about a failure.
    pub fn start(gfx: &Gfx, monitor: HMONITOR, into: &ID3D11Texture2D, window: HWND) -> Result<Self> {
        let parcel = unsafe { Parcel(gfx.device.cast::<IDXGIDevice>()?.GetAdapter()?, into.cast::<IDXGIResource>()?.GetSharedHandle()?) };
        let (shared, tell) = (Arc::<Shared>::default(), (window.0 as isize, monitor.0 as usize));
        let mine = shared.clone();
        std::thread::spawn(move || {
            let parcel = parcel;
            match unsafe { Remote::new(&parcel, HMONITOR(tell.1 as _)) } {
                Ok(r) => {
                    // For the tests: as if something were in the way for a while.
                    if std::env::var("OEDESS_LIVE").is_ok_and(|v| v == "held") {
                        say(HELD, tell);
                        std::thread::sleep(Duration::from_secs(12));
                    }
                    run(&r, &mine, tell)
                }
                Err(e) => fail(&e, tell),
            }
        });
        Ok(Self(shared))
    }

    /// Where to look from now on. Nowhere: the thread sleeps, and the picture is out of date when it wakes up.
    pub fn watch(&self, regions: &[RECT]) {
        let mut r = self.0.regions.lock().unwrap();
        if *r != regions {
            *r = regions.to_vec();
            self.0.asked.fetch_add(1, Ordering::AcqRel);
            self.0.fresh.store(true, Ordering::Release);
            self.0.bell.notify_all();
        }
    }

    /// Whether the picture holds all the regions asked for. Before that, there is nothing where the new ones are.
    pub fn served(&self) -> bool {
        self.0.served.load(Ordering::Acquire) == self.0.asked.load(Ordering::Acquire)
    }

    /// Call for every `WM_LIVE` message. Says where the picture has changed since the last one.
    pub fn handled(&self) -> Vec<RECT> {
        // In this order: what comes in between is announced again.
        self.0.pending.store(false, Ordering::Release);
        std::mem::take(&mut self.0.changed.lock().unwrap())
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.0.stop.store(true, Ordering::Release);
        // Taken so that the bell cannot ring between its last look and its falling asleep.
        let _r = self.0.regions.lock().unwrap();
        self.0.bell.notify_all();
    }
}

impl Remote {
    unsafe fn new(p: &Parcel, monitor: HMONITOR) -> Result<Self> {
        unsafe {
            let output = find_output(&p.0, monitor)?;
            let (device, ctx) = device_on(Some(&p.0), D3D_DRIVER_TYPE_UNKNOWN)?;
            let mut into: Option<ID3D11Texture2D> = None;
            device.OpenSharedResource(p.1, &mut into)?;
            let mut done = None;
            device.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut done))?;
            Ok(Self { device, ctx, into: into.unwrap(), output, done: done.unwrap() })
        }
    }
}

fn fail(e: &windows::core::Error, tell: (isize, usize)) {
    crate::log(&format!("live glass unavailable, each piece of it looks for itself: {e}"));
    say(FAILED, tell);
}

fn say(what: isize, (window, monitor): (isize, usize)) {
    let _ = unsafe { PostMessageW(Some(HWND(window as _)), WM_LIVE, WPARAM(monitor), LPARAM(what)) };
}

unsafe fn find_output(adapter: &IDXGIAdapter, monitor: HMONITOR) -> Result<IDXGIOutput1> {
    unsafe {
        let mut i = 0;
        loop {
            let o = adapter.EnumOutputs(i)?;
            if o.GetDesc()?.Monitor == monitor {
                return o.cast();
            }
            i += 1;
        }
    }
}

fn run(r: &Remote, shared: &Shared, tell: (isize, usize)) {
    // In a row: one that worked in between starts the count again.
    let (mut failures, mut logged) = (0, false);
    loop {
        {
            let mut regions = shared.regions.lock().unwrap();
            while regions.is_empty() && !shared.stop.load(Ordering::Acquire) {
                regions = shared.bell.wait(regions).unwrap();
            }
        }
        if shared.stop.load(Ordering::Acquire) {
            return;
        }
        let Err(e) = (unsafe { duplicate(r, shared, tell, &mut failures) }) else {
            failures = 0;
            continue;
        };
        // The duplication dies on every mode change, prompt of the administrator or exclusive full screen, and mostly starts again at
        // once. The lock screen hides the desktop for as long as it pleases, and other programs may be in the way: that is no reason
        // to give up for good, but not one to leave the glass without a picture either.
        failures += 1;
        let denied = e.code() == E_ACCESSDENIED;
        if failures == if denied { 3 } else { 6 } {
            if !std::mem::replace(&mut logged, true) {
                crate::log(&format!("the screen cannot be copied for now, each piece of glass looks for itself: {e}"));
            }
            say(HELD, tell);
        }
        let pause = if denied { 1000 } else { (80 * failures).min(5000) };
        let regions = shared.regions.lock().unwrap();
        if !shared.stop.load(Ordering::Acquire) {
            drop(shared.bell.wait_timeout(regions, Duration::from_millis(pause)).unwrap());
        }
    }
}

/// Until there is nothing to look at. `failures` goes back to 0 once a picture has come.
unsafe fn duplicate(r: &Remote, shared: &Shared, window: (isize, usize), failures: &mut u64) -> Result<()> {
    unsafe {
        let dup = r.output.DuplicateOutput(&r.device)?;
        let mut rects: Vec<u8> = Vec::new();
        let mut probes: Vec<Probe> = Vec::new();
        let mut first = true;
        shared.fresh.store(true, Ordering::Release);
        while !shared.stop.load(Ordering::Acquire) {
            let began = Instant::now();
            let (mut info, mut res) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            match dup.AcquireNextFrame(100, &mut info, &mut res) {
                Ok(()) => {}
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                    if shared.regions.lock().unwrap().is_empty() {
                        return Ok(());
                    }
                    if !shared.fresh.load(Ordering::Acquire) || first {
                        continue;
                    }
                    // Nothing moves, and yet there is a new place to look at: starting over brings the whole picture.
                    return Ok(());
                }
                Err(e) => return Err(e),
            }
            // 0 means that only the pointer moved. The picture that comes with it is still the one of the desktop, and there may be
            // a new place to look at.
            if info.LastPresentTime != 0 || first || shared.fresh.load(Ordering::Acquire) {
                let desk: ID3D11Texture2D = res.as_ref().unwrap().cast()?;
                let mut size = D3D11_TEXTURE2D_DESC::default();
                desk.GetDesc(&mut size);
                let moved = shared.fresh.swap(false, Ordering::AcqRel).then(|| {
                    let r = shared.regions.lock().unwrap();
                    (r.clone(), shared.asked.load(Ordering::Acquire))
                });
                let revision = moved.as_ref().map(|m| m.1);
                let moved = moved.map(|m| m.0);
                if moved.as_ref().is_some_and(|m| m.is_empty()) {
                    return Ok(());
                }
                let fresh = moved.is_some();
                if let Some(regions) = moved {
                    probes = regions.iter().filter_map(|a| Probe::new(r, a, &size).transpose()).collect::<Result<_>>()?;
                }
                if first || fresh {
                    // Everything, once: a menu that opens later must not start from a black picture.
                    r.ctx.CopySubresourceRegion(&r.into, 0, 0, 0, 0, &desk, 0, None);
                    for p in &mut probes {
                        p.changed(r, &desk)?;
                    }
                    r.finish();
                    if let Some(n) = revision {
                        shared.served.store(n, Ordering::Release);
                    }
                    (first, *failures) = (false, 0);
                    notify(shared, window, &[EVERYWHERE]);
                } else if let Some(dirty) = dirty(&dup, &info, &mut rects) {
                    let mut new = Vec::new();
                    for p in probes.iter_mut().filter(|p| dirty.iter().any(|d| overlap(d, &p.area))) {
                        if p.changed(r, &desk)? {
                            // From one picture of the graphics card to the other: what was read to compare them stays behind.
                            let (x, y) = (p.area.left as u32, p.area.top as u32);
                            r.ctx.CopySubresourceRegion(&r.into, 0, x, y, 0, &desk, 0, Some(&p.part()));
                            new.push(p.area);
                        }
                    }
                    if !new.is_empty() {
                        r.finish();
                        notify(shared, window, &new);
                    }
                }
            }
            drop(res);
            dup.ReleaseFrame()?;
            // What happens meanwhile comes with the next one.
            std::thread::sleep(PACE.saturating_sub(began.elapsed()));
        }
        Ok(())
    }
}

/// One piece of desktop under our glass, and what it looked like last time.
///
/// The system reports our own frames as changes too, although we are not in the picture. Reacting to them would never
/// end, and their rectangles cannot be told apart from a video playing behind us. The pixels can.
struct Probe {
    area: RECT,
    copy: ID3D11Texture2D,
    seen: u64,
}

impl Probe {
    unsafe fn new(r: &Remote, a: &RECT, desk: &D3D11_TEXTURE2D_DESC) -> Result<Option<Self>> {
        let area = RECT {
            left: a.left.max(0),
            top: a.top.max(0),
            right: a.right.min(desk.Width as i32),
            bottom: a.bottom.min(desk.Height as i32),
        };
        if area.left >= area.right || area.top >= area.bottom {
            return Ok(None);
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: (area.right - area.left) as u32,
            Height: (area.bottom - area.top) as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: desk.Format,
            SampleDesc: desk.SampleDesc,
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut copy = None;
        unsafe { r.device.CreateTexture2D(&desc, None, Some(&mut copy))? };
        Ok(Some(Self { area, copy: copy.unwrap(), seen: 0 }))
    }

    fn part(&self) -> D3D11_BOX {
        let a = self.area;
        D3D11_BOX { left: a.left as u32, top: a.top as u32, front: 0, right: a.right as u32, bottom: a.bottom as u32, back: 1 }
    }

    /// Fetches the pixels and tells whether they differ from the previous ones.
    unsafe fn changed(&mut self, r: &Remote, desk: &ID3D11Texture2D) -> Result<bool> {
        let (a, from) = (self.area, self.part());
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        let now = unsafe {
            r.ctx.CopySubresourceRegion(&self.copy, 0, 0, 0, 0, desk, 0, Some(&from));
            r.ctx.Map(&self.copy, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let width = (a.right - a.left) as usize * 4;
            let now = (0..(a.bottom - a.top) as usize).fold(1, |h, y| {
                let row = std::slice::from_raw_parts(m.pData.cast::<u8>().add(y * m.RowPitch as usize), width);
                digest(h, row)
            });
            r.ctx.Unmap(&self.copy, 0);
            now
        };
        Ok(std::mem::replace(&mut self.seen, now) != now)
    }
}

/// A fast fingerprint. Nobody is trying to fool it; it only has to notice that pixels moved. Four at a time, that do not wait for
/// each other: a processor multiplies much faster than it can use the result.
fn digest(h: u64, bytes: &[u8]) -> u64 {
    const K: u64 = 0x9e37_79b9_7f4a_7c15;
    let mix = |h: u64, w: u64| (h.rotate_left(5) ^ w).wrapping_mul(K);
    let mut lanes = [h, h ^ 1, h ^ 2, h ^ 3];
    let mut blocks = bytes.chunks_exact(32);
    for b in &mut blocks {
        for (l, w) in lanes.iter_mut().zip(b.as_chunks::<8>().0) {
            *l = mix(*l, u64::from_le_bytes(*w));
        }
    }
    let h = lanes.into_iter().fold(h, mix);
    blocks.remainder().iter().fold(h, |h, b| mix(h, *b as u64))
}

/// `window` is the one to tell, with the monitor this is about, and `new` where the picture has changed.
fn notify(shared: &Shared, window: (isize, usize), new: &[RECT]) {
    let mut all = shared.changed.lock().unwrap();
    let more: Vec<_> = new.iter().filter(|r| !all.contains(r)).copied().collect();
    all.extend(more);
    drop(all);
    if !shared.pending.swap(true, Ordering::AcqRel) {
        let _ = unsafe { PostMessageW(Some(HWND(window.0 as _)), WM_LIVE, WPARAM(window.1), LPARAM(0)) };
    }
}

/// Where the desktop changed. `None` if nothing did, the whole screen if the system would not say.
unsafe fn dirty(dup: &IDXGIOutputDuplication, info: &DXGI_OUTDUPL_FRAME_INFO, buf: &mut Vec<u8>) -> Option<Vec<RECT>> {
    let everything = Some(vec![RECT { left: 0, top: 0, right: i32::MAX, bottom: i32::MAX }]);
    buf.resize(info.TotalMetadataBufferSize as usize, 0);
    let mut size = 0u32;
    let len = buf.len() as u32;
    let mut out = Vec::new();
    unsafe {
        if dup.GetFrameMoveRects(len, buf.as_mut_ptr().cast(), &mut size).is_err() {
            return everything;
        }
        let moves = buf[..size as usize].chunks_exact(size_of::<DXGI_OUTDUPL_MOVE_RECT>());
        out.extend(moves.map(|c| c.as_ptr().cast::<DXGI_OUTDUPL_MOVE_RECT>().read_unaligned().DestinationRect));
        if dup.GetFrameDirtyRects(len, buf.as_mut_ptr().cast(), &mut size).is_err() {
            return everything;
        }
        out.extend(buf[..size as usize].chunks_exact(size_of::<RECT>()).map(|c| c.as_ptr().cast::<RECT>().read_unaligned()));
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_changed_pixel_is_noticed() {
        let mut row = vec![200u8; 4 * 301];
        let before = digest(1, &row);
        assert_eq!(before, digest(1, &row));
        for i in [0, 7, 31, 32, 640, row.len() - 1] {
            row[i] ^= 1;
            assert_ne!(before, digest(1, &row));
            row[i] ^= 1;
        }
    }

    #[test]
    fn rows_are_not_interchangeable() {
        let (a, b) = ([1u8; 16], [2u8; 16]);
        assert_ne!(digest(digest(1, &a), &b), digest(digest(1, &b), &a));
    }
}
