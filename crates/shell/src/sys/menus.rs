//! The menu bar an application drew for itself, read from the outside.
//!
//! Classic menus are system objects: any program of the same session may list them, and choosing an entry is one message.
//! Applications that draw their own menus have nothing to show here; the bar then falls back on the usual shortcuts.

use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PWSTR;

use crate::model::{Action, Command};
use crate::views::menu::Entry;

struct Item {
    text: String,
    hint: String,
    enabled: bool,
    checked: bool,
    submenu: isize,
    id: u32,
}

fn menu(h: isize) -> HMENU {
    HMENU(h as _)
}

/// The menu bar of `window`, if it has one.
pub fn bar_of(window: isize) -> Option<isize> {
    let m = unsafe { GetMenu(HWND(window as _)) };
    (!m.is_invalid() && unsafe { GetMenuItemCount(Some(m)) } > 0).then_some(m.0 as isize)
}

fn item(m: isize, position: u32) -> Option<Item> {
    let mut buf = [0u16; 200];
    let mut i = MENUITEMINFOW {
        cbSize: size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_STRING,
        dwTypeData: PWSTR(buf.as_mut_ptr()),
        cch: buf.len() as u32,
        ..Default::default()
    };
    unsafe { GetMenuItemInfoW(menu(m), position, true, &mut i) }.ok()?;
    let plain = i.fType & (MFT_OWNERDRAW | MFT_BITMAP | MFT_SEPARATOR) == MENU_ITEM_TYPE(0);
    let (text, hint) = if plain { label(&super::from_wide(&buf)) } else { Default::default() };
    Some(Item {
        text,
        hint,
        enabled: i.fState & MFS_GRAYED == MENU_ITEM_STATE(0),
        checked: i.fState & MFS_CHECKED != MENU_ITEM_STATE(0),
        submenu: i.hSubMenu.0 as isize,
        id: i.wID,
    })
}

/// Splits `&Save\tCtrl+S`, and drops the marks of the keyboard mnemonics.
fn label(raw: &str) -> (String, String) {
    let (text, hint) = raw.split_once(['\t', '\u{8}']).unwrap_or((raw, ""));
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        // A doubled ampersand is a real one.
        out.extend(if c == '&' { chars.next() } else { Some(c) });
    }
    // Some translations put the mnemonic in brackets at the end: `文件(F)`.
    if let Some(i) = out.trim_end().rfind('(').filter(|i| out[*i..].trim_end().chars().count() == 3 && raw.contains("(&")) {
        out.truncate(i);
    }
    (out.trim().to_owned(), hint.replace('+', " ").trim().to_owned())
}

/// Titles of the menus of `window`, with their positions. Empty when any of them cannot be read: half a menu bar would be
/// worse than none.
pub fn titles(window: isize) -> Vec<String> {
    let Some(m) = bar_of(window) else { return Vec::new() };
    let n = unsafe { GetMenuItemCount(Some(menu(m))) }.clamp(0, 14) as u32;
    let all: Vec<String> = (0..n).filter_map(|i| item(m, i)).map(|i| i.text).collect();
    // Child windows maximised inside their parent add wordless entries (their icon and buttons) at both ends.
    if all.iter().filter(|t| !t.is_empty()).count() < 2 { Vec::new() } else { all }
}

/// What a click on title number `i` of the menu bar does.
pub fn top(window: isize, i: usize) -> Option<Action> {
    let bar = bar_of(window)?;
    let it = item(bar, i as u32)?;
    Some(if it.submenu != 0 {
        Action::AppMenu(vec![it.submenu])
    } else {
        Action::Command(Command { window, menu: bar, position: i as u32, id: it.id })
    })
}

/// Entries of the last menu of `path`.
pub fn entries(window: isize, path: &[isize], back: &str) -> Vec<Entry> {
    let Some(&m) = path.last() else { return Vec::new() };
    unsafe {
        // Applications refresh their entries (greyed, ticked, recent files) when told that the menu is about to open.
        for (msg, wp) in [(WM_INITMENU, bar_of(window).unwrap_or(m)), (WM_INITMENUPOPUP, m)] {
            let wait = Duration::from_millis(150).as_millis() as u32;
            SendMessageTimeoutW(HWND(window as _), msg, WPARAM(wp as usize), LPARAM(0), SMTO_ABORTIFHUNG, wait, None);
        }
    }
    let mut out: Vec<Entry> = Vec::new();
    if path.len() > 1 {
        out.push(Entry::new(back, "", Action::AppMenu(path[..path.len() - 1].to_vec())).back());
        out.push(Entry::rule());
    }
    let n = unsafe { GetMenuItemCount(Some(menu(m))) }.clamp(0, 60) as u32;
    for position in 0..n {
        let Some(i) = item(m, position) else { continue };
        if i.text.is_empty() {
            if out.last().is_some_and(|e| !e.is_rule()) {
                out.push(Entry::rule());
            }
            continue;
        }
        let action = if i.submenu != 0 {
            let mut deeper = path.to_vec();
            deeper.push(i.submenu);
            Action::AppMenu(deeper)
        } else {
            Action::Command(Command { window, menu: m, position, id: i.id })
        };
        out.push(Entry::new(i.text, i.hint, action).checked(i.checked).enabled(i.enabled).submenu(i.submenu != 0));
    }
    while out.last().is_some_and(Entry::is_rule) {
        out.pop();
    }
    out
}

pub fn run(c: Command) {
    unsafe {
        let mut info = MENUINFO { cbSize: size_of::<MENUINFO>() as u32, fMask: MIM_STYLE, ..Default::default() };
        let by_position = GetMenuInfo(menu(c.menu), &mut info).is_ok() && info.dwStyle & MNS_NOTIFYBYPOS != MENUINFO_STYLE(0);
        let h = Some(HWND(c.window as _));
        let _ = if by_position {
            PostMessageW(h, WM_MENUCOMMAND, WPARAM(c.position as usize), LPARAM(c.menu))
        } else {
            PostMessageW(h, WM_COMMAND, WPARAM(c.id as usize & 0xffff), LPARAM(0))
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;

    #[test]
    fn labels_lose_their_marks() {
        let l = |s| label(s);
        assert_eq!(l("&Save\tCtrl+S"), ("Save".into(), "Ctrl S".into()));
        assert_eq!(l("Drag && drop"), ("Drag & drop".into(), "".into()));
        assert_eq!(l("ファイル(&F)"), ("ファイル".into(), "".into()));
        assert_eq!(l("Zoom (x2)"), ("Zoom (x2)".into(), "".into()));
    }

    #[test]
    fn a_native_menu_is_read_back() {
        unsafe {
            let (bar, file, recent) = (CreateMenu().unwrap(), CreatePopupMenu().unwrap(), CreatePopupMenu().unwrap());
            AppendMenuW(recent, MF_STRING, 7, w!("a.txt")).unwrap();
            AppendMenuW(file, MF_STRING, 1, w!("&Open...\tCtrl+O")).unwrap();
            AppendMenuW(file, MF_SEPARATOR, 0, None).unwrap();
            AppendMenuW(file, MF_STRING | MF_GRAYED, 2, w!("Close")).unwrap();
            AppendMenuW(file, MF_POPUP, recent.0 as usize, w!("Recent")).unwrap();
            AppendMenuW(file, MF_SEPARATOR, 0, None).unwrap();
            AppendMenuW(bar, MF_POPUP, file.0 as usize, w!("&File")).unwrap();
            let e = entries(0, &[file.0 as isize], "Back");
            assert_eq!(e.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(), ["Open...", "", "Close", "Recent"]);
            assert_eq!((e[0].hint.as_str(), e[0].enabled, e[2].enabled, e[3].submenu), ("Ctrl O", true, false, true));
            let Some(Action::AppMenu(path)) = &e[3].action else { panic!() };
            let inner = entries(0, path, "Back");
            assert_eq!((inner[0].label.as_str(), inner[2].label.as_str()), ("Back", "a.txt"));
            assert_eq!(inner[0].action, Some(Action::AppMenu(vec![file.0 as isize])));
            DestroyMenu(bar).unwrap();
        }
    }
}
