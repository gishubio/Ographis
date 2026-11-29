//! How much memory the computer has left, so that a run can make room before it runs out
//! rather than take the program down. When an allocation fails, Rust ends the program at
//! once, with no chance to save anything, so the run has to see it coming.

/// The memory of the computer, in bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Memory {
    /// What can still be had: on Windows what is left to commit, the limit at which the
    /// program is stopped; elsewhere what the system says is available.
    pub left: u64,
    /// All there is, of the same kind.
    pub total: u64,
}

const GB: u64 = 1 << 30;

impl Memory {
    /// Low: the run lets go of what it no longer needs. A tenth of all, and at least 1.5 GB.
    pub fn low(&self) -> bool {
        self.left < (self.total / 10).max(GB + GB / 2)
    }

    /// Too low to go on: the next tool would likely take the program down. A thirtieth of
    /// all, and at least 600 MB.
    pub fn too_low(&self) -> bool {
        self.left < (self.total / 30).max(600 << 20)
    }

    /// As said in the log, such as "1.2 of 16 GB".
    pub fn describe(&self) -> String {
        format!("{:.1} of {:.0} GB", self.left as f64 / GB as f64, self.total as f64 / GB as f64)
    }
}

/// The memory now, or None where it cannot be told.
pub fn now() -> Option<Memory> {
    // A test can pretend that memory is short.
    if let Some(m) = PRETEND.with(|p| p.get()) {
        return Some(m);
    }
    system()
}

thread_local! {
    static PRETEND: std::cell::Cell<Option<Memory>> = const { std::cell::Cell::new(None) };
}

/// For tests: the memory to report on this thread, or None for the real one.
pub fn pretend(m: Option<Memory>) {
    PRETEND.with(|p| p.set(m));
}

#[cfg(target_os = "linux")]
fn system() -> Option<Memory> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb = |name: &str| -> Option<u64> {
        let line = text.lines().find(|l| l.starts_with(name))?;
        line[name.len()..].trim().trim_end_matches("kB").trim().parse::<u64>().ok().map(|k| k * 1024)
    };
    Some(Memory { left: kb("MemAvailable:")?, total: kb("MemTotal:")? })
}

#[cfg(windows)]
fn system() -> Option<Memory> {
    // MEMORYSTATUSEX, as kernel32 fills it in.
    #[repr(C)]
    struct Status {
        length: u32,
        load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(buffer: *mut Status) -> i32;
    }
    let mut s = Status {
        length: std::mem::size_of::<Status>() as u32,
        load: 0,
        total_phys: 0,
        avail_phys: 0,
        total_page_file: 0,
        avail_page_file: 0,
        total_virtual: 0,
        avail_virtual: 0,
        avail_extended_virtual: 0,
    };
    // SAFETY: the structure has the layout kernel32 expects, with its length set.
    if unsafe { GlobalMemoryStatusEx(&mut s) } == 0 {
        return None;
    }
    // The program is stopped when the commit limit is reached, the memory together with
    // the page file; the memory itself running short makes it slow, as it swaps. What is
    // left is the less of the two, so that the run makes room before either.
    let left = s.avail_page_file.min(s.avail_phys);
    Some(Memory { left, total: s.total_phys })
}

#[cfg(not(any(target_os = "linux", windows)))]
fn system() -> Option<Memory> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_and_too_low_scale_with_the_computer() {
        let small = Memory { left: GB, total: 8 * GB };
        assert!(small.low() && !small.too_low());
        let big = Memory { left: 5 * GB, total: 64 * GB };
        assert!(big.low() && !big.too_low());
        assert!(!Memory { left: 8 * GB, total: 16 * GB }.low());
        assert!(Memory { left: 300 << 20, total: 8 * GB }.too_low());
        assert_eq!(Memory { left: 3 * GB / 2, total: 16 * GB }.describe(), "1.5 of 16 GB");
    }

    #[test]
    fn the_memory_of_this_computer_is_told() {
        if cfg!(target_os = "linux") {
            let m = system().expect("read from /proc/meminfo");
            assert!(m.total > 0 && m.left <= m.total);
        }
    }
}
