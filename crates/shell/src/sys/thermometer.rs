//! The temperature of the processor, read by ourselves.
//!
//! Only a driver can read it. PawnIO is one, signed by Microsoft, that monitoring programs install; it answers to administrators
//! alone. So a copy of us lives in Program Files, where no other program can replace it, and a scheduled task starts it with
//! these rights whenever we run. Windows asks the user once, when it is set up. That copy takes no orders: it reads one number,
//! shares it, and leaves when we do.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::SystemInformation::{GetSystemDirectoryW, GetTickCount64};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetForegroundWindow, GetWindowThreadProcessId, PostMessageW, SW_HIDE};
use windows::core::{Error, HSTRING, PCWSTR, PWSTR, Result, w};

use crate::window::WM_HEAT;

pub const SHARED: &str = "Global\\oedess-heat";
const MAGIC: u32 = 0x7461_6568;
/// Signed by its author: the driver takes nothing else. See the note next to it.
const MODULE: &[u8] = include_bytes!("../../pawnio/IntelMSR.bin");
const TASK: &str = "oedess temperature";
const LOAD: u32 = 0xa1b2_2084;
const EXECUTE: u32 = 0xa1b2_2104;
const TEMPERATURE_TARGET: u64 = 0x1a2;
const PACKAGE_THERM_STATUS: u64 = 0x1b1;

/// Whether this processor and this PC have what it takes.
pub fn possible() -> bool {
    let v = std::arch::x86_64::__cpuid(0);
    let intel = v.eax >= 6 && (v.ebx, v.edx, v.ecx) == (0x756e_6547, 0x4965_6e69, 0x6c65_746e);
    // A sensor for the whole chip.
    let sensor = intel && std::arch::x86_64::__cpuid(6).eax & (1 << 6) != 0;
    let key = w!("SYSTEM\\CurrentControlSet\\Services\\PawnIO");
    sensor && unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, w!("Type"), RRF_RT_REG_DWORD, None, None, None) }.is_ok()
}

fn home() -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        Some(PathBuf::from(s?).join("oedess"))
    }
}

fn helper() -> Option<PathBuf> {
    Some(home()?.join("oedess-temperature.exe"))
}

pub fn installed() -> bool {
    helper().is_some_and(|p| p.is_file())
}

/// `None` where it cannot work, otherwise whether it is set up.
pub fn state() -> Option<bool> {
    let there = installed();
    (there || possible()).then_some(there)
}

/// By its full path: what we start with more rights must not be found by its name alone.
fn schtasks() -> Command {
    let mut b = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut b)) } as usize;
    let mut c = Command::new(Path::new(&String::from_utf16_lossy(&b[..n.min(b.len())])).join("schtasks.exe"));
    c.creation_flags(CREATE_NO_WINDOW.0);
    c
}

/// Starts the reader. Nothing happens if it already runs.
pub fn start() {
    // Waited for elsewhere: it takes a tenth of a second.
    std::thread::spawn(|| schtasks().args(["/run", "/tn", TASK]).status());
}

/// Sets it up or takes it away. Windows asks the user; `owner` is told once it is over, whatever the answer was.
pub fn ask(owner: isize, on: bool) {
    let front = unsafe { GetForegroundWindow() }.0 as isize;
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        // A refusal is an answer.
        if let Err(e) = elevated(HWND(front as _), on)
            && e.code() != ERROR_CANCELLED.to_hresult()
        {
            crate::log(&format!("the reader of the temperature: {e}"));
        }
        if on && installed() {
            let _ = schtasks().args(["/run", "/tn", TASK]).status();
        }
        let _ = PostMessageW(Some(HWND(owner as _)), WM_HEAT, WPARAM(0), LPARAM(0));
    });
}

/// `front`: the window the question belongs to.
unsafe fn elevated(front: HWND, on: bool) -> Result<()> {
    unsafe {
        let exe = HSTRING::from(std::env::current_exe().map_err(|_| Error::from(E_FAIL))?.as_os_str());
        let args = HSTRING::from(if on { format!("--heat-on {}", user()?) } else { "--heat-off".into() });
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            hwnd: front,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        ShellExecuteExW(&mut i)?;
        WaitForSingleObject(i.hProcess, 30_000);
        CloseHandle(i.hProcess)
    }
}

/// Who we run for, as Windows writes it.
fn user() -> Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        // Of u64: the structure it begins with holds a pointer.
        let mut b = [0u64; 32];
        let mut n = 0;
        let r = GetTokenInformation(token, TokenUser, Some(b.as_mut_ptr().cast()), size_of_val(&b) as u32, &mut n);
        let _ = CloseHandle(token);
        r?;
        let mut s = PWSTR::null();
        ConvertSidToStringSidW((*b.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut s)?;
        let text = s.to_string();
        LocalFree(Some(HLOCAL(s.0 as _)));
        text.map_err(|_| E_FAIL.into())
    }
}

fn is_sid(s: &str) -> bool {
    s.starts_with("S-1-") && s.len() < 185 && s[4..].bytes().all(|c| c.is_ascii_digit() || c == b'-')
}

/// The user may start the task, not change what it does.
fn task(sid: &str, exe: &str) -> String {
    let exe = exe.replace('&', "&amp;").replace('<', "&lt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.4" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Reads the temperature of the processor for oedess, while it runs.</Description>
    <SecurityDescriptor>D:P(A;;FA;;;BA)(A;;FA;;;SY)(A;;FRFX;;;{sid})</SecurityDescriptor>
  </RegistrationInfo>
  <Triggers />
  <Principals>
    <Principal id="Author">
      <UserId>{sid}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>"{exe}"</Command>
      <Arguments>--heat</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

/// With the rights of an administrator. Returns whether it worked.
pub fn install(sid: &str) -> bool {
    let (Some(home), Some(exe)) = (home(), helper()) else { return false };
    if !is_sid(sid) {
        return false;
    }
    let done = (|| {
        let _ = schtasks().args(["/end", "/tn", TASK]).status();
        std::fs::create_dir_all(&home)?;
        replace(&exe)?;
        // Next to it, where nobody else can write.
        let file = home.join("task.xml");
        let text: Vec<u8> =
            std::iter::once(0xfeff).chain(task(sid, &exe.to_string_lossy()).encode_utf16()).flat_map(u16::to_le_bytes).collect();
        std::fs::write(&file, text)?;
        let made = schtasks().args(["/create", "/f", "/tn", TASK, "/xml"]).arg(&file).status();
        let _ = std::fs::remove_file(&file);
        std::io::Result::Ok(made?.success())
    })();
    let done = done.unwrap_or(false);
    if !done {
        remove();
    }
    done
}

/// The one that was running may take a moment to let go of its file.
fn replace(exe: &Path) -> std::io::Result<()> {
    let from = std::env::current_exe()?;
    for _ in 0..20 {
        if std::fs::copy(&from, exe).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::fs::copy(&from, exe).map(drop)
}

/// The same way back.
pub fn remove() -> bool {
    let _ = schtasks().args(["/end", "/tn", TASK]).status();
    let _ = schtasks().args(["/delete", "/f", "/tn", TASK]).status();
    let (Some(home), Some(exe)) = (home(), helper()) else { return false };
    for _ in 0..20 {
        if !exe.exists() || std::fs::remove_file(&exe).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Only if nothing else is in there.
    let _ = std::fs::remove_dir(home);
    !exe.exists()
}

struct Driver(HANDLE);

impl Driver {
    unsafe fn open() -> Result<Self> {
        unsafe {
            let path = w!("\\\\?\\GLOBALROOT\\Device\\PawnIO");
            let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
            let access = GENERIC_READ.0 | GENERIC_WRITE.0;
            let d = Self(CreateFileW(path, access, share, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None)?);
            DeviceIoControl(d.0, LOAD, Some(MODULE.as_ptr().cast()), MODULE.len() as u32, None, 0, None, None)?;
            Ok(d)
        }
    }

    /// One register of the processor.
    unsafe fn read(&self, register: u64) -> Result<u64> {
        // The name of the function, then what it is given.
        let mut call = [0u8; 40];
        call[..14].copy_from_slice(b"ioctl_read_msr");
        call[32..].copy_from_slice(&register.to_le_bytes());
        let (mut value, mut n) = (0u64, 0);
        unsafe {
            let into = Some((&raw mut value).cast());
            DeviceIoControl(self.0, EXECUTE, Some(call.as_ptr().cast()), call.len() as u32, into, 8, Some(&mut n), None)?;
        }
        if n == 8 { Ok(value) } else { Err(E_FAIL.into()) }
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The sensor counts down from the temperature the chip must not pass.
fn degrees(target: u64, status: u64) -> Option<f32> {
    let (limit, below) = (target >> 16 & 0xff, status >> 16 & 0x7f);
    (limit > below).then(|| (limit - below) as f32)
}

/// Reads and shares until we are gone.
pub fn serve() -> Result<()> {
    unsafe {
        let driver = Driver::open()?;
        let target = driver.read(TEMPERATURE_TARGET)?;
        // Everyone at this PC may read it, and only read.
        let mut sd = PSECURITY_DESCRIPTOR::default();
        let rights = w!("D:P(A;;GA;;;BA)(A;;GA;;;SY)(A;;GR;;;IU)");
        ConvertStringSecurityDescriptorToSecurityDescriptorW(rights, SDDL_REVISION_1, &mut sd, None)?;
        let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, ..Default::default() };
        let name = HSTRING::from(SHARED);
        let map = CreateFileMappingW(INVALID_HANDLE_VALUE, Some(&sa), PAGE_READWRITE, 0, 16, PCWSTR(name.as_ptr()))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let view = MapViewOfFile(map, FILE_MAP_WRITE, 0, 0, 16).Value.cast::<u32>();
        if view.is_null() {
            return Err(Error::from_thread());
        }
        let mut seen = Instant::now();
        while seen.elapsed() < Duration::from_secs(10) {
            let Some(us) = running() else {
                std::thread::sleep(Duration::from_secs(1));
                continue;
            };
            loop {
                let t = driver.read(PACKAGE_THERM_STATUS).ok().and_then(|s| degrees(target, s)).unwrap_or(0.0);
                view.add(1).write_volatile(t.to_bits());
                view.add(2).write_volatile(GetTickCount64() as u32);
                view.write_volatile(MAGIC);
                if WaitForSingleObject(us, 1000) != WAIT_TIMEOUT {
                    break;
                }
            }
            let _ = CloseHandle(us);
            seen = Instant::now();
        }
        Ok(())
    }
}

/// The process we read for.
unsafe fn running() -> Option<HANDLE> {
    unsafe {
        let h = FindWindowW(w!("oedess.controller"), None).ok()?;
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        OpenProcess(PROCESS_SYNCHRONIZE, false, pid).ok()
    }
}

/// What the reader shares: a mark, the degrees, and when that was.
pub fn shared(b: &[u8]) -> Option<f32> {
    fresh(b, unsafe { GetTickCount64() } as u32)
}

fn fresh(b: &[u8], now: u32) -> Option<f32> {
    let word = |i: usize| Some(u32::from_le_bytes(b.get(i * 4..i * 4 + 4)?.try_into().ok()?));
    (word(0)? == MAGIC && now.wrapping_sub(word(2)?) < 10_000).then_some(f32::from_bits(word(1)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sensor_counts_down() {
        // 100 °C at most, 48 below.
        assert_eq!(degrees(100 << 16, 48 << 16 | 0x8000_0000), Some(52.0));
        assert_eq!(degrees(0, 0), None);
    }

    #[test]
    fn an_old_reading_is_not_read() {
        let b: Vec<u8> = [MAGIC, 52.0f32.to_bits(), 5_000].iter().flat_map(|v| v.to_le_bytes()).collect();
        assert_eq!((fresh(&b, 6_000), fresh(&b, 16_000)), (Some(52.0), None));
        assert_eq!((fresh(&b[..8], 6_000), fresh(&[0; 16], 6_000)), (None, None));
    }

    #[test]
    fn only_a_user_goes_into_the_task() {
        let me = user().unwrap();
        assert!(is_sid(&me), "{me}");
        assert!(!is_sid("S-1-5</UserId>") && !is_sid("Administrators") && !is_sid(""));
        assert!(task(&me, "C:\\A & B\\x.exe").contains("\"C:\\A &amp; B\\x.exe\""));
    }
}
