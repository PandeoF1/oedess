//! Moving, copying, naming and throwing files away, the way Explorer does: with its progress window, its questions, and
//! something for Ctrl+Z.

use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Ole::{DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, OleInitialize};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, Result, w};

use super::wide;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Work {
    Move,
    Copy,
    Rename,
    Trash,
}

/// Does it away from the interface: it may ask something, or take minutes.
pub fn work(what: Work, files: Vec<String>, to: Option<PathBuf>) {
    if files.is_empty() {
        return;
    }
    std::thread::spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let list = |all: &[String]| -> Vec<u16> { all.iter().flat_map(|f| f.encode_utf16().chain([0])).chain([0]).collect() };
        let from = list(&files);
        let to = to.map(|t| list(&[t.to_string_lossy().into_owned()]));
        let mut flags = FOF_ALLOWUNDO;
        if what == Work::Trash {
            // It can be taken out again. What is too large for that is asked about.
            flags |= FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING;
        }
        if what == Work::Copy {
            flags |= FOF_RENAMEONCOLLISION;
        }
        let mut op = SHFILEOPSTRUCTW {
            wFunc: match what {
                Work::Move => FO_MOVE,
                Work::Copy => FO_COPY,
                Work::Rename => FO_RENAME,
                Work::Trash => FO_DELETE,
            },
            pFrom: PCWSTR(from.as_ptr()),
            pTo: to.as_ref().map_or(PCWSTR::null(), |t| PCWSTR(t.as_ptr())),
            fFlags: flags.0 as u16,
            ..Default::default()
        };
        let r = SHFileOperationW(&mut op);
        // 1223: the user changed their mind.
        if r != 0 && r != 1223 {
            crate::log(&format!("{what:?} of {} files: error {r:#x}", files.len()));
        }
        if com {
            CoUninitialize();
        }
    });
}

/// A name nobody has in `folder`: `Name`, `Name (2)`, and so on.
pub fn free_name(folder: &Path, name: &str, ext: &str) -> PathBuf {
    let first = folder.join(format!("{name}{ext}"));
    if !first.exists() {
        return first;
    }
    (2..).map(|n| folder.join(format!("{name} ({n}){ext}"))).find(|p| !p.exists()).unwrap_or(first)
}

/// What a file is called without the characters Windows keeps for itself.
pub fn proper(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !c.is_control() && !"\\/:*?\"<>|".contains(*c)).collect();
    clean.trim().trim_end_matches(['.', ' ']).to_owned()
}

/// Whether both are on the same drive: Explorer then moves what is dropped, rather than copying it.
pub fn same_drive(a: &str, b: &Path) -> bool {
    let drive = |p: &str| p.get(..2).map(str::to_lowercase);
    drive(a) == drive(&b.to_string_lossy())
}

/// Lets the user carry files to another program. Returns once they have been dropped.
pub fn carry_out(files: &[String]) -> Result<()> {
    unsafe {
        // Counted: once more does no harm.
        let _ = OleInitialize(None);
        let lists: Vec<_> = files.iter().map(|f| ILCreateFromPathW(&wide(f))).collect();
        let some: Vec<*const _> = lists.iter().map(|l| l.cast_const()).filter(|l| !l.is_null()).collect();
        let done = SHCreateShellItemArrayFromIDLists(&some)
            .and_then(|a| a.BindToHandler::<_, windows::Win32::System::Com::IDataObject>(None, &BHID_DataObject))
            .and_then(|data| SHDoDragDrop(None, &data, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK));
        lists.iter().for_each(|l| ILFree(Some(l.cast_const())));
        done.map(drop)
    }
}

/// Body of another copy of oedess: the properties of a file are a window that needs somebody to look after it.
pub fn run_properties(path: &str) -> Result<()> {
    unsafe {
        let _ = OleInitialize(None);
        let file = wide(path);
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_INVOKEIDLIST,
            lpVerb: w!("properties"),
            lpFile: PCWSTR(file.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        ShellExecuteExW(&mut i)?;
        super::desktop::linger();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_windows_refuses_are_mended() {
        assert_eq!(proper("  a/b:c*. "), "abc");
        assert_eq!(proper("..."), "");
        assert_eq!(proper("été 2026.txt"), "été 2026.txt");
    }

    #[test]
    fn drives_are_compared_whatever_their_case() {
        assert!(same_drive("c:\\x", Path::new("C:\\Users")));
        assert!(!same_drive("D:\\x", Path::new("C:\\Users")));
    }
}
