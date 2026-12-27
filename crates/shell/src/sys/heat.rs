//! The temperature of the processor. Windows only lets drivers read it, so it takes a program that has one: those people
//! install for that share what they read, and we look over their shoulder. Nothing here needs more rights than ours. For our own
//! reader, see `thermometer`.

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Memory::*;
use windows::core::{HSTRING, PCWSTR};

use super::thermometer;

type Reader = fn(&[u8]) -> Option<f32>;

/// The programs we know, with the name of what they share.
const SOURCES: [(&str, &str, Reader); 4] = [
    ("oedess", thermometer::SHARED, thermometer::shared),
    ("MSI Afterburner", "MAHMSharedMemory", afterburner),
    ("HWiNFO", "Global\\HWiNFO_SENS_SM2", hwinfo),
    ("Core Temp", "CoreTempMappingObjectEx", core_temp),
];

/// Degrees, and who says so.
pub fn processor() -> Option<(f32, &'static str)> {
    SOURCES.iter().find_map(|(who, name, read)| Some((with(name, read)?.filter(|t| (1.0..150.0).contains(t))?, *who)))
}

/// Where one of them is installed, if none is running.
pub fn installed() -> Option<(&'static str, String)> {
    let places = [
        ("MSI Afterburner", "ProgramFiles(x86)", "MSI Afterburner\\MSIAfterburner.exe"),
        ("Core Temp", "ProgramFiles", "Core Temp\\Core Temp.exe"),
        ("HWiNFO", "ProgramFiles", "HWiNFO64\\HWiNFO64.EXE"),
    ];
    places.into_iter().find_map(|(who, root, file)| {
        let p = std::path::PathBuf::from(std::env::var_os(root)?).join(file);
        p.is_file().then(|| (who, p.to_string_lossy().into_owned()))
    })
}

fn with<R>(name: &str, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
    unsafe {
        let map = OpenFileMappingW(FILE_MAP_READ.0, false, PCWSTR(HSTRING::from(name).as_ptr())).ok()?;
        let view = MapViewOfFile(map, FILE_MAP_READ, 0, 0, 0);
        let mut info = MEMORY_BASIC_INFORMATION::default();
        let known = !view.Value.is_null() && VirtualQuery(Some(view.Value), &mut info, size_of_val(&info)) != 0;
        // A copy: the other program may write at any moment.
        let bytes = known.then(|| std::slice::from_raw_parts(view.Value.cast::<u8>(), info.RegionSize.min(4 << 20)).to_vec());
        if !view.Value.is_null() {
            let _ = UnmapViewOfFile(view);
        }
        let _ = CloseHandle(map);
        Some(f(&bytes?))
    }
}

fn word(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}

fn float(b: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Text that ends at the first zero.
fn label(b: &[u8]) -> String {
    b.iter().take_while(|c| **c != 0).map(|c| c.to_ascii_lowercase() as char).collect()
}

/// A header (signature, version, its size, number of entries, their size), then entries that begin with five texts of 260 bytes
/// and a value.
fn afterburner(b: &[u8]) -> Option<f32> {
    if word(b, 0)? != 0x4d41_484d {
        return None;
    }
    let (head, count, size) = (word(b, 8)?, word(b, 12)?, word(b, 16)?);
    let named =
        |name: &str| (0..count.min(1024)).filter_map(|i| b.get(head + i * size..)).find(|e| e.len() > 1304 && label(&e[..260]) == name);
    // The whole chip, or its first core.
    float(named("cpu temperature").or_else(|| named("cpu1 temperature"))?, 1300).filter(|t| t.is_finite())
}

/// Two tables whose place, item size and length the header tells. The second holds the readings: kind, sensor, number, two names of
/// 128 bytes, a unit of 16, and the value.
fn hwinfo(b: &[u8]) -> Option<f32> {
    if word(b, 0)? != 0x5369_5748 {
        return None;
    }
    let (from, size, count) = (word(b, 32)?, word(b, 36)?, word(b, 40)?);
    let all = (0..count.min(8192)).filter_map(|i| b.get(from + i * size..)).filter(|e| e.len() >= 292 && word(e, 0) == Some(1));
    let named: Vec<(String, f32)> =
        all.filter_map(|e| Some((label(&e[12..140]), f64::from_le_bytes(e[284..292].try_into().ok()?) as f32))).collect();
    ["cpu package", "cpu (tctl/tdie)", "cpu die (average)", "core max", "cpu"]
        .iter()
        .find_map(|n| named.iter().find(|r| r.0 == *n))
        .map(|r| r.1)
}

/// Loads, limits, how many cores and chips, then the temperature of each core.
fn core_temp(b: &[u8]) -> Option<f32> {
    let cores = word(b, 1536)?.min(128) * word(b, 1540)?.clamp(1, 2);
    let (fahrenheit, below) = (*b.get(2684)? != 0, *b.get(2685)? != 0);
    let each = (0..cores).filter_map(|i| {
        let t = float(b, 1544 + 4 * i)?;
        // How far it is from its limit, for some.
        Some(if below { word(b, 1024 + 4 * (i / cores.max(1)))? as f32 - t } else { t })
    });
    let hottest = each.fold(0.0, f32::max);
    Some(if fahrenheit { (hottest - 32.0) / 1.8 } else { hottest })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(b: &mut [u8], at: usize, v: &[u8]) {
        b[at..at + v.len()].copy_from_slice(v);
    }

    #[test]
    fn afterburner_is_read() {
        let mut b = vec![0u8; 32 + 3 * 1324];
        for (at, v) in [(0, 0x4d41_484du32), (4, 0x20000), (8, 32), (12, 3), (16, 1324)] {
            put(&mut b, at, &v.to_le_bytes());
        }
        for (i, (name, v)) in [("GPU temperature", 48.0f32), ("CPU1 temperature", 61.0), ("CPU temperature", 57.5)].iter().enumerate() {
            put(&mut b, 32 + i * 1324, name.as_bytes());
            put(&mut b, 32 + i * 1324 + 1300, &v.to_le_bytes());
        }
        assert_eq!(afterburner(&b), Some(57.5));
        assert_eq!((afterburner(&b[..100]), afterburner(&[0; 64]), afterburner(&[])), (None, None, None));
    }

    #[test]
    fn hwinfo_is_read() {
        let mut b = vec![0u8; 44 + 2 * 316];
        for (at, v) in [(0, 0x5369_5748u32), (32, 44), (36, 316), (40, 2)] {
            put(&mut b, at, &v.to_le_bytes());
        }
        // The same name for a voltage, which comes first.
        for (i, (kind, v)) in [(2u32, 1.2f64), (1, 66.0)].iter().enumerate() {
            put(&mut b, 44 + i * 316, &kind.to_le_bytes());
            put(&mut b, 44 + i * 316 + 12, b"CPU Package");
            put(&mut b, 44 + i * 316 + 284, &v.to_le_bytes());
        }
        assert_eq!(hwinfo(&b), Some(66.0));
        assert_eq!(hwinfo(&b[..60]), None);
    }

    #[test]
    fn core_temp_is_read() {
        let mut b = vec![0u8; 2700];
        put(&mut b, 1536, &2u32.to_le_bytes());
        put(&mut b, 1540, &1u32.to_le_bytes());
        put(&mut b, 1024, &100u32.to_le_bytes());
        put(&mut b, 1544, &40.0f32.to_le_bytes());
        put(&mut b, 1548, &45.0f32.to_le_bytes());
        assert_eq!(core_temp(&b), Some(45.0));
        b[2685] = 1;
        assert_eq!(core_temp(&b), Some(60.0));
        assert_eq!(core_temp(&b[..1600]), None);
    }
}
