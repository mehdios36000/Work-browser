import { invoke } from "@tauri-apps/api/core";
import type {
  BookmarkItem,
  BrowserSettings,
  BrowserSnapshot,
  HistoryEntry,
  TabInfo,
} from "./types";

const NEWTAB_URL = "about:newtab";

export type PaletteBadgeKind =
  | "tab"
  | "sleeping"
  | "space"
  | "action"
  | "history"
  | "bookmark"
  | "closed"
  | "link";

export interface PaletteItem {
  id: string;
  title: string;
  subtitle: string;
  badge: string;
  badgeKind: PaletteBadgeKind;
  shortcut?: string;
  workspaceName?: string;
  workspaceColor?: string;
  score: number;
  canSplitTabId?: string;
  run: (opts?: { split?: boolean }) => void | Promise<void>;
}

/**
 * Lightweight fuzzy scorer supporting both contiguous substring and subsequence matches.
 * Returns -1 if the query does not match.
 */
export function fuzzyScore(query: string, text: string): number {
  const q = query.trim().toLowerCase();
  if (!q) return 1;
  const t = text.toLowerCase();
  if (!t) return -1;

  const exactIdx = t.indexOf(q);
  if (exactIdx === 0) return 220;
  if (exactIdx > 0) return 150 - Math.min(exactIdx, 60);

  // Token match (every space-separated token appears somewhere)
  const tokens = q.split(/\s+/).filter(Boolean);
  if (tokens.length > 1 && tokens.every((tok) => t.includes(tok))) {
    return 125;
  }

  // Subsequence match
  let qi = 0;
  let score = 0;
  let consecutive = 0;
  for (let ti = 0; ti < t.length && qi < q.length; ti++) {
    if (t[ti] === q[qi]) {
      qi++;
      consecutive++;
      score += 8 + consecutive * 4;
      if (ti === 0 || t[ti - 1] === " " || t[ti - 1] === "/" || t[ti - 1] === ".") {
        score += 10;
      }
    } else {
      consecutive = 0;
    }
  }
  return qi === q.length ? score : -1;
}

function hostFromUrl(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url;
  }
}

export function buildPaletteItems(
  snap: BrowserSnapshot,
  query: string,
  historyHits: HistoryEntry[],
  bookmarks: BookmarkItem[] = [],
): PaletteItem[] {
  const q = query.trim();
  const items: PaletteItem[] = [];
  const wsMap = new Map(snap.workspaces.map((w) => [w.id, w]));
  const activeTab: TabInfo | undefined = snap.tabs.find((t) => t.id === snap.active_tab_id);

  const closePalette = () => invoke("set_overlay_panel", { panel: "none" });

  // 1. Open & Sleeping Tabs across all workspaces
  for (const tab of snap.tabs) {
    const ws = wsMap.get(tab.workspace_id);
    const searchable = `${tab.title} ${tab.url} ${ws?.name ?? ""}`;
    const sc = fuzzyScore(q, searchable);
    if (sc < 0) continue;

    const isSleeping = tab.status === "sleeping";
    const isActive = tab.id === snap.active_tab_id;
    const inActiveWs = tab.workspace_id === snap.active_workspace_id;
    items.push({
      id: `tab:${tab.id}`,
      title: tab.title || "Untitled",
      subtitle: tab.url === NEWTAB_URL ? "New Tab" : tab.url,
      badge: isActive ? "Active" : isSleeping ? "Sleeping" : "Tab",
      badgeKind: isSleeping ? "sleeping" : "tab",
      workspaceName: ws?.name,
      workspaceColor: ws?.color,
      score: sc + (isActive ? 25 : inActiveWs ? 40 : 15),
      canSplitTabId: inActiveWs && !isActive ? tab.id : undefined,
      run: async (opts) => {
        if (opts?.split && inActiveWs && !isActive) {
          await invoke("set_split_tab", { tabId: tab.id });
        } else {
          await invoke("switch_tab", { tabId: tab.id });
        }
      },
    });
  }

  // 2. Workspaces (Switch or Create)
  for (const ws of snap.workspaces) {
    const tabCount = snap.tabs.filter((t) => t.workspace_id === ws.id).length;
    const isCurrent = ws.id === snap.active_workspace_id;
    const sc = fuzzyScore(q, `workspace space ${ws.name}`);
    if (sc < 0) continue;
    items.push({
      id: `ws:${ws.id}`,
      title: `Switch to ${ws.name} Space`,
      subtitle: isCurrent
        ? `Current workspace · ${tabCount} tab${tabCount === 1 ? "" : "s"}`
        : `Sleeps current space & opens ${ws.name} (${tabCount} tab${tabCount === 1 ? "" : "s"})`,
      badge: "Space",
      badgeKind: "space",
      workspaceColor: ws.color,
      score: sc + (q ? 25 : isCurrent ? -10 : 10),
      run: async () => {
        await closePalette();
        await invoke("switch_workspace", { workspaceId: ws.id });
      },
    });
  }

  // Move active tab to another workspace
  if (activeTab && snap.workspaces.length > 1) {
    for (const ws of snap.workspaces) {
      if (ws.id === snap.active_workspace_id) continue;
      const title = `Move Tab to ${ws.name}`;
      const sc = fuzzyScore(q, `${title} send workspace space`);
      if (sc < 0) continue;
      items.push({
        id: `move-tab:${ws.id}`,
        title,
        subtitle: `Move "${activeTab.title}" to ${ws.name}`,
        badge: "Action",
        badgeKind: "action",
        workspaceColor: ws.color,
        score: sc + (q ? 5 : -20),
        run: async () => {
          await closePalette();
          await invoke("move_tab_to_workspace", {
            tabId: activeTab.id,
            workspaceId: ws.id,
          });
        },
      });
    }
  }

  // 3. Browser Actions
  const updateSetting = async (patch: Partial<BrowserSettings>) => {
    await invoke("update_settings", {
      settings: { ...snap.settings, ...patch },
    });
    await closePalette();
  };

  const actions: Array<{
    id: string;
    title: string;
    subtitle: string;
    keywords: string;
    shortcut?: string;
    boost?: number;
    run: () => void | Promise<void>;
  }> = [
    {
      id: "act:new-tab",
      title: "New Tab",
      subtitle: "Open a fresh tab in the current workspace",
      keywords: "new tab open blank",
      shortcut: "⌘T",
      boost: 10,
      run: () => invoke("create_tab", { url: null, activate: true }),
    },
    {
      id: "act:new-private",
      title: "New Private Tab (Ephemeral Container)",
      subtitle: "Non-persistent WKWebsiteDataStore — zero cookies or history saved",
      keywords: "private incognito ephemeral container sandbox login",
      shortcut: "⌘⇧N",
      boost: 13,
      run: () => invoke("create_private_tab", { url: null }),
    },
    {
      id: "act:reader",
      title: activeTab?.reader_mode ? "Exit Reader Mode" : "Toggle Reader Mode",
      subtitle: "Extract article into a clean distraction-free reading view",
      keywords: "reader mode article clean reading view",
      shortcut: "⌘⇧R",
      boost: 11,
      run: async () => {
        await closePalette();
        await invoke("toggle_reader_mode");
      },
    },
    {
      id: "act:dark-site",
      title: "Toggle Per-Site Dark Mode",
      subtitle: "Invert blinding white docs/wikis while keeping images natural",
      keywords: "dark mode invert night theme site",
      shortcut: "⌘⇧D",
      boost: 11,
      run: async () => {
        await closePalette();
        await invoke("toggle_dark_mode_site");
      },
    },
    {
      id: "act:link-hints",
      title: "Toggle Keyboard Link Hints",
      subtitle: "Show clickable shortcut badges across the page (Shift+key opens in background tab)",
      keywords: "keyboard hints vimium mouseless click ctrl links",
      shortcut: "Tap Ctrl",
      boost: 12,
      run: async () => {
        await closePalette();
        await invoke("toggle_link_hints");
      },
    },
    ...(snap.focus.active
      ? [
          {
            id: "act:focus-stop",
            title: "Stop Focus / Pomodoro Session",
            subtitle: `Unblock distracting sites (${Math.ceil(snap.focus.remaining_secs / 60)}m remaining)`,
            keywords: "focus pomodoro stop end timer unblock",
            boost: 20,
            run: async () => {
              await closePalette();
              await invoke("stop_focus_session");
            },
          },
        ]
      : [
          {
            id: "act:focus-25",
            title: "Start Focus Session (25 min Pomodoro)",
            subtitle: "Blocks distracting sites via WebKit Content Blocker & sleeps them",
            keywords: "focus pomodoro timer 25 block distractions",
            boost: 14,
            run: async () => {
              await closePalette();
              await invoke("start_focus_session", { durationMins: 25 });
            },
          },
          {
            id: "act:focus-50",
            title: "Start Deep Work Focus (50 min)",
            subtitle: "50-minute focus timer + distracting site blocker",
            keywords: "focus deep work pomodoro 50 timer",
            run: async () => {
              await closePalette();
              await invoke("start_focus_session", { durationMins: 50 });
            },
          },
          {
            id: "act:focus-15",
            title: "Start Quick Sprint Focus (15 min)",
            subtitle: "15-minute focus timer + distracting site blocker",
            keywords: "focus sprint pomodoro 15 timer",
            run: async () => {
              await closePalette();
              await invoke("start_focus_session", { durationMins: 15 });
            },
          },
        ]),
    {
      id: "act:speed-15",
      title: "Set Video Speed: 1.5×",
      subtitle: "Speed up HTML5 videos / YouTube lectures on active tab",
      keywords: "video speed playback 1.5 fast lecture youtube",
      shortcut: "⌘⌥]",
      run: async () => {
        await closePalette();
        await invoke("adjust_playback_rate", { delta: 0, explicit: 1.5 });
      },
    },
    {
      id: "act:speed-20",
      title: "Set Video Speed: 2.0×",
      subtitle: "2× playback speed on active tab",
      keywords: "video speed playback 2.0 2x fast",
      run: async () => {
        await closePalette();
        await invoke("adjust_playback_rate", { delta: 0, explicit: 2.0 });
      },
    },
    {
      id: "act:speed-reset",
      title: "Reset Video Speed (1.0×)",
      subtitle: "Restore normal 1× video playback speed",
      keywords: "video speed normal reset 1x",
      shortcut: "⌘⌥\\",
      run: async () => {
        await closePalette();
        await invoke("adjust_playback_rate", { delta: 0, explicit: 1.0 });
      },
    },
    {
      id: "act:yt-home",
      title: `YouTube: Hide Home Feed (${snap.settings.yt_hide_home_feed ? "ON → OFF" : "OFF → ON"})`,
      subtitle: "Distraction-free YouTube home page",
      keywords: "youtube clean dearrow hide home feed focus",
      run: () => updateSetting({ yt_hide_home_feed: !snap.settings.yt_hide_home_feed }),
    },
    {
      id: "act:yt-comments",
      title: `YouTube: Hide Comments (${snap.settings.yt_hide_comments ? "ON → OFF" : "OFF → ON"})`,
      subtitle: "Hide video comment sections on YouTube",
      keywords: "youtube clean hide comments",
      run: () => updateSetting({ yt_hide_comments: !snap.settings.yt_hide_comments }),
    },
    {
      id: "act:yt-sidebar",
      title: `YouTube: Hide Recommendations Sidebar (${snap.settings.yt_hide_sidebar ? "ON → OFF" : "OFF → ON"})`,
      subtitle: "Hide up-next sidebar recommendations on YouTube",
      keywords: "youtube clean hide sidebar recommendations related",
      run: () => updateSetting({ yt_hide_sidebar: !snap.settings.yt_hide_sidebar }),
    },
    {
      id: "act:tracking",
      title: `URL Tracking Stripper (${snap.settings.strip_tracking_params ? "ON → OFF" : "OFF → ON"})`,
      subtitle: `Auto-strips utm_*, fbclid, gclid, si (${snap.stats.stripped_trackers_count} stripped)`,
      keywords: "privacy tracking utm fbclid gclid stripper clean url",
      run: () => updateSetting({ strip_tracking_params: !snap.settings.strip_tracking_params }),
    },
    {
      id: "act:cookies",
      title: `Cookie Banner Auto-Reject (${snap.settings.auto_reject_cookies ? "ON → OFF" : "OFF → ON"})`,
      subtitle: "Automatically decline GDPR consent walls",
      keywords: "privacy cookie banner gdpr auto reject",
      run: () => updateSetting({ auto_reject_cookies: !snap.settings.auto_reject_cookies }),
    },
    {
      id: "act:userscripts",
      title: "Open Custom CSS / Userscripts Folder",
      subtitle: "Drop <domain>.css or <domain>.js files in Finder (Mini-Stylus)",
      keywords: "userscript css stylus tampermonkey custom script folder",
      run: async () => {
        await closePalette();
        await invoke("open_userscripts_folder");
      },
    },
    ...(snap.downloads.length > 0
      ? [
          {
            id: "act:reveal-dl",
            title: `Reveal Latest Download (${snap.downloads[0].filename})`,
            subtitle: snap.downloads[0].path,
            keywords: "download finder reveal file latest",
            boost: 10,
            run: async () => {
              await closePalette();
              await invoke("reveal_download", { path: snap.downloads[0].path });
            },
          },
        ]
      : []),
    {
      id: "act:split",
      title: snap.split_tab_id ? "Close Split View" : "Toggle Split View",
      subtitle: snap.split_tab_id
        ? "Return to single-pane browsing"
        : "Show two tabs side-by-side with a draggable divider",
      keywords: "split view side by side dual pane",
      shortcut: "⌘⇧\\",
      boost: 14,
      run: async () => {
        await closePalette();
        await invoke("toggle_split_view");
      },
    },
    ...(snap.split_tab_id
      ? [
          {
            id: "act:split-swap",
            title: "Swap Split Panes",
            subtitle: "Swap left and right tabs in Split View",
            keywords: "swap split panes flip left right",
            boost: 12,
            run: async () => {
              await closePalette();
              await invoke("swap_split_panes");
            },
          },
        ]
      : []),
    ...(snap.closed_tabs.length > 0
      ? [
          {
            id: "act:reopen",
            title: `Reopen Closed Tab (${snap.closed_tabs[0].title})`,
            subtitle: snap.closed_tabs[0].url,
            keywords: "reopen undo closed tab restore",
            shortcut: "⌘⇧T",
            boost: 16,
            run: async () => {
              await closePalette();
              await invoke("reopen_closed_tab");
            },
          },
        ]
      : []),
    {
      id: "act:sleep-all",
      title: "Sleep All Inactive Tabs",
      subtitle: "Unload background WKWebViews to reclaim Mac RAM immediately",
      keywords: "sleep idle ram memory free tabs",
      shortcut: "⌘⇧S",
      boost: 14,
      run: async () => {
        await closePalette();
        await invoke("sleep_all_inactive");
      },
    },
    {
      id: "act:find",
      title: "Find in Page",
      subtitle: "Search and highlight text on the active page",
      keywords: "find search page text highlight",
      shortcut: "⌘F",
      boost: 10,
      run: () => invoke("set_find_bar_open", { open: true }),
    },
    {
      id: "act:zoom-in",
      title: "Zoom In",
      subtitle: `Increase page zoom (currently ${Math.round((activeTab?.zoom ?? 1) * 100)}%)`,
      keywords: "zoom in bigger larger scale",
      shortcut: "⌘+",
      run: async () => {
        await closePalette();
        await invoke("adjust_zoom", { delta: 1 });
      },
    },
    {
      id: "act:zoom-out",
      title: "Zoom Out",
      subtitle: `Decrease page zoom (currently ${Math.round((activeTab?.zoom ?? 1) * 100)}%)`,
      keywords: "zoom out smaller scale",
      shortcut: "⌘-",
      run: async () => {
        await closePalette();
        await invoke("adjust_zoom", { delta: -1 });
      },
    },
    {
      id: "act:zoom-reset",
      title: "Reset Page Zoom (100%)",
      subtitle: "Restore default 100% zoom for this domain",
      keywords: "zoom reset actual size 100 default",
      shortcut: "⌘0",
      run: async () => {
        await closePalette();
        await invoke("adjust_zoom", { delta: 0 });
      },
    },
    {
      id: "act:mute",
      title: activeTab?.muted ? "Unmute Active Tab" : "Mute Active Tab",
      subtitle: "Toggle audio on the current tab",
      keywords: "mute unmute audio sound silence",
      shortcut: "⌘⇧M",
      run: async () => {
        await closePalette();
        if (activeTab) {
          await invoke("toggle_mute_tab", { tabId: activeTab.id });
        }
      },
    },
    {
      id: "act:pip",
      title: "Toggle Picture-in-Picture",
      subtitle: "Pop out active video into floating macOS PiP window",
      keywords: "pip picture in picture video float",
      shortcut: "⌘⇧P",
      run: async () => {
        await closePalette();
        await invoke("toggle_pip");
      },
    },
    {
      id: "act:adblock",
      title: `Toggle WebKit AdBlock (${snap.settings.adblock_enabled ? "ON → OFF" : "OFF → ON"})`,
      subtitle: "Native WKContentRuleList ad & tracker blocker",
      keywords: "adblock ads shield blocker toggle",
      run: () => updateSetting({ adblock_enabled: !snap.settings.adblock_enabled }),
    },
    {
      id: "act:yt-adblock",
      title: `Toggle YouTube AdBlock (${snap.settings.youtube_adblock_enabled ? "ON → OFF" : "OFF → ON"})`,
      subtitle: "Strip YouTube player & feed ads",
      keywords: "youtube yt adblock toggle",
      run: () => updateSetting({ youtube_adblock_enabled: !snap.settings.youtube_adblock_enabled }),
    },
    {
      id: "act:sponsorblock",
      title: `Toggle SponsorBlock (${snap.settings.sponsorblock_enabled ? "ON → OFF" : "OFF → ON"})`,
      subtitle: "Auto-skip sponsored segments on YouTube",
      keywords: "sponsorblock youtube skip sponsor toggle",
      run: () => updateSetting({ sponsorblock_enabled: !snap.settings.sponsorblock_enabled }),
    },
    {
      id: "act:yt-lite",
      title: activeTab?.yt_lite_mode
        ? "Exit Lite YouTube Mode"
        : "Toggle Lite YouTube Mode (Low-RAM Theater)",
      subtitle: "Expand video player full-viewport and purge comments/sidebar/chat from RAM",
      keywords: "youtube lite theater low ram memory video toggle",
      shortcut: "⌘⇧Y",
      run: () => invoke("toggle_youtube_lite"),
    },
    {
      id: "act:video-mem-saver",
      title: `Toggle Video Memory Saver (${snap.settings.video_memory_saver !== false ? "ON → OFF" : "OFF → ON"})`,
      subtitle: "Force hardware H.264, disable Ambient Mode & hover previews",
      keywords: "video memory saver h264 vp9 av1 ram youtube ambient",
      run: () => updateSetting({ video_memory_saver: !(snap.settings.video_memory_saver !== false) }),
    },
    {
      id: "act:video-cap-60fps",
      title: `Toggle 60fps Video Cap (${snap.settings.video_block_60fps ? "ON → OFF" : "OFF → ON"})`,
      subtitle: "Limit high-framerate video streams to 30fps to save RAM",
      keywords: "60fps 30fps fps video framerate cap youtube memory",
      run: () => updateSetting({ video_block_60fps: !snap.settings.video_block_60fps }),
    },
    {
      id: "act:shorts",
      title: `Toggle Hide YouTube Shorts (${snap.settings.hide_youtube_shorts ? "ON → OFF" : "OFF → ON"})`,
      subtitle: "Hide Shorts shelves & distractions on YouTube",
      keywords: "shorts youtube hide clean focus toggle",
      run: () => updateSetting({ hide_youtube_shorts: !snap.settings.hide_youtube_shorts }),
    },
    {
      id: "act:bitwarden",
      title: "Open Bitwarden Vault Drawer",
      subtitle: "Side-by-side Bitwarden Web Vault & Autofill",
      keywords: "bitwarden password vault autofill login",
      shortcut: "⌘⇧B",
      run: () => invoke("set_bitwarden_drawer", { open: true }),
    },
    {
      id: "act:bw-autofill",
      title: "Bitwarden Quick Autofill (Current Site)",
      subtitle: "1-keystroke autofill using Touch ID if locked",
      keywords: "bitwarden quick autofill login password fill",
      shortcut: "⌘⇧L",
      boost: 16,
      run: async () => {
        await closePalette();
        await invoke("bw_quick_autofill_active_tab");
      },
    },
    {
      id: "act:bookmark",
      title: "Bookmark / Unbookmark Current Page",
      subtitle: "Save active page to local bookmarks (0 MB overhead)",
      keywords: "bookmark star save favorite page",
      shortcut: "⌘D",
      boost: 12,
      run: async () => {
        await closePalette();
        await invoke("toggle_bookmark_active");
      },
    },
    {
      id: "act:bookmarks-bar",
      title: `Bookmarks Bar (${snap.settings.show_bookmarks_bar ? "ON → OFF" : "OFF → ON"})`,
      subtitle: "Show or hide the compact 28px bookmarks bar",
      keywords: "bookmarks bar show hide toggle",
      shortcut: "⌘⇧O",
      run: async () => {
        await closePalette();
        await invoke("toggle_bookmarks_bar");
      },
    },
    {
      id: "act:copy-url",
      title: "Copy Current Page URL",
      subtitle: "Copy active tab address to macOS clipboard",
      keywords: "copy url link clipboard address",
      shortcut: "⌘⇧C",
      run: async () => {
        await closePalette();
        await invoke("copy_active_url");
      },
    },
    {
      id: "act:devtools",
      title: "Open Safari Web Inspector (DevTools)",
      subtitle: "Native DOM, Network & Console inspector (0 MB until opened)",
      keywords: "devtools inspector debug console network element",
      shortcut: "⌘⌥I",
      run: async () => {
        await closePalette();
        await invoke("open_devtools_active_tab");
      },
    },
    {
      id: "act:nerd-stats",
      title: "Stats for Nerds (Memory & Performance Inspector)",
      subtitle: "Inspect per-tab WebContent RAM, CPU, caches & optimization tips",
      keywords: "stats nerds memory ram cpu performance processes diagnostics optimize",
      shortcut: "⌘⌥S",
      run: () => invoke("set_overlay_panel", { panel: "stats" }),
    },
    {
      id: "act:settings",
      title: "Open Browser Settings",
      subtitle: "Memory Saver, AdBlock, Bitwarden & Preferences",
      keywords: "settings preferences options config",
      run: () => invoke("set_overlay_panel", { panel: "settings" }),
    },
    {
      id: "act:clear-history",
      title: "Clear Local Browsing History",
      subtitle: "Remove all saved offline autocomplete history entries",
      keywords: "clear delete wipe history",
      run: async () => {
        await invoke("clear_history");
        await closePalette();
      },
    },
  ];

  // Mute any background tab playing audio!
  for (const audioTab of snap.tabs) {
    if (audioTab.playing_audio && !audioTab.muted && audioTab.id !== snap.active_tab_id) {
      actions.unshift({
        id: `act:mute-audio:${audioTab.id}`,
        title: `Mute Audio Tab: ${audioTab.title}`,
        subtitle: audioTab.url,
        keywords: `mute audio playing sound ${audioTab.title}`,
        boost: 22,
        run: async () => {
          await closePalette();
          await invoke("toggle_mute_tab", { tabId: audioTab.id });
        },
      });
    }
  }

  for (const act of actions) {
    const sc = fuzzyScore(q, `${act.title} ${act.subtitle} ${act.keywords}`);
    if (sc < 0) continue;
    items.push({
      id: act.id,
      title: act.title,
      subtitle: act.subtitle,
      badge: "Action",
      badgeKind: "action",
      shortcut: act.shortcut,
      score: sc + (act.boost ?? 0),
      run: act.run,
    });
  }

  // 4. Bookmarks
  for (const bm of bookmarks) {
    const sc = fuzzyScore(q, `${bm.title} ${bm.url} ${bm.folder}`);
    if (sc < 0) continue;
    items.push({
      id: `bm:${bm.id}`,
      title: bm.title || hostFromUrl(bm.url),
      subtitle: bm.folder ? `${bm.folder} · ${bm.url}` : bm.url,
      badge: "Bookmark",
      badgeKind: "bookmark",
      score: sc + (q ? 28 : -3),
      run: () => invoke("navigate_active", { input: bm.url }),
    });
  }

  // 5. Quick Links
  for (const link of snap.settings.quick_links) {
    const sc = fuzzyScore(q, `${link.title} ${link.url}`);
    if (sc < 0) continue;
    items.push({
      id: `link:${link.url}`,
      title: link.title,
      subtitle: link.url,
      badge: "Link",
      badgeKind: "link",
      score: sc + (q ? 18 : -5),
      run: () => invoke("navigate_active", { input: link.url }),
    });
  }

  // 5. Recently Closed Tabs (beyond the top one)
  if (q) {
    for (let i = 0; i < Math.min(snap.closed_tabs.length, 6); i++) {
      const ct = snap.closed_tabs[i];
      const sc = fuzzyScore(q, `closed ${ct.title} ${ct.url}`);
      if (sc < 0) continue;
      items.push({
        id: `closed:${i}:${ct.url}`,
        title: ct.title || hostFromUrl(ct.url),
        subtitle: ct.url,
        badge: "Closed",
        badgeKind: "closed",
        score: sc + 8,
        run: () => invoke("create_tab", { url: ct.url, activate: true }),
      });
    }
  }

  // 6. Local History hits
  const existingUrls = new Set(snap.tabs.map((t) => t.url));
  for (const h of historyHits) {
    if (existingUrls.has(h.url)) continue;
    const sc = q ? fuzzyScore(q, `${h.title} ${h.url}`) : 5;
    if (sc < 0) continue;
    items.push({
      id: `hist:${h.url}`,
      title: h.title || hostFromUrl(h.url),
      subtitle: `${h.url} · ${h.visit_count} visit${h.visit_count === 1 ? "" : "s"}`,
      badge: "History",
      badgeKind: "history",
      score: Math.max(sc, 10) + (q ? 14 : -8),
      run: () => invoke("navigate_active", { input: h.url }),
    });
  }

  // 7. Create New Workspace shortcut when user types a name
  if (q && q.length <= 24 && !q.includes("://") && !q.includes(".")) {
    const cleanName = q.replace(/^(new\s+space|create\s+space|new\s+workspace|space)\s+/i, "").trim();
    if (cleanName) {
      items.push({
        id: `create-ws:${cleanName}`,
        title: `Create Workspace "${cleanName}"`,
        subtitle: "Start a fresh isolated tab space",
        badge: "Space",
        badgeKind: "space",
        score: /^(new\s+space|create\s+space|workspace|space)\s/i.test(q) ? 180 : 12,
        run: async () => {
          await closePalette();
          await invoke("create_workspace", { name: cleanName, color: null });
        },
      });
    }
  }

  // Sort by score descending
  items.sort((a, b) => b.score - a.score);

  // If query is non-empty, always offer a direct Navigate/Search fallback at the bottom
  if (q) {
    const looksLikeUrl = !q.includes(" ") && (q.includes(".") || q.startsWith("localhost"));
    items.push({
      id: `go:${q}`,
      title: looksLikeUrl ? `Open ${q}` : `Search web for "${q}"`,
      subtitle: "Open in active tab",
      badge: looksLikeUrl ? "URL" : "Search",
      badgeKind: "link",
      score: -100,
      run: () => invoke("navigate_active", { input: q }),
    });
  }

  return items.slice(0, 28);
}
