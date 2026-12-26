//! Installed memory modules, read from the firmware's SMBIOS table (type 17 records).

#[derive(Clone, Debug, PartialEq)]
pub struct MemoryModule {
    pub vendor: String,
    pub size_mb: u32,
    /// Transfer rate currently configured, MT/s. 0 when the firmware does not say.
    pub speed: u32,
    pub kind: &'static str,
}

/// `table` is the raw structure table, without the header Windows puts in front of it.
pub fn memory_modules(table: &[u8]) -> Vec<MemoryModule> {
    let mut out = Vec::new();
    let mut rest = table;
    while rest.len() >= 4 {
        let (kind, len) = (rest[0], rest[1] as usize);
        if len < 4 || len > rest.len() || kind == 127 {
            break;
        }
        let (body, tail) = rest.split_at(len);
        // The strings follow the record and end with a double NUL.
        let Some(end) = tail.windows(2).position(|w| w == [0, 0]) else { break };
        if kind == 17 {
            out.extend(module(body, &tail[..end]));
        }
        rest = &tail[end + 2..];
    }
    out
}

fn module(b: &[u8], strings: &[u8]) -> Option<MemoryModule> {
    let u16_at = |o: usize| b.get(o..o + 2).map_or(0, |v| u16::from_le_bytes([v[0], v[1]]));
    let u32_at = |o: usize| b.get(o..o + 4).map_or(0, |v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]));
    let size_mb = match u16_at(0x0c) {
        0 | 0xffff => return None, // empty slot
        0x7fff => u32_at(0x1c) & 0x7fff_ffff,
        v if v & 0x8000 != 0 => (v & 0x7fff) as u32 / 1024,
        v => v as u32,
    };
    let speed = match u16_at(0x20) {
        0 | 0xffff => u16_at(0x15),
        v => v,
    };
    let vendor = match b.get(0x17) {
        Some(&n) if n > 0 => strings.split(|c| *c == 0).nth(n as usize - 1).unwrap_or_default(),
        _ => &[],
    };
    let kind = match b.get(0x12) {
        Some(0x18) => "DDR3",
        Some(0x1a) => "DDR4",
        Some(0x1b..=0x1e) => "LPDDR",
        Some(0x22) => "DDR5",
        Some(0x23) => "LPDDR5",
        _ => "",
    };
    Some(MemoryModule {
        vendor: String::from_utf8_lossy(vendor).trim().to_owned(),
        size_mb,
        speed: if speed == 0xffff { 0 } else { speed as u32 },
        kind,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(size: u16, ext: u32, vendor: &str) -> Vec<u8> {
        let mut b = vec![0u8; 0x22];
        (b[0], b[1]) = (17, 0x22);
        b[0x0c..0x0e].copy_from_slice(&size.to_le_bytes());
        b[0x12] = 0x22;
        b[0x15..0x17].copy_from_slice(&5600u16.to_le_bytes());
        b[0x17] = 2;
        b[0x1c..0x20].copy_from_slice(&ext.to_le_bytes());
        b[0x20..0x22].copy_from_slice(&6000u16.to_le_bytes());
        b.extend(format!("DIMM 0\0{vendor}\0\0").bytes());
        b
    }

    #[test]
    fn reads_modules_and_skips_empty_slots() {
        let mut t = vec![0, 4, 0, 0, 0, 0]; // an unrelated record without strings
        t.extend(record(16384, 0, "Samsung "));
        t.extend(record(0, 0, "none"));
        t.extend(record(0x7fff, 65536, "Kingston"));
        t.extend([127, 4, 0, 0, 0, 0]);
        let m = memory_modules(&t);
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].vendor.as_str(), m[0].size_mb, m[0].speed, m[0].kind), ("Samsung", 16384, 6000, "DDR5"));
        assert_eq!((m[1].vendor.as_str(), m[1].size_mb), ("Kingston", 65536));
    }

    #[test]
    fn truncated_tables_never_panic() {
        let full = record(16384, 0, "Samsung");
        for n in 0..full.len() {
            memory_modules(&full[..n]);
        }
        memory_modules(&[17, 200, 0, 0]);
        memory_modules(&[17, 2, 0, 0, 0]);
    }
}
