import { invoke } from "@tauri-apps/api/core";
import { formatGb } from "./utils";
import type { NerdStatsReport } from "./types";

export interface NerdStatsController {
  refresh: () => Promise<void>;
  startPolling: () => void;
  stopPolling: () => void;
}

export interface MountNerdStatsOptions {
  mode: "overlay" | "window";
  onToast: (msg: string) => void;
  onClose?: () => void;
  onPopOut?: () => void;
}

function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function formatDurationShort(secs: number): string {
  if (secs < 60) return `${secs}s`;
  const m = Math.floor(secs / 60);
  if (m < 60) return `${m}m ${secs % 60}s`;
  const h = Math.floor(m / 60);
  return `${h}h ${m % 60}m`;
}

function formatKb(kb: number): string {
  if (kb >= 1024) return `${(kb / 1024).toFixed(1)} MB`;
  return `${kb < 10 ? kb.toFixed(1) : Math.round(kb)} KB`;
}

export function mountNerdStats(
  root: HTMLElement,
  options: MountNerdStatsOptions,
): NerdStatsController {
  const qs = <T extends HTMLElement>(sel: string) =>
    root.querySelector(sel) as T | null;

  const statsMeta = qs<HTMLSpanElement>("#stats-meta");
  const statsLiveToggle = qs<HTMLInputElement>("#stats-live-toggle");
  const btnStatsRefresh = qs<HTMLButtonElement>("#btn-stats-refresh");
  const btnStatsCopy = qs<HTMLButtonElement>("#btn-stats-copy");
  const btnStatsTrimCache = qs<HTMLButtonElement>("#btn-stats-trim-cache");
  const btnStatsSleepIdle = qs<HTMLButtonElement>("#btn-stats-sleep-idle");
  const btnStatsPopout = qs<HTMLButtonElement>("#btn-stats-popout");
  const btnCloseStats = qs<HTMLButtonElement>("#btn-close-stats");
  const statsKpis = qs<HTMLDivElement>("#stats-kpis");
  const statsRecs = qs<HTMLDivElement>("#stats-recs");
  const statsTabsSummary = qs<HTMLSpanElement>("#stats-tabs-summary");
  const statsTabsBody = qs<HTMLTableSectionElement>("#stats-tabs-body");
  const statsSpecialBody = qs<HTMLDivElement>("#stats-special-body");
  const statsCachesBody = qs<HTMLDivElement>("#stats-caches-body");
  const btnStatsClearSnapshots = qs<HTMLButtonElement>("#btn-stats-clear-snapshots");
  const statsWorkspacesBody = qs<HTMLDivElement>("#stats-workspaces-body");
  const statsSettingsPills = qs<HTMLDivElement>("#stats-settings-pills");

  if (options.mode === "window") {
    btnStatsPopout?.classList.add("hidden");
    btnCloseStats?.classList.add("hidden");
  }

  let pollTimer: number | null = null;
  let pollingWanted = false;
  let lastReport: NerdStatsReport | null = null;
  let inFlight = false;
  let lastKpiHtml = "";
  let lastRecsHtml = "";
  let lastTabsHtml = "";
  let lastSpecialHtml = "";
  let lastCachesHtml = "";
  let lastWorkspacesHtml = "";
  let lastSettingsHtml = "";

  const clearTimer = (): void => {
    if (pollTimer !== null) {
      window.clearInterval(pollTimer);
      pollTimer = null;
    }
  };

  const stopPolling = (): void => {
    pollingWanted = false;
    clearTimer();
  };

  const canPollNow = (): boolean =>
    pollingWanted &&
    (statsLiveToggle?.checked ?? true) &&
    !document.hidden &&
    (options.mode !== "window" || document.hasFocus());

  const syncTimer = (): void => {
    clearTimer();
    if (canPollNow()) {
      pollTimer = window.setInterval(() => {
        if (canPollNow()) {
          void refresh();
        } else {
          clearTimer();
        }
      }, 4000);
    }
  };

  const startPolling = (): void => {
    pollingWanted = true;
    syncTimer();
  };

  const handleVisibilityChange = (): void => {
    if (canPollNow()) {
      void refresh();
    }
    syncTimer();
  };
  document.addEventListener("visibilitychange", handleVisibilityChange);
  if (options.mode === "window") {
    window.addEventListener("focus", handleVisibilityChange);
    window.addEventListener("blur", clearTimer);
  }

  const render = (r: NerdStatsReport): void => {
    if (statsMeta) {
      statsMeta.textContent = `v${r.app_version} · up ${formatDurationShort(r.uptime_secs)} · host PID ${r.host_process.pid} · ${r.unique_web_process_count} WebContent`;
    }

    const sys = r.system_memory;
    const pressureLabel =
      sys?.pressure_level === 4
        ? " · Critical"
        : sys?.pressure_level === 2
          ? " · Warn"
          : sys?.pressure_level === 1
            ? " · Normal"
            : "";
    const sysSub = sys
      ? `${formatGb(sys.available_mb)} free / ${formatGb(sys.total_ram_mb)} · comp ${formatGb(sys.compressed_mb)}${pressureLabel}`
      : "macOS VM stats unavailable";
    const swapSub = sys
      ? `swap in ${sys.swapins} · out ${sys.swapouts} · pageouts ${sys.pageouts}`
      : "";

    const awakeWebCount = r.tabs.filter(
      (t) => t.status === "awake" && t.url !== "about:newtab",
    ).length;
    const sleepCount = r.tabs.filter((t) => t.status === "sleeping").length;

    if (statsKpis) {
      const kpiHtml = `
        <div class="stats-kpi-card">
          <div class="stats-kpi-label">Total Browser Footprint</div>
          <div class="stats-kpi-value">${formatGb(r.total_browser_footprint_mb)}</div>
          <div class="stats-kpi-sub">RSS ${formatGb(r.total_browser_rss_mb)} · host ${formatGb(r.host_process.phys_footprint_mb)}</div>
        </div>
        <div class="stats-kpi-card">
          <div class="stats-kpi-label">Active Web Tabs</div>
          <div class="stats-kpi-value">${awakeWebCount} / ${r.tabs.length}</div>
          <div class="stats-kpi-sub">${sleepCount} sleeping · ${r.unique_web_process_count} WebContent procs</div>
        </div>
        <div class="stats-kpi-card">
          <div class="stats-kpi-label">System RAM</div>
          <div class="stats-kpi-value">${sys ? formatGb(sys.available_mb) : "—"}</div>
          <div class="stats-kpi-sub">${escapeHtml(sysSub)}</div>
        </div>
        <div class="stats-kpi-card">
          <div class="stats-kpi-label">Session Efficiency</div>
          <div class="stats-kpi-value">${r.session.total_slept_count} slept</div>
          <div class="stats-kpi-sub">${r.session.blocked_popups_count} popups · ${r.session.stripped_trackers_count} trackers${swapSub ? ` · ${escapeHtml(swapSub)}` : ""}</div>
        </div>
      `;
      if (kpiHtml !== lastKpiHtml) {
        statsKpis.innerHTML = kpiHtml;
        lastKpiHtml = kpiHtml;
      }
    }

    if (statsRecs) {
      const recsHtml = r.recommendations
        .map((tip) => {
          const sev = tip.severity === "high" || tip.severity === "medium" ? tip.severity : "info";
          const btn =
            tip.action_id && tip.action_label
              ? `<button class="secondary-btn mini" type="button" data-stats-action="${escapeHtml(tip.action_id)}">${escapeHtml(tip.action_label)}</button>`
              : "";
          return `
            <div class="stats-rec-item sev-${sev}">
              <div class="stats-rec-body">
                <div class="stats-rec-title">${escapeHtml(tip.title)}</div>
                <div class="stats-rec-detail">${escapeHtml(tip.detail)}</div>
              </div>
              ${btn}
            </div>
          `;
        })
        .join("");
      if (recsHtml !== lastRecsHtml) {
        statsRecs.innerHTML = recsHtml;
        lastRecsHtml = recsHtml;
      }
    }

    if (statsTabsSummary) {
      statsTabsSummary.textContent = `${awakeWebCount} awake · ${sleepCount} sleeping`;
    }
    const maxFp = Math.max(1, ...r.tabs.map((t) => t.process?.phys_footprint_mb ?? 0));
    if (statsTabsBody) {
      const tabsHtml = r.tabs
        .map((t) => {
          const isAwake = t.status === "awake";
          const fp = t.process?.phys_footprint_mb ?? 0;
          const pct = isAwake && fp > 0 ? Math.min(100, (fp / maxFp) * 100) : 0;
          const heatClass = fp >= 300 ? "hot" : fp >= 150 ? "warm" : "cool";
          const flags: string[] = [];
          if (t.is_active) flags.push("active");
          if (t.is_split) flags.push("split");
          if (t.pinned) flags.push("pin");
          if (t.keep_awake) flags.push("keep");
          if (t.playing_audio) flags.push(t.muted ? "muted" : "audio");
          if (t.private) flags.push("priv");
          if (t.reader_mode) flags.push("reader");
          if (t.yt_lite_mode) flags.push("yt-lite");
          const flagHtml = flags.map((f) => `<span class="stats-flag">${f}</span>`).join("");

          const pidCell = t.web_pid
            ? `${t.web_pid}${t.shared_pid ? ' <span class="stats-flag shared" title="Multiple tabs share this WebContent process">shared</span>' : ""}`
            : "—";
          const fpCell =
            isAwake && t.process
              ? `<div class="mem-cell"><span>${fp.toFixed(1)} MB</span><div class="mem-bar"><i class="${heatClass}" style="width:${pct.toFixed(1)}%"></i></div></div>`
              : "—";
          const cpuCell = t.process ? `${t.process.cpu_time_secs.toFixed(1)}s` : "—";
          const threadsCell = t.process ? String(t.process.threads) : "—";
          const snapCell = t.interaction_state_kb > 0 ? formatKb(t.interaction_state_kb) : "—";
          const idleCell = t.is_active ? "now" : formatDurationShort(t.idle_secs);

          return `
            <tr class="${isAwake ? "" : "is-sleeping"}">
              <td class="tab-cell">
                <div class="stats-tab-title" title="${escapeHtml(t.url)}">${escapeHtml(t.title || t.host)}</div>
                <div class="stats-tab-host">${escapeHtml(t.host)} ${flagHtml}</div>
              </td>
              <td>${escapeHtml(t.workspace_name)}</td>
              <td><span class="stats-status ${isAwake ? "awake" : "sleeping"}">${isAwake ? "Awake" : "Sleep"}</span></td>
              <td class="mono">${pidCell}</td>
              <td class="num mono">${fpCell}</td>
              <td class="num mono">${cpuCell}</td>
              <td class="num mono">${threadsCell}</td>
              <td class="num mono">${snapCell}</td>
              <td class="num mono">${idleCell}</td>
              <td class="stats-row-actions">
                <button class="stats-mini-btn" type="button" data-stats-focus="${escapeHtml(t.id)}" title="Switch to tab">Go</button>
                ${isAwake && !t.is_active ? `<button class="stats-mini-btn" type="button" data-stats-sleep="${escapeHtml(t.id)}" title="Sleep tab">Sleep</button>` : ""}
                <button class="stats-mini-btn danger" type="button" data-stats-close="${escapeHtml(t.id)}" title="Close tab">×</button>
              </td>
            </tr>
          `;
        })
        .join("");
      if (tabsHtml !== lastTabsHtml) {
        statsTabsBody.innerHTML = tabsHtml;
        lastTabsHtml = tabsHtml;
      }
    }

    if (statsSpecialBody) {
      const specialHtml = r.special_webviews
        .map((sw) => {
          const fp = sw.process ? `${sw.process.phys_footprint_mb.toFixed(1)} MB` : "—";
          const meta = [
            sw.pid ? `PID ${sw.pid}` : null,
            sw.process ? `${sw.process.threads} thr` : null,
            sw.process ? `${sw.process.cpu_time_secs.toFixed(1)}s cpu` : null,
          ]
            .filter(Boolean)
            .join(" · ");
          const sleepBtn =
            sw.label === "bitwarden-vault" && sw.status !== "sleeping"
              ? `<button class="stats-mini-btn" type="button" data-stats-action="sleep-bitwarden">Sleep</button>`
              : "";
          return `
            <div class="stats-kv-row">
              <div>
                <div class="stats-kv-title">${escapeHtml(sw.kind)} <span class="stats-status ${sw.status === "sleeping" ? "sleeping" : "awake"}">${escapeHtml(sw.status)}</span></div>
                <div class="stats-kv-sub">${escapeHtml(sw.detail)}${meta ? ` · ${escapeHtml(meta)}` : ""}</div>
              </div>
              <div class="stats-kv-right">
                <span class="mono">${fp}</span>
                ${sleepBtn}
              </div>
            </div>
          `;
        })
        .join("");
      if (specialHtml !== lastSpecialHtml) {
        statsSpecialBody.innerHTML = specialHtml;
        lastSpecialHtml = specialHtml;
      }
    }

    if (statsCachesBody) {
      const c = r.caches;
      const cachesHtml = `
        <div class="stats-kv-row">
          <div><div class="stats-kv-title">Interaction State Snapshots</div><div class="stats-kv-sub">In-memory WebKit back/forward/scroll blobs</div></div>
          <div class="stats-kv-right mono">${c.interaction_state_count} · ${formatKb(c.interaction_state_kb)}</div>
        </div>
        <div class="stats-kv-row">
          <div><div class="stats-kv-title">Browsing History</div><div class="stats-kv-sub">Disk JSON cache</div></div>
          <div class="stats-kv-right mono">${c.history_entries}/${c.history_max} · ${formatKb(c.history_disk_kb)}</div>
        </div>
        <div class="stats-kv-row">
          <div><div class="stats-kv-title">Bookmarks</div><div class="stats-kv-sub">Disk JSON store</div></div>
          <div class="stats-kv-right mono">${c.bookmarks_count}/${c.bookmarks_max} · ${formatKb(c.bookmarks_disk_kb)}</div>
        </div>
        <div class="stats-kv-row">
          <div><div class="stats-kv-title">SponsorBlock Cache</div><div class="stats-kv-sub">In-memory YouTube segment cache</div></div>
          <div class="stats-kv-right mono">${c.sponsorblock_videos} vids · ${c.sponsorblock_segments} segs</div>
        </div>
        <div class="stats-kv-row">
          <div><div class="stats-kv-title">Userscripts &amp; CSS</div><div class="stats-kv-sub">Closed tabs: ${c.closed_tabs_count} · Domain zooms: ${c.domain_zooms_count}</div></div>
          <div class="stats-kv-right mono">${c.userscripts_count} files · ${formatKb(c.userscripts_kb)}</div>
        </div>
      `;
      if (cachesHtml !== lastCachesHtml) {
        statsCachesBody.innerHTML = cachesHtml;
        lastCachesHtml = cachesHtml;
      }
    }

    if (statsWorkspacesBody) {
      const wsHtml = r.workspaces
        .map(
          (w) => `
          <div class="stats-kv-row">
            <div>
              <div class="stats-kv-title">${escapeHtml(w.name)}${w.isolated_profile ? ' <span class="stats-flag">isolated</span>' : ""}</div>
              <div class="stats-kv-sub">${w.awake_tabs} awake · ${w.sleeping_tabs} sleeping</div>
            </div>
            <div class="stats-kv-right mono">${w.total_tabs} tabs</div>
          </div>
        `,
        )
        .join("");
      if (wsHtml !== lastWorkspacesHtml) {
        statsWorkspacesBody.innerHTML = wsHtml;
        lastWorkspacesHtml = wsHtml;
      }
    }

    if (statsSettingsPills) {
      const s = r.session;
      const pills: Array<{ label: string; on: boolean }> = [
        { label: `Max Awake: ${s.max_awake_tabs}`, on: s.max_awake_tabs <= 4 },
        { label: s.idle_sleep_minutes > 0 ? `Idle Sleep: ${s.idle_sleep_minutes}m` : "Idle Sleep: Off", on: s.idle_sleep_minutes > 0 },
        { label: s.low_ram_threshold_mb > 0 ? `Low-RAM: ${s.low_ram_threshold_mb} MB` : "Low-RAM: Off", on: s.low_ram_threshold_mb > 0 },
        { label: `Video Saver: ${s.video_memory_saver ? "On" : "Off"}`, on: s.video_memory_saver },
        { label: `Max Video: ${s.video_max_quality}`, on: s.video_max_quality !== "auto" },
        { label: `Cap 60fps: ${s.video_block_60fps ? "On" : "Off"}`, on: s.video_block_60fps },
        { label: `AdBlock: ${s.adblock_enabled ? "On" : "Off"}`, on: s.adblock_enabled },
        { label: `YT AdBlock: ${s.youtube_adblock_enabled ? "On" : "Off"}`, on: s.youtube_adblock_enabled },
        { label: `SponsorBlock: ${s.sponsorblock_enabled ? "On" : "Off"}`, on: s.sponsorblock_enabled },
        { label: `Bg Tabs Sleep: ${s.background_tabs_open_sleeping ? "On" : "Off"}`, on: s.background_tabs_open_sleeping },
        { label: `Sleep on Startup: ${s.sleep_on_startup ? "On" : "Off"}`, on: s.sleep_on_startup },
        { label: s.window_focused ? "Polling: Focused" : "Polling: Throttled", on: true },
      ];
      const settingsHtml = pills
        .map((p) => `<span class="stats-pill ${p.on ? "on" : "off"}">${escapeHtml(p.label)}</span>`)
        .join("");
      if (settingsHtml !== lastSettingsHtml) {
        statsSettingsPills.innerHTML = settingsHtml;
        lastSettingsHtml = settingsHtml;
      }
    }
  };

  const refresh = async (): Promise<void> => {
    if (inFlight) return;
    inFlight = true;
    try {
      const report = await invoke<NerdStatsReport>("get_nerd_stats");
      lastReport = report;
      render(report);
    } catch (err) {
      if (statsMeta) {
        statsMeta.textContent = `Error: ${String(err)}`;
      }
    } finally {
      inFlight = false;
    }
  };

  const runAction = async (actionId: string): Promise<void> => {
    if (actionId === "sleep-idle") {
      const count = await invoke<number>("sleep_all_inactive");
      options.onToast(
        count > 0 ? `Slept ${count} inactive tab${count === 1 ? "" : "s"}` : "No idle tabs to sleep",
      );
      void refresh();
    } else if (actionId === "sleep-bitwarden") {
      await invoke("sleep_bitwarden_drawer");
      void refresh();
    } else if (actionId === "clear-snapshots") {
      const kb = await invoke<number>("clear_sleeping_snapshots");
      if (kb === 0) options.onToast("No sleeping snapshots to clear");
      else options.onToast(`Cleared ${kb} KB of sleeping snapshots`);
      void refresh();
    } else if (actionId === "open-settings") {
      void invoke("set_overlay_panel", { panel: "settings" });
    } else if (actionId.startsWith("sleep-tab:")) {
      const tabId = actionId.slice("sleep-tab:".length);
      await invoke("sleep_tab", { tabId });
      void refresh();
    }
  };

  statsLiveToggle?.addEventListener("change", syncTimer);
  btnStatsRefresh?.addEventListener("click", () => void refresh());
  btnStatsCopy?.addEventListener("click", async () => {
    if (!lastReport) return;
    try {
      await navigator.clipboard.writeText(JSON.stringify(lastReport, null, 2));
      options.onToast("Copied Nerd Stats JSON to clipboard");
    } catch {
      options.onToast("Could not copy to clipboard");
    }
  });
  btnStatsTrimCache?.addEventListener("click", async () => {
    await invoke("flush_memory_cache");
    options.onToast("Trimmed WebKit in-memory cache");
    window.setTimeout(() => void refresh(), 250);
  });
  btnStatsSleepIdle?.addEventListener("click", () => void runAction("sleep-idle"));
  btnStatsClearSnapshots?.addEventListener("click", () => void runAction("clear-snapshots"));
  btnStatsPopout?.addEventListener("click", () => options.onPopOut?.());
  btnCloseStats?.addEventListener("click", () => options.onClose?.());

  root.addEventListener("click", (e) => {
    const target = e.target as HTMLElement | null;
    if (!target) return;
    const actionBtn = target.closest<HTMLElement>("[data-stats-action]");
    if (actionBtn?.dataset.statsAction) {
      void runAction(actionBtn.dataset.statsAction);
      return;
    }
    const focusBtn = target.closest<HTMLElement>("[data-stats-focus]");
    if (focusBtn?.dataset.statsFocus) {
      const tabId = focusBtn.dataset.statsFocus;
      if (options.mode === "overlay") {
        void invoke("set_overlay_panel", { panel: "none" });
      }
      void invoke("switch_tab", { tabId });
      return;
    }
    const sleepBtn = target.closest<HTMLElement>("[data-stats-sleep]");
    if (sleepBtn?.dataset.statsSleep) {
      void invoke("sleep_tab", { tabId: sleepBtn.dataset.statsSleep }).then(() => refresh());
      return;
    }
    const closeBtn = target.closest<HTMLElement>("[data-stats-close]");
    if (closeBtn?.dataset.statsClose) {
      void invoke("close_tab", { tabId: closeBtn.dataset.statsClose }).then(() => refresh());
    }
  });

  return {
    refresh,
    startPolling,
    stopPolling,
  };
}
