//! What "About This PC" says.

use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::{ComputerNameDnsHostname, GetComputerNameExW, GetTickCount64};
use windows::core::{PCWSTR, PWSTR, w};

use super::{from_wide, wide};
use crate::model::{About, Drive};

const VERSION: PCWSTR = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");

fn text(name: PCWSTR) -> String {
    let mut b = [0u16; 128];
    let mut size = size_of_val(&b) as u32;
    unsafe {
        let _ = RegGetValueW(HKEY_LOCAL_MACHINE, VERSION, name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut size));
    }
    from_wide(&b)
}

fn windows() -> String {
    let build = text(w!("CurrentBuildNumber"));
    let mut revision = 0u32;
    let mut size = 4u32;
    unsafe {
        let into = Some((&mut revision as *mut u32).cast());
        let _ = RegGetValueW(HKEY_LOCAL_MACHINE, VERSION, w!("UBR"), RRF_RT_REG_DWORD, None, into, Some(&mut size));
    }
    // The registry of Windows 11 still says 10.
    let new = build.parse::<u32>().is_ok_and(|b| b >= 22000);
    let mut name = text(w!("ProductName"));
    if new {
        name = name.replace("Windows 10", "Windows 11");
    }
    format!("{name} {} ({build}.{revision})", text(w!("DisplayVersion")))
}

/// `graphics` and `screens` are known elsewhere.
pub fn read(graphics: String, screens: String) -> About {
    unsafe {
        let mut b = [0u16; 128];
        let mut n = b.len() as u32;
        let _ = GetComputerNameExW(ComputerNameDnsHostname, Some(PWSTR(b.as_mut_ptr())), &mut n);
        About { computer: from_wide(&b), windows: windows(), graphics, screens, uptime: GetTickCount64() / 60_000, disk: disk() }
    }
}

/// Bytes on the system drive: free, total.
/// The disks inside the computer.
pub fn drives() -> Vec<Drive> {
    // Those of the network may take seconds to answer.
    const FIXED: u32 = 3;
    let all = unsafe { GetLogicalDrives() };
    let of = |i: u8| {
        let name = format!("{}:", (b'A' + i) as char);
        let root = wide(format!("{name}\\"));
        if all >> i & 1 == 0 || unsafe { GetDriveTypeW(&root) } != FIXED {
            return None;
        }
        let (mut free, mut total) = (0, 0);
        unsafe { GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None) }.ok()?;
        Some(Drive { name, free, total })
    };
    (0..26).filter_map(of).collect()
}

pub fn disk() -> (u64, u64) {
    let (mut free, mut total) = (0, 0);
    let drive = std::env::var("SystemDrive").unwrap_or("C:".into()) + "\\";
    let _ = unsafe { GetDiskFreeSpaceExW(&wide(drive), Some(&mut free), Some(&mut total), None) };
    (free, total)
}
