use serde::Serialize;
use std::process::Command;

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

/// Reads the current process (and any direct children) RSS in megabytes via `ps`.
/// Fast, zero extra crate dependencies, and runs only every few seconds on a background thread.
pub fn read_app_rss_mb() -> f64 {
    let my_pid = std::process::id();
    let output = Command::new("ps")
        .args(["-axo", "pid=,ppid=,rss="])
        .output();

    let Ok(out) = output else {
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

/// Reads available (free + inactive + speculative) macOS RAM in MB using `vm_stat`.
pub fn read_macos_available_mb() -> Option<f64> {
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("vm_stat").output().ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut page_size: u64 = 16384; // Apple Silicon default 16KB pages
        let mut free_pages: u64 = 0;
        let mut inactive_pages: u64 = 0;
        let mut speculative_pages: u64 = 0;

        for line in text.lines() {
            if line.contains("page size of") {
                if let Some(num) = line
                    .split("page size of")
                    .nth(1)
                    .and_then(|s| s.split_whitespace().next())
                    .and_then(|s| s.parse::<u64>().ok())
                {
                    page_size = num;
                }
            } else if let Some(rest) = line.strip_prefix("Pages free:") {
                free_pages = parse_vm_stat_num(rest);
            } else if let Some(rest) = line.strip_prefix("Pages inactive:") {
                inactive_pages = parse_vm_stat_num(rest);
            } else if let Some(rest) = line.strip_prefix("Pages speculative:") {
                speculative_pages = parse_vm_stat_num(rest);
            }
        }

        let avail_bytes = (free_pages + inactive_pages + speculative_pages) * page_size;
        Some(avail_bytes as f64 / (1024.0 * 1024.0))
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

#[cfg(target_os = "macos")]
fn parse_vm_stat_num(s: &str) -> u64 {
    s.trim().trim_end_matches('.').parse::<u64>().unwrap_or(0)
}
