# Changelog

All notable changes to Work Browser are documented in this file.

## [0.5.3] - 2027-01-01

### Added
- **Stats for Nerds (`⌘⌥S`)**: Added a live memory & performance inspector accessible via `⌘⌥S`, **View → Stats for Nerds**, clicking the RAM pill, or the Command Palette (`⌘K`). Uses zero-subprocess native macOS telemetry (`proc_pid_rusage`, `proc_pidinfo`, `mach_timebase_info`, `sysctlbyname`, and `host_statistics64`) to show browser physical footprint, RSS, system RAM/swap/compressed breakdown, macOS memory pressure (`Normal` / `Warn` / `Critical`), per-tab WebContent PIDs (with shared-process badges and inline heat bars), special WebViews, cache/storage sizes, workspace counts, active performance settings, actionable optimization tips, one-click actions (Go/Sleep/Close, Sleep Vault, Clear Sleeping Snapshots, Trim Cache), and **Copy JSON** export.
- **Detached Stats for Nerds Window**: Added an **Open in Window ↗** pop-out button so Stats for Nerds runs in its own native window (`stats.html` with a lean 7.5 KB `src/stats.css`) without obstructing active pages. `⌘W` closes the focused Stats window instead of a browser tab, and `⌘⌥S` focuses or closes it when open.

### Performance & Memory
- **Universal Streaming Buffer Cap & Back-Buffer Eviction**: Tracks `MediaSource` / `ManagedMediaSource` `SourceBuffer` instances in `video_memory_saver_js` to evict already-watched video segments more than 15s behind `currentTime` (keeping 15s of instant rewind), and caps `Hls.DefaultConfig` to `maxBufferLength: 30s`, `backBufferLength: 15s`, and `maxBufferSize: 30 MB` to prevent streaming tabs from climbing steadily past 300+ MB without hurting normal playback.
- **Universal Streaming Video Saver & WebKit Cache Trim**: Downgrades `preload="auto"` to `preload="metadata"` on paused `<video>` elements across all sites, pauses muted videos when hidden, and adds a **Trim Cache** action (`WKWebsiteDataTypeMemoryCache` flush with non-null completion block) that clears in-memory image/script caches without touching cookies or logins (also triggered automatically under memory pressure).
- **Real macOS Memory Pressure Auto-Sleep**: Reads `kern.memorystatus_vm_pressure_level` and penalizes excessive compressed RAM (> 15% of total RAM) in `effective_free_mb` so low-RAM auto-sleep kicks in before macOS starts thrashing swap on 8 GB Macs.
- **Lower Host Process CPU & Disk Writes**: Switched `browser_state.json` and `browser_bookmarks.json` to compact JSON, and throttled `snapshot_tab_page_state` (10s), audio polling (4s focused / 10s unfocused), and dirty history disk flushes (60s; still flushed immediately on close).
- **Leaner Stats Polling & Accurate Tab Counts**: Live polling defaults to 4s, pauses automatically when hidden/unfocused, diff-skips unchanged `.innerHTML` writes, and excludes `about:newtab` placeholders from the active web tab count.

## [0.4.0] - 2026-12-28

### Performance & Memory
- **Video Memory Saver (enabled by default, 1080p cap)**: Forces Apple Silicon hardware H.264/AVC1 decoding by rejecting VP8/VP9/AV1 in `MediaSource.isTypeSupported`, `ManagedMediaSource.isTypeSupported`, and `HTMLMediaElement.canPlayType`, with an optional 60fps → 30fps cap in Settings and the Command Palette.
- **YouTube RAM & GPU trims**: Caps YouTube `adaptiveFormats` and player quality (default `1080p`; configurable `1080p` / `720p` / `480p` / `Auto`), disables Ambient Mode (`yt-player-cinematic-lighting` and canvas hiding), and strips/hides inline hover video previews (`inlinePlaybackEndpoint`).
- **Native macOS background media suspension**: Calls `WKWebView.setAllMediaPlaybackSuspended:completionHandler:` when hiding silent background tabs (preserving tabs actively playing unmuted audio) and resumes visible/split tabs.

### Added
- **Lite YouTube Mode (`⌘⇧Y`)**: Added an in-page full-viewport low-RAM player toggle (omnibox button, **View → Lite YouTube Mode**, and Command Palette) that expands the native YouTube player on a black background, hides header/sidebar/comments/live chat/merch, purges heavy decoded thumbnails and chat/comment subtrees, and skips allocating `secondaryResults` / `engagementPanels` / `liveChatRenderer` on subsequent navigations — zero reloads and zero embed errors.

## [0.3.0] - 2026-12-27

### Added
- **Keyboard Link Hints (Mouseless Navigation)**: Tap `Ctrl` on any page to display prefix-free home-row shortcut badges (`sadfjklewcmpgh`) over links, buttons, inputs, videos, and open Shadow DOM components. Includes YouTube-aware `<video>` targeting, duplicate video card link deduplication, capture-phase shortcut interception (so YouTube shortcuts never fire while selecting a hint), `Shift+<key>` to open links in a background tab, and `Esc`/`Ctrl` to exit. Configurable in Settings, the View menu, and the Command Palette.
- **Secondary Window Top Toolbar**: Windows created with `⌘N` or **Move to New Window** now include a full 44px dark toolbar with Back/Forward/Reload, address/search bar, loading progress bar, Keyboard Link Hints toggle, Copy URL, Move to Main Window, and New Window buttons, plus focused-window routing for `⌘L`, `⌘W`, `⌘R`, `⌘[`, `⌘]`, `⌘⇧C`, `⌘P`, and `⌘⌥I`.

## [0.2.0] - 2026-12-27

### Performance & Memory
- Replaced `ps` and `vm_stat` subprocess spawns with native macOS Mach (`host_statistics64`) and `libproc` (`proc_pidinfo`) telemetry for zero-overhead RAM reporting.
- Added lightweight `browser-stats` IPC event and `WindowEvent::Focused` polling throttling so background telemetry updates only the RAM, audio, and focus pills without rebuilding the tab bar DOM.
- Preserved native `WKWebView.interactionState` (back/forward history and scroll position, capped at 4 MB/tab) across tab sleep and wake cycles.

### Security & Privacy
- Replaced `/usr/bin/security -w <token>` CLI calls with in-process macOS `Security.framework` Keychain FFI (`SecItemAdd` / `SecItemCopyMatching` / `SecItemDelete`), attempting `kSecAccessControlUserPresence` with an unsigned-build fallback so session tokens are never exposed in process arguments.
- Switched Bitwarden password and TOTP copy to `NSPasteboard` tagged with `org.nspasteboard.ConcealedType` and `org.nspasteboard.TransientType`, with automatic clipboard clearing after 30 seconds if unchanged.
- Added 15-minute idle auto-lock for the Bitwarden CLI session.

### Added
- **External protocol handoff**: prompts before delegating non-HTTP schemes (`mailto:`, `slack://`, `zoommtg:`, etc.) to macOS via a toolbar confirmation chip.
- **Media permissions**: added `NSCameraUsageDescription`, `NSMicrophoneUsageDescription`, and `NSLocationWhenInUseUsageDescription` to `Info.plist`.
- **Updatable AdBlock & per-site pause**: added Peter Lowe hosts filter list downloader/cache (`adblock_hosts.txt`) and per-site AdBlock pause (`adblock_paused_domains`, Shift/right-click on shield or tab context menu).
- **Multi-window support**: added `File → New Window` (`⌘N`) and `Move to New Window` in the tab context menu.
- **Update checker**: added in-app GitHub Releases update checker in Settings → Advanced.
- **Download sizes**: displays human-readable file sizes on completed downloads.

### Reliability & CI
- Added poison-safe mutex recovery (`lock_or_recover`) and replaced all 133 `.lock().unwrap()` sites across the Rust backend.
- Split the 3,724-line `tabs.rs` monolith into `src-tauri/src/tabs/` (`mod.rs`, `layout.rs`, `workspaces.rs`, `split_peek.rs`, `extras.rs`) and extracted shared frontend helpers to `src/utils.ts`.
- Added Vitest frontend unit tests (`src/utils.test.ts`, `src/palette.test.ts`) and new Rust unit tests for `memory`, `adblock`, and `updater`.
- Added GitHub Actions CI workflow (`.github/workflows/ci.yml`) and test gates in `.github/workflows/release.yml`.

## [0.1.1] - 2026-12-26

### Added
- Added local macOS code signing scripts (`pnpm sign:setup`, `pnpm build:local`, `pnpm build:install`) to stabilize Keychain prompts across local rebuilds.

## [0.1.0] - 2026-12-26

### Added
- Initial release of Work Browser with aggressive tab sleeping, native `WKContentRuleList` AdBlock & YouTube AdBlock, SponsorBlock, isolated workspaces, bookmarks, Chrome profile importer, Split View, Hover Peek, Focus Mode, Reader Mode, Per-Site Dark Mode, custom CSS/JS userscripts, and Bitwarden CLI + Touch ID integration.
- Automated Apple Silicon (`arm64`) and Intel (`x64`) macOS `.dmg` and `.zip` GitHub releases.
