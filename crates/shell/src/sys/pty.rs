//! A program that believes it talks to a console: the pseudo console of Windows, and whoever runs in it.

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};

use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows::Win32::System::Console::{COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{PCWSTR, PWSTR, Result, w};

use super::wide;

/// What a program may write before it has to wait for us: enough to never slow it down, not enough to fill the memory.
const ROOM: usize = 1 << 20;

/// What has been written and not read yet.
#[derive(Default)]
struct Waiting {
    bytes: Vec<u8>,
    /// The window has been told.
    told: bool,
    /// Nobody will read any more.
    over: bool,
}

type Shared = Arc<(Mutex<Waiting>, Condvar)>;

pub struct Pty {
    console: HPCON,
    input: HANDLE,
    process: HANDLE,
    pid: u32,
    waiting: Shared,
    watch: HANDLE,
}

/// Whom to tell, and what to say.
#[derive(Clone, Copy)]
pub struct Bell {
    pub window: isize,
    pub message: u32,
    pub id: usize,
}

impl Bell {
    fn ring(self, ended: bool) {
        let _ = unsafe { PostMessageW(Some(HWND(self.window as _)), self.message, WPARAM(self.id), LPARAM(ended as isize)) };
    }
}

unsafe extern "system" fn ended(bell: *mut core::ffi::c_void, _: bool) {
    unsafe { *bell.cast::<Bell>() }.ring(true);
}

impl Pty {
    /// Starts `command` in `folder`. `bell` rings when it has written something, and when it has ended.
    pub fn start(command: &str, folder: &str, (cols, rows): (usize, usize), bell: Bell) -> Result<Self> {
        unsafe {
            let (mut theirs_in, mut input, mut output, mut theirs_out) = Default::default();
            CreatePipe(&mut theirs_in, &mut input, None, 0)?;
            CreatePipe(&mut output, &mut theirs_out, None, 0)?;
            let console = CreatePseudoConsole(size(cols, rows), theirs_in, theirs_out, 0);
            // The console has its own copies.
            let _ = (CloseHandle(theirs_in), CloseHandle(theirs_out));
            let started = console.and_then(|c| spawn(c, command, folder).inspect_err(|_| ClosePseudoConsole(c)).map(|p| (c, p)));
            let (console, p) = started.inspect_err(|_| drop((CloseHandle(input), CloseHandle(output))))?;
            let _ = CloseHandle(p.hThread);

            let waiting = Shared::default();
            let (shared, output) = (waiting.clone(), output.0 as isize);
            // It only copies bytes: it needs next to no stack.
            let _ = std::thread::Builder::new().stack_size(64 << 10).spawn(move || read(HANDLE(output as _), &shared, bell));
            let mut watch = HANDLE::default();
            // Never freed: Windows may be about to use it when the terminal goes. Three numbers per terminal.
            let bell = Box::into_raw(Box::new(bell));
            RegisterWaitForSingleObject(&mut watch, p.hProcess, Some(ended), Some(bell.cast()), INFINITE, WT_EXECUTEONLYONCE)?;
            Ok(Self { console, input, process: p.hProcess, pid: p.dwProcessId, waiting, watch })
        }
    }

    /// Takes what has been written. Give back an empty `Vec`: it is used for what follows.
    pub fn take(&self, into: &mut Vec<u8>) {
        into.clear();
        let (lock, room) = &*self.waiting;
        let mut w = lock.lock().unwrap();
        std::mem::swap(&mut w.bytes, into);
        w.told = false;
        room.notify_one();
    }

    pub fn write(&self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            let mut n = 0;
            if unsafe { WriteFile(self.input, Some(bytes), Some(&mut n), None) }.is_err() || n == 0 {
                return;
            }
            bytes = &bytes[n as usize..];
        }
    }

    pub fn resize(&self, cols: usize, rows: usize) {
        let _ = unsafe { ResizePseudoConsole(self.console, size(cols, rows)) };
    }

    /// The program has started others that are still there.
    pub fn busy(&self) -> bool {
        unsafe {
            let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
            let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(all, &mut p).is_ok();
            let mut found = false;
            while more && !found {
                found = p.th32ParentProcessID == self.pid && p.th32ProcessID != self.pid;
                more = Process32NextW(all, &mut p).is_ok();
            }
            let _ = CloseHandle(all);
            found
        }
    }

    pub fn exit_code(&self) -> u32 {
        let mut code = 0;
        let _ = unsafe { GetExitCodeProcess(self.process, &mut code) };
        code
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        let (lock, room) = &*self.waiting;
        lock.lock().unwrap().over = true;
        room.notify_one();
        let _ = unsafe { UnregisterWait(self.watch) };
        let (console, input, process) = (self.console.0, self.input.0 as isize, self.process.0 as isize);
        // Waits until everything in the console has ended: not here.
        std::thread::spawn(move || unsafe {
            ClosePseudoConsole(HPCON(console));
            let _ = (CloseHandle(HANDLE(input as _)), CloseHandle(HANDLE(process as _)));
        });
    }
}

fn size(cols: usize, rows: usize) -> COORD {
    COORD { X: cols.clamp(2, 2000) as i16, Y: rows.clamp(1, 1000) as i16 }
}

fn read(from: HANDLE, shared: &Shared, bell: Bell) {
    let (lock, room) = &**shared;
    let mut buf = vec![0u8; 32 << 10];
    let mut n = 0;
    while unsafe { ReadFile(from, Some(&mut buf), Some(&mut n), None) }.is_ok() && n > 0 {
        let mut w = room.wait_while(lock.lock().unwrap(), |w| w.bytes.len() > ROOM && !w.over).unwrap();
        // Nobody listens any more, but the console must get rid of it to end.
        if w.over {
            continue;
        }
        w.bytes.extend_from_slice(&buf[..n as usize]);
        if !std::mem::replace(&mut w.told, true) {
            drop(w);
            bell.ring(false);
        }
    }
    let _ = unsafe { CloseHandle(from) };
}

unsafe fn spawn(console: HPCON, command: &str, folder: &str) -> Result<PROCESS_INFORMATION> {
    unsafe {
        let mut bytes = 0;
        let _ = InitializeProcThreadAttributeList(None, 1, None, &mut bytes);
        let mut list = vec![0usize; bytes.div_ceil(size_of::<usize>())];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(list.as_mut_ptr().cast());
        InitializeProcThreadAttributeList(Some(list), 1, None, &mut bytes)?;
        let which = PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize;
        UpdateProcThreadAttribute(list, 0, which, Some(console.0 as *const _), size_of::<HPCON>(), None, None)?;
        let mut s = STARTUPINFOEXW { lpAttributeList: list, ..Default::default() };
        s.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        // Without this the handles of whoever started us would be used instead of the console.
        s.StartupInfo.dwFlags = STARTF_USESTDHANDLES;

        let mut line: Vec<u16> = command.encode_utf16().chain([0]).collect();
        let folder = wide(folder);
        let env = environment();
        let mut p = PROCESS_INFORMATION::default();
        let flags = EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT;
        let env_ptr = env.as_ref().map(|e| e.as_ptr().cast());
        let start = |line: &mut Vec<u16>, dir: PCWSTR, p: &mut PROCESS_INFORMATION| {
            CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, flags, env_ptr, dir, &s.StartupInfo, p)
        };
        let mut r = start(&mut line, PCWSTR(folder.as_ptr()), &mut p);
        if r.as_ref().is_err_and(|e| e.code() == ERROR_DIRECTORY.to_hresult()) {
            r = start(&mut line, PCWSTR::null(), &mut p);
        }
        DeleteProcThreadAttributeList(list);
        r.map(|()| p)
    }
}

/// The variables as they are now, not as they were when oedess started: a program installed since is found.
fn environment() -> Option<Vec<u16>> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(
            GetCurrentProcess(),
            windows::Win32::Security::TOKEN_QUERY | windows::Win32::Security::TOKEN_DUPLICATE,
            &mut token,
        )
        .ok()?;
        let mut block = std::ptr::null_mut();
        let r = CreateEnvironmentBlock(&mut block, Some(token), false);
        let _ = CloseHandle(token);
        r.ok()?;
        let mut all: Vec<Vec<u16>> = Vec::new();
        let mut at = block.cast::<u16>().cast_const();
        while *at != 0 {
            let line = PCWSTR(at).as_wide().to_vec();
            at = at.add(line.len() + 1);
            all.push(line);
        }
        let _ = DestroyEnvironmentBlock(block);
        // So that programs know they may use every colour.
        all.extend(["COLORTERM=truecolor", "TERM_PROGRAM=oedess"].map(|s| s.encode_utf16().collect()));
        all.sort_by_key(|l| String::from_utf16_lossy(l).to_uppercase());
        Some(all.into_iter().flat_map(|l| l.into_iter().chain([0])).chain([0]).collect())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shell {
    pub name: String,
    pub command: String,
}

/// What there is to talk to, the best first. `chosen`: a command the user prefers.
pub fn shells(chosen: &str) -> Vec<Shell> {
    let var = |v: &str| std::env::var_os(v).map(PathBuf::from).unwrap_or_default();
    let system = var("SystemRoot").join("System32");
    let mut all = Vec::new();
    let mut add = |name: &str, exe: PathBuf, args: &str| {
        if exe.is_file() {
            all.push(Shell { name: name.into(), command: format!("\"{}\"{args}", exe.display()) });
        }
    };
    add("PowerShell 7", var("ProgramFiles").join("PowerShell\\7\\pwsh.exe"), " -NoLogo");
    add("Windows PowerShell", system.join("WindowsPowerShell\\v1.0\\powershell.exe"), " -NoLogo");
    add("Command Prompt", system.join("cmd.exe"), "");
    let git = [var("ProgramFiles").join("Git"), var("LOCALAPPDATA").join("Programs\\Git")];
    if let Some(g) = git.iter().find(|g| g.join("bin\\bash.exe").is_file()) {
        add("Git Bash", g.join("bin\\bash.exe"), " -i -l");
    }
    for d in distributions() {
        add(&d, system.join("wsl.exe"), &format!(" -d \"{d}\" --cd ~"));
    }
    let chosen = chosen.trim();
    if !chosen.is_empty() {
        let name = std::path::Path::new(chosen.trim_matches('"')).file_stem().map(|s| s.to_string_lossy().into_owned());
        all.insert(0, Shell { name: name.unwrap_or_else(|| chosen.to_owned()), command: chosen.to_owned() });
    }
    all
}

/// The Linux systems installed next to Windows.
fn distributions() -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let mut root = HKEY::default();
        let path = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Lxss");
        if RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_READ, &mut root).is_err() {
            return out;
        }
        for i in 0.. {
            let mut name = [0u16; 128];
            let mut n = name.len() as u32;
            if RegEnumKeyExW(root, i, Some(PWSTR(name.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                break;
            }
            let mut b = [0u16; 128];
            let mut size = size_of_val(&b) as u32;
            let value = w!("DistributionName");
            let r = RegGetValueW(root, PCWSTR(name.as_ptr()), value, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut size));
            let d = super::from_wide(&b);
            // Docker keeps one for itself. The name ends up on a command line.
            if r.is_ok() && !d.starts_with("docker-desktop") && !d.is_empty() && !d.contains('"') {
                out.push(d);
            }
        }
        let _ = RegCloseKey(root);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use oedess_core::vt::Term;
    use std::time::{Duration, Instant};

    #[test]
    fn a_program_talks_through_the_console() {
        let bell = Bell { window: 0, message: 0, id: 0 };
        let p = Pty::start("cmd.exe /q /k prompt $G", "C:\\Windows", (60, 10), bell).unwrap();
        let mut t = Term::new(60, 10, 100);
        let mut buf = Vec::new();
        let mut until = |t: &mut Term, what: &str| {
            let since = Instant::now();
            while since.elapsed() < Duration::from_secs(10) {
                p.take(&mut buf);
                t.feed(&buf);
                p.write(&std::mem::take(&mut t.replies));
                let (a, b) = t.span();
                if t.copy((a, 0), (b, 0)).contains(what) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            false
        };
        assert!(until(&mut t, ">"));
        assert!(!p.busy());
        p.write(b"echo oe%COLORTERM%\r");
        assert!(until(&mut t, "oetruecolor"));
        p.write(b"exit 3\r");
        let since = Instant::now();
        while p.exit_code() == 259 && since.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(p.exit_code(), 3);
    }

    #[test]
    fn there_is_always_a_shell() {
        let all = shells("");
        assert!(all.iter().any(|s| s.name == "Command Prompt") && all.iter().all(|s| s.command.starts_with('"')));
        assert_eq!(shells("nu.exe")[0], Shell { name: "nu".into(), command: "nu.exe".into() });
    }
}
