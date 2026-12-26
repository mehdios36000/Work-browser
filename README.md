# Work Browser

An ultra-lightweight native macOS browser built with **Tauri v2** and system **WKWebView**, designed specifically for **8GB Apple Silicon Macs**. It keeps idle tabs at ~0 MB by destroying their WebContent processes while preserving navigation state, scroll position, and logins.

## Download

**Apple Silicon (M1 / M2 / M3 / M4)**
- [Work-Browser-macos-arm64.dmg](https://github.com/mehdios36000/Work-browser/releases/latest/download/Work-Browser-macos-arm64.dmg) (installer)
- [Work-Browser-macos-arm64.zip](https://github.com/mehdios36000/Work-browser/releases/latest/download/Work-Browser-macos-arm64.zip) (`Work Browser.app`)

**Intel Mac (x64)**
- [Work-Browser-macos-x64.dmg](https://github.com/mehdios36000/Work-browser/releases/latest/download/Work-Browser-macos-x64.dmg) (installer)
- [Work-Browser-macos-x64.zip](https://github.com/mehdios36000/Work-browser/releases/latest/download/Work-Browser-macos-x64.zip) (`Work Browser.app`)

Or browse all versions on the [Releases](https://github.com/mehdios36000/Work-browser/releases) tab.

> **macOS Keychain note:** Prebuilt releases are currently unsigned (no paid Apple Developer ID yet). On sites that persist Web Crypto keys (e.g. WhatsApp Web), macOS may prompt for `"Work Browser WebCrypto Master Key"` — click **Always Allow**, or build a locally signed app with `pnpm sign:setup && pnpm build:install` (see [Local Code Signing](#local-code-signing-fixes-keychain-prompts)).

## Features

- **Aggressive Tab Sleeping (with zero friction)**
  - LRU cap (`max_awake_tabs`), idle sweep timer, and automatic low-RAM sweep via macOS `vm_stat`.
  - **Scroll position restore** across sleep/wake cycles.
  - **Dirty-form guard** skips sleeping tabs with unsaved text in `<input>`, `<textarea>`, or `contenteditable` fields.
  - **Per-tab "Lock Awake"** toggle and optional **⌘+Click opens as sleeping tab** (0 MB until clicked).
  - Keeps pinned tabs, playing-audio tabs, and configured keep-awake domains alive.
- **Native WebKit Content Blocking**
  - Built-in `WKContentRuleList` AdBlock & YouTube AdBlock (~0 MB RAM overhead).
  - Built-in **SponsorBlock** with privacy-preserving SHA-256 prefix lookup.
  - Clean YouTube toggles (hide Shorts, home feed, comments, recommendation sidebar).
  - URL tracking parameter stripper (`utm_*`, `fbclid`, `gclid`, `si`) & GDPR cookie banner auto-reject.
- **Workspaces & Isolated Profiles**
  - Switch between Work, Personal, Research, or custom workspaces.
  - Background workspaces automatically sleep to 0 MB.
  - Non-default workspaces support **isolated persistent `WKWebsiteDataStore` profiles** (`profile_identifier`) for Chrome-style account separation.
- **Bookmarks & Chrome Profile Importer**
  - Native local bookmarks (`⌘D`, compact `⌘⇧O` bookmarks bar, searchable in omnibox & `⌘K`).
  - Import from any macOS Chrome profile: **Bookmarks**, **History** (safe temp copy via `/usr/bin/sqlite3`, works while Chrome is open), **per-site zoom levels**, **search engine**, **top sites**, **extension-to-feature mapping**, and optional **new isolated Workspace**.
- **Bitwarden Hybrid Integration**
  - Side-by-side Bitwarden Web Vault drawer (`⌘⇧B`).
  - 1-keystroke **Quick Autofill** (`⌘⇧L`) via official `bw` CLI with optional **macOS Touch ID** unlock.
- **Daily Driver Ergonomics**
  - macOS default browser registration (`http`/`https` via `Info.plist`).
  - Trackpad swipe back/forward & native Safari Web Inspector (`⌘⌥I`).
  - **Split View** side-by-side tabs with draggable divider (`⌘⇧\`).
  - **Hover Peek** link previews (`⌥+Click` or `⇧+Click`).
  - Drag-to-reorder tabs, full right-click tab context menu, `Ctrl+Tab` MRU switching, `⌘⇧C` copy URL, and `⌘P` print / PDF.
  - Built-in Focus / Pomodoro blocker, Reader Mode (`⌘⇧R`), Per-Site Dark Mode (`⌘⇧D`), and Mini-Stylus custom CSS/JS userscripts.

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `⌘K` | Command Palette (tabs, workspaces, bookmarks, history, actions) |
| `⌘T` / `⌘⇧N` | New Tab / New Private Ephemeral Tab |
| `⌘W` / `⌘⇧T` | Close Tab / Reopen Closed Tab |
| `⌘L` | Focus Address Bar |
| `⌘D` / `⌘⇧O` | Bookmark Page / Toggle Bookmarks Bar |
| `⌘⇧L` / `⌘⇧B` | Bitwarden Quick Autofill / Bitwarden Vault Drawer |
| `⌘⇧S` | Sleep All Inactive Tabs |
| `⌘⇧\` | Toggle Split View |
| `Ctrl+Tab` | Switch to Last Used (MRU) Tab |
| `⌘⌥Left` / `Right` | Previous / Next Tab |
| `⌘⇧[` / `⌘⇧]` | Previous / Next Workspace |
| `⌘F` / `⌘G` | Find in Page / Next Match |
| `⌘⇧R` / `⌘⇧D` | Reader Mode / Per-Site Dark Mode |
| `⌘⇧P` / `⌘⇧M` | Picture-in-Picture / Mute Active Tab |
| `⌘⇧C` / `⌘P` | Copy Page URL / Print or Save as PDF |
| `⌘⌥I` | Open Safari Web Inspector (DevTools) |

## Prerequisites

- macOS (Apple Silicon recommended; macOS 14+ for isolated workspace profiles)
- [Rust](https://rustup.rs/) (stable toolchain)
- [Node.js](https://nodejs.org/) & [pnpm](https://pnpm.io/)
- *(Optional)* [Bitwarden CLI](https://bitwarden.com/help/cli/): `brew install bitwarden-cli`

## Getting Started

```bash
# Install frontend dependencies
pnpm install

# Run in development mode
pnpm tauri dev

# Build release macOS .app bundle
pnpm tauri build
```

The built macOS app bundle is output to:
`src-tauri/target/release/bundle/macos/Work Browser.app`

### Local Code Signing (Fixes Keychain Prompts)

Unsigned/ad-hoc builds get a new hash every time, which causes macOS to repeatedly prompt for `"Work Browser WebCrypto Master Key"` on pages like WhatsApp Web. Create a free local self-signed signing certificate once and build with it:

```bash
# One-time setup: generates and trusts "Work Browser Local Dev" in your login keychain
pnpm sign:setup

# Build signed app (without installing)
pnpm build:local

# Build signed app and install to /Applications/Work Browser.app
pnpm build:install
```

After switching to the signed build, if macOS prompts once for an existing `"Work Browser WebCrypto Master Key"`, click **Always Allow** — it will persist across future signed rebuilds.

Run backend unit tests with:

```bash
cargo test --manifest-path src-tauri/Cargo.toml
```

## Project Structure

```text
├── index.html                 # Browser chrome shell & overlays
├── src/
│   ├── main.ts                # Chrome UI, tabs, bookmarks, context menu, settings
│   ├── palette.ts             # Command Palette fuzzy search & actions
│   ├── styles.css             # Native macOS neutral graphite design system
│   └── types.ts               # Shared TypeScript interfaces
└── src-tauri/
    ├── Info.plist             # macOS http/https URL scheme registration
    ├── tauri.conf.json        # Tauri v2 window & bundle configuration
    └── src/
        ├── lib.rs             # Commands, native menu bar, RunEvent::Opened handler
        ├── tabs.rs            # Multi-webview manager, sleeping, layout, Split View
        ├── adblock.rs         # WKContentRuleList blockers, WebKit hardening, DevTools
        ├── persistence.rs     # State persistence & workspace UUID generation
        ├── bookmarks.rs       # Local bookmarks store
        ├── chrome_import.rs   # macOS Chrome profile & config importer
        ├── history.rs         # Offline frecency history store
        ├── bitwarden.rs       # Bitwarden CLI + Touch ID Keychain integration
        ├── sponsorblock.rs    # SponsorBlock segment cache & sync
        ├── focus.rs           # Focus / Pomodoro blocker rules
        ├── popup_guard.rs     # Strict popup & OAuth routing policy
        ├── privacy.rs         # Tracking parameter stripper & cookie auto-reject
        ├── memory.rs          # RSS & macOS vm_stat free memory monitor
        └── userscripts.rs     # Per-domain CSS/JS injection loader
```
