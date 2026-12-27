use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct MemoryStats {
    pub awake_tabs: usize,
    pub sleeping_tabs: usize,
    pub total_tabs: usize,
    pub max_awake_tabs: usize,
    pub app_rss_mb: f64,
    pub system_free_mb: Option<f64>,
    pub low_ram_active: bool,
    pub total_slept_count: u64,
    pub blocked_popups_count: u64,
    pub stripped_trackers_count: u64,
}

#[cfg(target_os = "macos")]
mod macos {
    use std::mem::size_of;

    const HOST_VM_INFO64: i32 = 4;
    const PROC_PIDTASKINFO: i32 = 4;

    #[repr(C, align(8))]
    #[derive(Default)]
    struct VmStatistics64 {
        free_count: u32,
        active_count: u32,
        inactive_count: u32,
        wire_count: u32,
        zero_fill_count: u64,
        reactivations: u64,
        pageins: u64,
        pageouts: u64,
        faults: u64,
        cow_faults: u64,
        lookups: u64,
        hits: u64,
        purges: u64,
        purgeable_count: u32,
        speculative_count: u32,
        decompressions: u64,
        compressions: u64,
        swapins: u64,
        swapouts: u64,
        compressor_page_count: u32,
        throttled_count: u32,
        external_page_count: u32,
        internal_page_count: u32,
        total_uncompressed_pages_in_compressor: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ProcTaskInfo {
        pti_virtual_size: u64,
        pti_resident_size: u64,
        pti_total_user: u64,
        pti_total_system: u64,
        pti_threads_user: u64,
        pti_threads_system: u64,
        pti_policy: i32,
        pti_faults: i32,
        pti_pageins: i32,
        pti_cow_faults: i32,
        pti_messages_sent: i32,
        pti_messages_received: i32,
        pti_syscalls_mach: i32,
        pti_syscalls_unix: i32,
        pti_csw: i32,
        pti_threadnum: i32,
        pti_numrunning: i32,
        pti_priority: i32,
    }

    extern "C" {
        fn mach_host_self() -> u32;
        fn mach_task_self() -> u32;
        fn mach_port_deallocate(task: u32, name: u32) -> i32;
        fn host_page_size(host: u32, out_page_size: *mut usize) -> i32;
        fn host_statistics64(
            host_priv: u32,
            flavor: i32,
            host_info64_out: *mut i32,
            host_info64_out_cnt: *mut u32,
        ) -> i32;
        fn proc_pidinfo(
            pid: i32,
            flavor: i32,
            arg: u64,
            buffer: *mut std::ffi::c_void,
            buffersize: i32,
        ) -> i32;
    }

    pub fn read_app_rss_mb() -> f64 {
        let mut info = ProcTaskInfo::default();
        let buf_size = size_of::<ProcTaskInfo>() as i32;
        let ret = unsafe {
            proc_pidinfo(
                std::process::id() as i32,
                PROC_PIDTASKINFO,
                0,
                (&mut info as *mut ProcTaskInfo).cast(),
                buf_size,
            )
        };
        if ret != buf_size {
            return 0.0;
        }
        (info.pti_resident_size as f64) / (1024.0 * 1024.0)
    }

    pub fn read_available_mb() -> Option<f64> {
        unsafe {
            let host = mach_host_self();
            let mut page_size: usize = 0;
            if host_page_size(host, &mut page_size) != 0 || page_size == 0 {
                mach_port_deallocate(mach_task_self(), host);
                return None;
            }

            let mut vm = VmStatistics64::default();
            let mut count = (size_of::<VmStatistics64>() / size_of::<u32>()) as u32;
            let kr = host_statistics64(
                host,
                HOST_VM_INFO64,
                (&mut vm as *mut VmStatistics64).cast(),
                &mut count,
            );
            mach_port_deallocate(mach_task_self(), host);
            if kr != 0 {
                return None;
            }

            // On macOS, vm_statistics64.free_count already includes speculative_count.
            let avail_pages = (vm.free_count as u64).saturating_add(vm.inactive_count as u64);
            let avail_bytes = avail_pages.saturating_mul(page_size as u64);
            Some(avail_bytes as f64 / (1024.0 * 1024.0))
        }
    }
}

/// Reads the current process resident memory in megabytes using native macOS `proc_pidinfo`
/// (zero subprocess spawns on macOS).
pub fn read_app_rss_mb() -> f64 {
    #[cfg(target_os = "macos")]
    {
        macos::read_app_rss_mb()
    }
    #[cfg(not(target_os = "macos"))]
    {
        use std::process::Command;
        let my_pid = std::process::id();
        let Ok(out) = Command::new("ps")
            .args(["-axo", "pid=,ppid=,rss="])
            .output()
        else {
            return 0.0;
        };
        if !out.status.success() {
            return 0.0;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut total_kb: u64 = 0;
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            let Some(pid) = parts.next().and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            let Some(ppid) = parts.next().and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            let Some(rss_kb) = parts.next().and_then(|s| s.parse::<u64>().ok()) else {
                continue;
            };
            if pid == my_pid || ppid == my_pid {
                total_kb = total_kb.saturating_add(rss_kb);
            }
        }
        (total_kb as f64) / 1024.0
    }
}

/// Reads available (free + inactive) macOS RAM in MB directly via Mach `host_statistics64`
/// (zero subprocess spawns).
pub fn read_macos_available_mb() -> Option<f64> {
    #[cfg(target_os = "macos")]
    {
        macos::read_available_mb()
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nonzero_process_rss() {
        let rss = read_app_rss_mb();
        assert!(rss > 0.0, "expected positive RSS MB, got {rss}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn reads_nonzero_macos_available_memory() {
        let avail = read_macos_available_mb();
        assert!(
            avail.is_some_and(|mb| mb > 0.0),
            "expected positive available MB on macOS, got {avail:?}"
        );
    }
}
