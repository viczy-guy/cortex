//! The memory in use, as the Mac's Activity Monitor counts it, from what
//! `vm_stat`, `top` and `sysctl` print.

use serde::Serialize;
use std::collections::HashMap;

/// How short of memory the Mac says it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Pressure {
    Normal,
    High,
    Critical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Memory {
    pub total: u64,
    pub used: u64,
    pub pressure: Pressure,
}

/// `sizes`: `sysctl -n hw.memsize kern.memorystatus_vm_pressure_level`.
pub fn memory(sizes: &str, vm_stat: &str) -> Option<Memory> {
    let mut sizes = sizes.split_whitespace();
    let total = sizes.next()?.parse().ok()?;
    let pressure = match sizes.next()? {
        "1" => Pressure::Normal,
        "2" => Pressure::High,
        "4" => Pressure::Critical,
        _ => return None,
    };
    let page: u64 = vm_stat
        .split("page size of ")
        .nth(1)?
        .split(' ')
        .next()?
        .parse()
        .ok()?;
    let pages = |name: &str| -> Option<u64> {
        let line = vm_stat.lines().find_map(|line| line.strip_prefix(name))?;
        line.trim_start_matches(':')
            .trim()
            .trim_end_matches('.')
            .parse()
            .ok()
    };
    // The apps' own, what cannot be moved, and what is kept compressed: files
    // kept at hand are free to whoever needs the space.
    let used = pages("Anonymous pages")?.saturating_sub(pages("Pages purgeable")?)
        + pages("Pages wired down")?
        + pages("Pages occupied by compressor")?;
    Some(Memory {
        total,
        used: used.checked_mul(page)?.min(total),
        pressure,
    })
}

/// Each program's memory, from `top -l 1 -stats pid,mem`: "1646   3181M".
pub fn by_program(top: &str) -> HashMap<u32, u64> {
    top.lines()
        .filter_map(|line| {
            let mut columns = line.split_whitespace();
            let pid = columns.next()?.trim_end_matches('*').parse().ok()?;
            let size = columns.next()?.trim_end_matches(['+', '-']);
            let at = size.find(|c: char| c.is_ascii_alphabetic())?;
            let unit: u64 = match &size[at..] {
                "B" => 1,
                "K" => 1 << 10,
                "M" => 1 << 20,
                "G" => 1 << 30,
                _ => return None,
            };
            Some((pid, (size[..at].parse::<f64>().ok()? * unit as f64) as u64))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memory_in_use_leaves_out_the_files_kept_at_hand() {
        let vm_stat = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\n\
            Pages free:                                     4634.\n\
            Pages wired down:                             172501.\n\
            Pages purgeable:                                  10.\n\
            File-backed pages:                            201385.\n\
            Anonymous pages:                              344752.\n\
            Pages stored in compressor:                  1464643.\n\
            Pages occupied by compressor:                 812916.\n";
        let memory = memory("25769803776\n2\n", vm_stat).unwrap();
        assert_eq!(memory.total, 24 << 30);
        assert_eq!(memory.used, (344_752 - 10 + 172_501 + 812_916) * 16_384);
        assert_eq!(memory.pressure, Pressure::High);
        assert_eq!(super::memory("25769803776\n", vm_stat), None);
        assert_eq!(super::memory("25769803776\n1\n", "vm_stat: failed"), None);
    }

    #[test]
    fn a_program_s_memory_is_read_with_its_unit() {
        let top = "Processes: 822 total\nPID    MEM  \n1646   3181M+\n20786  952K \n7 1.5G\nx 3M\n";
        let by = by_program(top);
        assert_eq!(by[&1646], 3181 << 20);
        assert_eq!(by[&20786], 952 << 10);
        assert_eq!(by[&7], 3 << 29);
        assert_eq!(by.len(), 3);
    }
}
