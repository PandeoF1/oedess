//! One answer from the web, for the weather and the calendars. Away from the interface: it takes as long as it takes.

use windows::Win32::Networking::WinHttp::*;
use windows::core::{PCWSTR, w};

use super::wide;

/// Closed when it goes out of scope.
struct Handle(*mut core::ffi::c_void);

impl Handle {
    fn new(h: *mut core::ffi::c_void) -> Option<Self> {
        (!h.is_null()).then_some(Self(h))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// The text at an `https` address, if there are fewer than `most` bytes of it.
pub fn get(url: &str, most: usize) -> Option<String> {
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
    unsafe {
        let s = Handle::new(WinHttpOpen(w!("oedess"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        let _ = WinHttpSetTimeouts(s.0, 5000, 5000, 8000, 15000);
        let c = Handle::new(WinHttpConnect(s.0, &wide(host), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let path = wide(format!("/{path}"));
        let r =
            Handle::new(WinHttpOpenRequest(c.0, w!("GET"), &path, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).ok()?;
        let (mut status, mut size) = (0u32, 4u32);
        let what = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        WinHttpQueryHeaders(r.0, what, PCWSTR::null(), Some((&raw mut status).cast()), &mut size, std::ptr::null_mut()).ok()?;
        if status != 200 {
            return None;
        }
        let mut all = Vec::new();
        let mut part = vec![0u8; 16384];
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n).ok()?;
            if n == 0 {
                break;
            }
            all.extend_from_slice(&part[..n as usize]);
            if all.len() > most {
                return None;
            }
        }
        Some(String::from_utf8_lossy(&all).into_owned())
    }
}
