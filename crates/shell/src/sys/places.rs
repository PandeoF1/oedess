//! Folders everybody has, the disks, and what a folder holds.

use std::os::windows::fs::MetadataExt;

use oedess_core::listing::Item;
use oedess_core::text::{Lang, S};
use windows::Win32::Foundation::{FILETIME, HANDLE, SYSTEMTIME};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::Shell::*;
use windows::core::GUID;

use super::{from_wide, wide};
use crate::gfx::glyphs::Glyph;
use crate::views::files::Place;

/// Between the year 1601, where Windows starts to count, and 1970.
const EPOCH: i64 = 11_644_473_600;
const HIDDEN: u32 = FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0;

fn known(id: &GUID) -> Option<String> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        s
    }
}

pub fn downloads() -> Option<String> {
    known(&FOLDERID_Downloads)
}

/// A disk may be asleep, or at the other end of a network: not for the interface to wait for.
pub fn places(l: Lang) -> Vec<Place> {
    let folders = [
        (S::Desktop, FOLDERID_Desktop, Glyph::Screen),
        (S::Downloads, FOLDERID_Downloads, Glyph::Download),
        (S::Documents, FOLDERID_Documents, Glyph::Note),
        (S::Pictures, FOLDERID_Pictures, Glyph::Picture),
        (S::MusicFolder, FOLDERID_Music, Glyph::Music),
        (S::Videos, FOLDERID_Videos, Glyph::Film),
    ];
    let mut out: Vec<Place> = folders
        .iter()
        .filter_map(|(s, id, glyph)| Some(Place { label: s.get(l).into(), path: known(id)?, glyph: *glyph, room: None }))
        .collect();
    let present = unsafe { GetLogicalDrives() };
    for n in (0..26).filter(|n| present >> n & 1 != 0) {
        let letter = (b'A' + n) as char;
        let root = format!("{letter}:\\");
        let path = wide(&root);
        unsafe {
            let (mut free, mut whole) = (0u64, 0u64);
            // An empty card reader is not worth a place.
            if GetDiskFreeSpaceExW(&path, None, Some(&mut whole), Some(&mut free)).is_err() || whole == 0 {
                continue;
            }
            let mut name = [0u16; 64];
            let _ = GetVolumeInformationW(&path, Some(&mut name), None, None, None, None);
            let name = from_wide(&name);
            let label = if name.is_empty() { format!("{} {letter}:", S::Disk.get(l)) } else { format!("{name} ({letter}:)") };
            out.push(Place { label, path: root, glyph: Glyph::Disk, room: Some((whole.saturating_sub(free), whole)) });
        }
    }
    out
}

/// What a folder holds. Windows gives sizes and dates along with the names: nothing is opened.
pub fn read(path: &str) -> std::io::Result<Vec<Item>> {
    let item = |e: std::fs::DirEntry| {
        let m = e.metadata().ok()?;
        let a = m.file_attributes();
        Some(Item {
            name: e.file_name().into_string().ok()?,
            folder: a & FILE_ATTRIBUTE_DIRECTORY.0 != 0,
            size: m.file_size(),
            modified: m.last_write_time() as i64 / 10_000_000 - EPOCH,
            hidden: a & HIDDEN != 0,
        })
    };
    let mut all: Vec<Item> = std::fs::read_dir(path)?.flatten().filter_map(item).collect();
    all.shrink_to_fit();
    Ok(all)
}

/// Signals when something in this folder changes. Costs nothing meanwhile.
pub fn watch(path: &str) -> Option<HANDLE> {
    let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE;
    unsafe { FindFirstChangeNotificationW(&wide(path), false, what) }.ok().filter(|h| !h.is_invalid())
}

/// The same moment on the clocks of here, summer time included.
pub fn local(seconds: i64) -> i64 {
    let ticks = ((seconds + EPOCH) * 10_000_000) as u64;
    let f = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    unsafe {
        let (mut utc, mut here, mut out) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
        let r = FileTimeToSystemTime(&f, &mut utc)
            .and_then(|()| SystemTimeToTzSpecificLocalTime(None, &utc, &mut here))
            .and_then(|()| SystemTimeToFileTime(&here, &mut out));
        if r.is_err() { seconds } else { ((out.dwHighDateTime as i64) << 32 | out.dwLowDateTime as i64) / 10_000_000 - EPOCH }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everybody_has_a_disk_and_a_desktop() {
        let all = places(Lang::En);
        assert!(all.iter().any(|p| p.label == "Desktop") && all.iter().any(|p| p.path == "C:\\" && p.room.is_some_and(|(u, w)| u < w)));
    }

    #[test]
    fn a_folder_is_read_and_watched() {
        let dir = std::env::temp_dir().join(format!("oedess-places-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("inside")).unwrap();
        let path = dir.to_string_lossy().into_owned();
        let h = watch(&path).unwrap();
        std::fs::write(dir.join("a.txt"), "12345").unwrap();
        let signaled = unsafe { windows::Win32::System::Threading::WaitForSingleObject(h, 3000) };
        assert_eq!(signaled.0, 0);
        let _ = unsafe { FindCloseChangeNotification(h) };
        let mut all = read(&path).unwrap();
        all.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(all.iter().map(|i| (i.name.as_str(), i.folder, i.size)).collect::<Vec<_>>()[0], ("a.txt", false, 5));
        assert!(all[1].folder && all[0].modified > 1_700_000_000);
        // At most a day away from the time of nowhere.
        assert!((local(all[0].modified) - all[0].modified).abs() <= 14 * 3600);
        assert!(read("C:\\nowhere at all").is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
