import { describe, expect, it, vi } from "vitest";
import { buildPaletteItems, fuzzyScore } from "./palette";
import type { BrowserSnapshot } from "./types";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

const sampleSnapshot: BrowserSnapshot = {
  tabs: [
    {
      id: "tab-1",
      url: "https://github.com/tauri-apps/tauri",
      title: "Tauri Repo",
      status: "awake",
      pinned: false,
      loading: false,
      playing_audio: false,
      muted: false,
      workspace_id: "ws-work",
      zoom: 1,
      private: false,
      reader_mode: false,
      yt_lite_mode: false,
      playback_rate: 1,
      keep_awake: false,
      scroll_y: 0,
      last_active_ms: 1000,
    },
    {
      id: "tab-2",
      url: "https://www.youtube.com/watch?v=abc",
      title: "YouTube Video",
      status: "sleeping",
      pinned: false,
      loading: false,
      playing_audio: false,
      muted: false,
      workspace_id: "ws-personal",
      zoom: 1,
      private: false,
      reader_mode: false,
      yt_lite_mode: false,
      playback_rate: 1,
      keep_awake: false,
      scroll_y: 0,
      last_active_ms: 500,
    },
  ],
  active_tab_id: "tab-1",
  workspaces: [
    { id: "ws-work", name: "Work", color: "#38bdf8", active_tab_id: "tab-1", isolated_profile: false },
    { id: "ws-personal", name: "Personal", color: "#a78bfa", active_tab_id: "tab-2", isolated_profile: false },
  ],
  active_workspace_id: "ws-work",
  split_tab_id: null,
  split_ratio: 0.5,
  find_bar_open: false,
  bookmarks_bar_open: false,
  peek_url: null,
  peek_title: null,
  downloads: [],
  focus: { active: false, duration_mins: 25, remaining_secs: 0, ends_at_ms: 0 },
  focus_blocked_notice: null,
  closed_tabs: [],
  settings: {
    max_awake_tabs: 3,
    idle_sleep_minutes: 5,
    strict_popup_blocker: true,
    adblock_enabled: true,
    adblock_paused_domains: [],
    youtube_adblock_enabled: true,
    sponsorblock_enabled: true,
    hide_youtube_shorts: true,
    yt_hide_home_feed: false,
    yt_hide_comments: false,
    yt_hide_sidebar: false,
    video_memory_saver: true,
    video_max_quality: "1080p",
    video_block_60fps: false,
    strip_tracking_params: true,
    auto_reject_cookies: true,
    dark_mode_domains: [],
    focus_blocked_domains: [],
    low_ram_sleep_mb: 1024,
    bitwarden_url: "https://vault.bitwarden.com",
    show_bookmarks_bar: false,
    keyboard_hints_enabled: true,
    background_tabs_open_sleeping: false,
    sleep_on_startup: true,
    search_engine: "google",
    keep_awake_domains: [],
    quick_links: [],
  },
  overlay_open: false,
  overlay_panel: "none",
  bitwarden_drawer_open: false,
  bitwarden_drawer_wide: false,
  bitwarden_vault_awake: false,
  google_signed_in: false,
  last_blocked_popup: null,
  pending_external_protocol: null,
  stats: {
    awake_tabs: 1,
    sleeping_tabs: 1,
    total_tabs: 2,
    max_awake_tabs: 3,
    app_rss_mb: 120,
    system_free_mb: 2048,
    low_ram_active: false,
    total_slept_count: 1,
    blocked_popups_count: 0,
    stripped_trackers_count: 0,
  },
};

describe("palette", () => {
  it("scores fuzzy matches and rejects non-matches", () => {
    expect(fuzzyScore("", "anything")).toBe(1);
    expect(fuzzyScore("tau", "Tauri Repo")).toBeGreaterThan(fuzzyScore("trp", "Tauri Repo"));
    expect(fuzzyScore("zzzz", "Tauri Repo")).toBe(-1);
  });

  it("builds matching tabs, bookmarks, and history items", () => {
    const items = buildPaletteItems(
      sampleSnapshot,
      "tauri",
      [{ url: "https://docs.rs/tauri", title: "Tauri Docs", visit_count: 4, last_visited_ms: 2000 }],
      [{ id: "bm-1", title: "Tauri Guide", url: "https://v2.tauri.app", folder: "Dev", created_at_ms: 100 }],
    );
    expect(items.some((i) => i.badgeKind === "tab" && i.title === "Tauri Repo")).toBe(true);
    expect(items.some((i) => i.badgeKind === "bookmark" && i.title === "Tauri Guide")).toBe(true);
    expect(items.some((i) => i.badgeKind === "history" && i.title === "Tauri Docs")).toBe(true);
  });

  it("surfaces Stats for Nerds action when searching nerd stats", () => {
    const items = buildPaletteItems(sampleSnapshot, "nerd stats", [], []);
    expect(items.some((i) => i.id === "act:nerd-stats")).toBe(true);
  });
});
