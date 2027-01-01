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

#[derive(Debug, Clone, Serialize, Default)]
pub struct ProcessMetrics {
    pub pid: i32,
    pub phys_footprint_mb: f64,
    pub rss_mb: f64,
    pub wired_mb: f64,
    pub threads: i32,
    pub cpu_time_secs: f64,
    pub pageins: u64,
    pub disk_read_mb: f64,
    pub disk_write_mb: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemMemoryBreakdown {
    pub total_ram_mb: f64,
    pub available_mb: f64,
    pub active_mb: f64,
    pub wired_mb: f64,
    pub compressed_mb: f64,
    pub pageouts: u64,
    pub swapins: u64,
    pub swapouts: u64,
    pub pressure_level: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TabNerdStat {
    pub id: String,
    pub title: String,
    pub url: String,
    pub host: String,
    pub workspace_id: String,
    pub workspace_name: String,
    pub status: String,
    pub is_active: bool,
    pub is_split: bool,
    pub pinned: bool,
    pub keep_awake: bool,
    pub playing_audio: bool,
    pub muted: bool,
    pub private: bool,
    pub reader_mode: bool,
    pub yt_lite_mode: bool,
    pub zoom: f64,
    pub idle_secs: u64,
    pub interaction_state_kb: f64,
    pub web_pid: Option<i32>,
    pub shared_pid: bool,
    pub process: Option<ProcessMetrics>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpecialWebviewStat {
    pub label: String,
    pub kind: String,
    pub status: String,
    pub detail: String,
    pub pid: Option<i32>,
    pub process: Option<ProcessMetrics>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceNerdStat {
    pub id: String,
    pub name: String,
    pub isolated_profile: bool,
    pub total_tabs: usize,
    pub awake_tabs: usize,
    pub sleeping_tabs: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct CacheStats {
    pub interaction_state_count: usize,
    pub interaction_state_kb: f64,
    pub history_entries: usize,
    pub history_max: usize,
    pub history_disk_kb: f64,
    pub bookmarks_count: usize,
    pub bookmarks_max: usize,
    pub bookmarks_disk_kb: f64,
    pub sponsorblock_videos: usize,
    pub sponsorblock_segments: usize,
    pub userscripts_count: usize,
    pub userscripts_kb: f64,
    pub closed_tabs_count: usize,
    pub domain_zooms_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionCounters {
    pub total_slept_count: u64,
    pub blocked_popups_count: u64,
    pub stripped_trackers_count: u64,
    pub low_ram_active: bool,
    pub low_ram_threshold_mb: u64,
    pub max_awake_tabs: usize,
    pub idle_sleep_minutes: u64,
    pub window_focused: bool,
    pub adblock_enabled: bool,
    pub youtube_adblock_enabled: bool,
    pub sponsorblock_enabled: bool,
    pub video_memory_saver: bool,
    pub video_max_quality: String,
    pub video_block_60fps: bool,
    pub background_tabs_open_sleeping: bool,
    pub sleep_on_startup: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct OptimizationTip {
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub action_id: Option<String>,
    pub action_label: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NerdStatsReport {
    pub timestamp_ms: u64,
    pub uptime_secs: u64,
    pub app_version: String,
    pub host_process: ProcessMetrics,
    pub total_browser_footprint_mb: f64,
    pub total_browser_rss_mb: f64,
    pub unique_web_process_count: usize,
    pub system_memory: Option<SystemMemoryBreakdown>,
    pub tabs: Vec<TabNerdStat>,
    pub special_webviews: Vec<SpecialWebviewStat>,
    pub workspaces: Vec<WorkspaceNerdStat>,
    pub caches: CacheStats,
    pub session: SessionCounters,
    pub recommendations: Vec<OptimizationTip>,
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{ProcessMetrics, SystemMemoryBreakdown};
    use std::ffi::{c_char, c_void, CString};
    use std::mem::size_of;

    const HOST_VM_INFO64: i32 = 4;
    const PROC_PIDTASKINFO: i32 = 4;
    const RUSAGE_INFO_V2: i32 = 2;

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

    #[repr(C)]
    #[derive(Default)]
    struct RusageInfoV2 {
        ri_uuid: [u8; 16],
        ri_user_time: u64,
        ri_system_time: u64,
        ri_pkg_idle_wkups: u64,
        ri_interrupt_wkups: u64,
        ri_pageins: u64,
        ri_wired_size: u64,
        ri_resident_size: u64,
        ri_phys_footprint: u64,
        ri_proc_start_abstime: u64,
        ri_proc_exit_abstime: u64,
        ri_child_user_time: u64,
        ri_child_system_time: u64,
        ri_child_pkg_idle_wkups: u64,
        ri_child_interrupt_wkups: u64,
        ri_child_pageins: u64,
        ri_child_elapsed_abstime: u64,
        ri_diskio_bytesread: u64,
        ri_diskio_byteswritten: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct MachTimebaseInfo {
        numer: u32,
        denom: u32,
    }

    extern "C" {
        fn mach_host_self() -> u32;
        fn mach_task_self() -> u32;
        fn mach_port_deallocate(task: u32, name: u32) -> i32;
        fn mach_timebase_info(info: *mut MachTimebaseInfo) -> i32;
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
            buffer: *mut c_void,
            buffersize: i32,
        ) -> i32;
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut c_void) -> i32;
        fn sysctlbyname(
            name: *const c_char,
            oldp: *mut c_void,
            oldlenp: *mut usize,
            newp: *mut c_void,
            newlen: usize,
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

    pub fn read_process_metrics(pid: i32) -> Option<ProcessMetrics> {
        if pid <= 0 {
            return None;
        }
        let mut ri = RusageInfoV2::default();
        let rusage_ret = unsafe {
            proc_pid_rusage(
                pid,
                RUSAGE_INFO_V2,
                (&mut ri as *mut RusageInfoV2).cast(),
            )
        };

        let mut info = ProcTaskInfo::default();
        let buf_size = size_of::<ProcTaskInfo>() as i32;
        let task_ret = unsafe {
            proc_pidinfo(
                pid,
                PROC_PIDTASKINFO,
                0,
                (&mut info as *mut ProcTaskInfo).cast(),
                buf_size,
            )
        };
        let has_rusage = rusage_ret == 0;
        let has_task = task_ret == buf_size;
        if !has_rusage && !has_task {
            return None;
        }

        let mut tb = MachTimebaseInfo { numer: 1, denom: 1 };
        unsafe {
            let _ = mach_timebase_info(&mut tb);
        }
        let ns_scale = if tb.denom > 0 {
            (tb.numer as f64) / (tb.denom as f64)
        } else {
            1.0
        };

        let mb = 1024.0 * 1024.0;
        let rss_bytes = if has_task {
            info.pti_resident_size
        } else {
            ri.ri_resident_size
        };
        let footprint_bytes = if has_rusage && ri.ri_phys_footprint > 0 {
            ri.ri_phys_footprint
        } else {
            rss_bytes
        };
        let cpu_ticks = if has_rusage {
            ri.ri_user_time.saturating_add(ri.ri_system_time)
        } else {
            info.pti_total_user.saturating_add(info.pti_total_system)
        };
        let cpu_time_secs = (cpu_ticks as f64 * ns_scale) / 1_000_000_000.0;

        Some(ProcessMetrics {
            pid,
            phys_footprint_mb: footprint_bytes as f64 / mb,
            rss_mb: rss_bytes as f64 / mb,
            wired_mb: if has_rusage {
                ri.ri_wired_size as f64 / mb
            } else {
                0.0
            },
            threads: if has_task { info.pti_threadnum } else { 0 },
            cpu_time_secs,
            pageins: if has_rusage {
                ri.ri_pageins
            } else {
                info.pti_pageins.max(0) as u64
            },
            disk_read_mb: if has_rusage {
                ri.ri_diskio_bytesread as f64 / mb
            } else {
                0.0
            },
            disk_write_mb: if has_rusage {
                ri.ri_diskio_byteswritten as f64 / mb
            } else {
                0.0
            },
        })
    }

    #[allow(dead_code)]
    pub fn read_available_mb() -> Option<f64> {
        read_system_memory_breakdown().map(|b| b.available_mb)
    }

    pub fn read_system_memory_breakdown() -> Option<SystemMemoryBreakdown> {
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

            let mut total_bytes: u64 = 0;
            let mut len = size_of::<u64>();
            if let Ok(key) = CString::new("hw.memsize") {
                let _ = sysctlbyname(
                    key.as_ptr(),
                    (&mut total_bytes as *mut u64).cast(),
                    &mut len,
                    std::ptr::null_mut(),
                    0,
                );
            }

            let page_mb = |pages: u64| -> f64 {
                pages.saturating_mul(page_size as u64) as f64 / (1024.0 * 1024.0)
            };

            let mut pressure_level: u32 = 0;
            let mut p_len = size_of::<u32>();
            let pressure_opt = CString::new("kern.memorystatus_vm_pressure_level")
                .ok()
                .and_then(|key| {
                    let rc = sysctlbyname(
                        key.as_ptr(),
                        (&mut pressure_level as *mut u32).cast(),
                        &mut p_len,
                        std::ptr::null_mut(),
                        0,
                    );
                    if rc == 0 && pressure_level > 0 {
                        Some(pressure_level)
                    } else {
                        None
                    }
                });

            // On macOS, vm_statistics64.free_count already includes speculative_count.
            let avail_pages = (vm.free_count as u64).saturating_add(vm.inactive_count as u64);
            Some(SystemMemoryBreakdown {
                total_ram_mb: total_bytes as f64 / (1024.0 * 1024.0),
                available_mb: page_mb(avail_pages),
                active_mb: page_mb(vm.active_count as u64),
                wired_mb: page_mb(vm.wire_count as u64),
                compressed_mb: page_mb(vm.compressor_page_count as u64),
                pageouts: vm.pageouts,
                swapins: vm.swapins,
                swapouts: vm.swapouts,
                pressure_level: pressure_opt,
            })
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
#[allow(dead_code)]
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

/// Reads native process metrics (physical footprint, RSS, wired, threads, CPU time, pageins, I/O)
/// for any PID via macOS `proc_pid_rusage` + `proc_pidinfo` (zero subprocess spawns).
pub fn read_process_metrics(pid: i32) -> Option<ProcessMetrics> {
    #[cfg(target_os = "macos")]
    {
        macos::read_process_metrics(pid)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = pid;
        None
    }
}

/// Reads detailed macOS system memory breakdown via `sysctlbyname("hw.memsize")` + `host_statistics64`.
pub fn read_system_memory_breakdown() -> Option<SystemMemoryBreakdown> {
    #[cfg(target_os = "macos")]
    {
        macos::read_system_memory_breakdown()
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// Computes effective free RAM after penalizing excessive macOS compressed memory
/// (> 15% of total RAM), so auto-sleep kicks in before swap thrashing.
pub fn effective_free_mb(b: &SystemMemoryBreakdown) -> f64 {
    let threshold = b.total_ram_mb * 0.15;
    let penalty = (b.compressed_mb - threshold).max(0.0);
    (b.available_mb - penalty).max(0.0)
}

/// Returns true when macOS reports Warn/Critical kernel memory pressure (level >= 2)
/// or effective free RAM falls below `low_ram_threshold_mb`.
pub fn is_under_memory_pressure(b: &SystemMemoryBreakdown, low_ram_threshold_mb: u64) -> bool {
    if b.pressure_level.is_some_and(|lvl| lvl >= 2) {
        return true;
    }
    low_ram_threshold_mb > 0 && effective_free_mb(b) < low_ram_threshold_mb as f64
}

/// Generates actionable optimization tips based on live tab, process, cache, and settings state.
pub fn build_recommendations(
    report_tabs: &[TabNerdStat],
    system: Option<&SystemMemoryBreakdown>,
    bitwarden_awake_closed: bool,
    bitwarden_mb: f64,
    caches: &CacheStats,
    session: &SessionCounters,
) -> Vec<OptimizationTip> {
    let mut tips = Vec::new();

    if session.low_ram_active {
        tips.push(OptimizationTip {
            severity: "high".to_string(),
            title: "Low Mac RAM pressure active".to_string(),
            detail: format!(
                "Available memory is below your {} MB threshold. Sleep idle tabs to reclaim WebContent RAM immediately.",
                session.low_ram_threshold_mb
            ),
            action_id: Some("sleep-idle".to_string()),
            action_label: Some("Sleep Idle Tabs".to_string()),
        });
    }

    for tab in report_tabs {
        if tab.status != "awake" {
            continue;
        }
        let fp = tab.process.as_ref().map(|p| p.phys_footprint_mb).unwrap_or(0.0);
        if fp > 250.0 {
            let label = if tab.title.is_empty() { &tab.host } else { &tab.title };
            if tab.is_active {
                tips.push(OptimizationTip {
                    severity: "medium".to_string(),
                    title: format!("Active tab using {:.0} MB", fp),
                    detail: format!(
                        "{label} is your heaviest awake WebContent process. Close unused tabs or enable Lite mode where available."
                    ),
                    action_id: None,
                    action_label: None,
                });
            } else {
                tips.push(OptimizationTip {
                    severity: "high".to_string(),
                    title: format!("Background tab using {:.0} MB", fp),
                    detail: format!(
                        "{label} is awake in the background{}. Sleeping it frees its WebContent process immediately.",
                        if tab.shared_pid { " (shares a WebContent process)" } else { "" }
                    ),
                    action_id: Some(format!("sleep-tab:{}", tab.id)),
                    action_label: Some("Sleep Tab".to_string()),
                });
            }
        }
    }

    if bitwarden_awake_closed {
        tips.push(OptimizationTip {
            severity: "medium".to_string(),
            title: format!("Bitwarden Vault awake while hidden ({:.0} MB)", bitwarden_mb),
            detail: "The side-by-side Bitwarden WebView stays resident for instant access. Unload it to reclaim RAM until next use.".to_string(),
            action_id: Some("sleep-bitwarden".to_string()),
            action_label: Some("Sleep Vault".to_string()),
        });
    }

    if !session.video_memory_saver || session.video_max_quality == "auto" || !session.video_block_60fps {
        let mut missing = Vec::new();
        if !session.video_memory_saver {
            missing.push("Video Memory Saver is off");
        }
        if session.video_max_quality == "auto" {
            missing.push("video quality is uncapped (auto)");
        }
        if !session.video_block_60fps {
            missing.push("60fps video is allowed");
        }
        tips.push(OptimizationTip {
            severity: "medium".to_string(),
            title: "Video decoding can use less RAM".to_string(),
            detail: format!(
                "{}. Tightening these settings cuts GPU frame buffer and MSE memory.",
                missing.join(", ")
            ),
            action_id: Some("open-settings".to_string()),
            action_label: Some("Open Settings".to_string()),
        });
    }

    let yt_non_lite: Vec<&TabNerdStat> = report_tabs
        .iter()
        .filter(|t| {
            t.status == "awake"
                && !t.yt_lite_mode
                && (t.host.contains("youtube.com") || t.host.contains("youtu.be"))
        })
        .collect();
    if !yt_non_lite.is_empty() {
        tips.push(OptimizationTip {
            severity: "info".to_string(),
            title: format!(
                "{} YouTube {} without Lite mode",
                yt_non_lite.len(),
                if yt_non_lite.len() == 1 { "tab" } else { "tabs" }
            ),
            detail: "Press ⌘⇧Y on a YouTube tab to switch to Lite YouTube mode (strips chat, comments & thumbnails).".to_string(),
            action_id: None,
            action_label: None,
        });
    }

    let is_8gb_class = system.is_some_and(|s| s.total_ram_mb > 0.0 && s.total_ram_mb <= 9000.0);
    if session.max_awake_tabs > 4 || session.idle_sleep_minutes == 0 {
        let mut notes = Vec::new();
        if session.max_awake_tabs > 4 {
            notes.push(format!(
                "max awake tabs is {}{}",
                session.max_awake_tabs,
                if is_8gb_class { " (high for an 8 GB Mac)" } else { "" }
            ));
        }
        if session.idle_sleep_minutes == 0 {
            notes.push("idle tab sleeping is disabled".to_string());
        }
        tips.push(OptimizationTip {
            severity: if is_8gb_class { "high" } else { "medium" }.to_string(),
            title: "Tab sleep policy is permissive".to_string(),
            detail: format!("Currently {}. Lowering these keeps RSS lean.", notes.join(" and ")),
            action_id: Some("open-settings".to_string()),
            action_label: Some("Open Settings".to_string()),
        });
    }

    if session.low_ram_threshold_mb == 0 {
        tips.push(OptimizationTip {
            severity: "medium".to_string(),
            title: "Low-RAM auto-sleep is disabled".to_string(),
            detail: "Set a threshold (e.g. 1024 MB) in Settings so Work Browser sheds idle WebContent processes automatically under memory pressure.".to_string(),
            action_id: Some("open-settings".to_string()),
            action_label: Some("Open Settings".to_string()),
        });
    }

    if !session.background_tabs_open_sleeping || !session.sleep_on_startup {
        let mut notes = Vec::new();
        if !session.background_tabs_open_sleeping {
            notes.push("background tabs open awake");
        }
        if !session.sleep_on_startup {
            notes.push("all tabs wake on startup");
        }
        tips.push(OptimizationTip {
            severity: "info".to_string(),
            title: "Startup / background tab wake settings".to_string(),
            detail: format!(
                "Currently {}. Enabling sleep-on-startup and background-tabs-sleeping keeps memory minimal.",
                notes.join(" and ")
            ),
            action_id: Some("open-settings".to_string()),
            action_label: Some("Open Settings".to_string()),
        });
    }

    if caches.interaction_state_kb >= 1024.0 {
        tips.push(OptimizationTip {
            severity: "info".to_string(),
            title: format!(
                "Interaction state cache is {:.1} MB",
                caches.interaction_state_kb / 1024.0
            ),
            detail: format!(
                "{} saved WebKit back/forward/scroll snapshots in RAM. Clear sleeping snapshots to free memory.",
                caches.interaction_state_count
            ),
            action_id: Some("clear-snapshots".to_string()),
            action_label: Some("Clear Snapshots".to_string()),
        });
    }

    if tips.is_empty() {
        tips.push(OptimizationTip {
            severity: "info".to_string(),
            title: "Looking lean!".to_string(),
            detail: "No heavy background tabs, idle caches, or overly permissive memory settings detected.".to_string(),
            action_id: None,
            action_label: None,
        });
    }

    tips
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

    #[cfg(target_os = "macos")]
    #[test]
    fn reads_own_process_metrics() {
        let pid = std::process::id() as i32;
        let m = read_process_metrics(pid).expect("expected own process metrics");
        assert_eq!(m.pid, pid);
        assert!(m.phys_footprint_mb > 0.0, "expected positive footprint, got {}", m.phys_footprint_mb);
        assert!(m.rss_mb > 0.0, "expected positive RSS, got {}", m.rss_mb);
        assert!(m.threads > 0, "expected positive threads, got {}", m.threads);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn reads_system_memory_breakdown() {
        let b = read_system_memory_breakdown().expect("expected system memory breakdown");
        assert!(b.total_ram_mb > 0.0, "expected positive total RAM, got {}", b.total_ram_mb);
        assert!(b.available_mb > 0.0, "expected positive available RAM, got {}", b.available_mb);
    }

    #[test]
    fn detects_memory_pressure_with_compressed_ram_or_kern_level() {
        let compressed_heavy = SystemMemoryBreakdown {
            total_ram_mb: 8192.0,
            available_mb: 2100.0,
            active_mb: 2000.0,
            wired_mb: 1700.0,
            compressed_mb: 2400.0,
            pageouts: 0,
            swapins: 0,
            swapouts: 0,
            pressure_level: Some(1),
        };
        // 15% of 8192 = 1228.8 -> penalty = 1171.2 -> effective = 928.8 < 1024
        assert!(effective_free_mb(&compressed_heavy) < 1024.0);
        assert!(is_under_memory_pressure(&compressed_heavy, 1024));

        let kern_warn = SystemMemoryBreakdown {
            total_ram_mb: 16384.0,
            available_mb: 6000.0,
            active_mb: 4000.0,
            wired_mb: 2000.0,
            compressed_mb: 200.0,
            pageouts: 0,
            swapins: 0,
            swapouts: 0,
            pressure_level: Some(2),
        };
        assert!(is_under_memory_pressure(&kern_warn, 1024));

        let healthy = SystemMemoryBreakdown {
            pressure_level: Some(1),
            ..kern_warn
        };
        assert!(!is_under_memory_pressure(&healthy, 1024));
    }

    #[test]
    fn builds_optimization_recommendations() {
        let lean_session = SessionCounters {
            total_slept_count: 5,
            blocked_popups_count: 2,
            stripped_trackers_count: 3,
            low_ram_active: false,
            low_ram_threshold_mb: 1024,
            max_awake_tabs: 3,
            idle_sleep_minutes: 5,
            window_focused: true,
            adblock_enabled: true,
            youtube_adblock_enabled: true,
            sponsorblock_enabled: true,
            video_memory_saver: true,
            video_max_quality: "1080p".to_string(),
            video_block_60fps: true,
            background_tabs_open_sleeping: true,
            sleep_on_startup: true,
        };
        let lean_caches = CacheStats {
            interaction_state_count: 1,
            interaction_state_kb: 120.0,
            history_entries: 10,
            history_max: 1500,
            history_disk_kb: 4.0,
            bookmarks_count: 5,
            bookmarks_max: 2500,
            bookmarks_disk_kb: 2.0,
            sponsorblock_videos: 1,
            sponsorblock_segments: 2,
            userscripts_count: 0,
            userscripts_kb: 0.0,
            closed_tabs_count: 0,
            domain_zooms_count: 0,
        };
        let lean_tips = build_recommendations(&[], None, false, 0.0, &lean_caches, &lean_session);
        assert_eq!(lean_tips.len(), 1);
        assert_eq!(lean_tips[0].title, "Looking lean!");

        let heavy_tab = TabNerdStat {
            id: "tab-9".to_string(),
            title: "Heavy App".to_string(),
            url: "https://example.com".to_string(),
            host: "example.com".to_string(),
            workspace_id: "ws-1".to_string(),
            workspace_name: "Work".to_string(),
            status: "awake".to_string(),
            is_active: false,
            is_split: false,
            pinned: false,
            keep_awake: false,
            playing_audio: false,
            muted: false,
            private: false,
            reader_mode: false,
            yt_lite_mode: false,
            zoom: 1.0,
            idle_secs: 90,
            interaction_state_kb: 0.0,
            web_pid: Some(1234),
            shared_pid: false,
            process: Some(ProcessMetrics {
                pid: 1234,
                phys_footprint_mb: 340.0,
                rss_mb: 310.0,
                ..Default::default()
            }),
        };
        let mut noisy_session = lean_session;
        noisy_session.low_ram_threshold_mb = 0;
        let mut big_caches = lean_caches;
        big_caches.interaction_state_kb = 2048.0;
        let tips = build_recommendations(
            &[heavy_tab],
            None,
            true,
            180.0,
            &big_caches,
            &noisy_session,
        );
        assert!(tips.iter().any(|t| t.action_id.as_deref() == Some("sleep-tab:tab-9")));
        assert!(tips.iter().any(|t| t.action_id.as_deref() == Some("sleep-bitwarden")));
        assert!(tips.iter().any(|t| t.action_id.as_deref() == Some("clear-snapshots")));
        assert!(tips.iter().any(|t| t.action_id.as_deref() == Some("open-settings")));
    }
}
