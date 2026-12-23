/// Reads current process Resident Set Size (RSS) in bytes using zero extra crates.
#[cfg(target_os = "linux")]
pub fn process_rss_bytes() -> Option<u64> {
    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    let resident_pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    // Standard Linux page size (4096 bytes) via sysconf when available, fallback 4096.
    let page_size = unsafe { libc_page_size() };
    Some(resident_pages.saturating_mul(page_size))
}

#[cfg(target_os = "linux")]
unsafe fn libc_page_size() -> u64 {
    unsafe extern "C" {
        fn sysconf(name: i32) -> isize;
    }
    const SC_PAGESIZE: i32 = 30;
    let sz = unsafe { sysconf(SC_PAGESIZE) };
    if sz > 0 { sz as u64 } else { 4096 }
}

#[cfg(windows)]
pub fn process_rss_bytes() -> Option<u64> {
    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(
            process: isize,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    let mut counters = ProcessMemoryCounters {
        cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
        page_fault_count: 0,
        peak_working_set_size: 0,
        working_set_size: 0,
        quota_peak_paged_pool_usage: 0,
        quota_paged_pool_usage: 0,
        quota_peak_non_paged_pool_usage: 0,
        quota_non_paged_pool_usage: 0,
        pagefile_usage: 0,
        peak_pagefile_usage: 0,
    };

    let ok = unsafe {
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            std::mem::size_of::<ProcessMemoryCounters>() as u32,
        )
    };
    if ok != 0 {
        Some(counters.working_set_size as u64)
    } else {
        None
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn process_rss_bytes() -> Option<u64> {
    None
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_bytes_cleanly() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(4096), "4 KB");
        assert_eq!(format_bytes(24 * 1024 * 1024), "24.0 MB");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reads_positive_linux_rss() {
        let rss = process_rss_bytes().expect("RSS should be readable on Linux");
        assert!(rss > 0);
    }
}
