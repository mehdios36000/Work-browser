# Changelog

All notable changes to Work Browser are documented in this file.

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
