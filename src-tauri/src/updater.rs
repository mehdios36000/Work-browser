use serde::Serialize;
use std::process::Command;

const RELEASES_API_URL: &str =
    "https://api.github.com/repos/mehdios36000/Work-browser/releases/latest";

#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let base = clean.split(['-', '+']).next()?;
    let mut parts = base.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

pub fn check_latest_release() -> Result<UpdateCheckResult, String> {
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    let output = Command::new("/usr/bin/curl")
        .args([
            "-fsSL",
            "--max-time",
            "6",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: Work-Browser",
            RELEASES_API_URL,
        ])
        .output()
        .map_err(|e| format!("Failed to launch curl: {e}"))?;

    if !output.status.success() {
        return Err("Could not reach GitHub Releases. Check your connection.".to_string());
    }

    let body = String::from_utf8_lossy(&output.stdout);
    let parsed: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("Invalid GitHub response: {e}"))?;

    let tag = parsed
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or(&current_version)
        .trim_start_matches(['v', 'V'])
        .to_string();
    let release_url = parsed
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://github.com/mehdios36000/Work-browser/releases/latest")
        .to_string();

    Ok(UpdateCheckResult {
        update_available: is_newer_version(&current_version, &tag),
        current_version,
        latest_version: tag,
        release_url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions() {
        assert!(is_newer_version("0.1.1", "0.1.2"));
        assert!(is_newer_version("0.1.1", "v0.2.0"));
        assert!(is_newer_version("0.9.9", "1.0.0"));
        assert!(!is_newer_version("0.1.1", "0.1.1"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
        assert!(!is_newer_version("0.1.1", "not-a-version"));
    }
}
