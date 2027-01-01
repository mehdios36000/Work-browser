use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::process::Command;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SponsorSegment {
    pub start: f64,
    pub end: f64,
    pub category: String,
}

#[derive(Default)]
struct CacheInner {
    segments: HashMap<String, Vec<SponsorSegment>>,
    in_flight: HashSet<String>,
}

#[derive(Clone, Default)]
pub struct SponsorBlockCache {
    inner: Arc<Mutex<CacheInner>>,
}

impl SponsorBlockCache {
    pub fn stats(&self) -> (usize, usize) {
        let g = crate::sync_util::lock_or_recover(&self.inner);
        let segs: usize = g.segments.values().map(|v| v.len()).sum();
        (g.segments.len(), segs)
    }
}

#[derive(Debug, Deserialize)]
struct RawHashEntry {
    #[serde(rename = "videoID")]
    video_id: String,
    #[serde(default)]
    segments: Vec<RawSegment>,
}

#[derive(Debug, Deserialize)]
struct RawSegment {
    segment: [f64; 2],
    category: String,
}

/// Extracts an 11-character YouTube video ID from standard watch, youtu.be, embed, shorts, or nocookie URLs.
pub fn extract_youtube_video_id(raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url).ok()?;
    let host = parsed.host_str()?.to_lowercase();
    let is_yt = host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host == "youtube-nocookie.com"
        || host.ends_with(".youtube-nocookie.com")
        || host == "youtu.be"
        || host.ends_with(".youtu.be");
    if !is_yt {
        return None;
    }

    let candidate = if host == "youtu.be" || host.ends_with(".youtu.be") {
        parsed.path_segments()?.next()?.to_string()
    } else if parsed.path() == "/watch" {
        parsed
            .query_pairs()
            .find(|(k, _)| k == "v")
            .map(|(_, v)| v.to_string())?
    } else if let Some(rest) = parsed.path().strip_prefix("/embed/") {
        rest.split('/').next()?.to_string()
    } else if let Some(rest) = parsed.path().strip_prefix("/shorts/") {
        rest.split('/').next()?.to_string()
    } else {
        return None;
    };

    if candidate.len() == 11
        && candidate
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        Some(candidate)
    } else {
        None
    }
}

/// Returns true if `raw_url` is a YouTube `/embed/` URL (either `youtube.com` or `youtube-nocookie.com`).
pub fn is_youtube_embed_url(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url) else {
        return false;
    };
    let Some(host) = parsed.host_str().map(|h| h.to_lowercase()) else {
        return false;
    };
    let is_yt = host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host == "youtube-nocookie.com"
        || host.ends_with(".youtube-nocookie.com");
    is_yt && parsed.path().starts_with("/embed/")
}



/// Pure-Rust SHA-256 returning lowercase hex digest (zero external crates).
pub fn sha256_hex(input: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (input.len() as u64) * 8;
    let mut data = input.to_vec();
    data.push(0x80);
    while (data.len() % 64) != 56 {
        data.push(0);
    }
    data.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in data.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

pub fn parse_sponsorblock_response(raw_json: &str, video_id: &str) -> Vec<SponsorSegment> {
    let Ok(entries) = serde_json::from_str::<Vec<RawHashEntry>>(raw_json) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries {
        if entry.video_id == video_id {
            for seg in entry.segments {
                if seg.segment[1] > seg.segment[0] + 0.5 {
                    out.push(SponsorSegment {
                        start: seg.segment[0],
                        end: seg.segment[1],
                        category: seg.category,
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| {
        a.start
            .partial_cmp(&b.start)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

fn fetch_segments_blocking(video_id: &str) -> Vec<SponsorSegment> {
    let prefix = &sha256_hex(video_id.as_bytes())[..4];
    let url = format!(
        "https://sponsor.ajay.app/api/skipSegments/{prefix}?categories=%5B%22sponsor%22%2C%22selfpromo%22%2C%22interaction%22%2C%22intro%22%2C%22outro%22%5D"
    );

    let output = Command::new("/usr/bin/curl")
        .args(["-fsSL", "--max-time", "4", &url])
        .output();

    let Ok(out) = output else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let body = String::from_utf8_lossy(&out.stdout);
    parse_sponsorblock_response(&body, video_id)
}

fn push_segments_js(app: &AppHandle, tab_id: &str, video_id: &str, segments: &[SponsorSegment]) {
    let Some(wv) = app.get_webview(tab_id) else {
        return;
    };
    let vid_json = serde_json::to_string(video_id).unwrap_or_else(|_| "\"\"".to_string());
    let seg_json = serde_json::to_string(segments).unwrap_or_else(|_| "[]".to_string());
    let js = format!(
        "window.__wbSetSponsorSegments && window.__wbSetSponsorSegments({vid_json}, {seg_json});"
    );
    let _ = wv.eval(&js);
}

/// Fetches (with privacy-preserving hash prefix & in-memory cache) and pushes SponsorBlock
/// segments into a YouTube tab without being affected by YouTube CSP/CORS.
pub fn sync_tab_sponsorblock(app: &AppHandle, tab_id: &str, url: &str) {
    let enabled = {
        let state = app.state::<crate::tabs::BrowserState>();
        let g = crate::sync_util::lock_or_recover(&state.inner);
        g.settings.sponsorblock_enabled
    };
    if !enabled {
        return;
    }

    let Some(video_id) = extract_youtube_video_id(url) else {
        return;
    };

    let cache = app.state::<SponsorBlockCache>().inner().clone();

    let cached_hit = {
        let mut g = crate::sync_util::lock_or_recover(&cache.inner);
        if let Some(segs) = g.segments.get(&video_id) {
            Some(segs.clone())
        } else if g.in_flight.contains(&video_id) {
            return;
        } else {
            g.in_flight.insert(video_id.clone());
            None
        }
    };

    if let Some(segs) = cached_hit {
        push_segments_js(app, tab_id, &video_id, &segs);
        return;
    }

    let app_bg = app.clone();
    let tab_id_bg = tab_id.to_string();
    let vid_bg = video_id.clone();

    std::thread::spawn(move || {
        let segs = fetch_segments_blocking(&vid_bg);
        {
            let mut g = crate::sync_util::lock_or_recover(&cache.inner);
            g.in_flight.remove(&vid_bg);
            if g.segments.len() > 200 {
                g.segments.clear();
            }
            g.segments.insert(vid_bg.clone(), segs.clone());
        }
        let app_main = app_bg.clone();
        let _ = app_bg.run_on_main_thread(move || {
            push_segments_js(&app_main, &tab_id_bg, &vid_bg, &segs);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_abc_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn extracts_youtube_video_ids() {
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s"),
            Some("dQw4w9WgXcQ".to_string())
        );
        assert_eq!(
            extract_youtube_video_id("https://youtu.be/dQw4w9WgXcQ?si=abc"),
            Some("dQw4w9WgXcQ".to_string())
        );
        assert_eq!(
            extract_youtube_video_id("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?autoplay=1"),
            Some("dQw4w9WgXcQ".to_string())
        );
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/shorts/dQw4w9WgXcQ"),
            Some("dQw4w9WgXcQ".to_string())
        );
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/"),
            None
        );
        assert_eq!(
            extract_youtube_video_id("https://www.chess.com/play"),
            None
        );
    }

    #[test]
    fn detects_youtube_embed_urls() {
        assert!(is_youtube_embed_url("https://www.youtube.com/embed/dQw4w9WgXcQ?autoplay=1"));
        assert!(is_youtube_embed_url("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ"));
        assert!(!is_youtube_embed_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
    }

    #[test]
    fn parses_sponsorblock_hash_prefix_response() {
        let sample = r#"[
            {"videoID":"other123456","segments":[{"segment":[1.0,10.0],"category":"sponsor"}]},
            {"videoID":"dQw4w9WgXcQ","segments":[
                {"segment":[45.5,78.2],"category":"sponsor"},
                {"segment":[0.0,8.5],"category":"intro"}
            ]}
        ]"#;
        let segs = parse_sponsorblock_response(sample, "dQw4w9WgXcQ");
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].category, "intro");
        assert_eq!(segs[1].category, "sponsor");
        assert!((segs[1].end - 78.2).abs() < 0.001);
    }
}
