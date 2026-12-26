//! Live mode: refracts whatever is on screen, by duplicating the desktop.
//!
//! A thread sleeps until the compositor reports a change, ignores it unless it happened under our glass, and copies just
//! those regions. A still desktop costs nothing; a video playing behind the dock costs one small copy per frame.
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
            std::thread::spawn(move || run(remote, &stop, &pending, &shared, window));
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

fn run(r: Remote, stop: &AtomicBool, pending: &AtomicBool, shared: &Mutex<Shared>, window: isize) {
    while !stop.load(Ordering::Acquire) {
        // The duplication dies on every mode change, UAC prompt or exclusive full screen; try again quietly.
        let _ = unsafe { duplicate(&r, stop, pending, shared, window) };
        std::thread::sleep(Duration::from_millis(500));
    }
}

unsafe fn duplicate(r: &Remote, stop: &AtomicBool, pending: &AtomicBool, shared: &Mutex<Shared>, window: isize) -> Result<()> {
    unsafe {
        let dup = r.output.DuplicateOutput(&r.device)?;
        let mut rects: Vec<u8> = Vec::new();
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
                let (regions, fresh) = {
                    let mut s = shared.lock().unwrap();
                    (s.regions.clone(), std::mem::take(&mut s.fresh))
                };
                let desk: ID3D11Texture2D = res.as_ref().unwrap().cast()?;
                if first || fresh {
                    // Everything, once: a menu that opens later must not start from a black picture.
                    r.ctx.CopySubresourceRegion(&r.into, 0, 0, 0, 0, &desk, 0, None);
                    r.finish();
                    first = false;
                    notify(pending, window);
                } else if touched(&dup, &info, &mut rects, &regions) {
                    for a in &regions {
                        let b = D3D11_BOX {
                            left: a.left.max(0) as u32,
                            top: a.top.max(0) as u32,
                            front: 0,
                            right: a.right.max(0) as u32,
                            bottom: a.bottom.max(0) as u32,
                            back: 1,
                        };
                        r.ctx.CopySubresourceRegion(&r.into, 0, b.left, b.top, 0, &desk, 0, Some(&b));
                    }
                    r.finish();
                    notify(pending, window);
                }
            }
            drop(res);
            dup.ReleaseFrame()?;
        }
        Ok(())
    }
}

fn notify(pending: &AtomicBool, window: isize) {
    if !pending.swap(true, Ordering::AcqRel) {
        let _ = unsafe { PostMessageW(Some(HWND(window as _)), WM_LIVE, WPARAM(0), LPARAM(0)) };
    }
}

/// Did something other than ourselves change under the glass?
unsafe fn touched(dup: &IDXGIOutputDuplication, info: &DXGI_OUTDUPL_FRAME_INFO, buf: &mut Vec<u8>, regions: &[RECT]) -> bool {
    buf.resize(info.TotalMetadataBufferSize as usize, 0);
    let mut size = 0u32;
    let len = buf.len() as u32;
    unsafe {
        if dup.GetFrameMoveRects(len, buf.as_mut_ptr().cast(), &mut size).is_err() {
            return true;
        }
        let moves = buf[..size as usize].chunks_exact(size_of::<DXGI_OUTDUPL_MOVE_RECT>());
        if moves.map(|c| c.as_ptr().cast::<DXGI_OUTDUPL_MOVE_RECT>().read_unaligned().DestinationRect).any(|m| relevant(&m, regions)) {
            return true;
        }
        if dup.GetFrameDirtyRects(len, buf.as_mut_ptr().cast(), &mut size).is_err() {
            return true;
        }
        let dirty = buf[..size as usize].chunks_exact(size_of::<RECT>());
        dirty.map(|c| c.as_ptr().cast::<RECT>().read_unaligned()).any(|d| relevant(&d, regions))
    }
}

fn relevant(d: &RECT, regions: &[RECT]) -> bool {
    let close = |a: i32, b: i32| (a - b).abs() <= 2;
    // Our own frames are reported too, as a change of exactly one of our windows. Reacting to them would never end.
    let own = |r: &RECT| close(d.left, r.left) && close(d.top, r.top) && close(d.right, r.right) && close(d.bottom, r.bottom);
    !regions.iter().any(own) && regions.iter().any(|r| d.left < r.right && r.left < d.right && d.top < r.bottom && r.top < d.bottom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_foreign_changes_under_the_glass_count() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let glass = [r(500, 900, 1400, 1080)];
        assert!(!relevant(&r(500, 900, 1400, 1080), &glass));
        assert!(!relevant(&r(0, 0, 400, 400), &glass));
        assert!(relevant(&r(0, 0, 1920, 1080), &glass));
        assert!(relevant(&r(600, 1000, 640, 1010), &glass));
    }
}
