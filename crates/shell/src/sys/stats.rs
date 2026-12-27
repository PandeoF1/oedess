//! Processor and memory figures.
//!
//! Two system calls give everything: one per-core table, one table of all processes. No performance counters, no WMI, no
//! handle opened per process. The process table is only read while a panel shows it.

use std::collections::HashMap;

use oedess_core::smbios::{self, MemoryModule};
use windows::Wdk::System::SystemInformation::*;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::core::{BOOL, w};

use super::from_wide;

/// `SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION`, in 100 ns units. Kernel time includes idle time.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CoreTimes {
    idle: i64,
    kernel: i64,
    user: i64,
    dpc: i64,
    interrupt: i64,
    interrupts: u32,
    _pad: u32,
}

/// 50 ms, in units of 100 ns: the clocks of Windows move in steps of 15.
const TOO_SOON: i64 = 500_000;

#[derive(Default)]
pub struct Sampler {
    cores: Vec<CoreTimes>,
    processes: HashMap<u32, i64>,
    /// Total processor time, idle included, at the last process sample.
    clock: i64,
    /// What each program used then.
    shares: HashMap<String, f32>,
    load: Vec<f32>,
}

pub struct Row {
    pub pid: u32,
    pub name: String,
    pub count: u32,
    pub cpu: f32,
    pub memory: u64,
}

impl Sampler {
    /// Load of every core since the previous call, 0..=1.
    pub fn cores(&mut self) -> Vec<f32> {
        let mut now = vec![CoreTimes::default(); 256];
        let mut len = 0u32;
        let size = size_of_val(now.as_slice()) as u32;
        let ok =
            unsafe { NtQuerySystemInformation(SystemProcessorPerformanceInformation, now.as_mut_ptr().cast(), size, &mut len) }.is_ok();
        if !ok {
            return Vec::new();
        }
        now.truncate(len as usize / size_of::<CoreTimes>());
        let spent = |c: &[CoreTimes]| c.iter().map(|c| c.kernel + c.user).sum::<i64>();
        if self.cores.len() == now.len() && spent(&now) - spent(&self.cores) < TOO_SOON * now.len() as i64 {
            return self.load.clone();
        }
        let load: Vec<f32> = now
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let p = self.cores.get(i).copied().unwrap_or(*n);
                let total = (n.kernel - p.kernel) + (n.user - p.user);
                if total <= 0 { 0.0 } else { 1.0 - ((n.idle - p.idle) as f32 / total as f32).clamp(0.0, 1.0) }
            })
            .collect();
        self.cores = now;
        self.load.clone_from(&load);
        load
    }

    /// All processes, merged by executable name. Call [`Sampler::cores`] first: it provides the clock.
    pub fn processes(&mut self) -> Vec<Row> {
        let Some(buf) = process_table() else { return Vec::new() };
        let clock: i64 = self.cores.iter().map(|c| c.kernel + c.user).sum();
        let elapsed = (clock - self.clock).max(1) as f32;
        let first = self.processes.is_empty();
        // Two looks at the same instant: there is nothing to divide by, and what was true still is.
        let again = !first && clock - self.clock < TOO_SOON * self.cores.len().max(1) as i64;
        let mut seen = HashMap::new();
        let mut rows: HashMap<String, Row> = HashMap::new();
        let mut at = 0usize;
        // Field offsets of SYSTEM_PROCESS_INFORMATION on 64-bit Windows.
        let i64_at = |o: usize| i64::from_ne_bytes(buf[o..o + 8].try_into().unwrap());
        while at + 0x100 <= buf.len() {
            let next = u32::from_ne_bytes(buf[at..at + 4].try_into().unwrap()) as usize;
            let pid = i64_at(at + 80) as u32;
            if pid != 0 {
                let busy = i64_at(at + 40) + i64_at(at + 48);
                let delta = if first { 0 } else { busy - self.processes.get(&pid).copied().unwrap_or(busy) };
                seen.insert(pid, busy);
                let name = image_name(&buf, at).unwrap_or_else(|| "System".into());
                let row = rows.entry(name.to_lowercase()).or_insert_with(|| Row { pid, name, count: 0, cpu: 0.0, memory: 0 });
                row.count += 1;
                row.cpu += delta as f32 / elapsed;
                row.memory += i64_at(at + 8).max(0) as u64;
            }
            if next == 0 {
                break;
            }
            at += next;
        }
        let mut rows: Vec<Row> = rows.into_values().collect();
        if again {
            rows.iter_mut().for_each(|r| r.cpu = self.shares.get(&r.name).copied().unwrap_or(0.0));
            return rows;
        }
        rows.iter_mut().for_each(|r| r.cpu = r.cpu.clamp(0.0, 1.0));
        self.shares = rows.iter().filter(|r| r.cpu > 0.0).map(|r| (r.name.clone(), r.cpu)).collect();
        self.processes = seen;
        self.clock = clock;
        rows
    }

    /// Forgets the process table; nothing is kept while no panel is open.
    pub fn rest(&mut self) {
        self.processes = HashMap::new();
        self.shares = HashMap::new();
    }
}

/// Ends every process of that name, as they are now. Returns false if one of them stays, and touches none when Windows
/// itself would not survive it.
pub fn end(name: &str) -> bool {
    let Some(buf) = process_table() else { return false };
    let mut all = Vec::new();
    let mut at = 0usize;
    while at + 0x100 <= buf.len() {
        let next = u32::from_ne_bytes(buf[at..at + 4].try_into().unwrap()) as usize;
        let pid = u32::from_ne_bytes(buf[at + 80..at + 84].try_into().unwrap());
        if pid != 0 && image_name(&buf, at).is_some_and(|n| n.eq_ignore_ascii_case(name)) {
            let access = PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION;
            all.push(unsafe { OpenProcess(access, false, pid) }.ok());
        }
        if next == 0 {
            break;
        }
        at += next;
    }
    let vital = |h: &HANDLE| {
        let mut yes = BOOL(0);
        unsafe { IsProcessCritical(*h, &mut yes) }.is_err() || yes.as_bool()
    };
    let safe = !all.iter().flatten().any(vital);
    let mut done = safe && !all.is_empty();
    for h in all {
        match h {
            Some(h) => unsafe {
                if safe {
                    done &= TerminateProcess(h, 1).is_ok();
                }
                let _ = CloseHandle(h);
            },
            None => done = false,
        }
    }
    done
}

fn process_table() -> Option<Vec<u8>> {
    let mut size = 512 * 1024;
    for _ in 0..6 {
        // u64 storage keeps the records aligned.
        let mut buf = vec![0u8; size];
        let mut len = 0;
        let r = unsafe { NtQuerySystemInformation(SystemProcessInformation, buf.as_mut_ptr().cast(), size as u32, &mut len) };
        if r.is_ok() {
            buf.truncate(len as usize);
            return Some(buf);
        }
        size = (len as usize + 64 * 1024).max(size * 2);
    }
    None
}

fn image_name(buf: &[u8], at: usize) -> Option<String> {
    let len = u16::from_ne_bytes(buf[at + 56..at + 58].try_into().unwrap()) as usize;
    let ptr = usize::from_ne_bytes(buf[at + 64..at + 72].try_into().unwrap());
    // The text sits inside the same buffer.
    let start = ptr.checked_sub(buf.as_ptr() as usize)?;
    let raw = buf.get(start..start + len).filter(|r| !r.is_empty())?;
    let wide: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_ne_bytes([c[0], c[1]])).collect();
    let name = String::from_utf16_lossy(&wide);
    Some(name.strip_suffix(".exe").or(name.strip_suffix(".EXE")).unwrap_or(&name).to_owned())
}

/// Used and total physical memory, bytes.
pub fn memory() -> (u64, u64) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    match unsafe { GlobalMemoryStatusEx(&mut m) } {
        Ok(()) => (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys),
        Err(_) => (0, 1),
    }
}

pub fn modules() -> Vec<MemoryModule> {
    let rsmb = FIRMWARE_TABLE_PROVIDER(u32::from_be_bytes(*b"RSMB"));
    unsafe {
        let size = GetSystemFirmwareTable(rsmb, 0, None);
        let mut buf = vec![0u8; size as usize];
        let len = GetSystemFirmwareTable(rsmb, 0, Some(&mut buf));
        buf.truncate(len as usize);
        // Eight bytes of version numbers and length come before the table itself.
        buf.get(8..).map(smbios::memory_modules).unwrap_or_default()
    }
}

/// Marketing name of the processor without the noise around it.
pub fn cpu_name() -> String {
    let mut buf = [0u16; 128];
    let mut size = size_of_val(&buf) as u32;
    unsafe {
        let _ = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0"),
            w!("ProcessorNameString"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        );
    }
    let mut s = from_wide(&buf).replace("(R)", "").replace("(TM)", "").replace("(tm)", "");
    if let Some(i) = s.find('@') {
        s.truncate(i);
    }
    let noise = |w: &str| matches!(w, "CPU" | "Processor" | "AMD" | "Intel" | "Core") || w.ends_with("-Core") || w == "0";
    s.split_whitespace().filter(|w| !noise(w)).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_very_process_shows_up() {
        let mut s = Sampler::default();
        s.cores();
        s.processes();
        let t = std::time::Instant::now();
        while t.elapsed().as_millis() < 300 {}
        let cores = s.cores();
        assert!(!cores.is_empty() && cores.iter().all(|c| (0.0..=1.0).contains(c)));
        let rows = s.processes();
        let me = std::env::current_exe().unwrap();
        let me = me.file_stem().unwrap().to_string_lossy().to_lowercase();
        let row = rows.iter().find(|r| r.name.to_lowercase() == me).expect("own process");
        assert!(row.cpu > 0.0 && row.cpu <= 1.01, "{}", row.cpu);
    }

    #[test]
    fn looking_twice_at_once_makes_no_wild_figures() {
        let mut s = Sampler::default();
        s.cores();
        s.processes();
        for _ in 0..4 {
            // With and without a look at the cores in between.
            assert!(s.processes().iter().all(|r| (0.0..=1.0).contains(&r.cpu)));
            s.cores();
            assert!(s.processes().iter().all(|r| (0.0..=1.0).contains(&r.cpu)));
        }
    }

    #[test]
    fn memory_is_plausible() {
        let (used, total) = memory();
        assert!(used > 0 && used < total);
    }
}
