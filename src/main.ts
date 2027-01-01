import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { buildPaletteItems, fuzzyScore, type PaletteItem } from "./palette";
import { mountNerdStats } from "./nerd-stats";
import {
  computeDrawerWidth,
  formatBytes,
  formatCountdown,
  formatGb,
  hostFromUrl,
} from "./utils";
import type {
  BookmarkItem,
  BrowserSettings,
  BrowserSnapshot,
  BwLoginItem,
  BwStatus,
  ChromeImportSummary,
  ChromeProfileInfo,
  FindResultsPayload,
  HistoryEntry,
  StatsTickPayload,
  TabInfo,
  UpdateCheckResult,
  UserSnippet,
} from "./types";

const NEWTAB_URL = "about:newtab";

let currentState: BrowserSnapshot | null = null;
let cachedBwStatus: BwStatus | null = null;
let cachedBookmarks: BookmarkItem[] = [];
let sleepFlashTimer: number | null = null;
let toastTimer: number | null = null;
let draggedTabId: string | null = null;
let contextMenuOpen = false;

// Workspace inline creation / rename state
let addingWorkspace = false;
let renamingWorkspaceId: string | null = null;

// Find-in-page state
let findDebounceTimer: number | null = null;
let lastFindQuery = "";

// Omnibox autocomplete state
interface OmniSuggestion {
  kind: "tab" | "link" | "history";
  title: string;
  url: string;
  tabId?: string;
}
let omniSuggestions: OmniSuggestion[] = [];
let omniSelectedIdx = -1;
let omniBarVisible = false;
let omniSearchSeq = 0;

// Command Palette state
let paletteItems: PaletteItem[] = [];
let paletteSelectedIdx = 0;
let paletteSearchSeq = 0;

// Split divider dragging state
let isDraggingSplit = false;
let splitDragRaf: number | null = null;
let pendingSplitRatio: number | null = null;

// DOM refs — top chrome
const appEl = document.getElementById("app") as HTMLDivElement;
const workspaceSwitcherEl = document.getElementById("workspace-switcher") as HTMLDivElement;
const tabListEl = document.getElementById("tab-list") as HTMLDivElement;
const btnNewTab = document.getElementById("btn-new-tab") as HTMLButtonElement;
const btnPrivateTab = document.getElementById("btn-private-tab") as HTMLButtonElement;
const audioPill = document.getElementById("audio-pill") as HTMLDivElement;
const audioPillTitle = document.getElementById("audio-pill-title") as HTMLButtonElement;
const btnAudioToggle = document.getElementById("btn-audio-toggle") as HTMLButtonElement;
const btnAudioSkip = document.getElementById("btn-audio-skip") as HTMLButtonElement;
const btnAudioMute = document.getElementById("btn-audio-mute") as HTMLButtonElement;
const focusPill = document.getElementById("focus-pill") as HTMLButtonElement;
const focusPillText = document.getElementById("focus-pill-text") as HTMLSpanElement;
const ramPillEl = document.getElementById("ram-pill") as HTMLDivElement;
const ramPillText = document.getElementById("ram-pill-text") as HTMLSpanElement;
const btnSleepAll = document.getElementById("btn-sleep-all") as HTMLButtonElement;
const sleepAllLabel = document.getElementById("sleep-all-label") as HTMLSpanElement;

const btnBack = document.getElementById("btn-back") as HTMLButtonElement;
const btnForward = document.getElementById("btn-forward") as HTMLButtonElement;
const btnReload = document.getElementById("btn-reload") as HTMLButtonElement;
const btnHome = document.getElementById("btn-home") as HTMLButtonElement;

const omniboxForm = document.getElementById("omnibox-form") as HTMLFormElement;
const omniboxPrivateBadge = document.getElementById("omnibox-private-badge") as HTMLSpanElement;
const omniboxInput = document.getElementById("omnibox-input") as HTMLInputElement;
const speedPill = document.getElementById("speed-pill") as HTMLButtonElement;
const zoomPill = document.getElementById("zoom-pill") as HTMLButtonElement;
const btnBookmark = document.getElementById("btn-bookmark") as HTMLButtonElement;
const btnReader = document.getElementById("btn-reader") as HTMLButtonElement;
const btnYtLite = document.getElementById("btn-yt-lite") as HTMLButtonElement;
const btnDarkMode = document.getElementById("btn-dark-mode") as HTMLButtonElement;
const bookmarksBar = document.getElementById("bookmarks-bar") as HTMLDivElement;
const bookmarksBarItems = document.getElementById("bookmarks-bar-items") as HTMLDivElement;
const tabContextBackdrop = document.getElementById("tab-context-backdrop") as HTMLDivElement;
const tabContextMenu = document.getElementById("tab-context-menu") as HTMLDivElement;
const toastChip = document.getElementById("toast-chip") as HTMLDivElement;
const loadingBar = document.getElementById("loading-bar") as HTMLDivElement;

const focusBlockedChip = document.getElementById("focus-blocked-chip") as HTMLDivElement;
const focusBlockedText = document.getElementById("focus-blocked-text") as HTMLSpanElement;
const btnFocusNoticeDismiss = document.getElementById("btn-focus-notice-dismiss") as HTMLButtonElement;

const downloadChip = document.getElementById("download-chip") as HTMLDivElement;
const downloadChipIcon = document.getElementById("download-chip-icon") as HTMLSpanElement;
const downloadChipText = document.getElementById("download-chip-text") as HTMLSpanElement;
const btnDlOpen = document.getElementById("btn-dl-open") as HTMLButtonElement;
const btnDlFinder = document.getElementById("btn-dl-finder") as HTMLButtonElement;
const btnDlDismiss = document.getElementById("btn-dl-dismiss") as HTMLButtonElement;

const peekLayer = document.getElementById("peek-layer") as HTMLDivElement;
const peekCard = document.getElementById("peek-card") as HTMLDivElement;
const peekTitleEl = document.getElementById("peek-title") as HTMLSpanElement;
const peekHostEl = document.getElementById("peek-host") as HTMLSpanElement;
const btnPeekPromote = document.getElementById("btn-peek-promote") as HTMLButtonElement;
const btnPeekSplit = document.getElementById("btn-peek-split") as HTMLButtonElement;
const btnPeekClose = document.getElementById("btn-peek-close") as HTMLButtonElement;

const omniboxBar = document.getElementById("omnibox-bar") as HTMLDivElement;
const omniboxSuggestionsEl = document.getElementById("omnibox-suggestions") as HTMLDivElement;

const findBar = document.getElementById("find-bar") as HTMLDivElement;
const findInput = document.getElementById("find-input") as HTMLInputElement;
const findCount = document.getElementById("find-count") as HTMLSpanElement;
const btnFindPrev = document.getElementById("btn-find-prev") as HTMLButtonElement;
const btnFindNext = document.getElementById("btn-find-next") as HTMLButtonElement;
const btnFindClose = document.getElementById("btn-find-close") as HTMLButtonElement;

const splitControls = document.getElementById("split-controls") as HTMLDivElement;
const btnSplitSwap = document.getElementById("btn-split-swap") as HTMLButtonElement;
const btnSplitClose = document.getElementById("btn-split-close") as HTMLButtonElement;
const btnPalette = document.getElementById("btn-palette") as HTMLButtonElement;
const btnSplit = document.getElementById("btn-split") as HTMLButtonElement;

const splitLayer = document.getElementById("split-layer") as HTMLDivElement;
const splitDivider = document.getElementById("split-divider") as HTMLDivElement;
const splitPaneLeft = document.getElementById("split-pane-left") as HTMLDivElement;
const splitPaneRight = document.getElementById("split-pane-right") as HTMLDivElement;

const popupChip = document.getElementById("popup-chip") as HTMLDivElement;
const popupChipText = document.getElementById("popup-chip-text") as HTMLSpanElement;
const btnPopupAllow = document.getElementById("btn-popup-allow") as HTMLButtonElement;
const btnPopupDismiss = document.getElementById("btn-popup-dismiss") as HTMLButtonElement;

const protocolChip = document.getElementById("protocol-chip") as HTMLDivElement;
const protocolChipText = document.getElementById("protocol-chip-text") as HTMLSpanElement;
const btnProtocolAllow = document.getElementById("btn-protocol-allow") as HTMLButtonElement;
const btnProtocolDismiss = document.getElementById("btn-protocol-dismiss") as HTMLButtonElement;

const btnUpdateAdblock = document.getElementById("btn-update-adblock") as HTMLButtonElement;
const adblockUpdateStatus = document.getElementById("adblock-update-status") as HTMLParagraphElement;
const btnCheckUpdates = document.getElementById("btn-check-updates") as HTMLButtonElement;
const updateCheckStatus = document.getElementById("update-check-status") as HTMLParagraphElement;

const bwModeBar = document.getElementById("bw-mode-bar") as HTMLDivElement;
const btnBwModeVault = document.getElementById("btn-bw-mode-vault") as HTMLButtonElement;
const btnBwModeCli = document.getElementById("btn-bw-mode-cli") as HTMLButtonElement;
const btnBwModeWide = document.getElementById("btn-bw-mode-wide") as HTMLButtonElement;
const btnBwModeSleep = document.getElementById("btn-bw-mode-sleep") as HTMLButtonElement;
const btnBwModeClose = document.getElementById("btn-bw-mode-close") as HTMLButtonElement;

const btnPip = document.getElementById("btn-pip") as HTMLButtonElement;
const btnShield = document.getElementById("btn-shield") as HTMLButtonElement;
const shieldCount = document.getElementById("shield-count") as HTMLSpanElement;
const btnYtBlock = document.getElementById("btn-yt-block") as HTMLButtonElement;
const btnBitwarden = document.getElementById("btn-bitwarden") as HTMLButtonElement;
const btnGoogle = document.getElementById("btn-google") as HTMLButtonElement;
const btnSettings = document.getElementById("btn-settings") as HTMLButtonElement;

// DOM refs — viewport surfaces
const viewportSurface = document.getElementById("viewport-surface") as HTMLElement;
const viewNewtab = document.getElementById("view-newtab") as HTMLElement;
const viewPalette = document.getElementById("view-palette") as HTMLElement;
const viewSleeping = document.getElementById("view-sleeping") as HTMLElement;
const viewBitwarden = document.getElementById("view-bitwarden") as HTMLElement;
const viewSettings = document.getElementById("view-settings") as HTMLElement;
const viewStats = document.getElementById("view-stats") as HTMLElement;

const paletteInput = document.getElementById("palette-input") as HTMLInputElement;
const paletteListEl = document.getElementById("palette-list") as HTMLDivElement;
const btnClearHistory = document.getElementById("btn-clear-history") as HTMLButtonElement;

const newtabSearchForm = document.getElementById("newtab-search-form") as HTMLFormElement;
const newtabSearchInput = document.getElementById("newtab-search-input") as HTMLInputElement;
const newtabStats = document.getElementById("newtab-stats") as HTMLDivElement;
const quickLinksGrid = document.getElementById("quick-links-grid") as HTMLDivElement;
const btnToggleAddLink = document.getElementById("btn-toggle-add-link") as HTMLButtonElement;
const addLinkForm = document.getElementById("add-link-form") as HTMLFormElement;
const addLinkTitle = document.getElementById("add-link-title") as HTMLInputElement;
const addLinkUrl = document.getElementById("add-link-url") as HTMLInputElement;

const sleepingTitle = document.getElementById("sleeping-title") as HTMLHeadingElement;
const sleepingUrl = document.getElementById("sleeping-url") as HTMLParagraphElement;
const btnWakeActive = document.getElementById("btn-wake-active") as HTMLButtonElement;

// DOM refs — Bitwarden CLI panel
const bwStatusPill = document.getElementById("bw-status-pill") as HTMLSpanElement;
const bwMessage = document.getElementById("bw-message") as HTMLDivElement;
const btnBwOpenWebvault = document.getElementById("btn-bw-open-webvault") as HTMLButtonElement;
const btnCloseBw = document.getElementById("btn-close-bw") as HTMLButtonElement;
const bwViewMissing = document.getElementById("bw-view-missing") as HTMLDivElement;
const btnBwRefresh = document.getElementById("btn-bw-refresh") as HTMLButtonElement;
const btnBwMissingVault = document.getElementById("btn-bw-missing-vault") as HTMLButtonElement;
const bwLoginForm = document.getElementById("bw-login-form") as HTMLFormElement;
const bwLoginEmail = document.getElementById("bw-login-email") as HTMLInputElement;
const bwLoginPass = document.getElementById("bw-login-pass") as HTMLInputElement;
const bwLoginCode = document.getElementById("bw-login-code") as HTMLInputElement;
const bwLoginServer = document.getElementById("bw-login-server") as HTMLInputElement;
const btnBwLoginSubmit = document.getElementById("btn-bw-login-submit") as HTMLButtonElement;
const bwUnlockForm = document.getElementById("bw-unlock-form") as HTMLFormElement;
const bwLockedEmail = document.getElementById("bw-locked-email") as HTMLElement;
const btnBwTouchIdUnlock = document.getElementById("btn-bw-touchid-unlock") as HTMLButtonElement;
const bwUnlockPass = document.getElementById("bw-unlock-pass") as HTMLInputElement;
const btnBwUnlockSubmit = document.getElementById("btn-bw-unlock-submit") as HTMLButtonElement;
const bwViewUnlocked = document.getElementById("bw-view-unlocked") as HTMLDivElement;
const bwSearchForm = document.getElementById("bw-search-form") as HTMLFormElement;
const bwSearchInput = document.getElementById("bw-search-input") as HTMLInputElement;
const btnBwTouchIdToggle = document.getElementById("btn-bw-touchid-toggle") as HTMLButtonElement;
const btnBwSync = document.getElementById("btn-bw-sync") as HTMLButtonElement;
const btnBwLock = document.getElementById("btn-bw-lock") as HTMLButtonElement;
const bwContextNote = document.getElementById("bw-context-note") as HTMLDivElement;
const bwItemsList = document.getElementById("bw-items-list") as HTMLDivElement;

// DOM refs — Settings panel
const settingsForm = document.getElementById("settings-form") as HTMLFormElement;
const btnCloseSettings = document.getElementById("btn-close-settings") as HTMLButtonElement;
const btnCancelSettings = document.getElementById("btn-cancel-settings") as HTMLButtonElement;
const setAdblock = document.getElementById("set-adblock") as HTMLInputElement;
const setYtAdblock = document.getElementById("set-yt-adblock") as HTMLInputElement;
const setSponsorblock = document.getElementById("set-sponsorblock") as HTMLInputElement;
const setYtShorts = document.getElementById("set-yt-shorts") as HTMLInputElement;
const setYtHome = document.getElementById("set-yt-home") as HTMLInputElement;
const setYtComments = document.getElementById("set-yt-comments") as HTMLInputElement;
const setYtSidebar = document.getElementById("set-yt-sidebar") as HTMLInputElement;
const setVideoMemSaver = document.getElementById("set-video-mem-saver") as HTMLInputElement;
const setVideoMaxQuality = document.getElementById("set-video-max-quality") as HTMLSelectElement;
const setVideoBlock60fps = document.getElementById("set-video-block-60fps") as HTMLInputElement;
const setStripTrackers = document.getElementById("set-strip-trackers") as HTMLInputElement;
const setTrackersHint = document.getElementById("set-trackers-hint") as HTMLParagraphElement;
const setCookieReject = document.getElementById("set-cookie-reject") as HTMLInputElement;
const setPopupBlocker = document.getElementById("set-popup-blocker") as HTMLInputElement;
const setGoogleHint = document.getElementById("set-google-hint") as HTMLParagraphElement;
const btnSettingsGoogle = document.getElementById("btn-settings-google") as HTMLButtonElement;
const setBwUrl = document.getElementById("set-bw-url") as HTMLInputElement;
const setMaxAwake = document.getElementById("set-max-awake") as HTMLInputElement;
const setMaxAwakeVal = document.getElementById("set-max-awake-val") as HTMLSpanElement;
const setIdleMins = document.getElementById("set-idle-mins") as HTMLSelectElement;
const setLowRam = document.getElementById("set-low-ram") as HTMLSelectElement;
const setShowBookmarks = document.getElementById("set-show-bookmarks") as HTMLInputElement;
const setKeyboardHints = document.getElementById("set-keyboard-hints") as HTMLInputElement;
const setBgSleeping = document.getElementById("set-bg-sleeping") as HTMLInputElement;
const setSleepStartup = document.getElementById("set-sleep-startup") as HTMLInputElement;
const btnChromeRefresh = document.getElementById("btn-chrome-refresh") as HTMLButtonElement;
const chromeProfileSelect = document.getElementById("chrome-profile-select") as HTMLSelectElement;
const btnChromeImport = document.getElementById("btn-chrome-import") as HTMLButtonElement;
const ciBookmarks = document.getElementById("ci-bookmarks") as HTMLInputElement;
const ciHistory = document.getElementById("ci-history") as HTMLInputElement;
const ciZooms = document.getElementById("ci-zooms") as HTMLInputElement;
const ciSearch = document.getElementById("ci-search") as HTMLInputElement;
const ciQuicklinks = document.getElementById("ci-quicklinks") as HTMLInputElement;
const ciExtensions = document.getElementById("ci-extensions") as HTMLInputElement;
const ciWorkspace = document.getElementById("ci-workspace") as HTMLInputElement;
const chromeImportStatus = document.getElementById("chrome-import-status") as HTMLParagraphElement;
const setSearchEngine = document.getElementById("set-search-engine") as HTMLSelectElement;
const setKeepAwake = document.getElementById("set-keep-awake") as HTMLInputElement;
const setFocusDomains = document.getElementById("set-focus-domains") as HTMLInputElement;
const userscriptsListEl = document.getElementById("userscripts-list") as HTMLDivElement;
const btnUsFolder = document.getElementById("btn-us-folder") as HTMLButtonElement;
const btnUsReload = document.getElementById("btn-us-reload") as HTMLButtonElement;
const usDomainInput = document.getElementById("us-domain") as HTMLInputElement;
const usKindSelect = document.getElementById("us-kind") as HTMLSelectElement;
const usCodeTextarea = document.getElementById("us-code") as HTMLTextAreaElement;
const btnUsSave = document.getElementById("btn-us-save") as HTMLButtonElement;

let currentAudioTabId: string | null = null;
let currentLatestDownloadId: number | null = null;
let currentLatestDownloadPath: string | null = null;

function getActiveTab(snap: BrowserSnapshot): TabInfo | undefined {
  return snap.tabs.find((t) => t.id === snap.active_tab_id);
}

function showBwMessage(text: string | null, kind: "info" | "error" | "good" = "info"): void {
  if (!text) {
    bwMessage.classList.add("hidden");
    bwMessage.textContent = "";
    bwMessage.className = "bw-message hidden";
    return;
  }
  bwMessage.textContent = text;
  bwMessage.className = `bw-message${kind === "error" ? " error" : kind === "good" ? " good" : ""}`;
}

function renderWorkspaces(snap: BrowserSnapshot): void {
  workspaceSwitcherEl.innerHTML = "";

  for (const ws of snap.workspaces) {
    if (renamingWorkspaceId === ws.id) {
      const inp = document.createElement("input");
      inp.className = "ws-inline-input";
      inp.value = ws.name;
      inp.maxLength = 20;
      const finish = (save: boolean) => {
        const val = inp.value.trim();
        renamingWorkspaceId = null;
        if (save && val && val !== ws.name) {
          void invoke("rename_workspace", { workspaceId: ws.id, name: val });
        } else if (currentState) {
          renderWorkspaces(currentState);
        }
      };
      inp.addEventListener("keydown", (e) => {
        if (e.key === "Enter") {
          e.preventDefault();
          finish(true);
        } else if (e.key === "Escape") {
          e.preventDefault();
          finish(false);
        }
      });
      inp.addEventListener("blur", () => finish(true));
      workspaceSwitcherEl.appendChild(inp);
      requestAnimationFrame(() => {
        inp.focus();
        inp.select();
      });
      continue;
    }

    const isActive = ws.id === snap.active_workspace_id;
    const count = snap.tabs.filter((t) => t.workspace_id === ws.id).length;

    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = `ws-pill${isActive ? " active" : ""}`;
    btn.title = `${ws.name} Space (${count} tab${count === 1 ? "" : "s"}) · Double-click to rename · ⌘⇧[ / ⌘⇧]`;

    const dot = document.createElement("span");
    dot.className = "ws-dot";
    dot.style.background = ws.color || "#38bdf8";

    const label = document.createElement("span");
    label.textContent = ws.name;

    const cnt = document.createElement("span");
    cnt.className = "ws-count";
    cnt.textContent = String(count);

    btn.appendChild(dot);
    btn.appendChild(label);
    if (ws.isolated_profile && ws.id !== "ws-work") {
      const iso = document.createElement("span");
      iso.className = "ws-iso-icon";
      iso.textContent = "·";
      iso.title = "Isolated cookie profile";
      btn.appendChild(iso);
    }
    btn.appendChild(cnt);

    btn.addEventListener("click", () => {
      if (!isActive) {
        void invoke("switch_workspace", { workspaceId: ws.id });
      }
    });
    btn.addEventListener("dblclick", (e) => {
      e.stopPropagation();
      renamingWorkspaceId = ws.id;
      renderWorkspaces(snap);
    });
    btn.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      if (snap.workspaces.length > 1 && confirm(`Delete "${ws.name}" workspace? Its tabs will move safely to another space.`)) {
        void invoke("delete_workspace", { workspaceId: ws.id });
      }
    });

    workspaceSwitcherEl.appendChild(btn);
  }

  if (addingWorkspace) {
    const inp = document.createElement("input");
    inp.className = "ws-inline-input";
    inp.placeholder = "Space name…";
    inp.maxLength = 20;
    const finish = (create: boolean) => {
      const val = inp.value.trim();
      addingWorkspace = false;
      if (create && val) {
        void invoke("create_workspace", { name: val, color: null });
      } else if (currentState) {
        renderWorkspaces(currentState);
      }
    };
    inp.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        finish(true);
      } else if (e.key === "Escape") {
        e.preventDefault();
        finish(false);
      }
    });
    inp.addEventListener("blur", () => finish(true));
    workspaceSwitcherEl.appendChild(inp);
    requestAnimationFrame(() => inp.focus());
  } else {
    const addBtn = document.createElement("button");
    addBtn.type = "button";
    addBtn.className = "ws-add-btn";
    addBtn.title = "Create new Workspace";
    addBtn.textContent = "+";
    addBtn.addEventListener("click", () => {
      addingWorkspace = true;
      renderWorkspaces(snap);
    });
    workspaceSwitcherEl.appendChild(addBtn);
  }
}

function renderTabs(snap: BrowserSnapshot): void {
  tabListEl.innerHTML = "";
  const workspaceTabs = snap.tabs.filter((t) => t.workspace_id === snap.active_workspace_id);
  const hasSplit = Boolean(snap.split_tab_id);

  for (const tab of workspaceTabs) {
    const isActive = tab.id === snap.active_tab_id;
    const isSplitRight = tab.id === snap.split_tab_id;
    const isSleeping = tab.status === "sleeping";
    const isNewTab = tab.url === NEWTAB_URL;

    const el = document.createElement("div");
    el.className = `tab${isActive ? " active" : ""}${isSplitRight ? " split-secondary" : ""}${isSleeping ? " sleeping" : ""}${tab.pinned ? " pinned" : ""}${tab.private ? " private-tab" : ""}`;
    el.setAttribute("role", "tab");
    el.setAttribute("aria-selected", String(isActive));
    el.title = isSleeping
      ? `${tab.title} (Sleeping — 0 MB RAM. Click to wake · ⌥+Click for Split View)`
      : `${tab.title}${tab.private ? " · Private Ephemeral Container" : ""}${tab.pinned ? " · Keep-Awake Pinned" : ""} · ⌥+Click for Split View`;

    if (tab.private) {
      const privIcon = document.createElement("span");
      privIcon.className = "tab-private-badge";
      privIcon.textContent = "◉";
      privIcon.title = "Private Ephemeral Container (zero cookies/history saved)";
      el.appendChild(privIcon);
    } else if (isSleeping) {
      const moon = document.createElement("span");
      moon.className = "tab-moon";
      moon.textContent = "☾";
      el.appendChild(moon);
    } else {
      const dot = document.createElement("span");
      dot.className = `tab-dot ${tab.loading ? "loading" : isNewTab ? "newtab" : "awake"}`;
      el.appendChild(dot);
    }

    if (hasSplit && (isActive || isSplitRight)) {
      const tag = document.createElement("span");
      tag.className = "tab-split-tag";
      tag.textContent = isActive ? "L" : "R";
      el.appendChild(tag);
    }

    const titleSpan = document.createElement("span");
    titleSpan.className = "tab-title";
    titleSpan.textContent = tab.title || "Untitled";
    el.appendChild(titleSpan);

    if (tab.keep_awake) {
      const lockBadge = document.createElement("span");
      lockBadge.className = "tab-keep-awake-badge";
      lockBadge.textContent = "●";
      lockBadge.title = "Locked awake (will not auto-sleep)";
      el.appendChild(lockBadge);
    }

    el.draggable = true;
    el.addEventListener("dragstart", (e) => {
      draggedTabId = tab.id;
      el.classList.add("dragging");
      if (e.dataTransfer) {
        e.dataTransfer.effectAllowed = "move";
        e.dataTransfer.setData("text/plain", tab.id);
      }
    });
    el.addEventListener("dragend", () => {
      draggedTabId = null;
      el.classList.remove("dragging");
      document.querySelectorAll(".tab.drag-over-left").forEach((n) => n.classList.remove("drag-over-left"));
    });
    el.addEventListener("dragover", (e) => {
      if (!draggedTabId || draggedTabId === tab.id) return;
      e.preventDefault();
      el.classList.add("drag-over-left");
    });
    el.addEventListener("dragleave", () => {
      el.classList.remove("drag-over-left");
    });
    el.addEventListener("drop", (e) => {
      e.preventDefault();
      el.classList.remove("drag-over-left");
      const fromId = draggedTabId || e.dataTransfer?.getData("text/plain");
      if (fromId && fromId !== tab.id) {
        void invoke("reorder_tab", { tabId: fromId, targetTabId: tab.id });
      }
    });
    el.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      e.stopPropagation();
      openTabContextMenu(tab, e.clientX, e.clientY);
    });

    const actions = document.createElement("div");
    actions.className = "tab-actions";

    // 1-click Split View pin button on non-active tabs
    if (!isActive) {
      const splitBtn = document.createElement("button");
      splitBtn.className = "tab-mini-btn split-trigger";
      splitBtn.type = "button";
      splitBtn.title = isSplitRight
        ? "Close Split View"
        : "Open side-by-side in Split View (⌥+Click)";
      splitBtn.innerHTML = `<svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><rect x="3" y="4" width="18" height="16" rx="2"/><line x1="12" y1="4" x2="12" y2="20"/></svg>`;
      splitBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        void invoke("set_split_tab", { tabId: isSplitRight ? null : tab.id });
      });
      actions.appendChild(splitBtn);
    }

    // Audio playing badge & 1-click mute/unmute button (for awake web tabs)
    if (!isNewTab && !isSleeping) {
      const audioBtn = document.createElement("button");
      audioBtn.className = `tab-mini-btn audio-btn${tab.muted ? " muted" : tab.playing_audio ? " playing" : ""}`;
      audioBtn.type = "button";
      audioBtn.title = tab.muted
        ? "Unmute tab (⌘⇧M)"
        : tab.playing_audio
          ? "Playing audio — click to mute (⌘⇧M)"
          : "Mute tab (⌘⇧M)";
      audioBtn.innerHTML = tab.muted
        ? `<svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><line x1="23" y1="9" x2="17" y2="15"/><line x1="17" y1="9" x2="23" y2="15"/></svg>`
        : `<svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>`;
      audioBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        void invoke("toggle_mute_tab", { tabId: tab.id });
      });
      actions.appendChild(audioBtn);
    }

    if (!isNewTab) {
      const pinBtn = document.createElement("button");
      pinBtn.className = `tab-mini-btn${tab.pinned ? " pinned-on" : ""}`;
      pinBtn.type = "button";
      pinBtn.title = tab.pinned
        ? "Unpin (allow auto-sleep)"
        : "Pin / Keep Awake (prevent auto-sleep)";
      pinBtn.innerHTML = `<svg width="11" height="11" viewBox="0 0 24 24" fill="${tab.pinned ? "currentColor" : "none"}" stroke="currentColor" stroke-width="2.2"><path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V17h14v-1.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V6a1 1 0 0 1 1-1h.5V3h-9v2H8a1 1 0 0 1 1 1z"/></svg>`;
      pinBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        void invoke("toggle_pin_tab", { tabId: tab.id });
      });
      actions.appendChild(pinBtn);
    }

    if (!isNewTab && !isSleeping) {
      const sleepBtn = document.createElement("button");
      sleepBtn.className = "tab-mini-btn sleep-trigger";
      sleepBtn.type = "button";
      sleepBtn.title = "Sleep this tab now (free RAM)";
      sleepBtn.innerHTML = `<svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>`;
      sleepBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        void invoke("sleep_tab", { tabId: tab.id });
      });
      actions.appendChild(sleepBtn);
    }

    const closeBtn = document.createElement("button");
    closeBtn.className = `tab-mini-btn close-trigger${isActive ? " always-visible" : ""}`;
    closeBtn.type = "button";
    closeBtn.title = "Close tab (⌘W)";
    closeBtn.textContent = "×";
    closeBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      void invoke("close_tab", { tabId: tab.id });
    });
    actions.appendChild(closeBtn);

    el.appendChild(actions);

    el.addEventListener("click", (e) => {
      if (e.altKey && !isActive) {
        e.preventDefault();
        void invoke("set_split_tab", { tabId: isSplitRight ? null : tab.id });
      } else {
        void invoke("switch_tab", { tabId: tab.id });
      }
    });

    el.addEventListener("auxclick", (e) => {
      if (e.button === 1) {
        e.preventDefault();
        void invoke("close_tab", { tabId: tab.id });
      }
    });

    tabListEl.appendChild(el);
    if (isActive) {
      requestAnimationFrame(() => el.scrollIntoView({ inline: "nearest", block: "nearest" }));
    }
  }
}

function renderRamPill(snap: BrowserSnapshot): void {
  const { awake_tabs, sleeping_tabs, max_awake_tabs, system_free_mb, low_ram_active } = snap.stats;
  const parts = [`${awake_tabs}/${max_awake_tabs} awake`];
  if (sleeping_tabs > 0) {
    parts.push(`${sleeping_tabs} asleep`);
  }
  if (system_free_mb !== null && system_free_mb > 0) {
    parts.push(`${formatGb(system_free_mb)} free`);
  }
  if (low_ram_active) {
    parts.push("Low RAM Guard");
  }
  ramPillText.textContent = parts.join(" · ");
  ramPillEl.classList.toggle("warn", awake_tabs >= max_awake_tabs && !low_ram_active);
  ramPillEl.classList.toggle("low-ram", low_ram_active);
}

function renderAudioAndFocusPills(snap: BrowserSnapshot): void {
  // Floating Mini Audio Controller: prefer any background tab playing audio, or active tab if playing
  const bgAudio = snap.tabs.find(
    (t) =>
      t.status === "awake" &&
      t.playing_audio &&
      !t.muted &&
      t.id !== snap.active_tab_id,
  );
  const activeAudio = snap.tabs.find(
    (t) =>
      t.status === "awake" &&
      t.playing_audio &&
      !t.muted &&
      t.id === snap.active_tab_id,
  );
  const audioTab = bgAudio ?? activeAudio ?? null;
  currentAudioTabId = audioTab ? audioTab.id : null;
  audioPill.classList.toggle("hidden", !audioTab);
  if (audioTab) {
    audioPillTitle.textContent = audioTab.title || hostFromUrl(audioTab.url);
    audioPill.title = `Playing audio in "${audioTab.title}" — click title to jump to tab`;
  }

  // Focus / Pomodoro Timer Pill (hidden when idle to keep tab strip quiet; start via ⌘K)
  const f = snap.focus;
  focusPill.classList.toggle("active", f.active);
  focusPill.classList.toggle("hidden", !f.active);
  if (f.active) {
    focusPillText.textContent = formatCountdown(f.remaining_secs);
    focusPill.title = `Focus Mode active (${formatCountdown(f.remaining_secs)} left) — click to stop early`;
  } else {
    focusPillText.textContent = "Focus";
  }
}

function renderToolbar(snap: BrowserSnapshot): void {
  const active = getActiveTab(snap);
  const isWebTab = Boolean(active && active.url !== NEWTAB_URL && active.status === "awake");

  renderAudioAndFocusPills(snap);

  if (document.activeElement !== omniboxInput) {
    omniboxInput.value = !active || active.url === NEWTAB_URL ? "" : active.url;
  }

  // Ephemeral Private container chrome tint
  const isPrivate = Boolean(active?.private);
  omniboxForm.classList.toggle("private-mode", isPrivate);
  omniboxPrivateBadge.classList.toggle("hidden", !isPrivate);

  // Video Speed pill (show on active web tab)
  const rate = active?.playback_rate ?? 1.0;
  const speedNonDefault = Math.abs(rate - 1.0) > 0.01;
  speedPill.classList.toggle("hidden", !isWebTab);
  speedPill.classList.toggle("active", speedNonDefault);
  speedPill.textContent = `${Number(rate.toFixed(2))}×`;

  // Page Zoom indicator pill inside omnibox
  const zoomPct = Math.round((active?.zoom ?? 1) * 100);
  const showZoom = Boolean(isWebTab && zoomPct !== 100);
  zoomPill.classList.toggle("hidden", !showZoom);
  if (showZoom) {
    zoomPill.textContent = `${zoomPct}%`;
  }

  // Bookmark star & Reader Mode & Per-Site Dark Mode omnibox toggles
  const isBookmarked = Boolean(
    active && isWebTab && cachedBookmarks.some((b) => b.url === active.url),
  );
  btnBookmark.classList.toggle("hidden", !isWebTab);
  btnBookmark.classList.toggle("bookmarked", isBookmarked);
  btnBookmark.title = isBookmarked ? "Remove bookmark (⌘D)" : "Bookmark this page (⌘D)";

  btnReader.classList.toggle("hidden", !isWebTab);
  btnReader.classList.toggle("active", Boolean(active?.reader_mode));

  const isYtVideo =
    Boolean(active && isWebTab) &&
    /^https?:\/\/([^/]*\.)?(youtube\.com|youtube-nocookie\.com|youtu\.be)\//i.test(active!.url) &&
    (/\/watch\?.*v=/.test(active!.url) ||
      /\/embed\/[A-Za-z0-9_-]{11}/.test(active!.url) ||
      /\/shorts\/[A-Za-z0-9_-]{11}/.test(active!.url) ||
      /youtu\.be\/[A-Za-z0-9_-]{11}/.test(active!.url));
  const isYtEmbed = isYtVideo && /\/embed\/[A-Za-z0-9_-]{11}/.test(active!.url);
  const isYtLiteActive = Boolean(active?.yt_lite_mode) || isYtEmbed;
  btnYtLite.classList.toggle("hidden", !isYtVideo);
  btnYtLite.classList.toggle("active", isYtLiteActive);
  btnYtLite.title = isYtLiteActive
    ? "Exit Lite YouTube Mode (⌘⇧Y)"
    : "Lite YouTube Mode — full-viewport low-RAM player (⌘⇧Y)";

  renderBookmarksBar(snap);

  const activeHost = active && isWebTab ? hostFromUrl(active.url).toLowerCase() : "";
  const isDarkOn = Boolean(
    activeHost &&
      snap.settings.dark_mode_domains.some(
        (d) => activeHost === d.toLowerCase() || activeHost.endsWith(`.${d.toLowerCase()}`),
      ),
  );
  btnDarkMode.classList.toggle("hidden", !isWebTab);
  btnDarkMode.classList.toggle("active", isDarkOn);

  // Focus blocked notice chip
  if (snap.focus_blocked_notice) {
    focusBlockedChip.classList.remove("hidden");
    focusBlockedText.textContent = `Blocked ${snap.focus_blocked_notice} (Focus)`;
  } else {
    focusBlockedChip.classList.add("hidden");
  }

  // Native Downloads chip (shows latest active or completed download)
  const latestDl = snap.downloads[0] ?? null;
  if (latestDl) {
    currentLatestDownloadId = latestDl.id;
    currentLatestDownloadPath = latestDl.path;
    downloadChip.classList.remove("hidden");
    downloadChip.classList.toggle("downloading", latestDl.status === "downloading");
    downloadChip.classList.toggle("failed", latestDl.status === "failed");
    downloadChipIcon.textContent =
      latestDl.status === "downloading" ? "↓" : latestDl.status === "completed" ? "✓" : "!";
    const sizeLabel =
      latestDl.status === "completed" && latestDl.size_bytes
        ? ` (${formatBytes(latestDl.size_bytes)})`
        : "";
    downloadChipText.textContent = `${latestDl.filename}${sizeLabel}`;
    downloadChip.title = latestDl.path;
    btnDlOpen.classList.toggle("hidden", latestDl.status !== "completed");
    btnDlFinder.classList.toggle("hidden", latestDl.status !== "completed");
  } else {
    currentLatestDownloadId = null;
    currentLatestDownloadPath = null;
    downloadChip.classList.add("hidden");
  }

  // Split View toolbar controls
  const hasSplit = Boolean(snap.split_tab_id);
  splitControls.classList.toggle("hidden", !hasSplit);
  btnSplit.classList.toggle("active", hasSplit);
  btnPalette.classList.toggle("active", snap.overlay_panel === "palette");

  // Find in Page sub-bar
  const showFind = snap.find_bar_open && !snap.overlay_open && !snap.peek_url;
  findBar.classList.toggle("hidden", !showFind);
  appEl.classList.toggle("has-find-bar", showFind);

  loadingBar.classList.toggle("active", Boolean(active?.loading));

  // AdBlock + Popup Shield button
  const shieldActive = snap.settings.adblock_enabled;
  const hostPaused = Boolean(
    activeHost &&
      snap.settings.adblock_paused_domains.some(
        (d) => activeHost === d.toLowerCase() || activeHost.endsWith(`.${d.toLowerCase()}`),
      ),
  );
  btnShield.classList.toggle("on", shieldActive && !hostPaused);
  btnShield.classList.toggle("paused", hostPaused);
  btnShield.title = hostPaused
    ? `AdBlock paused on ${activeHost} (right-click or Shift+click to resume)`
    : shieldActive
      ? `WebKit AdBlock: ON · Popup Blocker: ${snap.settings.strict_popup_blocker ? "Strict" : "Standard"} (click: toggle global · right-click: pause on site)`
      : "WebKit AdBlock: OFF (click to enable)";
  shieldCount.textContent = String(snap.stats.blocked_popups_count);

  // YouTube AdBlock toggle pill
  const ytOn = snap.settings.youtube_adblock_enabled;
  btnYtBlock.classList.toggle("on", ytOn);
  btnYtBlock.title = ytOn
    ? "YouTube AdBlock: ON (click to toggle)"
    : "YouTube AdBlock: OFF (click to enable)";

  // Bitwarden toolbar button & compact mode switcher
  const bwOpen = snap.bitwarden_drawer_open || snap.overlay_panel === "bitwarden";
  btnBitwarden.classList.toggle("on", bwOpen);
  btnBitwarden.title = snap.bitwarden_vault_awake
    ? "Bitwarden Vault (Connected — click to show/hide, ⌘⇧B)"
    : "Bitwarden Vault & Autofill (⌘⇧B)";
  bwModeBar.classList.toggle("hidden", !bwOpen);
  btnBwModeVault.classList.toggle("active", snap.bitwarden_drawer_open);
  btnBwModeCli.classList.toggle("active", snap.overlay_panel === "bitwarden");
  btnBwModeWide.classList.toggle("hidden", !snap.bitwarden_drawer_open);
  btnBwModeWide.classList.toggle("active", snap.bitwarden_drawer_wide);
  btnBwModeWide.textContent = snap.bitwarden_drawer_wide ? "⤡" : "⤢";
  btnBwModeWide.title = snap.bitwarden_drawer_wide
    ? "Shrink Bitwarden drawer back to side-by-side"
    : "Expand Bitwarden drawer wide (100% scale)";
  btnBwModeSleep.classList.toggle("hidden", !snap.bitwarden_vault_awake);

  // Google Account indicator
  btnGoogle.classList.toggle("connected", snap.google_signed_in);
  btnGoogle.title = snap.google_signed_in
    ? "Google Account: Connected (click to open My Account)"
    : "Sign in to your Google Account (YouTube, Gmail, Drive)";

  // Blocked popup chip
  if (snap.last_blocked_popup) {
    popupChip.classList.remove("hidden");
    popupChipText.textContent = `Blocked ${snap.last_blocked_popup.host}`;
    popupChip.title = snap.last_blocked_popup.url;
  } else {
    popupChip.classList.add("hidden");
  }

  // External protocol handoff chip (mailto:, slack://, zoommtg:, etc.)
  if (snap.pending_external_protocol) {
    protocolChip.classList.remove("hidden");
    protocolChipText.textContent = `Open ${snap.pending_external_protocol.scheme} link?`;
    protocolChip.title = snap.pending_external_protocol.url;
  } else {
    protocolChip.classList.add("hidden");
  }

  btnSettings.classList.toggle("active", snap.overlay_panel === "settings");
}

function renderSplitPanePlaceholder(
  container: HTMLDivElement,
  tab: TabInfo | undefined,
  isRightPane: boolean,
  snap: BrowserSnapshot,
): void {
  const needsPlaceholder = !tab || tab.url === NEWTAB_URL || tab.status === "sleeping";
  container.classList.toggle("hidden", !needsPlaceholder);
  if (!needsPlaceholder || !tab) {
    container.innerHTML = "";
    return;
  }

  container.innerHTML = "";
  const heading = document.createElement("h3");
  heading.textContent =
    tab.status === "sleeping"
      ? `${tab.title} (Sleeping)`
      : isRightPane
        ? "Right Split Pane"
        : "Left Split Pane";

  const sub = document.createElement("p");
  sub.textContent =
    tab.status === "sleeping"
      ? tab.url
      : "Enter a URL or search query to load into this pane side-by-side.";

  container.appendChild(heading);
  container.appendChild(sub);

  if (tab.status === "sleeping") {
    const wakeBtn = document.createElement("button");
    wakeBtn.type = "button";
    wakeBtn.className = "primary-btn";
    wakeBtn.textContent = "Wake Pane";
    wakeBtn.addEventListener("click", () => {
      void invoke("set_split_tab", { tabId: tab.id });
    });
    container.appendChild(wakeBtn);
    return;
  }

  const form = document.createElement("form");
  form.className = "split-quick-form";
  const input = document.createElement("input");
  input.type = "text";
  input.placeholder = "Search or enter URL…";
  const goBtn = document.createElement("button");
  goBtn.type = "submit";
  goBtn.className = "primary-btn";
  goBtn.textContent = "Go";
  form.appendChild(input);
  form.appendChild(goBtn);

  const navigateThisPane = async (val: string) => {
    if (!val.trim()) return;
    if (isRightPane) {
      await invoke("swap_split_panes");
      await invoke("navigate_active", { input: val.trim() });
      await invoke("swap_split_panes");
    } else {
      await invoke("navigate_active", { input: val.trim() });
    }
  };

  form.addEventListener("submit", (e) => {
    e.preventDefault();
    void navigateThisPane(input.value);
  });
  container.appendChild(form);

  if (snap.settings.quick_links.length > 0) {
    const linksWrap = document.createElement("div");
    linksWrap.className = "split-quick-links";
    for (const ql of snap.settings.quick_links.slice(0, 6)) {
      const chip = document.createElement("button");
      chip.type = "button";
      chip.className = "secondary-btn";
      chip.style.padding = "5px 10px";
      chip.style.fontSize = "11.5px";
      chip.textContent = ql.title;
      chip.addEventListener("click", () => {
        void navigateThisPane(ql.url);
      });
      linksWrap.appendChild(chip);
    }
    container.appendChild(linksWrap);
  }
}

function positionSplitLayer(snap: BrowserSnapshot, ratioOverride?: number): void {
  const showSplit = Boolean(snap.split_tab_id) && !snap.overlay_open;
  splitLayer.classList.toggle("hidden", !showSplit);
  if (!showSplit) return;

  const w = window.innerWidth;
  const drawerW = computeDrawerWidth(w, snap.bitwarden_drawer_open, snap.bitwarden_drawer_wide);
  const contentW = Math.max(w - drawerW, 180);
  const dividerW = 6;
  const ratio = Math.min(0.75, Math.max(0.25, ratioOverride ?? snap.split_ratio ?? 0.5));
  const maxLeft = Math.max(contentW - 200 - dividerW, 200);
  const leftW = Math.min(Math.max(contentW * ratio - dividerW / 2, 200), maxLeft);
  const rightX = leftW + dividerW;
  const rightW = Math.max(contentW - rightX, 160);

  splitLayer.style.right = `${drawerW}px`;
  splitDivider.style.left = `${leftW}px`;
  splitPaneLeft.style.left = "0px";
  splitPaneLeft.style.width = `${leftW}px`;
  splitPaneRight.style.left = `${rightX}px`;
  splitPaneRight.style.width = `${rightW}px`;
}

function positionPeekLayer(snap: BrowserSnapshot): void {
  const showPeek = Boolean(snap.peek_url) && !snap.overlay_open;
  peekLayer.classList.toggle("hidden", !showPeek);
  if (!showPeek || !snap.peek_url) return;

  const w = window.innerWidth;
  const h = window.innerHeight;
  const topH = 78 + (omniBarVisible ? 36 : 0);
  const cardW = Math.min(Math.max(Math.min(w * 0.8, 1040), 520), Math.max(w - 48, 320));
  const cardX = Math.max((w - cardW) / 2, 16);
  const cardTop = 24;
  const cardH = Math.max(h - topH - cardTop - 28, 244);

  peekCard.style.left = `${cardX}px`;
  peekCard.style.top = `${cardTop}px`;
  peekCard.style.width = `${cardW}px`;
  peekCard.style.height = `${cardH}px`;

  peekTitleEl.textContent = snap.peek_title || hostFromUrl(snap.peek_url);
  peekHostEl.textContent = hostFromUrl(snap.peek_url);
}

function renderSurface(snap: BrowserSnapshot): void {
  const active = getActiveTab(snap);
  const splitTab = snap.split_tab_id
    ? snap.tabs.find((t) => t.id === snap.split_tab_id)
    : undefined;
  const showPeek = Boolean(snap.peek_url) && !snap.overlay_open;
  const hasSplit = Boolean(splitTab) && !snap.overlay_open && !showPeek;

  const showSettings = snap.overlay_panel === "settings";
  const showBitwarden = snap.overlay_panel === "bitwarden";
  const showPalette = snap.overlay_panel === "palette";
  const showStats = snap.overlay_panel === "stats";
  const showNewTab =
    !showSettings &&
    !showBitwarden &&
    !showPalette &&
    !showStats &&
    !showPeek &&
    !hasSplit &&
    (!active || active.url === NEWTAB_URL);
  const showSleeping =
    !showSettings &&
    !showBitwarden &&
    !showPalette &&
    !showStats &&
    !showPeek &&
    !hasSplit &&
    Boolean(active && active.url !== NEWTAB_URL && active.status === "sleeping");

  const anySurface = showSettings || showBitwarden || showPalette || showStats || showNewTab || showSleeping;
  viewportSurface.classList.toggle("hidden", !anySurface);
  viewSettings.classList.toggle("hidden", !showSettings);
  viewBitwarden.classList.toggle("hidden", !showBitwarden);
  viewPalette.classList.toggle("hidden", !showPalette);
  viewStats.classList.toggle("hidden", !showStats);
  viewNewtab.classList.toggle("hidden", !showNewTab);
  viewSleeping.classList.toggle("hidden", !showSleeping);

  positionPeekLayer(snap);
  positionSplitLayer(snap);
  if (hasSplit) {
    renderSplitPanePlaceholder(splitPaneLeft, active, false, snap);
    renderSplitPanePlaceholder(splitPaneRight, splitTab, true, snap);
  }

  if (showNewTab) {
    renderNewTab(snap);
  }
  if (showSleeping && active) {
    sleepingTitle.textContent = active.title || "Tab is asleep";
    sleepingUrl.textContent = active.url;
  }
}

function renderNewTab(snap: BrowserSnapshot): void {
  const clockEl = document.getElementById("newtab-clock");
  const greetEl = document.getElementById("newtab-greeting");
  if (clockEl) {
    const now = new Date();
    clockEl.textContent = now.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    if (greetEl) {
      const hr = now.getHours();
      greetEl.textContent = hr < 12 ? "Good morning" : hr < 18 ? "Good afternoon" : "Good evening";
    }
  }

  const { awake_tabs, sleeping_tabs, blocked_popups_count, system_free_mb } = snap.stats;
  const freeLabel = system_free_mb ? `${formatGb(system_free_mb)} free` : "—";
  const adLabel = snap.settings.adblock_enabled ? "AdBlock on" : "AdBlock off";
  newtabStats.innerHTML = `
    <span class="nt-meta-item">${awake_tabs}/${snap.settings.max_awake_tabs} awake</span>
    <span class="nt-meta-sep">·</span>
    <span class="nt-meta-item">${sleeping_tabs} asleep</span>
    <span class="nt-meta-sep">·</span>
    <span class="nt-meta-item">${adLabel} (${blocked_popups_count} blocked)</span>
    <span class="nt-meta-sep">·</span>
    <span class="nt-meta-item">${freeLabel}</span>
  `;

  quickLinksGrid.innerHTML = "";
  for (const link of snap.settings.quick_links) {
    const card = document.createElement("div");
    card.className = "quick-link";

    const badge = document.createElement("div");
    badge.className = "quick-link-badge";
    badge.style.background = link.accent || "#38bdf8";
    badge.textContent = link.title.slice(0, 1).toUpperCase();

    const title = document.createElement("div");
    title.className = "quick-link-title";
    title.textContent = link.title;

    const host = document.createElement("div");
    host.className = "quick-link-host";
    host.textContent = hostFromUrl(link.url);

    const rm = document.createElement("button");
    rm.className = "quick-link-remove";
    rm.type = "button";
    rm.title = "Remove shortcut";
    rm.textContent = "×";
    rm.addEventListener("click", (e) => {
      e.stopPropagation();
      void invoke("remove_quick_link", { url: link.url });
    });

    card.appendChild(badge);
    card.appendChild(title);
    card.appendChild(host);
    card.appendChild(rm);

    card.addEventListener("click", () => {
      void invoke("navigate_active", { input: link.url });
    });

    quickLinksGrid.appendChild(card);
  }
}

async function refreshUserscriptsList(): Promise<void> {
  try {
    const list = await invoke<UserSnippet[]>("list_userscripts");
    renderUserscriptsList(list);
  } catch {
    renderUserscriptsList([]);
  }
}

function renderUserscriptsList(snippets: UserSnippet[]): void {
  userscriptsListEl.innerHTML = "";
  if (snippets.length === 0) {
    userscriptsListEl.innerHTML = `<div class="setting-hint">No custom snippets yet. Add one below or drop .css/.js files into the folder.</div>`;
    return;
  }
  for (const s of snippets) {
    const row = document.createElement("div");
    row.className = "us-item";

    const meta = document.createElement("div");
    meta.className = "us-item-meta";

    const tag = document.createElement("span");
    tag.className = `us-kind-tag${s.kind === "js" ? " js" : ""}`;
    tag.textContent = s.kind;

    const name = document.createElement("span");
    name.textContent = s.filename;

    meta.appendChild(tag);
    meta.appendChild(name);

    const del = document.createElement("button");
    del.type = "button";
    del.className = "secondary-btn mini";
    del.textContent = "Delete";
    del.addEventListener("click", async () => {
      try {
        const next = await invoke<UserSnippet[]>("delete_userscript", { filename: s.filename });
        renderUserscriptsList(next);
      } catch {
        // ignore
      }
    });

    row.appendChild(meta);
    row.appendChild(del);
    userscriptsListEl.appendChild(row);
  }
}

function populateSettingsForm(snap: BrowserSnapshot): void {
  const { settings, google_signed_in, stats } = snap;
  setAdblock.checked = settings.adblock_enabled;
  setYtAdblock.checked = settings.youtube_adblock_enabled;
  setSponsorblock.checked = settings.sponsorblock_enabled;
  setYtShorts.checked = settings.hide_youtube_shorts;
  setYtHome.checked = settings.yt_hide_home_feed;
  setYtComments.checked = settings.yt_hide_comments;
  setYtSidebar.checked = settings.yt_hide_sidebar;
  setVideoMemSaver.checked = settings.video_memory_saver !== false;
  setVideoMaxQuality.value = settings.video_max_quality || "1080p";
  setVideoBlock60fps.checked = Boolean(settings.video_block_60fps);
  setStripTrackers.checked = settings.strip_tracking_params;
  setTrackersHint.textContent = `Automatically strips ?utm_*, fbclid, gclid, si= before navigating (${stats.stripped_trackers_count} stripped this session).`;
  setCookieReject.checked = settings.auto_reject_cookies;
  setPopupBlocker.checked = settings.strict_popup_blocker;
  setBwUrl.value = settings.bitwarden_url || "https://vault.bitwarden.com";
  setMaxAwake.value = String(settings.max_awake_tabs);
  setMaxAwakeVal.textContent = String(settings.max_awake_tabs);
  setIdleMins.value = String(settings.idle_sleep_minutes);
  setLowRam.value = String(settings.low_ram_sleep_mb);
  setShowBookmarks.checked = Boolean(settings.show_bookmarks_bar);
  setKeyboardHints.checked = settings.keyboard_hints_enabled !== false;
  setBgSleeping.checked = Boolean(settings.background_tabs_open_sleeping);
  setSleepStartup.checked = settings.sleep_on_startup;
  setSearchEngine.value = settings.search_engine;
  setKeepAwake.value = settings.keep_awake_domains.join(", ");
  setFocusDomains.value = settings.focus_blocked_domains.join(", ");

  setGoogleHint.textContent = google_signed_in
    ? "Connected — your Google session persists across tab sleeps and restarts."
    : "Not signed in yet. Sign in once to stay logged in on YouTube, Gmail, Drive & OAuth popups.";
  btnSettingsGoogle.textContent = google_signed_in ? "Manage Google Account" : "Sign In to Google";
  void refreshUserscriptsList();
  void refreshChromeProfiles();
}

function renderBwStatusView(st: BwStatus): void {
  cachedBwStatus = st;
  bwViewMissing.classList.add("hidden");
  bwLoginForm.classList.add("hidden");
  bwUnlockForm.classList.add("hidden");
  bwViewUnlocked.classList.add("hidden");

  // Touch ID button states
  btnBwTouchIdUnlock.classList.toggle("hidden", !(st.touch_id_available && st.touch_id_saved));
  btnBwTouchIdToggle.classList.toggle("hidden", !st.touch_id_available);
  btnBwTouchIdToggle.textContent = st.touch_id_saved ? "Touch ID: ON" : "Enable Touch ID";
  btnBwTouchIdToggle.title = st.touch_id_saved
    ? "Click to remove Bitwarden session from macOS Keychain"
    : "Save Bitwarden session in macOS Keychain behind Touch ID";

  bwStatusPill.className = "bw-status-pill";
  if (!st.cli_installed || st.status === "missing") {
    bwStatusPill.textContent = "CLI not installed";
    bwViewMissing.classList.remove("hidden");
  } else if (st.status === "unauthenticated") {
    bwStatusPill.textContent = "Logged out";
    bwLoginServer.value =
      st.server_url || currentState?.settings.bitwarden_url || "https://vault.bitwarden.com";
    bwLoginForm.classList.remove("hidden");
  } else if (st.status === "locked") {
    bwStatusPill.textContent = "Locked";
    bwStatusPill.classList.add("locked");
    bwLockedEmail.textContent = st.user_email || "your Bitwarden account";
    bwUnlockForm.classList.remove("hidden");
    bwUnlockPass.focus();
  } else {
    bwStatusPill.textContent = st.user_email ? `Unlocked · ${st.user_email}` : "Unlocked";
    bwStatusPill.classList.add("unlocked");
    bwViewUnlocked.classList.remove("hidden");
  }
}

async function refreshBitwardenPanel(): Promise<void> {
  showBwMessage(null);
  bwStatusPill.textContent = "Checking...";
  try {
    const st = await invoke<BwStatus>("bw_get_status");
    renderBwStatusView(st);
    if (st.status === "unlocked") {
      await loadBwItems();
    }
  } catch (err) {
    showBwMessage(String(err), "error");
  }
}

async function loadBwItems(searchOverride?: string): Promise<void> {
  const active = currentState ? getActiveTab(currentState) : undefined;
  const activeUrl =
    active && active.url !== NEWTAB_URL ? active.url : null;
  const search = (searchOverride ?? bwSearchInput.value).trim();

  bwItemsList.innerHTML = `<div class="bw-empty">Loading vault items...</div>`;
  if (search) {
    bwContextNote.textContent = `Search results for "${search}"`;
  } else if (activeUrl) {
    bwContextNote.textContent = `Matching logins for ${hostFromUrl(activeUrl)}`;
  } else {
    bwContextNote.textContent = "Showing vault logins (open a website tab to auto-match by domain)";
  }

  try {
    const items = await invoke<BwLoginItem[]>("bw_list_items", {
      url: search ? null : activeUrl,
      search: search || null,
    });
    renderBwItems(items, Boolean(activeUrl));
  } catch (err) {
    bwItemsList.innerHTML = "";
    showBwMessage(String(err), "error");
  }
}

function renderBwItems(items: BwLoginItem[], hasWebTab: boolean): void {
  bwItemsList.innerHTML = "";
  if (items.length === 0) {
    bwItemsList.innerHTML = `<div class="bw-empty">No matching logins found. Try searching above or click Sync.</div>`;
    return;
  }

  for (const item of items) {
    const card = document.createElement("div");
    card.className = "bw-item-card";

    const meta = document.createElement("div");
    meta.className = "bw-item-meta";

    const name = document.createElement("div");
    name.className = "bw-item-name";
    name.textContent = item.name || "Untitled Login";

    const user = document.createElement("div");
    user.className = "bw-item-user";
    user.textContent = item.username || "(no username)";

    meta.appendChild(name);
    meta.appendChild(user);

    const actions = document.createElement("div");
    actions.className = "bw-item-actions";

    if (hasWebTab) {
      const fillBtn = document.createElement("button");
      fillBtn.type = "button";
      fillBtn.className = "bw-mini-btn fill";
      fillBtn.textContent = "Fill";
      fillBtn.title = "Autofill username & password into the active tab";
      fillBtn.addEventListener("click", async () => {
        fillBtn.disabled = true;
        try {
          await invoke("bw_autofill_active_tab", { itemId: item.id });
        } catch (err) {
          showBwMessage(String(err), "error");
        } finally {
          fillBtn.disabled = false;
        }
      });
      actions.appendChild(fillBtn);
    }

    if (item.username) {
      const copyUser = document.createElement("button");
      copyUser.type = "button";
      copyUser.className = "bw-mini-btn";
      copyUser.textContent = "User";
      copyUser.addEventListener("click", async () => {
        try {
          await invoke("bw_copy_field", { itemId: item.id, field: "username" });
          showBwMessage(`Copied username for ${item.name}`, "good");
        } catch (err) {
          showBwMessage(String(err), "error");
        }
      });
      actions.appendChild(copyUser);
    }

    if (item.has_password) {
      const copyPass = document.createElement("button");
      copyPass.type = "button";
      copyPass.className = "bw-mini-btn";
      copyPass.textContent = "Pass";
      copyPass.addEventListener("click", async () => {
        try {
          await invoke("bw_copy_field", { itemId: item.id, field: "password" });
          showBwMessage(`Copied password for ${item.name}`, "good");
        } catch (err) {
          showBwMessage(String(err), "error");
        }
      });
      actions.appendChild(copyPass);
    }

    if (item.has_totp) {
      const copyTotp = document.createElement("button");
      copyTotp.type = "button";
      copyTotp.className = "bw-mini-btn";
      copyTotp.textContent = "TOTP";
      copyTotp.addEventListener("click", async () => {
        try {
          await invoke("bw_copy_field", { itemId: item.id, field: "totp" });
          showBwMessage(`Copied 2FA code for ${item.name}`, "good");
        } catch (err) {
          showBwMessage(String(err), "error");
        }
      });
      actions.appendChild(copyTotp);
    }

    card.appendChild(meta);
    card.appendChild(actions);
    bwItemsList.appendChild(card);
  }
}

// ─── Command Palette (⌘K) ───

async function refreshPaletteList(): Promise<void> {
  if (!currentState || currentState.overlay_panel !== "palette") return;
  const query = paletteInput.value;
  const seq = ++paletteSearchSeq;

  let historyHits: HistoryEntry[] = [];
  try {
    historyHits = await invoke<HistoryEntry[]>("search_history", {
      query,
      limit: query.trim() ? 10 : 6,
    });
  } catch {
    historyHits = [];
  }
  if (seq !== paletteSearchSeq || !currentState) return;

  paletteItems = buildPaletteItems(currentState, query, historyHits, cachedBookmarks);
  paletteSelectedIdx = 0;
  renderPaletteItems();
}

function renderPaletteItems(): void {
  paletteListEl.innerHTML = "";
  if (paletteItems.length === 0) {
    paletteListEl.innerHTML = `<div class="palette-empty">No matching tabs, spaces, history, or actions.</div>`;
    return;
  }

  paletteItems.forEach((item, idx) => {
    const row = document.createElement("button");
    row.type = "button";
    row.className = `palette-item${idx === paletteSelectedIdx ? " selected" : ""}`;
    row.setAttribute("role", "option");
    row.setAttribute("aria-selected", String(idx === paletteSelectedIdx));

    const left = document.createElement("div");
    left.className = "palette-item-left";

    const badge = document.createElement("span");
    badge.className = `palette-badge ${item.badgeKind}`;
    badge.textContent = item.badge;
    left.appendChild(badge);

    const textWrap = document.createElement("div");
    textWrap.className = "palette-item-text";

    const title = document.createElement("div");
    title.className = "palette-item-title";
    title.textContent = item.title;
    textWrap.appendChild(title);

    const sub = document.createElement("div");
    sub.className = "palette-item-sub";
    sub.textContent = item.subtitle;
    textWrap.appendChild(sub);

    left.appendChild(textWrap);
    row.appendChild(left);

    const right = document.createElement("div");
    right.className = "palette-item-right";

    if (item.workspaceName) {
      const wsTag = document.createElement("span");
      wsTag.className = "palette-ws-tag";
      const dot = document.createElement("span");
      dot.className = "ws-dot";
      dot.style.background = item.workspaceColor || "#38bdf8";
      wsTag.appendChild(dot);
      wsTag.appendChild(document.createTextNode(item.workspaceName));
      right.appendChild(wsTag);
    }

    if (item.shortcut) {
      const k = document.createElement("kbd");
      k.textContent = item.shortcut;
      right.appendChild(k);
    }

    row.appendChild(right);

    row.addEventListener("mouseenter", () => {
      if (paletteSelectedIdx !== idx) {
        paletteSelectedIdx = idx;
        updatePaletteSelectionVisual();
      }
    });
    row.addEventListener("click", (e) => {
      void item.run({ split: e.altKey });
    });

    paletteListEl.appendChild(row);
  });
}

function updatePaletteSelectionVisual(): void {
  const children = paletteListEl.children;
  for (let i = 0; i < children.length; i++) {
    const child = children[i] as HTMLElement;
    const isSel = i === paletteSelectedIdx;
    child.classList.toggle("selected", isSel);
    child.setAttribute("aria-selected", String(isSel));
    if (isSel) {
      child.scrollIntoView({ block: "nearest" });
    }
  }
}

// ─── Omnibox Autocomplete Strip ───

function setOmniboxBarVisible(visible: boolean): void {
  if (omniBarVisible === visible) return;
  omniBarVisible = visible;
  omniboxBar.classList.toggle("hidden", !visible);
  appEl.classList.toggle("has-omnibox-bar", visible);
  void invoke("set_omnibox_suggestions_open", { open: visible });
}

function renderOmniboxSuggestions(): void {
  omniboxSuggestionsEl.innerHTML = "";
  if (omniSuggestions.length === 0 || document.activeElement !== omniboxInput) {
    setOmniboxBarVisible(false);
    return;
  }

  setOmniboxBarVisible(true);
  omniSuggestions.forEach((s, idx) => {
    const chip = document.createElement("button");
    chip.type = "button";
    chip.className = `omni-chip${idx === omniSelectedIdx ? " selected" : ""}`;
    chip.title = `${s.title} — ${s.url}`;

    const kind = document.createElement("span");
    kind.className = `omni-chip-kind ${s.kind}`;
    kind.textContent = s.kind === "tab" ? "Tab" : s.kind === "link" ? "Link" : "Hist";

    const title = document.createElement("span");
    title.className = "omni-chip-title";
    title.textContent = s.title;

    const host = document.createElement("span");
    host.className = "omni-chip-host";
    host.textContent = hostFromUrl(s.url);

    chip.appendChild(kind);
    chip.appendChild(title);
    chip.appendChild(host);

    // mousedown prevents omnibox blur before click fires
    chip.addEventListener("mousedown", (e) => {
      e.preventDefault();
      applyOmniboxSuggestion(s);
    });

    omniboxSuggestionsEl.appendChild(chip);
  });
}

function applyOmniboxSuggestion(s: OmniSuggestion): void {
  setOmniboxBarVisible(false);
  omniSuggestions = [];
  omniSelectedIdx = -1;
  omniboxInput.blur();
  if (s.kind === "tab" && s.tabId) {
    void invoke("switch_tab", { tabId: s.tabId });
  } else {
    void invoke("navigate_active", { input: s.url });
  }
}

async function updateOmniboxAutocomplete(): Promise<void> {
  const q = omniboxInput.value.trim();
  if (!q || !currentState || document.activeElement !== omniboxInput) {
    omniSuggestions = [];
    omniSelectedIdx = -1;
    setOmniboxBarVisible(false);
    return;
  }
  const seq = ++omniSearchSeq;
  let hist: HistoryEntry[] = [];
  try {
    hist = await invoke<HistoryEntry[]>("search_history", { query: q, limit: 6 });
  } catch {
    hist = [];
  }
  if (seq !== omniSearchSeq || !currentState || document.activeElement !== omniboxInput) {
    return;
  }

  const seen = new Set<string>();
  const results: OmniSuggestion[] = [];

  // Open / sleeping tabs matching query
  for (const tab of currentState.tabs) {
    if (tab.url === NEWTAB_URL || tab.id === currentState.active_tab_id) continue;
    if (fuzzyScore(q, `${tab.title} ${tab.url}`) >= 0) {
      seen.add(tab.url);
      results.push({ kind: "tab", title: tab.title, url: tab.url, tabId: tab.id });
    }
  }

  // Quick links matching query
  for (const ql of currentState.settings.quick_links) {
    if (seen.has(ql.url)) continue;
    if (fuzzyScore(q, `${ql.title} ${ql.url}`) >= 0) {
      seen.add(ql.url);
      results.push({ kind: "link", title: ql.title, url: ql.url });
    }
  }

  // Local history matches
  for (const h of hist) {
    if (seen.has(h.url)) continue;
    seen.add(h.url);
    results.push({ kind: "history", title: h.title || hostFromUrl(h.url), url: h.url });
  }

  omniSuggestions = results.slice(0, 6);
  omniSelectedIdx = -1;
  renderOmniboxSuggestions();
}

// ─── Find in Page ───

function runFind(direction: number, reset: boolean): void {
  const q = findInput.value;
  lastFindQuery = q;
  if (!q) {
    findCount.textContent = "0 / 0";
    findCount.classList.remove("no-match");
  }
  void invoke("find_in_page", { query: q, direction, reset });
}

function render(snap: BrowserSnapshot): void {
  const prevPanel = currentState?.overlay_panel ?? "none";
  currentState = snap;
  renderWorkspaces(snap);
  renderTabs(snap);
  renderRamPill(snap);
  renderToolbar(snap);
  renderSurface(snap);

  if (snap.overlay_panel === "settings" && prevPanel !== "settings") {
    populateSettingsForm(snap);
  }
  if (snap.overlay_panel === "bitwarden" && prevPanel !== "bitwarden") {
    void refreshBitwardenPanel();
  }
  if (snap.overlay_panel === "palette" && prevPanel !== "palette") {
    paletteInput.value = "";
    paletteSelectedIdx = 0;
    void refreshPaletteList();
    requestAnimationFrame(() => paletteInput.focus());
  }
  if (snap.overlay_panel === "stats") {
    if (prevPanel !== "stats") {
      void nerdStatsController.refresh();
    }
    nerdStatsController.startPolling();
  } else {
    nerdStatsController.stopPolling();
  }
}

// ─── Event Listeners ───
// Allow vertical scroll wheel to scroll the horizontal tab strip smoothly
tabListEl.addEventListener(
  "wheel",
  (e) => {
    if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
      tabListEl.scrollLeft += e.deltaY;
      e.preventDefault();
    }
  },
  { passive: false },
);

btnNewTab.addEventListener("click", () => {
  void invoke("create_tab", { url: null, activate: true });
});

btnPrivateTab.addEventListener("click", () => {
  void invoke("create_private_tab", { url: null });
});

// Floating Mini Audio Controller
audioPillTitle.addEventListener("click", () => {
  if (currentAudioTabId) {
    void invoke("switch_tab", { tabId: currentAudioTabId });
  }
});
btnAudioToggle.addEventListener("click", () => {
  if (currentAudioTabId) {
    void invoke("media_control_tab", { tabId: currentAudioTabId, action: "toggle" });
  }
});
btnAudioSkip.addEventListener("click", () => {
  if (currentAudioTabId) {
    void invoke("media_control_tab", { tabId: currentAudioTabId, action: "skip-forward" });
  }
});
btnAudioMute.addEventListener("click", () => {
  if (currentAudioTabId) {
    void invoke("toggle_mute_tab", { tabId: currentAudioTabId });
  }
});

// Focus / Pomodoro Timer Pill
focusPill.addEventListener("click", () => {
  if (currentState?.focus.active) {
    void invoke("stop_focus_session");
  } else {
    void invoke("start_focus_session", { durationMins: 25 });
  }
});
focusPill.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  if (currentState?.focus.active) {
    void invoke("stop_focus_session");
  } else {
    void invoke("start_focus_session", { durationMins: 50 });
  }
});
btnFocusNoticeDismiss.addEventListener("click", () => {
  void invoke("dismiss_focus_notice");
});

// Reader Mode, Per-Site Dark Mode & Video Speed Controller
btnReader.addEventListener("click", () => {
  void invoke("toggle_reader_mode");
});
btnYtLite.addEventListener("click", () => {
  void invoke("toggle_youtube_lite");
});
btnDarkMode.addEventListener("click", () => {
  void invoke("toggle_dark_mode_site");
});
const SPEED_CYCLE = [1.0, 1.25, 1.5, 2.0, 2.5];
speedPill.addEventListener("click", () => {
  const active = currentState ? getActiveTab(currentState) : undefined;
  const cur = active?.playback_rate ?? 1.0;
  const next = SPEED_CYCLE.find((s) => s > cur + 0.01) ?? 1.0;
  void invoke("adjust_playback_rate", { delta: 0, explicit: next });
});
speedPill.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  void invoke("adjust_playback_rate", { delta: 0, explicit: 1.0 });
});

// Native Downloads Chip
btnDlOpen.addEventListener("click", () => {
  if (currentLatestDownloadPath) {
    void invoke("open_download", { path: currentLatestDownloadPath });
  }
});
btnDlFinder.addEventListener("click", () => {
  if (currentLatestDownloadPath) {
    void invoke("reveal_download", { path: currentLatestDownloadPath });
  }
});
btnDlDismiss.addEventListener("click", () => {
  if (currentLatestDownloadId !== null) {
    void invoke("dismiss_download", { id: currentLatestDownloadId });
  }
});

// Hover Peek Popover Controls
btnPeekPromote.addEventListener("click", () => {
  void invoke("promote_peek", { asSplit: false });
});
btnPeekSplit.addEventListener("click", () => {
  void invoke("promote_peek", { asSplit: true });
});
btnPeekClose.addEventListener("click", () => {
  void invoke("close_peek");
});
peekLayer.addEventListener("click", (e) => {
  if (e.target === peekLayer) {
    void invoke("close_peek");
  }
});

btnSleepAll.addEventListener("click", async () => {
  const slept = await invoke<number>("sleep_all_inactive");
  if (sleepFlashTimer) window.clearTimeout(sleepFlashTimer);
  sleepAllLabel.textContent = slept > 0 ? `Slept ${slept}!` : "All Clean";
  sleepFlashTimer = window.setTimeout(() => {
    sleepAllLabel.textContent = "Sleep Idle";
  }, 1600);
});

btnBack.addEventListener("click", () => void invoke("nav_action", { action: "back" }));
btnForward.addEventListener("click", () => void invoke("nav_action", { action: "forward" }));
btnReload.addEventListener("click", () => {
  const active = currentState ? getActiveTab(currentState) : undefined;
  void invoke("nav_action", { action: active?.loading ? "stop" : "reload" });
});
btnHome.addEventListener("click", () => void invoke("navigate_active", { input: NEWTAB_URL }));

omniboxForm.addEventListener("submit", (e) => {
  e.preventDefault();
  if (omniSelectedIdx >= 0 && omniSuggestions[omniSelectedIdx]) {
    applyOmniboxSuggestion(omniSuggestions[omniSelectedIdx]);
    return;
  }
  const val = omniboxInput.value.trim();
  setOmniboxBarVisible(false);
  omniSuggestions = [];
  omniSelectedIdx = -1;
  omniboxInput.blur();
  if (val) {
    void invoke("navigate_active", { input: val });
  }
});

omniboxInput.addEventListener("focus", () => {
  omniboxInput.select();
});

omniboxInput.addEventListener("input", () => {
  void updateOmniboxAutocomplete();
});

omniboxInput.addEventListener("keydown", (e) => {
  if (omniSuggestions.length > 0) {
    if (e.key === "ArrowDown" || (e.key === "Tab" && !e.shiftKey)) {
      e.preventDefault();
      omniSelectedIdx = (omniSelectedIdx + 1) % omniSuggestions.length;
      renderOmniboxSuggestions();
      return;
    }
    if (e.key === "ArrowUp" || (e.key === "Tab" && e.shiftKey)) {
      e.preventDefault();
      omniSelectedIdx =
        omniSelectedIdx <= 0 ? omniSuggestions.length - 1 : omniSelectedIdx - 1;
      renderOmniboxSuggestions();
      return;
    }
  }
  if (e.key === "Escape") {
    setOmniboxBarVisible(false);
    omniSuggestions = [];
    omniSelectedIdx = -1;
    omniboxInput.blur();
  }
});

omniboxInput.addEventListener("blur", () => {
  window.setTimeout(() => {
    if (document.activeElement !== omniboxInput) {
      setOmniboxBarVisible(false);
      omniSuggestions = [];
      omniSelectedIdx = -1;
    }
  }, 80);
});

zoomPill.addEventListener("click", () => {
  void invoke("adjust_zoom", { delta: 0 });
});

btnPalette.addEventListener("click", () => {
  const next = currentState?.overlay_panel === "palette" ? "none" : "palette";
  void invoke("set_overlay_panel", { panel: next });
});

btnSplit.addEventListener("click", () => {
  void invoke("toggle_split_view");
});

btnSplitSwap.addEventListener("click", () => {
  void invoke("swap_split_panes");
});

btnSplitClose.addEventListener("click", () => {
  void invoke("set_split_tab", { tabId: null });
});

// Draggable Split View divider
splitDivider.addEventListener("pointerdown", (e) => {
  if (!currentState?.split_tab_id) return;
  isDraggingSplit = true;
  splitDivider.classList.add("dragging");
  splitDivider.setPointerCapture(e.pointerId);
});

splitDivider.addEventListener("pointermove", (e) => {
  if (!isDraggingSplit || !currentState) return;
  const w = window.innerWidth;
  const drawerW = computeDrawerWidth(
    w,
    currentState.bitwarden_drawer_open,
    currentState.bitwarden_drawer_wide,
  );
  const contentW = Math.max(w - drawerW, 180);
  const ratio = Math.min(0.75, Math.max(0.25, e.clientX / contentW));
  pendingSplitRatio = ratio;
  positionSplitLayer(currentState, ratio);
  if (splitDragRaf === null) {
    splitDragRaf = window.requestAnimationFrame(() => {
      splitDragRaf = null;
      if (pendingSplitRatio !== null) {
        const r = pendingSplitRatio;
        pendingSplitRatio = null;
        void invoke("set_split_ratio", { ratio: r });
      }
    });
  }
});

const stopSplitDrag = () => {
  if (!isDraggingSplit) return;
  isDraggingSplit = false;
  splitDivider.classList.remove("dragging");
  if (pendingSplitRatio !== null) {
    const r = pendingSplitRatio;
    pendingSplitRatio = null;
    void invoke("set_split_ratio", { ratio: r });
  }
};
splitDivider.addEventListener("pointerup", stopSplitDrag);
splitDivider.addEventListener("pointercancel", stopSplitDrag);
splitDivider.addEventListener("dblclick", () => {
  if (currentState) {
    positionSplitLayer(currentState, 0.5);
  }
  void invoke("set_split_ratio", { ratio: 0.5 });
});

window.addEventListener("resize", () => {
  if (currentState?.split_tab_id && !currentState.overlay_open) {
    positionSplitLayer(currentState);
  }
  if (currentState?.peek_url && !currentState.overlay_open) {
    positionPeekLayer(currentState);
  }
});

// Find-in-page bar events
findInput.addEventListener("input", () => {
  if (findDebounceTimer) window.clearTimeout(findDebounceTimer);
  findDebounceTimer = window.setTimeout(() => {
    runFind(0, true);
  }, 55);
});

findInput.addEventListener("keydown", (e) => {
  if (e.key === "Enter") {
    e.preventDefault();
    runFind(e.shiftKey ? -1 : 1, false);
  } else if (e.key === "Escape") {
    e.preventDefault();
    void invoke("set_find_bar_open", { open: false });
  }
});

btnFindPrev.addEventListener("click", () => runFind(-1, false));
btnFindNext.addEventListener("click", () => runFind(1, false));
btnFindClose.addEventListener("click", () => {
  void invoke("set_find_bar_open", { open: false });
});

// Command Palette events
paletteInput.addEventListener("input", () => {
  void refreshPaletteList();
});

paletteInput.addEventListener("keydown", (e) => {
  if (e.key === "ArrowDown") {
    e.preventDefault();
    if (paletteItems.length > 0) {
      paletteSelectedIdx = (paletteSelectedIdx + 1) % paletteItems.length;
      updatePaletteSelectionVisual();
    }
  } else if (e.key === "ArrowUp") {
    e.preventDefault();
    if (paletteItems.length > 0) {
      paletteSelectedIdx =
        (paletteSelectedIdx - 1 + paletteItems.length) % paletteItems.length;
      updatePaletteSelectionVisual();
    }
  } else if (e.key === "Enter") {
    e.preventDefault();
    const chosen = paletteItems[paletteSelectedIdx];
    if (chosen) {
      void chosen.run({ split: e.altKey });
    }
  } else if (e.key === "Escape") {
    e.preventDefault();
    void invoke("set_overlay_panel", { panel: "none" });
  }
});

viewPalette.addEventListener("click", (e) => {
  if (e.target === viewPalette) {
    void invoke("set_overlay_panel", { panel: "none" });
  }
});

btnClearHistory.addEventListener("click", async () => {
  await invoke("clear_history");
  btnClearHistory.textContent = "Cleared!";
  window.setTimeout(() => {
    btnClearHistory.textContent = "Clear History";
  }, 1400);
});

newtabSearchForm.addEventListener("submit", (e) => {
  e.preventDefault();
  const val = newtabSearchInput.value.trim();
  if (val) {
    newtabSearchInput.value = "";
    void invoke("navigate_active", { input: val });
  }
});

btnToggleAddLink.addEventListener("click", () => {
  addLinkForm.classList.toggle("hidden");
  if (!addLinkForm.classList.contains("hidden")) {
    addLinkTitle.focus();
  }
});

addLinkForm.addEventListener("submit", (e) => {
  e.preventDefault();
  const title = addLinkTitle.value.trim();
  const url = addLinkUrl.value.trim();
  if (url) {
    void invoke("add_quick_link", { title, url });
    addLinkTitle.value = "";
    addLinkUrl.value = "";
    addLinkForm.classList.add("hidden");
  }
});

btnWakeActive.addEventListener("click", () => {
  if (currentState?.active_tab_id) {
    void invoke("wake_tab", { tabId: currentState.active_tab_id });
  }
});

btnPopupAllow.addEventListener("click", () => void invoke("allow_last_blocked_popup"));
btnPopupDismiss.addEventListener("click", () => void invoke("dismiss_blocked_popup"));

btnProtocolAllow.addEventListener("click", () => void invoke("allow_external_protocol"));
btnProtocolDismiss.addEventListener("click", () => void invoke("dismiss_external_protocol"));

btnPip.addEventListener("click", () => {
  void invoke("toggle_pip");
});

btnShield.addEventListener("click", (e) => {
  if (e.shiftKey) {
    void invoke("toggle_adblock_site");
    return;
  }
  if (!currentState) return;
  const updated: BrowserSettings = {
    ...currentState.settings,
    adblock_enabled: !currentState.settings.adblock_enabled,
  };
  void invoke("update_settings", { settings: updated });
});

btnShield.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  void invoke("toggle_adblock_site");
});

btnUpdateAdblock.addEventListener("click", async () => {
  btnUpdateAdblock.disabled = true;
  adblockUpdateStatus.textContent = "Downloading filter list…";
  try {
    const count = await invoke<number>("update_adblock_lists");
    adblockUpdateStatus.textContent = `Updated (${count.toLocaleString()} hosts compiled natively).`;
    showToast(`AdBlock updated (${count} hosts)`);
  } catch (err) {
    adblockUpdateStatus.textContent = `Update failed: ${String(err)}`;
  } finally {
    btnUpdateAdblock.disabled = false;
  }
});

btnCheckUpdates.addEventListener("click", async () => {
  btnCheckUpdates.disabled = true;
  updateCheckStatus.textContent = "Checking GitHub Releases…";
  try {
    const res = await invoke<UpdateCheckResult>("check_for_updates");
    if (res.update_available) {
      updateCheckStatus.textContent = `Update available: v${res.latest_version} (current v${res.current_version}). Opening release page…`;
      void invoke("create_tab", { url: res.release_url, activate: true });
    } else {
      updateCheckStatus.textContent = `You're up to date (v${res.current_version}).`;
    }
  } catch (err) {
    updateCheckStatus.textContent = `Check failed: ${String(err)}`;
  } finally {
    btnCheckUpdates.disabled = false;
  }
});

btnYtBlock.addEventListener("click", () => {
  if (!currentState) return;
  const updated: BrowserSettings = {
    ...currentState.settings,
    youtube_adblock_enabled: !currentState.settings.youtube_adblock_enabled,
  };
  void invoke("update_settings", { settings: updated });
});

// Bitwarden hybrid toolbar + drawer controls
const closeBitwarden = () => {
  void invoke("set_bitwarden_drawer", { open: false });
  void invoke("set_overlay_panel", { panel: "none" });
};

btnBitwarden.addEventListener("click", () => {
  const isOpen =
    Boolean(currentState?.bitwarden_drawer_open) ||
    currentState?.overlay_panel === "bitwarden";
  if (isOpen) {
    closeBitwarden();
  } else if (cachedBwStatus?.status === "unlocked") {
    void invoke("set_overlay_panel", { panel: "bitwarden" });
  } else {
    void invoke("set_bitwarden_drawer", { open: true });
  }
});

btnBwModeVault.addEventListener("click", () => {
  void invoke("set_bitwarden_drawer", { open: true });
});

btnBwModeCli.addEventListener("click", () => {
  void invoke("set_overlay_panel", { panel: "bitwarden" });
});

btnBwModeWide.addEventListener("click", () => {
  void invoke("toggle_bitwarden_drawer_wide");
});

btnBwModeSleep.addEventListener("click", () => {
  void invoke("sleep_bitwarden_drawer");
});

btnBwModeClose.addEventListener("click", closeBitwarden);
btnCloseBw.addEventListener("click", closeBitwarden);
btnBwOpenWebvault.addEventListener("click", () => {
  void invoke("set_bitwarden_drawer", { open: true });
});
btnBwMissingVault.addEventListener("click", () => {
  void invoke("set_bitwarden_drawer", { open: true });
});
btnBwRefresh.addEventListener("click", () => {
  void refreshBitwardenPanel();
});

bwLoginForm.addEventListener("submit", async (e) => {
  e.preventDefault();
  btnBwLoginSubmit.disabled = true;
  showBwMessage("Signing in to Bitwarden...", "info");
  try {
    const st = await invoke<BwStatus>("bw_login", {
      email: bwLoginEmail.value.trim(),
      masterPassword: bwLoginPass.value,
      twoFactorCode: bwLoginCode.value.trim() || null,
      serverUrl: bwLoginServer.value.trim() || null,
    });
    bwLoginPass.value = "";
    bwLoginCode.value = "";
    renderBwStatusView(st);
    if (st.status === "unlocked") {
      showBwMessage("Vault unlocked (session kept in RAM only).", "good");
      await loadBwItems();
    }
  } catch (err) {
    showBwMessage(String(err), "error");
  } finally {
    btnBwLoginSubmit.disabled = false;
  }
});

bwUnlockForm.addEventListener("submit", async (e) => {
  e.preventDefault();
  btnBwUnlockSubmit.disabled = true;
  showBwMessage("Unlocking vault...", "info");
  try {
    const st = await invoke<BwStatus>("bw_unlock", {
      masterPassword: bwUnlockPass.value,
    });
    bwUnlockPass.value = "";
    renderBwStatusView(st);
    if (st.status === "unlocked") {
      showBwMessage("Vault unlocked.", "good");
      await loadBwItems();
    }
  } catch (err) {
    showBwMessage(String(err), "error");
  } finally {
    btnBwUnlockSubmit.disabled = false;
  }
});

bwSearchForm.addEventListener("submit", (e) => {
  e.preventDefault();
  void loadBwItems();
});

btnBwSync.addEventListener("click", async () => {
  btnBwSync.disabled = true;
  showBwMessage("Syncing Bitwarden vault...", "info");
  try {
    await invoke("bw_sync");
    showBwMessage("Vault synced.", "good");
    await loadBwItems();
  } catch (err) {
    showBwMessage(String(err), "error");
  } finally {
    btnBwSync.disabled = false;
  }
});

btnBwTouchIdUnlock.addEventListener("click", async () => {
  btnBwTouchIdUnlock.disabled = true;
  showBwMessage("Waiting for Touch ID…", "info");
  try {
    const st = await invoke<BwStatus>("bw_unlock_touch_id");
    renderBwStatusView(st);
    if (st.status === "unlocked") {
      showBwMessage("Vault unlocked via Touch ID.", "good");
      await loadBwItems();
    }
  } catch (err) {
    showBwMessage(String(err), "error");
  } finally {
    btnBwTouchIdUnlock.disabled = false;
  }
});

btnBwTouchIdToggle.addEventListener("click", async () => {
  btnBwTouchIdToggle.disabled = true;
  try {
    if (cachedBwStatus?.touch_id_saved) {
      const st = await invoke<BwStatus>("bw_disable_touch_id");
      renderBwStatusView(st);
      showBwMessage("Removed Bitwarden session from macOS Keychain.", "info");
    } else {
      const st = await invoke<BwStatus>("bw_enable_touch_id");
      renderBwStatusView(st);
      showBwMessage("Touch ID unlock enabled via macOS Keychain.", "good");
    }
  } catch (err) {
    showBwMessage(String(err), "error");
  } finally {
    btnBwTouchIdToggle.disabled = false;
  }
});

btnUsFolder.addEventListener("click", () => {
  void invoke("open_userscripts_folder");
});

btnUsReload.addEventListener("click", async () => {
  const list = await invoke<UserSnippet[]>("reload_userscripts");
  renderUserscriptsList(list);
});

btnUsSave.addEventListener("click", async () => {
  const domain = usDomainInput.value.trim();
  const kind = usKindSelect.value;
  const code = usCodeTextarea.value;
  if (!domain || !code.trim()) return;
  try {
    const list = await invoke<UserSnippet[]>("save_userscript", { domain, kind, code });
    renderUserscriptsList(list);
    usDomainInput.value = "";
    usCodeTextarea.value = "";
  } catch {
    // ignore
  }
});

btnBwLock.addEventListener("click", async () => {
  try {
    const st = await invoke<BwStatus>("bw_lock");
    renderBwStatusView(st);
    showBwMessage("Vault locked & session cleared from RAM.", "info");
  } catch (err) {
    showBwMessage(String(err), "error");
  }
});

// Google Account quick sign-in / manage
btnGoogle.addEventListener("click", () => {
  void invoke("open_google_account");
});

btnSettingsGoogle.addEventListener("click", () => {
  void invoke("set_overlay_panel", { panel: "none" });
  void invoke("open_google_account");
});

// Settings overlay
btnSettings.addEventListener("click", () => {
  const next = currentState?.overlay_panel === "settings" ? "none" : "settings";
  if (next === "settings" && currentState) {
    populateSettingsForm(currentState);
  }
  void invoke("set_overlay_panel", { panel: next });
});

const closeSettings = () => void invoke("set_overlay_panel", { panel: "none" });
btnCloseSettings.addEventListener("click", closeSettings);
btnCancelSettings.addEventListener("click", closeSettings);

setMaxAwake.addEventListener("input", () => {
  setMaxAwakeVal.textContent = setMaxAwake.value;
});

settingsForm.addEventListener("submit", async (e) => {
  e.preventDefault();
  if (!currentState) return;
  const domains = setKeepAwake.value
    .split(",")
    .map((d) => d.trim())
    .filter(Boolean);
  const focusDomains = setFocusDomains.value
    .split(",")
    .map((d) => d.trim())
    .filter(Boolean);
  const updated: BrowserSettings = {
    ...currentState.settings,
    adblock_enabled: setAdblock.checked,
    youtube_adblock_enabled: setYtAdblock.checked,
    sponsorblock_enabled: setSponsorblock.checked,
    hide_youtube_shorts: setYtShorts.checked,
    yt_hide_home_feed: setYtHome.checked,
    yt_hide_comments: setYtComments.checked,
    yt_hide_sidebar: setYtSidebar.checked,
    video_memory_saver: setVideoMemSaver.checked,
    video_max_quality: setVideoMaxQuality.value || "1080p",
    video_block_60fps: setVideoBlock60fps.checked,
    strip_tracking_params: setStripTrackers.checked,
    auto_reject_cookies: setCookieReject.checked,
    strict_popup_blocker: setPopupBlocker.checked,
    low_ram_sleep_mb: Number(setLowRam.value) || 0,
    bitwarden_url: setBwUrl.value.trim() || "https://vault.bitwarden.com",
    show_bookmarks_bar: setShowBookmarks.checked,
    keyboard_hints_enabled: setKeyboardHints.checked,
    background_tabs_open_sleeping: setBgSleeping.checked,
    max_awake_tabs: Number(setMaxAwake.value) || 3,
    idle_sleep_minutes: Number(setIdleMins.value) || 0,
    sleep_on_startup: setSleepStartup.checked,
    search_engine: setSearchEngine.value,
    keep_awake_domains: domains,
    focus_blocked_domains: focusDomains,
  };
  await invoke("update_settings", { settings: updated });
  await invoke("set_overlay_panel", { panel: "none" });
});

let chromeCtrlTapArmed = false;
let chromeCtrlDownAt = 0;

window.addEventListener("keydown", (e) => {
  if (e.key === "Control") {
    if (!e.metaKey && !e.altKey && !e.shiftKey && !e.repeat) {
      chromeCtrlTapArmed = true;
      chromeCtrlDownAt = Date.now();
    }
    return;
  }
  chromeCtrlTapArmed = false;

  if (e.key === "Escape") {
    if (contextMenuOpen) {
      closeTabContextMenu();
    } else if (currentState?.peek_url) {
      void invoke("close_peek");
    } else if (currentState?.overlay_open) {
      void invoke("set_overlay_panel", { panel: "none" });
    } else if (currentState?.find_bar_open) {
      void invoke("set_find_bar_open", { open: false });
    } else if (currentState?.bitwarden_drawer_open) {
      void invoke("set_bitwarden_drawer", { open: false });
    }
  }
});

window.addEventListener("keyup", (e) => {
  if (e.key !== "Control" || !chromeCtrlTapArmed) return;
  const elapsed = Date.now() - chromeCtrlDownAt;
  chromeCtrlTapArmed = false;
  if (elapsed >= 800 || !currentState) return;
  if (currentState.settings.keyboard_hints_enabled === false) return;
  if (
    contextMenuOpen ||
    currentState.overlay_open ||
    currentState.find_bar_open ||
    currentState.peek_url
  ) {
    return;
  }
  const activeTab = currentState.tabs.find((t) => t.id === currentState?.active_tab_id);
  if (!activeTab || activeTab.status !== "awake" || activeTab.url === NEWTAB_URL) return;
  e.preventDefault();
  void invoke("toggle_link_hints");
});

window.addEventListener("mousedown", () => {
  chromeCtrlTapArmed = false;
}, true);

window.addEventListener("blur", () => {
  chromeCtrlTapArmed = false;
});

function showToast(msg: string): void {
  toastChip.textContent = msg;
  toastChip.classList.remove("hidden");
  if (toastTimer !== null) {
    window.clearTimeout(toastTimer);
  }
  toastTimer = window.setTimeout(() => {
    toastChip.classList.add("hidden");
    toastTimer = null;
  }, 2400);
}

async function refreshBookmarks(): Promise<void> {
  try {
    cachedBookmarks = await invoke<BookmarkItem[]>("list_bookmarks");
    if (currentState) {
      renderToolbar(currentState);
    }
  } catch {
    cachedBookmarks = [];
  }
}

function renderBookmarksBar(snap: BrowserSnapshot): void {
  const show = Boolean(snap.settings.show_bookmarks_bar && !snap.overlay_open && !snap.peek_url);
  bookmarksBar.classList.toggle("hidden", !show);
  appEl.classList.toggle("has-bookmarks-bar", show);
  if (!show) return;
  bookmarksBarItems.innerHTML = "";
  if (cachedBookmarks.length === 0) {
    const empty = document.createElement("span");
    empty.className = "bm-empty";
    empty.textContent = "No bookmarks yet — press ⌘D on any page or import from Chrome in Settings.";
    bookmarksBarItems.appendChild(empty);
    return;
  }
  for (const bm of cachedBookmarks.slice(0, 24)) {
    const pill = document.createElement("button");
    pill.type = "button";
    pill.className = "bm-pill";
    pill.title = `${bm.title}\n${bm.url}`;
    pill.textContent = bm.title || hostFromUrl(bm.url);
    pill.addEventListener("click", (e) => {
      if (e.metaKey) {
        void invoke("create_tab", { url: bm.url, activate: false });
      } else {
        void invoke("navigate_active", { input: bm.url });
      }
    });
    bookmarksBarItems.appendChild(pill);
  }
}

function closeTabContextMenu(): void {
  if (!contextMenuOpen) return;
  contextMenuOpen = false;
  tabContextBackdrop.classList.add("hidden");
  tabContextMenu.classList.add("hidden");
  tabContextMenu.innerHTML = "";
  void invoke("set_chrome_menu_open", { open: false });
}

function openTabContextMenu(tab: TabInfo, x: number, y: number): void {
  if (!currentState) return;
  tabContextMenu.innerHTML = "";

  const addItem = (label: string, onClick: () => void, danger = false) => {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = `ctx-item${danger ? " danger" : ""}`;
    btn.textContent = label;
    btn.addEventListener("click", () => {
      closeTabContextMenu();
      onClick();
    });
    tabContextMenu.appendChild(btn);
  };
  const addSep = () => {
    const sep = document.createElement("div");
    sep.className = "ctx-sep";
    tabContextMenu.appendChild(sep);
  };

  addItem("Duplicate Tab", () => void invoke("duplicate_tab", { tabId: tab.id }));
  if (tab.url !== NEWTAB_URL) {
    addItem("Copy URL", () => {
      void navigator.clipboard?.writeText(tab.url);
      showToast("Copied URL to clipboard");
    });
  }
  addSep();
  addItem(tab.pinned ? "Unpin Tab" : "Pin Tab", () => void invoke("toggle_pin_tab", { tabId: tab.id }));
  addItem(tab.keep_awake ? "Allow Auto-Sleep" : "Lock Tab Awake", () =>
    void invoke("toggle_keep_awake_tab", { tabId: tab.id }),
  );
  if (tab.url !== NEWTAB_URL && tab.status === "awake") {
    addItem("Sleep Tab Now (0 MB)", () => void invoke("sleep_tab", { tabId: tab.id }));
  }
  if (tab.id !== currentState.active_tab_id) {
    addItem("Open in Split View", () => void invoke("set_split_tab", { tabId: tab.id }));
  }
  addItem("Move to New Window", () => void invoke("pop_tab_to_window", { tabId: tab.id }));
  if (tab.id === currentState.active_tab_id && tab.url !== NEWTAB_URL) {
    const h = hostFromUrl(tab.url).toLowerCase();
    const isPaused = currentState.settings.adblock_paused_domains.some(
      (d) => h === d.toLowerCase() || h.endsWith(`.${d.toLowerCase()}`),
    );
    addItem(isPaused ? "Resume AdBlock on Site" : "Pause AdBlock on Site", () =>
      void invoke("toggle_adblock_site"),
    );
  }
  if (currentState.workspaces.length > 1) {
    addSep();
    const lbl = document.createElement("div");
    lbl.className = "ctx-label";
    lbl.textContent = "Move to Workspace";
    tabContextMenu.appendChild(lbl);
    for (const ws of currentState.workspaces) {
      if (ws.id === tab.workspace_id) continue;
      addItem(`→ ${ws.name}`, () =>
        void invoke("move_tab_to_workspace", { tabId: tab.id, workspaceId: ws.id }),
      );
    }
  }
  addSep();
  addItem("Close Tabs to Right", () => void invoke("close_tabs_to_right", { tabId: tab.id }));
  addItem("Close Other Tabs", () => void invoke("close_other_tabs", { tabId: tab.id }));
  addItem("Close Tab", () => void invoke("close_tab", { tabId: tab.id }), true);

  const clampedX = Math.max(8, Math.min(x, window.innerWidth - 228));
  const clampedY = Math.max(38, Math.min(y, 320));
  tabContextMenu.style.left = `${clampedX}px`;
  tabContextMenu.style.top = `${clampedY}px`;
  contextMenuOpen = true;
  tabContextBackdrop.classList.remove("hidden");
  tabContextMenu.classList.remove("hidden");
  void invoke("set_chrome_menu_open", { open: true });
}

tabContextBackdrop.addEventListener("click", closeTabContextMenu);
btnBookmark.addEventListener("click", () => void invoke("toggle_bookmark_active"));

// Tabbed macOS System Settings navigation
const SETTINGS_META: Record<string, { title: string; sub: string }> = {
  general: {
    title: "Memory & General",
    sub: "Configure tab sleeping, startup behavior, and bookmarks.",
  },
  privacy: {
    title: "Privacy & AdBlock",
    sub: "Native WebKit content blocking, SponsorBlock, and tracker protection.",
  },
  accounts: {
    title: "Accounts & Focus",
    sub: "Google session, Bitwarden Vault URL, and Focus blocked domains.",
  },
  import: {
    title: "Chrome Import",
    sub: "Import bookmarks, history, site zooms, and settings from Chrome.",
  },
  advanced: {
    title: "Userscripts & Data",
    sub: "Per-domain custom CSS/JS snippets and local browsing history.",
  },
};

function switchSettingsTab(tab: string): void {
  document.querySelectorAll<HTMLButtonElement>(".settings-nav-btn").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.settingsTab === tab);
  });
  document.querySelectorAll<HTMLElement>(".settings-group").forEach((grp) => {
    grp.classList.toggle("hidden", grp.dataset.settingsGroup !== tab);
  });
  const meta = SETTINGS_META[tab] ?? SETTINGS_META.general;
  const titleEl = document.getElementById("settings-section-title");
  const subEl = document.getElementById("settings-section-sub");
  if (titleEl) titleEl.textContent = meta.title;
  if (subEl) subEl.textContent = meta.sub;
}

document.querySelectorAll<HTMLButtonElement>(".settings-nav-btn").forEach((btn) => {
  btn.addEventListener("click", () => {
    if (btn.dataset.settingsTab) {
      switchSettingsTab(btn.dataset.settingsTab);
    }
  });
});

// Clicking RAM pill opens Stats for Nerds (⌘⌥S)
ramPillEl.style.cursor = "pointer";
ramPillEl.title = "Active WebViews & RAM — Click or press ⌘⌥S for Stats for Nerds";
const toggleStatsPanel = (): void => {
  const next = currentState?.overlay_panel === "stats" ? "none" : "stats";
  void invoke("set_overlay_panel", { panel: next });
};
ramPillEl.addEventListener("click", toggleStatsPanel);
ramPillEl.addEventListener("keydown", (e) => {
  if (e.key === "Enter" || e.key === " ") {
    e.preventDefault();
    toggleStatsPanel();
  }
});

// ─── Stats for Nerds (⌘⌥S) ───
const nerdStatsController = mountNerdStats(viewStats, {
  mode: "overlay",
  onToast: (msg) => showToast(msg),
  onClose: () => void invoke("set_overlay_panel", { panel: "none" }),
  onPopOut: () => void invoke("open_nerd_stats_window"),
});

async function refreshChromeProfiles(): Promise<void> {
  try {
    const profiles = await invoke<ChromeProfileInfo[]>("list_chrome_profiles");
    chromeProfileSelect.innerHTML = "";
    if (profiles.length === 0) {
      const opt = document.createElement("option");
      opt.value = "";
      opt.textContent = "No Chrome profiles found on this Mac";
      chromeProfileSelect.appendChild(opt);
      btnChromeImport.disabled = true;
      return;
    }
    btnChromeImport.disabled = false;
    for (const p of profiles) {
      const opt = document.createElement("option");
      opt.value = p.dir_name;
      opt.textContent = p.user_name ? `${p.name} (${p.user_name})` : `${p.name} [${p.dir_name}]`;
      chromeProfileSelect.appendChild(opt);
    }
  } catch {
    btnChromeImport.disabled = true;
  }
}

btnChromeRefresh.addEventListener("click", () => void refreshChromeProfiles());
btnChromeImport.addEventListener("click", async () => {
  const dir = chromeProfileSelect.value;
  if (!dir) return;
  btnChromeImport.disabled = true;
  chromeImportStatus.textContent = "Importing from Chrome…";
  try {
    const res = await invoke<ChromeImportSummary>("import_chrome_profile", {
      options: {
        profile_dir: dir,
        import_bookmarks: ciBookmarks.checked,
        import_history: ciHistory.checked,
        import_zooms: ciZooms.checked,
        import_search_engine: ciSearch.checked,
        import_quick_links: ciQuicklinks.checked,
        map_extensions: ciExtensions.checked,
        create_workspace: ciWorkspace.checked,
      },
    });
    const parts = [
      `${res.bookmarks_added} bookmarks`,
      `${res.history_added} history`,
      `${res.zooms_added} zooms`,
      `${res.quick_links_added} top sites`,
    ];
    if (res.search_engine_set) parts.push(`search: ${res.search_engine_set}`);
    if (res.mapped_extensions.length > 0) {
      parts.push(`mapped: ${res.mapped_extensions.map((e) => e.mapped_to).join(", ")}`);
    }
    if (res.created_workspace_name) {
      parts.push(`space: ${res.created_workspace_name}`);
    }
    chromeImportStatus.textContent = `Imported ${res.profile_name} — ${parts.join(" · ")}.`;
    await refreshBookmarks();
    showToast(`Imported Chrome profile "${res.profile_name}"`);
  } catch (err) {
    chromeImportStatus.textContent = `Import failed: ${String(err)}`;
  } finally {
    btnChromeImport.disabled = false;
  }
});

async function boot(): Promise<void> {
  await listen<BrowserSnapshot>("browser-state", (event) => {
    render(event.payload);
  });

  await listen<StatsTickPayload>("browser-stats", (event) => {
    if (!currentState) return;
    currentState.stats = event.payload.stats;
    currentState.focus = event.payload.focus;
    renderRamPill(currentState);
    renderAudioAndFocusPills(currentState);
  });

  await listen<string>("toast", (event) => {
    showToast(event.payload);
  });

  await listen("bookmarks-changed", () => {
    void refreshBookmarks();
  });

  await listen("focus-omnibox", () => {
    omniboxInput.focus();
    omniboxInput.select();
  });

  await listen("focus-palette", () => {
    paletteInput.value = "";
    paletteSelectedIdx = 0;
    void refreshPaletteList();
    requestAnimationFrame(() => paletteInput.focus());
  });

  await listen("focus-find", () => {
    requestAnimationFrame(() => {
      findInput.focus();
      findInput.select();
      if (findInput.value) {
        runFind(0, true);
      }
    });
  });

  await listen<number>("find-step", (event) => {
    if (!currentState?.find_bar_open) {
      void invoke("set_find_bar_open", { open: true });
      return;
    }
    if (findInput.value) {
      runFind(event.payload >= 0 ? 1 : -1, false);
    }
  });

  await listen<FindResultsPayload>("find-results", (event) => {
    const { current, total } = event.payload;
    findCount.textContent = `${current} / ${total}`;
    findCount.classList.toggle("no-match", Boolean(lastFindQuery) && total === 0);
  });

  const initial = await invoke<BrowserSnapshot>("get_browser_state");
  render(initial);
  void refreshBookmarks();

  // Quietly detect Bitwarden CLI status in background so clicking Bitwarden picks the best mode
  try {
    cachedBwStatus = await invoke<BwStatus>("bw_get_status");
  } catch {
    cachedBwStatus = null;
  }
}

void boot();
