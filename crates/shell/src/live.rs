//! Live mode: refracts whatever is on screen, by duplicating the desktop.
//!
//! A thread sleeps until the compositor reports a change, ignores it unless pixels under our glass really are different,
//! and copies just those regions. A still desktop costs nothing; a video behind the dock costs one small copy per frame.
//!
//! Our own windows must stay out of the picture, or the glass would refract itself. That is why they are excluded from
//! every capture in this mode, screenshots included.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{Interface, Result};

use crate::gfx::{Gfx, device_on};
use crate::screen::overlap;
use crate::window::WM_LIVE;

#[derive(Default)]
struct Shared {
    /// Windows made of glass, relative to the monitor.
    regions: Vec<RECT>,
    fresh: bool,
}

pub struct Live {
    stop: Arc<AtomicBool>,
    /// A change was announced and not handled yet.
    pending: Arc<AtomicBool>,
    shared: Arc<Mutex<Shared>>,
}

/// What the thread works with. It has a device of its own: waiting for the next frame holds the device's lock, and on a
/// shared one that would freeze the interface. The picture itself is a texture both devices can see.
struct Remote {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    into: ID3D11Texture2D,
    output: IDXGIOutput1,
    done: ID3D11Query,
}
// Built on the main thread, then used by the capture thread alone.
unsafe impl Send for Remote {}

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
    pub fn start(gfx: &Gfx, monitor: HMONITOR, into: &ID3D11Texture2D, window: HWND) -> Result<Self> {
        let tag = monitor.0 as usize;
        unsafe {
            let adapter = gfx.device.cast::<IDXGIDevice>()?.GetAdapter()?;
            let output = find_output(&adapter, monitor)?;
            let (device, ctx) = device_on(Some(&adapter), D3D_DRIVER_TYPE_UNKNOWN)?;
            // Fails early, on this thread, when the desktop cannot be duplicated (remote session, another adapter).
            drop(output.DuplicateOutput(&device)?);
            let mut shared_into: Option<ID3D11Texture2D> = None;
            device.OpenSharedResource(into.cast::<IDXGIResource>()?.GetSharedHandle()?, &mut shared_into)?;
            let mut done = None;
            device.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut done))?;
            let me = Self { stop: Arc::default(), pending: Arc::default(), shared: Arc::default() };
            let remote = Remote { device, ctx, into: shared_into.unwrap(), output, done: done.unwrap() };
            let (stop, pending, shared, window) = (me.stop.clone(), me.pending.clone(), me.shared.clone(), window.0 as isize);
            std::thread::spawn(move || run(remote, &stop, &pending, &shared, (window, tag)));
            Ok(me)
        }
    }

    pub fn watch(&self, regions: Vec<RECT>) {
        let mut s = self.shared.lock().unwrap();
        if s.regions != regions {
            s.regions = regions;
            s.fresh = true;
        }
    }

    /// Call when a `WM_LIVE` message has been dealt with.
    pub fn handled(&self) {
        self.pending.store(false, Ordering::Release);
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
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

fn run(r: Remote, stop: &AtomicBool, pending: &AtomicBool, shared: &Mutex<Shared>, window: (isize, usize)) {
    while !stop.load(Ordering::Acquire) {
        // The duplication dies on every mode change, UAC prompt or exclusive full screen; try again quietly.
        let _ = unsafe { duplicate(&r, stop, pending, shared, window) };
        std::thread::sleep(Duration::from_millis(500));
    }
}

unsafe fn duplicate(r: &Remote, stop: &AtomicBool, pending: &AtomicBool, shared: &Mutex<Shared>, window: (isize, usize)) -> Result<()> {
    unsafe {
        let dup = r.output.DuplicateOutput(&r.device)?;
        let mut rects: Vec<u8> = Vec::new();
        let mut probes: Vec<Probe> = Vec::new();
        let mut first = true;
        while !stop.load(Ordering::Acquire) {
            let (mut info, mut res) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            match dup.AcquireNextFrame(300, &mut info, &mut res) {
                Ok(()) => {}
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => continue,
                Err(e) => return Err(e),
            }
            // 0 means that only the pointer moved.
            if info.LastPresentTime != 0 || first {
                let desk: ID3D11Texture2D = res.as_ref().unwrap().cast()?;
                let mut size = D3D11_TEXTURE2D_DESC::default();
                desk.GetDesc(&mut size);
                let moved = {
                    let mut s = shared.lock().unwrap();
                    std::mem::take(&mut s.fresh).then(|| s.regions.clone())
                };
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
                    first = false;
                    notify(pending, window);
                } else if let Some(dirty) = dirty(&dup, &info, &mut rects) {
                    let mut any = false;
                    for p in probes.iter_mut().filter(|p| dirty.iter().any(|d| overlap(d, &p.area))) {
                        if p.changed(r, &desk)? {
                            let (x, y) = (p.area.left as u32, p.area.top as u32);
                            r.ctx.CopySubresourceRegion(&r.into, 0, x, y, 0, &p.copy, 0, None);
                            any = true;
                        }
                    }
                    if any {
                        r.finish();
                        notify(pending, window);
                    }
                }
            }
            drop(res);
            dup.ReleaseFrame()?;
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

    /// Fetches the pixels and tells whether they differ from the previous ones.
    unsafe fn changed(&mut self, r: &Remote, desk: &ID3D11Texture2D) -> Result<bool> {
        let a = self.area;
        let from = D3D11_BOX { left: a.left as u32, top: a.top as u32, front: 0, right: a.right as u32, bottom: a.bottom as u32, back: 1 };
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

/// A fast fingerprint. Nobody is trying to fool it; it only has to notice that pixels moved.
fn digest(mut h: u64, bytes: &[u8]) -> u64 {
    const K: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut words = bytes.chunks_exact(8);
    for w in &mut words {
        h = (h.rotate_left(5) ^ u64::from_le_bytes(w.try_into().unwrap())).wrapping_mul(K);
    }
    for b in words.remainder() {
        h = (h.rotate_left(5) ^ *b as u64).wrapping_mul(K);
    }
    h
}

/// `window` is the one to tell, with the monitor this is about.
fn notify(pending: &AtomicBool, window: (isize, usize)) {
    if !pending.swap(true, Ordering::AcqRel) {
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
        for i in [0, 7, 640, row.len() - 1] {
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
