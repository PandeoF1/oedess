//! Text and files, by way of the clipboard.

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{DROPFILES, DragQueryFileW, HDROP};
use windows::core::w;

/// Open for as long as it lives.
struct Open;

impl Open {
    fn new(owner: Option<HWND>) -> Option<Self> {
        // Another program may be looking at it.
        (0..5).find_map(|i| {
            if i > 0 {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            unsafe { OpenClipboard(owner) }.is_ok().then_some(Self)
        })
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

fn effect() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) }
}

/// The bytes of one of its formats.
fn read(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let h = HGLOBAL(GetClipboardData(format).ok()?.0);
        let p = GlobalLock(h);
        if p.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts(p.cast::<u8>(), GlobalSize(h)).to_vec();
        let _ = GlobalUnlock(h);
        Some(v)
    }
}

fn write(format: u32, bytes: &[u8]) -> Option<()> {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).ok()?;
        let p = GlobalLock(h);
        if p.is_null() {
            let _ = GlobalFree(Some(h));
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p.cast(), bytes.len());
        let _ = GlobalUnlock(h);
        // From here on it belongs to the system, unless that fails.
        if SetClipboardData(format, Some(HANDLE(h.0))).is_err() {
            let _ = GlobalFree(Some(h));
            return None;
        }
        Some(())
    }
}

fn units(s: &str) -> impl Iterator<Item = u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes)
}

pub fn text() -> Option<String> {
    let _open = Open::new(None)?;
    let wide: Vec<u16> = read(CF_UNICODETEXT.0 as u32)?.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
    Some(super::from_wide(&wide))
}

pub fn set_text(owner: HWND, s: &str) {
    if let Some(_open) = Open::new(Some(owner)) {
        let _ = unsafe { EmptyClipboard() };
        write(CF_UNICODETEXT.0 as u32, &units(s).collect::<Vec<_>>());
    }
}

pub fn has_files() -> bool {
    unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32) }.is_ok()
}

/// The files, and whether they were cut rather than copied.
pub fn files() -> Option<(Vec<String>, bool)> {
    let _open = Open::new(None)?;
    let cut = read(effect()).and_then(|b| Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?))).is_some_and(|e| e & 2 != 0);
    unsafe {
        let drop = HDROP(GetClipboardData(CF_HDROP.0 as u32).ok()?.0);
        let one = |i| {
            let mut b = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
            DragQueryFileW(drop, i, Some(&mut b));
            super::from_wide(&b)
        };
        Some(((0..DragQueryFileW(drop, u32::MAX, None)).map(one).collect(), cut))
    }
}

pub fn set_files(owner: HWND, files: &[String], cut: bool) {
    let head = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
    let mut bytes = unsafe { std::slice::from_raw_parts((&raw const head).cast::<u8>(), size_of::<DROPFILES>()) }.to_vec();
    files.iter().for_each(|f| bytes.extend(units(f)));
    bytes.extend([0, 0]);
    if let Some(_open) = Open::new(Some(owner)) {
        let _ = unsafe { EmptyClipboard() };
        write(CF_HDROP.0 as u32, &bytes);
        write(effect(), &(if cut { 2u32 } else { 5 }).to_le_bytes());
    }
}

/// What was cut has been pasted: once is enough.
pub fn clear() {
    if let Some(_open) = Open::new(None) {
        let _ = unsafe { EmptyClipboard() };
    }
}
