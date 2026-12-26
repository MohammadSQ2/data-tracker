const { invoke } = window.__TAURI__.core;

let currentView = "live";
let currentTimeFilter = 24;
let bandwidthDown = [];
let bandwidthUp = [];
let allProcesses = [];
let sortedProcesses = [];
let detailPid = null;
let searchQuery = "";
let sortKey = "name";
let sortAsc = true;

let lastRenderedKey = "";
const renderedRows = new Map();

let protectApps = [];
let selectedAppPaths = new Set();
let protectFilter = "all";
let currentProfiles = [];
let activeProfile = "Default";
let appSettings = {};
let graphEvents = [];
let eventsPrimed = false;
let allGraphDown = [];
let allGraphUp = [];
let graphGranularity = "30s"; // "5s" | "30s" | "hour" | "day" | "month" from get_history_graph
let graphSelStart = 0;
let calendarGen = 0;
let graphSelEnd = 1;
let graphScaleMode = "auto";
let dragStartX = null;
let dragEndX = null;
let hoverX = null;

let firewallRules = [];

let currentCalDate = new Date();
let selectedDateStr = null;
let dayLoadGen = 0;
let dayNetsCache = [];
let daySelectedNet = "__all__";
let dayDetailGen = 0;
let dayAppsCache = [];

let currentSsid = null;
let selectedSsid = null;
let ssidProfiles = [];
let ssidPeriod = "all";
let ssidDailyData = [];
let ssidDetailGen = 0;
let ssidPeriodGen = 0;
let ssidProcsCache = [];
let currentTheme = "light";

/* --- commercial-polish state --- */
let protectSearch = "";
let fwSearch = "";
let netDevices = [];
let netScanning = false;
let graphDirty = false;     // set when the backend has newer history than we show

/* --- quotas, per-app QoS, live sockets --- */
let detailQosPath = "";
let detailQosName = "";
let quotaStatus = null;
let quotaPrevLevels = null;   // { day, month } after first poll (null = not primed)
let liveConnections = [];
let connsInFlight = false;
let lastGraphFetch = 0;

/* Time-filter value -> backend Period name. The backend decides the SQL range. */
const PERIOD_BY_HOURS = {
  "0.083": "Today",
  "3": "Today",
  "24": "Today",
  "168": "Week",
  "720": "Month",
  "0": "All",
};
function periodForHours(h) {
  return PERIOD_BY_HOURS[String(h)] || "Today";
}
let COLORS = {};

/* ---------- Toast ---------- */
function showToast(msg, type = "info", duration = 3000) {
  const container = document.getElementById("toast-container");
  if (!container) return;
  const toast = document.createElement("div");
  toast.className = `toast ${type}`;
  toast.textContent = msg;
  container.appendChild(toast);
  setTimeout(() => {
    toast.classList.add("hiding");
    setTimeout(() => toast.remove(), 300);
  }, duration);
}

/* ---------- theme ---------- */
function resolveTheme(theme) {
  if (theme === "system") {
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }
  return theme === "dark" ? "dark" : "light";
}

function refreshColors() {
  const isDark = document.documentElement.getAttribute("data-theme") === "dark";
  COLORS = {
    // Download = light grass green, Upload = light sky blue
    down: isDark ? "#4ade80" : "#22c55e",
    downFill: isDark ? "rgba(74, 222, 128, 0.62)" : "rgba(34, 197, 94, 0.52)",
    up: isDark ? "#38bdf8" : "#0ea5e9",
    upFill: isDark ? "rgba(56, 189, 248, 0.50)" : "rgba(14, 165, 233, 0.42)",
    bgFade: isDark ? "rgba(18, 24, 38, 0)" : "rgba(255, 255, 255, 0)",
    hourBar: isDark ? "#4ade80" : "#22c55e",
    hourBarDim: isDark ? "#243044" : "#e2e8f0",
    grid: isDark ? "rgba(148, 163, 184, 0.10)" : "rgba(15, 23, 42, 0.07)",
    axis: isDark ? "rgba(203, 213, 225, 0.62)" : "rgba(71, 85, 105, 0.78)",
    hoverLine: isDark ? "rgba(226, 232, 240, 0.38)" : "rgba(15, 23, 42, 0.30)",
    dragFill: isDark ? "rgba(96, 165, 250, 0.16)" : "rgba(14, 165, 233, 0.12)",
    dragStroke: isDark ? "rgba(96, 165, 250, 0.65)" : "rgba(14, 165, 233, 0.55)",
    panel: isDark ? "#121826" : "#ffffff",
  };
}

function syncNativeTheme(resolved) {
  try {
    window.__TAURI__.window.getCurrentWindow().setTheme(resolved === "dark" ? "dark" : "light").catch(() => {});
  } catch (e) {}
}

function applyTheme(theme) {
  const resolved = resolveTheme(theme);
  document.documentElement.setAttribute("data-theme", resolved);
  syncNativeTheme(resolved);
  const btn = document.getElementById("btn-theme");
  if (btn) btn.innerHTML = svgIcon(resolved === "dark" ? "sun" : "moon");
  const sel = document.getElementById("set-theme");
  if (sel) sel.value = theme;
  currentTheme = theme;
  refreshColors();
  if (currentView === "live") drawChart();
  redrawSsidChart();
}

document.getElementById("btn-theme").addEventListener("click", async () => {
  const resolved = document.documentElement.getAttribute("data-theme") || "light";
  const next = resolved === "dark" ? "light" : "dark";
  applyTheme(next);
  await saveSetting("theme", next);
});

document.getElementById("set-theme").addEventListener("change", async (e) => {
  applyTheme(e.target.value);
  await saveSetting("theme", e.target.value);
});

window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
  if (currentTheme === "system") applyTheme("system");
});

/* ---------- desktop shortcut ---------- */
{
  const btn = document.getElementById("btn-shortcut");
  if (btn) {
    btn.addEventListener("click", async () => {
      if (btn.disabled) return;
      const label = btn.querySelector("span");
      const original = label ? label.textContent : "";
      btn.disabled = true;
      if (label) label.textContent = "Creating…";
      try {
        const path = await invoke("create_desktop_shortcut");
        showToast("Desktop shortcut created: " + path, "success", 5000);
      } catch (e) {
        showToast("Could not create desktop shortcut: " + e, "error", 6000);
      } finally {
        if (label) label.textContent = original;
        btn.disabled = false;
      }
    });
  }
}

/* ---------- formatters ---------- */
function fmtBytes(n) {
  n = Number(n) || 0;
  if (appSettings.speed_units === "bits") {
    const b = n * 8;
    if (b < 1000) return b + " b";
    if (b < 1e6) return (b / 1000).toFixed(1) + " Kb";
    if (b < 1e9) return (b / 1e6).toFixed(1) + " Mb";
    return (b / 1e9).toFixed(2) + " Gb";
  }
  if (n < 1024) return Math.round(n) + " B";
  if (n < 1048576) return (n / 1024).toFixed(1) + " KB";
  if (n < 1073741824) return (n / 1048576).toFixed(1) + " MB";
  return (n / 1073741824).toFixed(2) + " GB";
}
function fmtRate(bps) { return fmtBytes(Math.round(Number(bps) || 0)) + "/s"; }
function initialOf(name) { return (name && name[0] ? name[0] : "?").toUpperCase(); }
function escapeHtml(s) {
  return String(s || "").replace(/[&<>"']/g, c => ({
    "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"
  }[c]));
}

/* ---------- SVG icon set ---------- */
const SVG_ATTR = 'viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"';
const ICONS = {
  activity: '<path d="M3 12h4l2.5-7 5 14 2.5-7H21"/>',
  shield: '<path d="M12 3l7 3v5c0 4.5-3 8.2-7 10-4-1.8-7-5.5-7-10V6l7-3z"/><path d="M9.3 12l2 2 3.5-3.8"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.2 2"/>',
  flame: '<path d="M12 3c.6 3-1.5 4.7-2.7 6.3C8 11 8 13.2 9.6 14.8 8 14 7 12.5 7 11c-1.4 1.5-2 3.4-2 5.2A7 7 0 0 0 19 16c0-4.6-3.5-8-7-13z"/>',
  globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><path d="M12 3c2.5 2.6 3.8 5.6 3.8 9s-1.3 6.4-3.8 9c-2.5-2.6-3.8-5.6-3.8-9S9.5 5.6 12 3z"/>',
  wifi: '<path d="M2.5 9a15 15 0 0 1 19 0"/><path d="M5.6 12.7a10 10 0 0 1 12.8 0"/><path d="M8.8 16.3a5 5 0 0 1 6.4 0"/><circle cx="12" cy="19.4" r="1" fill="currentColor" stroke="none"/>',
  moon: '<path d="M20 14.5A8.5 8.5 0 0 1 9.5 4 7 7 0 1 0 20 14.5z"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2.5v2.2M12 19.3v2.2M4.9 4.9l1.6 1.6M17.5 17.5l1.6 1.6M2.5 12h2.2M19.3 12h2.2M4.9 19.1l1.6-1.6M17.5 6.5l1.6-1.6"/>',
  refresh: '<path d="M21 12a9 9 0 1 1-2.64-6.36"/><path d="M21 3v6h-6"/>',
  folder: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"/>',
  trash: '<path d="M4 7h16"/><path d="M9 7V5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2"/><path d="M6.5 7l.8 12a1.5 1.5 0 0 0 1.5 1.4h6.4a1.5 1.5 0 0 0 1.5-1.4l.8-12"/><path d="M10 11v5M14 11v5"/>',
  alert: '<path d="M12 4l9.5 16h-19L12 4z"/><path d="M12 10v4"/><circle cx="12" cy="17" r="0.7" fill="currentColor"/>',
  radar: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="4.6"/><circle cx="12" cy="12" r="1" fill="currentColor"/><path d="M12 12l6.4-6.4"/>',
  download: '<path d="M12 5v14"/><path d="M6 13l6 6 6-6"/>',
  upload: '<path d="M12 19V5"/><path d="M6 11l6-6 6 6"/>',
  check: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
  x: '<path d="M6 6l12 12M18 6L6 18"/>',
  power: '<path d="M12 3.5v8"/><path d="M6.4 6.8a8 8 0 1 0 11.2 0"/>',
};
function svgIcon(name, cls = "icon") {
  return `<svg class="${cls}" ${SVG_ATTR}>${ICONS[name] || ""}</svg>`;
}

/* ---------- generated SVG avatars for apps without an extracted icon ---------- */
const AVATAR_PALETTE = [
  ["#6366f1", "#8b5cf6"], ["#0ea5e9", "#2563eb"], ["#10b981", "#059669"],
  ["#f59e0b", "#ea580c"], ["#ec4899", "#db2777"], ["#14b8a6", "#0891b2"],
  ["#8b5cf6", "#d946ef"], ["#f43f5e", "#e11d48"], ["#3b82f6", "#6366f1"],
];
let avatarSeq = 0;
function avatarSvg(name) {
  const s = String(name || "?").toLowerCase();
  let h = 0;
  for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) >>> 0;
  const [c1, c2] = AVATAR_PALETTE[h % AVATAR_PALETTE.length];
  const id = "av" + (++avatarSeq);
  const letter = escapeHtml(initialOf(name));
  return `<svg viewBox="0 0 32 32" aria-hidden="true"><defs><linearGradient id="${id}" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${c1}"/><stop offset="1" stop-color="${c2}"/></linearGradient></defs><rect width="32" height="32" rx="9" fill="url(#${id})"/><circle cx="27" cy="5" r="11" fill="rgba(255,255,255,0.12)"/><circle cx="4" cy="29" r="8" fill="rgba(0,0,0,0.10)"/><text x="16" y="21.6" text-anchor="middle" font-family="'Segoe UI', -apple-system, sans-serif" font-weight="700" font-size="15" fill="#ffffff">${letter}</text></svg>`;
}
function setTextIfChanged(el, txt) { if (el && el.textContent !== txt) el.textContent = txt; }
function setHtmlIfChanged(el, html) { if (el && el.innerHTML !== html) el.innerHTML = html; }
function getIconFromLive(name) {
  const p = allProcesses.find(x => x.name === name);
  return p && p.icon_b64 ? p.icon_b64 : null;
}
function sleep(ms) { return new Promise(r => setTimeout(r, ms)); }
function truncateText(s, max) {
  s = String(s || "");
  return s.length > max ? s.slice(0, max - 1) + "…" : s;
}
function formatTimeLabel(t) {
  if (t > 1e9) {
    const d = new Date(t * 1000);
    return `${d.getHours().toString().padStart(2, '0')}:${d.getMinutes().toString().padStart(2, '0')}`;
  }
  const s = Math.max(0, Math.round(t));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

/* ---------- history chart axis helpers ---------- */
const GRAPH_MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const GRAPH_MONTHS_LONG = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const GRAPH_WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/* 5 Minutes streams the 1 s live buffer; every other range (Unlimited too,
   hours = 0) is a history series from get_history_graph. */
function isLiveBufferRange(h) { return h > 0.01 && h <= 0.1; }
function graphTotalsMode() {
  return !isLiveBufferRange(currentTimeFilter) &&
    (graphGranularity === "hour" || graphGranularity === "day" || graphGranularity === "month");
}
function formatHourTick(ts) { return pad2(new Date(ts * 1000).getHours()) + ":00"; }
function formatDayTick(ts, withWeekday) {
  const d = new Date(ts * 1000);
  return withWeekday ? `${GRAPH_WEEKDAYS[d.getDay()]} ${d.getDate()}` : String(d.getDate());
}
function formatMonthTick(ts) {
  const d = new Date(ts * 1000);
  return `${GRAPH_MONTHS[d.getMonth()]} ${d.getFullYear()}`;
}
function formatBucketLabel(ts) {
  if (!graphTotalsMode()) return formatTimeLabel(ts);
  const d = new Date(ts * 1000);
  if (graphGranularity === "hour") {
    const h0 = d.getHours();
    return `${GRAPH_WEEKDAYS[d.getDay()]}, ${d.getDate()} ${GRAPH_MONTHS[d.getMonth()]} · ${pad2(h0)}:00–${pad2((h0 + 1) % 24)}:00`;
  }
  if (graphGranularity === "day") {
    return `${GRAPH_WEEKDAYS[d.getDay()]}, ${d.getDate()} ${GRAPH_MONTHS[d.getMonth()]} ${d.getFullYear()}`;
  }
  return `${GRAPH_MONTHS_LONG[d.getMonth()]} ${d.getFullYear()}`;
}

/* Turn the sparse bucket rows from SQLite into a contiguous timeline for the
   selected range, in chronological order, with empty buckets filled with 0:
   24 h -> the last 24 local hours, 1 week -> the last 7 days, 1 month -> the
   last 30 days, Unlimited -> every day/month from the first record to now. */
function buildGraphSeries(granularity, sparse) {
  const now = new Date();
  const nowSec = Math.floor(now.getTime() / 1000);
  const byTs = new Map();
  for (const p of sparse || []) {
    const ts = Math.round(Number(p[0]) || 0);
    if (!ts) continue;
    const prev = byTs.get(ts);
    if (prev) { prev[0] += Number(p[1]) || 0; prev[1] += Number(p[2]) || 0; }
    else byTs.set(ts, [Number(p[1]) || 0, Number(p[2]) || 0]);
  }
  const slots = [];
  if (granularity === "5s" || granularity === "30s") {
    const step = granularity === "30s" ? 30 : 5;
    const hours = currentTimeFilter > 0 ? currentTimeFilter : 3;
    const count = Math.max(2, Math.round((hours * 3600) / step));
    const end = Math.floor(nowSec / step) * step;
    for (let i = count - 1; i >= 0; i--) slots.push(end - i * step);
  } else if (granularity === "hour") {
    const hours = Math.max(1, Math.round(currentTimeFilter > 0 ? currentTimeFilter : 24));
    const base = new Date(now); base.setMinutes(0, 0, 0);
    for (let i = hours - 1; i >= 0; i--) {
      const d = new Date(base); d.setHours(base.getHours() - i);
      slots.push(Math.floor(d.getTime() / 1000));
    }
  } else if (granularity === "day") {
    const base = new Date(now); base.setHours(0, 0, 0, 0);
    if (currentTimeFilter <= 0.01) {
      const keys = Array.from(byTs.keys()).sort((a, b) => a - b);
      if (!keys.length) return [];
      const first = new Date(keys[0] * 1000); first.setHours(0, 0, 0, 0);
      for (let d = first; d.getTime() <= base.getTime(); d.setDate(d.getDate() + 1)) {
        slots.push(Math.floor(d.getTime() / 1000));
      }
    } else {
      const days = Math.max(1, Math.round(currentTimeFilter / 24));
      for (let i = days - 1; i >= 0; i--) {
        const d = new Date(base); d.setDate(base.getDate() - i);
        slots.push(Math.floor(d.getTime() / 1000));
      }
    }
  } else if (granularity === "month") {
    const keys = Array.from(byTs.keys()).sort((a, b) => a - b);
    if (!keys.length) return [];
    const base = new Date(now); base.setDate(1); base.setHours(0, 0, 0, 0);
    const first = new Date(keys[0] * 1000); first.setDate(1); first.setHours(0, 0, 0, 0);
    for (let d = first; d.getTime() <= base.getTime(); d.setMonth(d.getMonth() + 1)) {
      slots.push(Math.floor(d.getTime() / 1000));
    }
  }
  return slots.map(ts => {
    const v = byTs.get(ts);
    return [ts, v ? v[0] : 0, v ? v[1] : 0];
  });
}

/* ---------- tab switching ---------- */
document.querySelectorAll(".view-tab").forEach(tab => {
  tab.addEventListener("click", () => {
    document.querySelectorAll(".view-tab").forEach(t => t.classList.remove("active"));
    tab.classList.add("active");
    currentView = tab.dataset.view;
    document.getElementById("view-live").style.display     = currentView === "live"     ? "flex" : "none";
    document.getElementById("view-history").style.display  = currentView === "history"  ? "flex" : "none";
    document.getElementById("view-rules").style.display    = currentView === "rules"    ? "flex" : "none";
    document.getElementById("view-firewall").style.display = currentView === "firewall" ? "flex" : "none";
    const netView = document.getElementById("view-network");
    if (netView) netView.style.display = currentView === "network" ? "flex" : "none";
    const connView = document.getElementById("view-connections");
    if (connView) connView.style.display = currentView === "connections" ? "flex" : "none";
    if (currentView === "history") handleHistoryViewChange();
    if (currentView === "rules") loadProtect();
    if (currentView === "firewall") loadFirewall();
    if (currentView === "network") loadNetworkDevices(false);
    if (currentView === "connections") loadConnections(false);
  });
});

/* ---------- settings menu ---------- */
document.getElementById("btn-settings").addEventListener("click", (e) => {
  e.stopPropagation();
  document.getElementById("settings-menu").classList.toggle("hidden");
});
document.addEventListener("click", (e) => {
  const menu = document.getElementById("settings-menu");
  const btn = document.getElementById("btn-settings");
  if (!menu.classList.contains("hidden") && !menu.contains(e.target) && e.target !== btn) {
    menu.classList.add("hidden");
  }
});

async function loadSettingsIntoUI() {
  try {
    appSettings = await invoke("get_settings");
    document.getElementById("set-speed-units").value = appSettings.speed_units;
    document.getElementById("set-time-format").value = appSettings.time_format;
    document.getElementById("set-graph-scale").value = appSettings.graph_scale;
    document.getElementById("set-cleanup-uninstalled").checked = appSettings.cleanup_uninstalled;
    document.getElementById("set-cleanup-inactive").checked = appSettings.cleanup_inactive;
    document.getElementById("set-cleanup-days").value = appSettings.cleanup_threshold_days;
    if (appSettings.sort_key) sortKey = appSettings.sort_key;
    if (typeof appSettings.sort_asc === "boolean") sortAsc = appSettings.sort_asc;
    graphScaleMode = appSettings.graph_scale || "auto";
    applyTheme(appSettings.theme || "light");
  } catch (e) { console.error("loadSettings", e); }

  // Autostart is owned by the OS (schtasks), so ask the backend, not settings.json.
  try {
    const auto = await invoke("get_autostart_status");
    const cb = document.getElementById("set-autostart");
    if (cb) cb.checked = !!auto;
  } catch (e) { console.error("get_autostart_status", e); }
}

async function saveSetting(key, value) {
  try { await invoke("set_setting", { key, value }); appSettings[key] = value; }
  catch (e) { console.error("set_setting", key, e); }
}

document.getElementById("set-speed-units").addEventListener("change", e => saveSetting("speed_units", e.target.value));
document.getElementById("set-time-format").addEventListener("change", e => saveSetting("time_format", e.target.value));
document.getElementById("set-graph-scale").addEventListener("change", e => {
  saveSetting("graph_scale", e.target.value);
  graphScaleMode = e.target.value;
  drawChart();
});
document.getElementById("set-cleanup-uninstalled").addEventListener("change", e => saveSetting("cleanup_uninstalled", e.target.checked));
document.getElementById("set-cleanup-inactive").addEventListener("change", e => saveSetting("cleanup_inactive", e.target.checked));
document.getElementById("set-cleanup-days").addEventListener("change", e => saveSetting("cleanup_threshold_days", parseInt(e.target.value) || 30));

/* ---------- autostart + database maintenance ---------- */
const autostartEl = document.getElementById("set-autostart");
if (autostartEl) {
  autostartEl.addEventListener("change", async (e) => {
    const want = e.target.checked;
    e.target.disabled = true;
    try {
      await invoke("set_autostart", { enable: want });
      showToast(want ? "Will start with Windows" : "Autostart disabled", "success");
    } catch (err) {
      showToast("Failed to change autostart: " + err, "error");
      e.target.checked = !want;
    } finally {
      e.target.disabled = false;
    }
  });
}

async function purgeHistory(days) {
  try {
    const n = await invoke("clear_traffic_history", { daysToKeep: days });
    showToast(`Database cleaned: ${n} history rows removed`, "success");
    if (days > 0) graphDirty = true;
    else {
      allGraphDown = []; allGraphUp = []; bandwidthDown = []; bandwidthUp = [];
      chartSelReset();
      chartSetData([], []);
    }
    refreshFast();
  } catch (e) {
    showToast("Cleanup failed: " + e, "error");
  }
}
const purgeOldBtn = document.getElementById("btn-purge-old");
if (purgeOldBtn) purgeOldBtn.addEventListener("click", () => purgeHistory(30));
const clearAllBtn = document.getElementById("btn-clear-all-db");
if (clearAllBtn) {
  clearAllBtn.addEventListener("click", () => {
    if (!confirm("Delete ALL stored traffic history? This cannot be undone.")) return;
    purgeHistory(0);
  });
}

document.getElementById("btn-run-cleanup").addEventListener("click", async () => {
  try {
    const n = await invoke("run_cleanup_now");
    showToast(`Cleanup complete: ${n} apps removed`, "success");
    if (currentView === "rules") loadProtect(true);
    if (currentView === "firewall") loadFirewall(true);
  } catch (e) {
    showToast("Cleanup failed: " + e, "error");
  }
});
document.getElementById("btn-view-cleanup-log").addEventListener("click", async () => {
  try {
    const log = await invoke("get_cleanup_log");
    const list = document.getElementById("cleanup-log-list");
    if (!log || log.length === 0) {
      list.innerHTML = '<div style="padding:20px; color:var(--text-dim)">No cleanup events yet.</div>';
    } else {
      const sorted = [...log].reverse();
      list.innerHTML = sorted.map(e => {
        const date = new Date(e.timestamp * 1000).toLocaleString();
        return `<div class="pp-row" style="grid-template-columns: 160px 90px 1fr 2fr">
          <div class="dim small">${escapeHtml(date)}</div>
          <div><span class="rule-action block">${escapeHtml(e.kind)}</span></div>
          <div><b>${escapeHtml(e.app_name)}</b></div>
          <div class="dim small" title="${escapeHtml(e.app_path)}">${escapeHtml(e.reason)}</div>
        </div>`;
      }).join("");
    }
    document.getElementById("cleanup-log-modal").classList.remove("hidden");
  } catch (e) { console.error(e); }
});
function closeCleanupLog() { document.getElementById("cleanup-log-modal").classList.add("hidden"); }
window.closeCleanupLog = closeCleanupLog;

/* ---------- main chart source ---------- */
let historyInFlight = false;
let historyReqSeq = 0;
let lastGraphAttempt = 0;

async function reloadHistoryGraph(force = false) {
  if (isLiveBufferRange(currentTimeFilter)) return false;
  if (historyInFlight && !force) return false;
  const seq = ++historyReqSeq;
  const hours = currentTimeFilter;
  historyInFlight = true;
  lastGraphAttempt = Date.now();
  try {
    const res = await invoke("get_history_graph", { hours });
    // Drop responses that belong to a range the user already switched away from.
    if (seq !== historyReqSeq) return false;
    const granularity = (res && res.granularity) || "30s";
    const series = buildGraphSeries(granularity, (res && res.points) || []);
    graphGranularity = granularity;
    if (!series.length) {
      allGraphDown = []; allGraphUp = []; bandwidthDown = []; bandwidthUp = [];
      graphSelStart = 0; graphSelEnd = 1;
      graphDirty = false;
      lastGraphFetch = Date.now();
      chartSetData([], []);
      return true;
    }
    // Remember where the user zoomed to, as fractions of the old window, so a
    // periodic refresh does not yank the viewport back to "everything".
    const oldLen = allGraphDown.length;
    const wasZoomed = oldLen > 2 && (graphSelStart > 0 || graphSelEnd < oldLen - 1);
    const fracStart = wasZoomed ? graphSelStart / (oldLen - 1) : 0;
    const fracEnd = wasZoomed ? graphSelEnd / (oldLen - 1) : 1;

    // Sub-minute buckets stay bytes/s; hourly / daily / monthly buckets are
    // plotted as raw totals (how much was transferred in that hour/day/month).
    const div = granularity === "30s" ? 30 : granularity === "5s" ? 5 : 1;
    allGraphDown = series.map(p => [p[0], p[1] / div]);
    allGraphUp = series.map(p => [p[0], p[2] / div]);
    bandwidthDown = allGraphDown;
    bandwidthUp = allGraphUp;

    const n = allGraphDown.length;
    if (wasZoomed && !force) {
      graphSelStart = Math.max(0, Math.min(n - 1, Math.round(fracStart * (n - 1))));
      graphSelEnd = Math.max(0, Math.min(n - 1, Math.round(fracEnd * (n - 1))));
      if (graphSelEnd - graphSelStart < 2) { graphSelStart = 0; graphSelEnd = Math.max(1, n - 1); }
    } else {
      graphSelStart = 0;
      graphSelEnd = Math.max(1, n - 1);
    }
    lastGraphFetch = Date.now();
    graphDirty = false;
    chartSetData(allGraphDown, allGraphUp);
    return true;
  } catch (e) { console.error("reloadHistoryGraph", e); }
  finally { if (seq === historyReqSeq) historyInFlight = false; }
  return false;
}

document.getElementById("time-filter").addEventListener("change", async (e) => {
  currentTimeFilter = parseFloat(e.target.value);
  // Keep the backend's accounting period in sync with the graph window, so the
  // "Period" column and the history chart always describe the same time range.
  try { await invoke("set_period", { period: periodForHours(currentTimeFilter) }); }
  catch (err) { console.error("set_period", err); }

  if (!isLiveBufferRange(currentTimeFilter)) {
    const ok = await reloadHistoryGraph(true);
    if (ok) return;
  }
  bandwidthDown = []; bandwidthUp = [];
  refreshFast();
});

setInterval(() => {
  // Only re-fetch when the live view is visible AND the user is not dragging a
  // selection on the chart, to avoid fighting with the pointer.
  if (currentView === "live" && !isLiveBufferRange(currentTimeFilter) && dragStartX === null) {
    if (Date.now() - lastGraphFetch > 6000) graphDirty = true;
    reloadHistoryGraph();
  }
}, 3000);

setInterval(() => {
  // Keep icons, versions and block state fresh while Protect is open.
  if (currentView === "rules" && !document.hidden && !document.querySelector(".modal:not(.hidden)")) {
    loadProtect(true);
  }
}, 5000);

/* ---------- top buttons ---------- */
document.getElementById("btn-mini").addEventListener("click", async () => {
  try {
    const { Window } = window.__TAURI__.window;
    const mini = await Window.getByLabel("mini");
    if (mini) {
      const isVisible = await mini.isVisible();
      if (isVisible) await mini.hide();
      else { await mini.show(); await mini.setFocus(); }
    }
  } catch (e) { console.error("Mini Graph toggle error:", e); }
});

document.getElementById("mini-mode").addEventListener("change", async (e) => {
  try {
    await invoke("set_mini_mode", { mode: e.target.value });
    showToast(`Mini window set to ${e.target.value}`, "info", 2000);
  } catch (err) { console.error("set_mini_mode", err); }
});

document.getElementById("btn-block-all").addEventListener("click", async (e) => {
  const btn = e.target;
  const enabling = btn.textContent === "Block All";
  if (enabling && !confirm("Block ALL internet access? Windows Defender is exempt.")) return;
  try {
    await invoke("set_block_all", { enable: enabling });
    showToast(enabling ? "Block All enabled" : "Block All disabled", "success");
    btn.textContent = enabling ? "Unblock All" : "Block All";
    btn.style.background = enabling ? "var(--success)" : "";
    updateBlockAllBanner(enabling);
    if (currentView === "rules") loadProtect(true);
    if (currentView === "firewall") loadFirewall(true);
  } catch (err) {
    showToast("Block all failed: " + err, "error");
  }
});

document.getElementById("btn-disable-block-all").addEventListener("click", async () => {
  try {
    await invoke("set_block_all", { enable: false });
    showToast("Block All disabled", "success");
    document.getElementById("btn-block-all").textContent = "Block All";
    document.getElementById("btn-block-all").style.background = "";
    updateBlockAllBanner(false);
    if (currentView === "rules") loadProtect(true);
    if (currentView === "firewall") loadFirewall(true);
  } catch (e) {
    showToast("Failed to disable Block All: " + e, "error");
  }
});

function updateBlockAllBanner(active) {
  const b = document.getElementById("block-all-banner-global");
  if (active) b.classList.remove("hidden");
  else b.classList.add("hidden");
}

async function checkBlockAllStatus() {
  try {
    const st = await invoke("get_block_all_status");
    updateBlockAllBanner(st);
    const btn = document.getElementById("btn-block-all");
    btn.textContent = st ? "Unblock All" : "Block All";
    btn.style.background = st ? "var(--success)" : "";
  } catch (e) {}
}

/* ---------- search ---------- */
document.getElementById("search-input").addEventListener("input", (e) => {
  searchQuery = e.target.value.toLowerCase();
  renderProcesses();
});

document.getElementById("btn-export-csv").addEventListener("click", () => {
  let csv = "App Name,PID,Download (Session),Upload (Session),Period Total\n";
  const csvCell = value => `"${String(value ?? "").replace(/"/g, '""')}"`;
  sortedProcesses.forEach(p => {
    const pid = p.pid > 0 ? p.pid : "";
    const dl = p.pid > 0 ? p.total_in : "";
    const ul = p.pid > 0 ? p.total_out : "";
    csv += `${csvCell(p.name)},${pid},${dl},${ul},${p.period_in + p.period_out}\r\n`;
  });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([csv], { type: "text/csv" }));
  a.download = "traffic_export.csv";
  a.click();
});

/* ---------- process list ---------- */
function rowKey(p) {
  return `${p.pid}:${p.name}`;
}

function qosBadgeHtml(p) {
  let html = "";
  if (p.qos_limit_kbps > 0) {
    html += `<span class="qos-badge limit" title="Upload limit: ${p.qos_limit_kbps} KB/s (Windows QoS)">↑${p.qos_limit_kbps} KB/s</span>`;
  }
  if (p.qos_priority === "high") {
    html += `<span class="qos-badge pri-high" title="High priority (DSCP EF + CPU above normal)">HIGH</span>`;
  } else if (p.qos_priority === "low") {
    html += `<span class="qos-badge pri-low" title="Low priority (DSCP CS1 + CPU below normal)">LOW</span>`;
  }
  return html;
}

function buildRowHtml(p, idx) {
  const iconHtml = p.icon_b64
    ? `<img class="proc-icon" src="data:image/png;base64,${p.icon_b64}" />`
    : `<div class="proc-avatar">${avatarSvg(p.name)}</div>`;
  const blockedHtml = (p.blocked_in || p.blocked_out) ? '<span class="blocked-badge">BLOCKED</span>' : "";
  // pid 0 marks an app that is not running right now but has recorded traffic
  // for the selected period; it has no live session totals.
  const live = p.pid > 0;
  return `
    <div class="process-row" data-pid="${p.pid}" data-name="${escapeHtml(p.name)}">
      <div class="mono col-num" data-field="num">${idx + 1}</div>
      <div class="proc-cell proc-name-col" data-pid="${p.pid}" data-name="${escapeHtml(p.name)}" data-action="detail">
        <span class="proc-name-line">
          <span data-field="icon">${iconHtml}</span>
          <span class="proc-label">${escapeHtml(p.name)}</span>
          ${blockedHtml}
          <span class="qos-badges" data-field="qos">${qosBadgeHtml(p)}</span>
        </span>
      </div>
      <div class="mono pid-col" data-field="pid">${live ? p.pid : "—"}</div>
      <div class="mono down-col" data-field="down">${live ? fmtBytes(p.total_in) : "—"}</div>
      <div class="mono up-col" data-field="up">${live ? fmtBytes(p.total_out) : "—"}</div>
      <div class="mono" data-field="total">${fmtBytes(p.period_in + p.period_out)}</div>
      <div class="proc-actions">
        <button type="button" class="row-action-btn" data-action="open-folder" title="Open file location"${p.path ? "" : " disabled"}>${svgIcon("folder", "icon icon-sm")}</button>
        <button type="button" class="row-action-btn danger" data-action="end-task" title="End task"${live ? "" : " disabled"}>${svgIcon("power", "icon icon-sm")}</button>
      </div>
    </div>`;
}

function updateRowCells(row, p) {
  const live = p.pid > 0;
  setTextIfChanged(row.querySelector('[data-field="pid"]'), live ? String(p.pid) : "—");
  setTextIfChanged(row.querySelector('[data-field="down"]'), live ? fmtBytes(p.total_in) : "—");
  setTextIfChanged(row.querySelector('[data-field="up"]'), live ? fmtBytes(p.total_out) : "—");
  setTextIfChanged(row.querySelector('[data-field="total"]'), fmtBytes(p.period_in + p.period_out));
  const endBtn = row.querySelector("[data-action='end-task']");
  if (endBtn) endBtn.disabled = !live;
  const folderBtn = row.querySelector("[data-action='open-folder']");
  if (folderBtn) folderBtn.disabled = !p.path;
  const iconEl = row.querySelector('[data-field="icon"]');
  if (p.icon_b64 && !iconEl.querySelector("img")) {
    iconEl.innerHTML = `<img class="proc-icon" src="data:image/png;base64,${p.icon_b64}" />`;
  }
  // Sync the BLOCKED badge — without this, removing a rule from the
  // Firewall tab leaves the badge on the row forever even after the
  // backend state is cleared.
  const nameCell = row.querySelector("[data-action='detail']");
  if (nameCell) {
    const nameLine = nameCell.querySelector(".proc-name-line") || nameCell;
    let badge = nameLine.querySelector(".blocked-badge");
    const shouldShow = !!(p.blocked_in || p.blocked_out);
    if (shouldShow && !badge) {
      badge = document.createElement("span");
      badge.className = "blocked-badge";
      badge.textContent = "BLOCKED";
      nameLine.appendChild(badge);
    } else if (!shouldShow && badge) {
      badge.remove();
    }
  }
  const qosEl = row.querySelector('[data-field="qos"]');
  if (qosEl) setHtmlIfChanged(qosEl, qosBadgeHtml(p));
}

function renderProcesses() {
  let filtered = allProcesses.filter(p => p.name.toLowerCase().includes(searchQuery));
  // Locked alphabetical order: the list must never reshuffle as traffic
  // numbers change. pid is only a tie-breaker inside the same app name.
  filtered.sort((a, b) => {
    const n = a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
    if (n !== 0) return n;
    return (a.pid || 0) - (b.pid || 0);
  });
  sortedProcesses = filtered;

  const visible = filtered.filter(p => !(p.name.startsWith("PID:") && p.total_in === 0 && p.total_out === 0));
  const newKey = visible.map(rowKey).join(",");
  const list = document.getElementById("process-list");

  if (newKey === lastRenderedKey && renderedRows.size === visible.length) {
    visible.forEach((p, i) => {
      const row = renderedRows.get(rowKey(p));
      if (row) {
        setTextIfChanged(row.querySelector('[data-field="num"]'), String(i + 1));
        updateRowCells(row, p);
      }
    });
    return;
  }

  list.innerHTML = visible.map((p, i) => buildRowHtml(p, i)).join("");
  renderedRows.clear();
  lastRenderedKey = newKey;

  list.querySelectorAll(".process-row").forEach(row => {
    const pid = parseInt(row.dataset.pid);
    const name = row.dataset.name || null;
    renderedRows.set(`${pid}:${name || ""}`, row);
    row.querySelector("[data-action='detail']").addEventListener("click", () => openDetail(pid, name));
    const findProcess = () => allProcesses.find(x => x.pid === pid && x.name === (name || ""));
    row.querySelector("[data-action='open-folder']").addEventListener("click", async (e) => {
      e.stopPropagation();
      const p = findProcess();
      const path = p && p.path;
      if (!path) { showToast("File location is not available for this app", "error"); return; }
      try {
        await invoke("open_file_location_cmd", { path });
      } catch (err) {
        showToast("Could not open file location: " + err, "error");
      }
    });
    row.querySelector("[data-action='end-task']").addEventListener("click", async (e) => {
      e.stopPropagation();
      const p = findProcess();
      if (!p || !(p.pid > 0)) { showToast("This process is not running", "error"); return; }
      const ok = window.confirm(`End task "${p.name}" (PID ${p.pid})?\n\nUnsaved work in this app may be lost.`);
      if (!ok) return;
      try {
        await invoke("kill_process_cmd", { pid: p.pid });
        showToast(`Ended ${p.name} (PID ${p.pid})`, "success");
      } catch (err) {
        showToast("Could not end task: " + err, "error");
      }
    });
  });
}

/* ---------- live polling ---------- */
function updateSsidPill(ssid) {
  const pill = document.getElementById("ssid-pill");
  if (!pill) return;
  let name = (ssid || "").trim();
  if (!name || name === "Unknown" || /^Initializing/i.test(name)) name = "";
  if (name) {
    if (currentSsid !== name) {
      const changed = currentSsid !== null;
      currentSsid = name;
      pill.innerHTML = `${svgIcon("wifi", "icon icon-sm")}<span class="ssid-text">${escapeHtml(name)}</span>`;
      pill.title = "Current Network Profile: " + name;
      pill.classList.remove("ssid-unknown");
      onNetworkChanged(changed);
    }
  } else if (currentSsid !== null) {
    currentSsid = null;
    pill.innerHTML = `${svgIcon("wifi", "icon icon-sm")}<span class="ssid-text">Detecting…</span>`;
    pill.title = "No Wi-Fi network detected";
    pill.classList.add("ssid-unknown");
  }
}

/* Called whenever the connected Wi-Fi/network name changes so the network
   profile report stays in sync with the live connection. */
function onNetworkChanged(hadPrevious) {
  if (hadPrevious) {
    selectedSsid = null;
    ssidPeriod = "all";
  }
  const netLayout = document.getElementById("history-network-layout");
  if (currentView === "history" && netLayout && !netLayout.classList.contains("hidden")) {
    loadSsids();
  }
}

function notifyNewApp(ev) {
  const container = document.getElementById("toast-container");
  if (!container) return;
  const stacked = container.querySelectorAll(".toast.toast-app");
  for (let i = 0; i <= stacked.length - 3; i++) stacked[i].remove();
  const el = document.createElement("div");
  el.className = "toast info toast-app";
  el.innerHTML = `
    <span class="toast-icon">${svgIcon("radar")}</span>
    <span class="toast-body">
      <span class="toast-title">New app on the network</span>
      <span class="toast-sub">${escapeHtml(ev.label || ev.name || "Unknown")}${ev.path ? " — " + escapeHtml(ev.path) : ""}</span>
    </span>`;
  container.appendChild(el);
  setTimeout(() => {
    el.classList.add("hiding");
    setTimeout(() => el.remove(), 320);
  }, 6000);
}

let refreshFastInFlight = false;
async function refreshFast() {
  if (currentView !== "live" || refreshFastInFlight) return;
  refreshFastInFlight = true;
  try {
    const s = await invoke("get_state");
    document.getElementById("total-down").textContent = fmtBytes(s.total_in);
    document.getElementById("total-up").textContent = fmtBytes(s.total_out);
    document.getElementById("rate-down").textContent = fmtRate(s.down_rate);
    document.getElementById("rate-up").textContent = fmtRate(s.up_rate);
    setTextIfChanged(document.getElementById("leg-down-rate"), fmtRate(s.down_rate));
    setTextIfChanged(document.getElementById("leg-up-rate"), fmtRate(s.up_rate));
    document.getElementById("diag").textContent =
      `Captured: ${s.captured_packets} pkts | Dropped:${s.dropped_packets || 0} | PID OK:${s.pid_ok} FAIL:${s.pid_fail}`;

    // Real WAN/LAN split measured per packet in the Rust capture loop.
    // No more "90% / 10%" guesswork.
    const wanTotal = (s.wan_in || 0) + (s.wan_out || 0);
    const lanTotal = (s.lan_in || 0) + (s.lan_out || 0);
    const splitTotal = wanTotal + lanTotal;
    const wanPct = splitTotal > 0 ? (wanTotal / splitTotal) * 100 : 0;
    const lanPct = splitTotal > 0 ? (lanTotal / splitTotal) * 100 : 0;

    document.getElementById("wan-val").textContent = fmtBytes(wanTotal);
    document.getElementById("lan-val").textContent = fmtBytes(lanTotal);
    document.getElementById("wan-bar").style.width = wanPct.toFixed(1) + "%";
    document.getElementById("lan-bar").style.width = lanPct.toFixed(1) + "%";
    const wanPctEl = document.getElementById("wan-pct");
    const lanPctEl = document.getElementById("lan-pct");
    if (wanPctEl) wanPctEl.textContent = splitTotal > 0 ? wanPct.toFixed(0) + "%" : "—";
    if (lanPctEl) lanPctEl.textContent = splitTotal > 0 ? lanPct.toFixed(0) + "%" : "—";

    updateSsidPill(s.current_ssid);

    if (!eventsPrimed) {
      // First snapshot: treat everything already running as known so launch
      // doesn't fire a burst of "new app" toasts.
      eventsPrimed = true;
      graphEvents = s.events || [];
    } else if (s.events && s.events.length) {
      const known = new Set(graphEvents.map(e => (e.label || e.name || "").toLowerCase()));
      s.events.forEach(e => {
        const key = (e.label || e.name || "").toLowerCase();
        // Quota alerts get their own persistent banner/toast via pollQuota();
        // only genuine new-app events should use the new-app toast.
        if (e.kind !== "new_app") { known.add(key); return; }
        if (key && !known.has(key)) { notifyNewApp(e); known.add(key); }
      });
      graphEvents = s.events;
    }

    if (isLiveBufferRange(currentTimeFilter)) {
      let bd = s.bandwidth || [];
      let bu = s.bandwidth_up || [];
      // Live 1 s buffer: trim to the selected window (e.g. 5 Minutes = 300 s).
      const keep = Math.max(2, Math.round(currentTimeFilter * 3600));
      if (bd.length > 2 && bd.length > keep) { bd = bd.slice(-keep); bu = bu.slice(-keep); }
      allGraphDown = bd;
      allGraphUp = bu;
      bandwidthDown = allGraphDown;
      bandwidthUp = allGraphUp;
      graphSelStart = 0;
      graphSelEnd = Math.max(1, bandwidthDown.length - 1);
      chartSetData(allGraphDown, allGraphUp);
    } else {
      // History ranges (24 h, 1 week, 1 month, Unlimited) come from
      // get_history_graph as a complete, zero-filled timeline; the 3 s history
      // refresh feeds new bucket totals into the animated chart.
      if (dragStartX === null) {
        if (graphDirty) reloadHistoryGraph();
        else if (allGraphDown.length < 2 && Date.now() - lastGraphAttempt > 2000) reloadHistoryGraph();
      }
    }

    allProcesses = s.processes;
    renderProcesses();
  } catch (e) {
    console.error(e);
  } finally {
    refreshFastInFlight = false;
  }
}

/* ---------- chart ---------- */
function scaleMaxFromMode() {
  const m = graphScaleMode || "auto";
  const map = { "100K": 100*1024, "1M": 1024*1024, "10M": 10*1024*1024, "100M": 100*1024*1024 };
  return map[m] || 0;
}

function niceMax(v) {
  if (!isFinite(v) || v <= 0) return 1024;
  const exp = Math.floor(Math.log10(v));
  const base = Math.pow(10, exp);
  const f = v / base;
  const nf = f <= 1 ? 1 : f <= 2 ? 2 : f <= 2.5 ? 2.5 : f <= 5 ? 5 : 10;
  return nf * base;
}

function roundRectTop(ctx, x, y, w, h, r) {
  if (h <= 0 || w <= 0) return;
  r = Math.min(r, w / 2, h);
  ctx.beginPath();
  ctx.moveTo(x, y + h);
  ctx.lineTo(x, y + r);
  ctx.quadraticCurveTo(x, y, x + r, y);
  ctx.lineTo(x + w - r, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + r);
  ctx.lineTo(x + w, y + h);
  ctx.closePath();
}

function chartSelReset() {
  graphSelStart = 0;
  graphSelEnd = Math.max(1, allGraphDown.length - 1);
}

const chartCanvas = document.getElementById("main-chart");

/* Chart data is animated: new snapshots are interpolated from the currently
   shown values. Live ranges react quickly with an ease-out curve; longer
   historical ranges glide slower with an ease-in-out curve. */
const CHART_ANIM_LIVE_MS = 320;
let chartTargetDown = [];
let chartTargetUp = [];
let chartPrevDown = [];
let chartPrevUp = [];
let chartAnimT0 = 0;
let chartAnimDur = CHART_ANIM_LIVE_MS;
let chartRaf = 0;
let chartSig = "";

function chartAnimMs() {
  const h = currentTimeFilter;
  if (isLiveBufferRange(h)) return CHART_ANIM_LIVE_MS; // 5 Minutes (live 1 s buffer)
  if (h <= 0.01) return 2000;               // Unlimited  (aggregate summary)
  if (h <= 3.5) return 650;                 // 3 hours    (30 s buckets)
  if (h <= 48) return 950;                  // 24 hours   (hourly buckets)
  if (h <= 168) return 1400;                // 1 week     (daily buckets)
  return 2000;                              // 1 month    (daily buckets)
}

function seriesSig(down, up) {
  let h = (down.length * 2654435761 + up.length * 40503) >>> 0;
  const step = Math.max(1, Math.floor(down.length / 64));
  for (let i = 0; i < down.length; i += step) {
    const d = down[i], u = up[i] || [d[0], 0];
    h = (h ^ Math.round((d[0] || 0) * 10)) >>> 0;
    h = (Math.imul(h, 31) ^ Math.round(d[1] || 0)) >>> 0;
    h = (Math.imul(h, 31) ^ Math.round(u[1] || 0)) >>> 0;
  }
  const ld = down[down.length - 1], lu = up[up.length - 1];
  if (ld) {
    h = (Math.imul(h, 31) ^ Math.round((ld[0] || 0) * 10)) >>> 0;
    h = (Math.imul(h, 31) ^ Math.round(ld[1] || 0)) >>> 0;
  }
  if (lu) h = (Math.imul(h, 31) ^ Math.round(lu[1] || 0)) >>> 0;
  return h + ":" + down.length;
}

function easeOutCubic(t) { return 1 - Math.pow(1 - t, 3); }

function chartEase(t) {
  if (chartAnimDur <= CHART_ANIM_LIVE_MS) return easeOutCubic(t);
  return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
}

function chartDisplayed(now) {
  if (!chartTargetDown.length) return { down: [], up: [] };
  const p = chartAnimT0 ? Math.min(1, Math.max(0, (now - chartAnimT0) / chartAnimDur)) : 1;
  if (p >= 1) return { down: chartTargetDown, up: chartTargetUp };
  const e = chartEase(p);
  const lerpSeries = (target, prev) => target.map((pt, i) => {
    const pv = prev[i] != null ? prev[i] : 0;
    return [pt[0], pv + (pt[1] - pv) * e];
  });
  return { down: lerpSeries(chartTargetDown, chartPrevDown), up: lerpSeries(chartTargetUp, chartPrevUp) };
}

function startChartAnim() {
  if (chartRaf) cancelAnimationFrame(chartRaf);
  const tick = (now) => {
    if (!chartAnimT0 || now - chartAnimT0 >= chartAnimDur) {
      chartAnimT0 = 0;
      chartRaf = 0;
      drawChart(performance.now());
      return;
    }
    drawChart(now);
    chartRaf = requestAnimationFrame(tick);
  };
  chartRaf = requestAnimationFrame(tick);
}

// Start values for a new target: reuse the shown value at the same timestamp,
// otherwise sample the shown curve there (range switches morph the old shape
// into the new one instead of rising from zero).
function chartBuildPrev(newTarget, oldTarget, oldVals) {
  const byKey = new Map();
  for (let i = 0; i < oldTarget.length; i++) byKey.set(Math.round(oldTarget[i][0] * 10), oldVals[i]);
  const n = oldTarget.length;
  return newTarget.map(pt => {
    const k = Math.round(pt[0] * 10);
    if (byKey.has(k)) return byKey.get(k);
    if (!n || pt[0] < oldTarget[0][0] || pt[0] > oldTarget[n - 1][0]) return 0;
    let lo = 0, hi = n - 1;
    while (hi - lo > 1) {
      const m = (lo + hi) >> 1;
      if (oldTarget[m][0] <= pt[0]) lo = m; else hi = m;
    }
    const t0 = oldTarget[lo][0], t1 = oldTarget[hi][0];
    if (t1 <= t0) return oldVals[lo];
    return oldVals[lo] + (oldVals[hi] - oldVals[lo]) * ((pt[0] - t0) / (t1 - t0));
  });
}

function chartSetData(down, up) {
  down = down || []; up = up || [];
  if (!down.length && !up.length) {
    const wasEmpty = !chartTargetDown.length;
    chartTargetDown = []; chartTargetUp = [];
    chartPrevDown = []; chartPrevUp = [];
    chartSig = "";
    if (!wasEmpty) drawChart();
    return;
  }
  const sig = seriesSig(down, up);
  if (sig === chartSig && chartTargetDown.length === down.length) return;
  chartSig = sig;

  const nextDown = down.map(pt => [Number(pt[0]) || 0, Number(pt[1]) || 0]);
  const nextUp = up.map(pt => [Number(pt[0]) || 0, Number(pt[1]) || 0]);
  if (!chartTargetDown.length) {
    // Nothing on screen yet: show the first snapshot instantly instead of
    // animating the whole graph up from zero.
    if (chartRaf) { cancelAnimationFrame(chartRaf); chartRaf = 0; }
    chartTargetDown = nextDown;
    chartTargetUp = nextUp;
    chartPrevDown = nextDown.map(pt => pt[1]);
    chartPrevUp = nextUp.map(pt => pt[1]);
    chartAnimT0 = 0;
    chartAnimDur = chartAnimMs();
    drawChart();
    return;
  }

  const mid = chartDisplayed(performance.now());
  const oldDown = chartTargetDown, oldUp = chartTargetUp;
  const oldDownVals = oldDown.map((pt, i) => (mid.down[i] ? mid.down[i][1] : pt[1]));
  const oldUpVals = oldUp.map((pt, i) => (mid.up[i] ? mid.up[i][1] : pt[1]));
  chartPrevDown = chartBuildPrev(nextDown, oldDown, oldDownVals);
  chartPrevUp = chartBuildPrev(nextUp, oldUp, oldUpVals);
  chartTargetDown = nextDown;
  chartTargetUp = nextUp;
  chartAnimDur = chartAnimMs();
  chartAnimT0 = performance.now();
  startChartAnim();
}

chartCanvas.addEventListener("mousedown", (e) => {
  const rect = chartCanvas.getBoundingClientRect();
  dragStartX = e.clientX - rect.left;
  dragEndX = dragStartX;
});
chartCanvas.addEventListener("mousemove", (e) => {
  const rect = chartCanvas.getBoundingClientRect();
  const x = e.clientX - rect.left;
  if (dragStartX !== null) { dragEndX = x; drawChart(); }
  else { hoverX = x; drawChart(); }
});
chartCanvas.addEventListener("mouseleave", () => {
  hoverX = null;
  drawChart();
});
chartCanvas.addEventListener("mouseup", () => {
  if (dragStartX === null) return;
  const x0 = Math.min(dragStartX, dragEndX);
  const x1 = Math.max(dragStartX, dragEndX);
  dragStartX = null;
  dragEndX = null;

  // The plot area is inset by the y-axis gutter; without subtracting it, every
  // selection is shifted left by ~70px worth of samples.
  const leftPad = 64, rightPad = 14;
  const chartW = Math.max(1, chartCanvas.clientWidth - leftPad - rightPad);

  if (x1 - x0 < 15) {
    graphSelStart = 0;
    graphSelEnd = Math.max(1, allGraphDown.length - 1);
  } else {
    const n = allGraphDown.length;
    if (n < 2) return;
    const rel = (x) => Math.max(0, Math.min(1, (x - leftPad) / chartW));
    const s = Math.max(0, Math.min(n - 1, Math.floor(rel(x0) * (n - 1))));
    const e_ = Math.max(0, Math.min(n - 1, Math.ceil(rel(x1) * (n - 1))));
    if (e_ - s >= 2) { graphSelStart = s; graphSelEnd = e_; }
  }
  drawChart();
});

function drawChart(now = performance.now()) {
  const canvas = chartCanvas;
  if (!canvas) return;
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.clientWidth, h = canvas.clientHeight;
  if (w < 10 || h < 10) return;
  if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
  }
  const ctx = canvas.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);

  const tooltip = document.getElementById("chart-tooltip");
  if (chartTargetDown.length < 2 && chartTargetUp.length < 2) {
    tooltip.classList.add("hidden");
    ctx.fillStyle = COLORS.axis;
    ctx.font = "12px 'Segoe UI', sans-serif";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText("Waiting for network traffic…", w / 2, h / 2);
    return;
  }

  const shown = chartDisplayed(now);
  const leftPad = 64, rightPad = 14, topPad = 14, bottomPad = 24;
  const chartW = w - leftPad - rightPad;
  const chartH = h - topPad - bottomPad;
  const baseY = topPad + chartH;

  const totalPts = Math.min(shown.down.length, shown.up.length) || shown.down.length;
  const start = Math.max(0, Math.min(totalPts - 1, graphSelStart || 0));
  const end = Math.max(start, Math.min(totalPts - 1, graphSelEnd || totalPts - 1));
  const downSlice = shown.down.slice(start, end + 1);
  const upAligned = shown.up.length === shown.down.length
    ? shown.up
    : shown.down.map((d, i) => [d[0], shown.up[i] ? shown.up[i][1] : 0]);
  const upSlice = upAligned.slice(start, end + 1);

  const infoEl = document.getElementById("graph-selection-info");
  if (start > 0 || end < totalPts - 1) {
    infoEl.textContent = `Zoomed · ${downSlice.length} pts — click to reset`;
  } else {
    infoEl.textContent = "";
  }

  const dataDown = downsample(downSlice, 320);
  const dataUp = downsample(upSlice, 320);

  // Hourly / daily / monthly buckets are plotted as usage totals (bytes);
  // live and 3-hour buckets stay bytes/s. A fixed KB/s scale only makes sense
  // for the rate-based views.
  const totalsMode = graphTotalsMode();
  const fmtVal = totalsMode ? fmtBytes : fmtRate;
  const fixedMax = totalsMode ? 0 : scaleMaxFromMode();
  let max = fixedMax || 1;
  if (!fixedMax) {
    let peak = 0;
    for (const p of dataDown) if (p[1] > peak) peak = p[1];
    for (const p of dataUp) if (p[1] > peak) peak = p[1];
    max = Math.max(1024, niceMax(peak * 1.15));
  }

  const ySteps = 4;
  ctx.font = "10.5px 'JetBrains Mono', Consolas, monospace";
  ctx.textAlign = "right";
  ctx.textBaseline = "middle";
  let lastLabel = null;
  for (let i = 0; i <= ySteps; i++) {
    const ratio = i / ySteps;
    const y = Math.round(topPad + ratio * chartH) + 0.5;
    const value = max * (1 - ratio);
    ctx.strokeStyle = COLORS.grid;
    ctx.lineWidth = 1;
    ctx.setLineDash(i === ySteps ? [] : [4, 5]);
    ctx.beginPath();
    ctx.moveTo(leftPad, y);
    ctx.lineTo(w - rightPad, y);
    ctx.stroke();
    const label = fmtVal(value);
    if (label !== lastLabel) {
      ctx.fillStyle = COLORS.axis;
      ctx.fillText(label, leftPad - 8, y);
      lastLabel = label;
    }
  }
  ctx.setLineDash([]);

  ctx.textAlign = "center";
  ctx.textBaseline = "top";
  ctx.fillStyle = COLORS.axis;
  const srcForTime = dataDown.length ? dataDown : dataUp;
  const plotN = srcForTime.length;
  if (plotN > 0) {
    const MONO = "10px 'JetBrains Mono', Consolas, monospace";
    const tickX = (idx) => leftPad + (plotN > 1 ? (idx / (plotN - 1)) * chartW : chartW / 2);
    const drawXTick = (idx, text, font) => {
      if (!srcForTime[idx]) return;
      ctx.font = font || MONO;
      ctx.fillText(text, Math.min(w - rightPad - 16, Math.max(leftPad + 16, tickX(idx))), baseY + 7);
    };
    const fineBuckets = isLiveBufferRange(currentTimeFilter) || graphGranularity === "5s" || graphGranularity === "30s";
    const slotPx = plotN > 1 ? chartW / (plotN - 1) : chartW;
    if (fineBuckets) {
      const xTicks = Math.max(2, Math.min(7, Math.floor(chartW / 110)));
      for (let i = 0; i <= xTicks; i++) {
        const idx = Math.round((i / xTicks) * (plotN - 1));
        if (srcForTime[idx]) drawXTick(idx, formatTimeLabel(srcForTime[idx][0]));
      }
    } else if (graphGranularity === "hour") {
      // All 24 hours of the window, oldest -> newest.
      const font = slotPx < 42 ? "9.5px 'JetBrains Mono', Consolas, monospace" : "10.5px 'JetBrains Mono', Consolas, monospace";
      for (let i = 0; i < plotN; i++) drawXTick(i, formatHourTick(srcForTime[i][0]), font);
    } else if (graphGranularity === "day") {
      // 1 week: "Mon 15" per day; 1 month / unlimited: every day of the month.
      const withWeekday = plotN <= 8;
      const font = !withWeekday && slotPx < 32 ? "9.5px 'JetBrains Mono', Consolas, monospace" : "10.5px 'JetBrains Mono', Consolas, monospace";
      for (let i = 0; i < plotN; i++) drawXTick(i, formatDayTick(srcForTime[i][0], withWeekday), font);
    } else if (graphGranularity === "month") {
      const step = Math.max(1, Math.ceil(64 / Math.max(1, slotPx)));
      for (let i = 0; i < plotN; i += step) drawXTick(i, formatMonthTick(srcForTime[i][0]));
    }
  }

  const buildPts = (data) => {
    const N = data.length;
    return data.map((pt, i) => ({
      x: leftPad + (N > 1 ? (i / (N - 1)) * chartW : 0),
      y: topPad + chartH - Math.min(1, Math.max(0, pt[1] / max)) * chartH,
    }));
  };

  const traceSmooth = (pts) => {
    if (!pts.length) return;
    ctx.moveTo(pts[0].x, pts[0].y);
    if (pts.length === 2) { ctx.lineTo(pts[1].x, pts[1].y); return; }
    const clampY = (y) => Math.max(topPad, Math.min(baseY, y));
    for (let i = 0; i < pts.length - 1; i++) {
      const p0 = pts[Math.max(0, i - 1)];
      const p1 = pts[i];
      const p2 = pts[i + 1];
      const p3 = pts[Math.min(pts.length - 1, i + 2)];
      const c1x = p1.x + (p2.x - p0.x) / 6;
      const c1y = clampY(p1.y + (p2.y - p0.y) / 6);
      const c2x = p2.x - (p3.x - p1.x) / 6;
      const c2y = clampY(p2.y - (p3.y - p1.y) / 6);
      ctx.bezierCurveTo(c1x, c1y, c2x, c2y, p2.x, p2.y);
    }
  };

  const drawSeries = (pts, stroke, fill) => {
    if (pts.length < 2) return;
    ctx.beginPath();
    traceSmooth(pts);
    ctx.lineTo(pts[pts.length - 1].x, baseY);
    ctx.lineTo(pts[0].x, baseY);
    ctx.closePath();
    // Solid, fully coloured area under the curve all the way to the x-axis
    // (no fade to transparent at the bottom).
    ctx.fillStyle = fill;
    ctx.fill();

    ctx.save();
    ctx.beginPath();
    traceSmooth(pts);
    ctx.strokeStyle = stroke;
    ctx.lineWidth = 2.1;
    ctx.lineJoin = "round";
    ctx.lineCap = "round";
    ctx.shadowColor = stroke;
    ctx.shadowBlur = 7;
    ctx.stroke();
    ctx.restore();

    const last = pts[pts.length - 1];
    ctx.save();
    ctx.shadowColor = stroke;
    ctx.shadowBlur = 10;
    ctx.fillStyle = stroke;
    ctx.beginPath();
    ctx.arc(last.x, last.y, 3.4, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
    ctx.strokeStyle = COLORS.panel;
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.arc(last.x, last.y, 3.4, 0, Math.PI * 2);
    ctx.stroke();
  };

  const ptsDown = buildPts(dataDown);
  const ptsUp = buildPts(dataUp);
  drawSeries(ptsDown, COLORS.down, COLORS.downFill);
  drawSeries(ptsUp, COLORS.up, COLORS.upFill);

  if (hoverX !== null && hoverX >= leftPad && hoverX <= w - rightPad && ptsDown.length > 1) {
    const ratio = (hoverX - leftPad) / chartW;
    const idx = Math.max(0, Math.min(ptsDown.length - 1, Math.round(ratio * (ptsDown.length - 1))));
    const px = ptsDown[idx].x;
    const vd = dataDown[idx][1];
    const vu = dataUp[idx] ? dataUp[idx][1] : 0;
    const t = dataDown[idx][0];

    ctx.strokeStyle = COLORS.hoverLine;
    ctx.lineWidth = 1;
    ctx.setLineDash([4, 4]);
    ctx.beginPath();
    ctx.moveTo(px, topPad);
    ctx.lineTo(px, baseY);
    ctx.stroke();
    ctx.setLineDash([]);

    const drawDot = (pt, color) => {
      ctx.beginPath();
      ctx.arc(pt.x, pt.y, 5, 0, Math.PI * 2);
      ctx.fillStyle = COLORS.panel;
      ctx.fill();
      ctx.lineWidth = 2.4;
      ctx.strokeStyle = color;
      ctx.stroke();
    };
    drawDot(ptsDown[idx], COLORS.down);
    if (ptsUp[idx]) drawDot(ptsUp[idx], COLORS.up);

    tooltip.classList.remove("hidden");
    tooltip.innerHTML = `
      <div class="tip-time">${escapeHtml(formatBucketLabel(t))}</div>
      <div class="tip-row down-col"><span class="tip-ic">${svgIcon("download", "icon icon-sm")}</span>${fmtVal(vd)}</div>
      <div class="tip-row up-col"><span class="tip-ic">${svgIcon("upload", "icon icon-sm")}</span>${fmtVal(vu)}</div>
      <div class="tip-total">Total ${fmtVal(vd + vu)}</div>
    `;
    const tipW = tooltip.offsetWidth || 150;
    const tipX = Math.max(leftPad, Math.min(hoverX + 14, w - tipW - 8));
    tooltip.style.left = tipX + "px";
    tooltip.style.top = (topPad + 4) + "px";
  } else {
    tooltip.classList.add("hidden");
  }

  if (dragStartX !== null && dragEndX !== null) {
    const x0 = Math.min(dragStartX, dragEndX);
    const x1 = Math.max(dragStartX, dragEndX);
    ctx.fillStyle = COLORS.dragFill;
    ctx.fillRect(x0, topPad, x1 - x0, chartH);
    ctx.strokeStyle = COLORS.dragStroke;
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(x0, topPad); ctx.lineTo(x0, baseY);
    ctx.moveTo(x1, topPad); ctx.lineTo(x1, baseY);
    ctx.stroke();
  }
}

function downsample(data, maxPoints = 320) {
  if (data.length <= maxPoints) return data;
  const step = Math.ceil(data.length / maxPoints);
  const result = [];
  for (let i = 0; i < data.length; i += step) {
    let peak = -Infinity, sumT = 0, count = 0;
    for (let j = i; j < i + step && j < data.length; j++) {
      const v = data[j][1] || 0;
      if (v > peak) peak = v;
      sumT += data[j][0] || 0;
      count++;
    }
    result.push([sumT / (count || 1), peak === -Infinity ? 0 : peak]);
  }
  return result;
}

/* ---------- process detail modal ---------- */
async function openDetail(pid, name = null) {
  const requestKey = `${pid}:${name || ""}`;
  detailPid = requestKey;
  document.getElementById("detail-modal").classList.remove("hidden");
  await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
  try {
    const d = await invoke("get_process_detail", { pid, name });
    if (detailPid !== requestKey) return;
    document.getElementById("detail-name").textContent = d.name;
    document.getElementById("detail-path").textContent = d.path || "—";
    loadDetailQos(d.name, d.path);

    const av = document.getElementById("detail-avatar");
    const ic = document.getElementById("detail-icon");
    if (d.icon_b64) {
      ic.src = "data:image/png;base64," + d.icon_b64;
      ic.classList.remove("hidden");
      av.classList.add("hidden");
    } else {
      ic.classList.add("hidden");
      av.classList.remove("hidden");
      av.innerHTML = avatarSvg(d.name);
    }

    const total = d.all_in + d.all_out;
    document.getElementById("detail-total").textContent = fmtBytes(total);
    const gauge = document.getElementById("gauge-progress");
    const circ = 2 * Math.PI * 45;
    gauge.style.strokeDasharray = `${circ} ${circ}`;
    gauge.style.strokeDashoffset = circ - Math.min(total / (1024 * 1024 * 1024), 1) * circ;

    document.getElementById("detail-today-dl").textContent = fmtBytes(d.today_in);
    document.getElementById("detail-today-ul").textContent = fmtBytes(d.today_out);
    document.getElementById("detail-month-total").textContent = fmtBytes(d.month_in + d.month_out);
    document.getElementById("detail-all-total").textContent = fmtBytes(d.all_in + d.all_out);

    drawDetailChart(d.hourly || []);

    if (pid > 0) {
      try {
        const extra = await invoke("get_process_info", { pid });
        if (detailPid !== requestKey) return;
        const parts = [];
        const app = protectApps.find(a => a.pid === pid && a.name === d.name) || protectApps.find(a => a.pid === pid);
        if (app && app.version) parts.push(`Version: ${app.version}`);
        if (extra.services && extra.services.length) parts.push(`Services: ${extra.services.join(", ")}`);
        if (extra.ports && extra.ports.length) parts.push(`Ports: ${extra.ports.map(p => p[1] + ":" + p[0]).join(", ")}`);
        document.getElementById("detail-extra").innerHTML = parts.length ? escapeHtml(parts.join(" • ")) : "";
        renderDetailConnections(extra.connections || []);
      } catch (e) {
        if (detailPid !== requestKey) return;
        renderDetailConnections([]);
        document.getElementById("detail-extra").textContent = "Connection details unavailable.";
      }
    } else {
      renderDetailConnections([]);
      document.getElementById("detail-extra").textContent = d.path ? `Not running right now • ${d.path}` : "Not running right now";
    }

    if (detailPid !== requestKey) return;
    const p = allProcesses.find(x => x.pid === pid && x.name === d.name)
      || allProcesses.find(x => x.pid === pid && (!name || x.name === name));
    const fwIn = document.getElementById("fw-toggle-in");
    const fwOut = document.getElementById("fw-toggle-out");
    fwIn.checked = !(p && p.blocked_in);
    fwOut.checked = !(p && p.blocked_out);
    document.getElementById("fw-in-text").textContent = fwIn.checked ? "Allowed" : "Blocked";
    document.getElementById("fw-out-text").textContent = fwOut.checked ? "Allowed" : "Blocked";
    const canToggle = !!(p && p.path && p.pid > 0);
    fwIn.disabled = !canToggle;
    fwOut.disabled = !canToggle;

    fwIn.onchange = async (e) => {
      if (!p || !p.path) return;
      try {
        if (e.target.checked) {
          await invoke("unblock_process", { pid, direction: "in", path: p.path });
          showToast("Inbound allowed successfully", "success");
        } else {
          await invoke("block_process", { pid, path: p.path, direction: "in" });
          showToast("Inbound blocked successfully", "success");
        }
        document.getElementById("fw-in-text").textContent = e.target.checked ? "Allowed" : "Blocked";
        refreshFast();
      } catch (err) {
        showToast("Failed to change firewall state: " + err, "error");
        e.target.checked = !e.target.checked;
      }
    };
    fwOut.onchange = async (e) => {
      if (!p || !p.path) return;
      try {
        if (e.target.checked) {
          await invoke("unblock_process", { pid, direction: "out", path: p.path });
          showToast("Outbound allowed successfully", "success");
        } else {
          await invoke("block_process", { pid, path: p.path, direction: "out" });
          showToast("Outbound blocked successfully", "success");
        }
        document.getElementById("fw-out-text").textContent = e.target.checked ? "Allowed" : "Blocked";
        refreshFast();
      } catch (err) {
        showToast("Failed to change firewall state: " + err, "error");
        e.target.checked = !e.target.checked;
      }
    };
  } catch (e) {
    if (detailPid === requestKey) {
      console.error(e);
      document.getElementById("detail-extra").textContent = "Unable to load process details.";
      showToast("Unable to load process details", "error");
    }
  }
}
function closeDetail() {
  document.getElementById("detail-modal").classList.add("hidden");
  detailPid = null;
}
window.closeDetail = closeDetail;

/* ---------- per-app speed limit & priority (detail modal) ---------- */
const QOS_DEFAULT_HINT = (document.getElementById("qos-hint")?.textContent || "")
  .trim().replace(/\s+/g, " ");

function setQosControlsEnabled(enabled) {
  ["qos-upload", "qos-priority", "qos-apply"].forEach(id => {
    const el = document.getElementById(id);
    if (el) el.disabled = !enabled;
  });
}

function setQosHint(text, cls = "") {
  const el = document.getElementById("qos-hint");
  if (!el) return;
  el.className = "qos-hint" + (cls ? " " + cls : "");
  el.textContent = text;
}

async function loadDetailQos(name, path) {
  detailQosName = name || "";
  detailQosPath = path || "";
  const upEl = document.getElementById("qos-upload");
  const priEl = document.getElementById("qos-priority");
  const tag = document.getElementById("qos-active-tag");
  if (!detailQosPath) {
    upEl.value = "";
    priEl.value = "normal";
    tag.classList.add("hidden");
    setQosControlsEnabled(false);
    setQosHint("No executable path is known for this entry, so a limit cannot be applied.");
    return;
  }
  setQosControlsEnabled(true);
  setQosHint(QOS_DEFAULT_HINT);
  try {
    const q = await invoke("get_app_qos", { path: detailQosPath });
    if (!detailQosPath || detailQosPath.toLowerCase() !== path.toLowerCase()) return;
    upEl.value = q && q.upload_limit_kbps > 0 ? q.upload_limit_kbps : "";
    priEl.value = (q && q.priority) || "normal";
    const active = !!(q && (q.upload_limit_kbps > 0 || q.priority === "high" || q.priority === "low"));
    tag.classList.toggle("hidden", !active);
  } catch (e) {
    console.error("get_app_qos", e);
  }
}

document.getElementById("qos-apply").addEventListener("click", async () => {
  if (!detailQosPath) return;
  const upEl = document.getElementById("qos-upload");
  const priEl = document.getElementById("qos-priority");
  const btn = document.getElementById("qos-apply");
  const tag = document.getElementById("qos-active-tag");
  let limit = parseInt(String(upEl.value || "").trim(), 10);
  if (!Number.isFinite(limit) || limit < 0) limit = 0;
  limit = Math.min(limit, 10000000);
  upEl.value = limit > 0 ? String(limit) : "";
  const priority = priEl.value || "normal";
  const pathAtClick = detailQosPath;
  const nameAtClick = detailQosName;
  const prevLabel = btn.textContent;
  btn.disabled = true;
  btn.textContent = "Applying…";
  try {
    const res = await invoke("set_app_qos", {
      path: pathAtClick, name: nameAtClick, uploadLimitKbps: limit, priority,
    });
    if (detailQosPath !== pathAtClick) return;
    const active = !!(res && (res.upload_limit_kbps > 0 || res.priority === "high" || res.priority === "low"));
    tag.classList.toggle("hidden", !active);
    const parts = [];
    if (res && res.upload_limit_kbps > 0) parts.push(`upload limit ${res.upload_limit_kbps} KB/s`);
    if (res && res.priority === "high") parts.push("priority high (DSCP EF)");
    else if (res && res.priority === "low") parts.push("priority low (DSCP CS1)");
    setQosHint(
      active
        ? "Applied: " + parts.join(" · ") + " via Windows QoS."
        : "Limit removed — back to unlimited / normal priority.",
      "ok"
    );
    showToast(active ? "Speed limit applied" : "Speed limit removed", "success");
    refreshFast();
  } catch (err) {
    if (detailQosPath === pathAtClick) setQosHint("Failed: " + err, "error");
    showToast("Failed to apply limit: " + err, "error");
  } finally {
    btn.disabled = false;
    btn.textContent = prevLabel;
  }
});

/* Active remote endpoints for the app currently open in the modal. */
function isPrivateIp(ip) {
  if (!ip) return false;
  if (ip.startsWith("10.") || ip.startsWith("192.168.") || ip.startsWith("127.")) return true;
  if (ip.startsWith("169.254.")) return true;
  if (ip.startsWith("::1") || ip.startsWith("fe80:") || ip.startsWith("fc") || ip.startsWith("fd")) return true;
  if (/^172\.(1[6-9]|2\d|3[01])\./.test(ip)) return true;
  if (/^100\.(6[4-9]|[7-9]\d|1[01]\d|12[0-7])\./.test(ip)) return true;
  return false;
}

function fmtEndpoint(ip, port) {
  if (!ip) return "*";
  const host = ip.includes(":") ? `[${ip}]` : ip;
  return port ? `${host}:${port}` : host;
}

function renderDetailConnections(conns) {
  const wrap = document.getElementById("detail-conns-wrap");
  const list = document.getElementById("detail-conns-list");
  if (!wrap || !list) return;
  if (!conns || conns.length === 0) {
    wrap.classList.add("hidden");
    list.innerHTML = "";
    return;
  }
  const title = wrap.querySelector(".detail-conns-title");
  if (title) title.textContent = `Active Connections (${conns.length})`;
  list.innerHTML = conns.map(c => {
    const lan = isPrivateIp(c.remote_ip);
    const local = c.local_port ? fmtEndpoint(c.local_ip, c.local_port) : (c.local_ip || "—");
    const remote = c.remote_port
      ? fmtEndpoint(c.remote_ip, c.remote_port)
      : (c.remote_ip || "—");
    return `<div class="detail-conns-row">
      <span class="dc-proto">${escapeHtml(c.proto)}</span>
      <span class="dc-local" title="${escapeHtml(local)}">${escapeHtml(local)}</span>
      <span class="dc-remote ${lan ? "dc-lan" : ""}" title="${escapeHtml(remote)}">${escapeHtml(remote)}</span>
      <span class="dc-state">${escapeHtml(c.state || "")}</span>
    </div>`;
  }).join("");
  wrap.classList.remove("hidden");
}

let detailChartRaf = 0;
function drawDetailChart(hourly) {
  const canvas = document.getElementById("detail-chart");
  if (!canvas) return;
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.clientWidth, h = canvas.clientHeight;
  if (w < 10 || h < 10) return;
  canvas.width = Math.round(w * dpr);
  canvas.height = Math.round(h * dpr);
  const ctx = canvas.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);

  const N = 24;
  const dlArr = new Array(N).fill(0);
  const ulArr = new Array(N).fill(0);
  if (hourly && hourly.length) {
    for (const [hr, dl, ul] of hourly) {
      const i = Math.min(23, Math.max(0, hr | 0));
      dlArr[i] += dl || 0; ulArr[i] += ul || 0;
    }
  }
  const totals = dlArr.map((v, i) => v + ulArr[i]);
  const max = Math.max(...totals, 1);
  const nowHour = new Date().getHours();
  const leftPad = 6, rightPad = 6, topPad = 12, bottomPad = 22;
  const chartW = w - leftPad - rightPad;
  const chartH = h - topPad - bottomPad;
  const baseY = topPad + chartH;

  if (detailChartRaf) cancelAnimationFrame(detailChartRaf);
  const t0 = performance.now();
  const DUR = 620;
  const render = (now) => {
    const p = Math.min(1, Math.max(0, (now - t0) / DUR));
    const e = easeOutCubic(p);
    ctx.clearRect(0, 0, w, h);

    ctx.strokeStyle = COLORS.grid;
    ctx.lineWidth = 1;
    ctx.setLineDash([4, 5]);
    for (let g = 1; g <= 2; g++) {
      const y = Math.round(topPad + (g / 2.5) * chartH) + 0.5;
      ctx.beginPath(); ctx.moveTo(leftPad, y); ctx.lineTo(w - rightPad, y); ctx.stroke();
    }
    ctx.setLineDash([]);
    ctx.beginPath(); ctx.moveTo(leftPad, baseY + 0.5); ctx.lineTo(w - rightPad, baseY + 0.5); ctx.stroke();

    const slot = chartW / N;
    const barW = Math.max(3, Math.min(14, slot * 0.58));
    for (let i = 0; i < N; i++) {
      const x = leftPad + i * slot + (slot - barW) / 2;
      const totalH = (totals[i] / max) * chartH * e;
      if (totalH <= 0.2) continue;
      const dlH = (dlArr[i] / max) * chartH * e;
      const ulH = Math.max(0, totalH - dlH);
      const dim = i === nowHour ? 1 : 0.68;
      const r = Math.min(4, barW / 2);
      ctx.save();
      ctx.globalAlpha = dim;
      if (ulH > 0.6) {
        const gd = ctx.createLinearGradient(0, baseY - dlH, 0, baseY);
        gd.addColorStop(0, COLORS.down);
        gd.addColorStop(1, COLORS.downFill);
        ctx.fillStyle = gd;
        ctx.fillRect(x, baseY - dlH, barW, dlH);
        const gu = ctx.createLinearGradient(0, baseY - totalH, 0, baseY - dlH);
        gu.addColorStop(0, COLORS.up);
        gu.addColorStop(1, COLORS.upFill);
        ctx.fillStyle = gu;
        roundRectTop(ctx, x, baseY - totalH, barW, ulH, r);
        ctx.fill();
      } else {
        const gd = ctx.createLinearGradient(0, baseY - totalH, 0, baseY);
        gd.addColorStop(0, COLORS.down);
        gd.addColorStop(1, COLORS.downFill);
        ctx.fillStyle = gd;
        roundRectTop(ctx, x, baseY - totalH, barW, totalH, r);
        ctx.fill();
      }
      ctx.restore();
    }

    ctx.fillStyle = COLORS.axis;
    ctx.font = "9.5px 'JetBrains Mono', Consolas, monospace";
    ctx.textAlign = "center";
    ctx.textBaseline = "top";
    // All 24 hours of the day, in order (00 .. 23).
    for (let i = 0; i < N; i++) {
      ctx.fillText(String(i).padStart(2, "0"), leftPad + i * slot + slot / 2, baseY + 6);
    }
    if (p < 1) detailChartRaf = requestAnimationFrame(render);
    else detailChartRaf = 0;
  };
  detailChartRaf = requestAnimationFrame(render);
}

/* ---------- HISTORY ---------- */
function handleHistoryViewChange() {
  const mode = document.getElementById("history-view-select").value;
  const daily = document.getElementById("history-daily-layout");
  const summary = document.getElementById("history-summary-layout");
  const network = document.getElementById("history-network-layout");

  daily.classList.add("hidden");
  summary.classList.add("hidden");
  network.classList.add("hidden");

  if (mode === "daily") {
    daily.classList.remove("hidden");
    loadCalendar();
    if (selectedDateStr) loadHistoryForDay(selectedDateStr);
  } else if (mode === "network") {
    network.classList.remove("hidden");
    loadSsids();
  } else {
    summary.classList.remove("hidden");
    loadHistorySummary(mode);
  }
}

document.getElementById("history-view-select").addEventListener("change", handleHistoryViewChange);

async function loadCalendar() {
  const gen = ++calendarGen;
  const year = currentCalDate.getFullYear();
  const month = currentCalDate.getMonth();
  const monthNames = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
  document.getElementById("cal-month-year").textContent = `${monthNames[month]} ${year}`;

  const firstDay = new Date(year, month, 1);
  const lastDay = new Date(year, month + 1, 0);
  const startingDayOfWeek = (firstDay.getDay() + 6) % 7;
  const numDays = lastDay.getDate();

  // Fetch FIRST — only clear the container once the data is ready.
  // This avoids the "two calendars" race when loadCalendar is invoked
  // twice in quick succession (rapid prev/next clicks, tab re-click).
  let daysWithData = [];
  try {
    const yearMonth = `${year}-${String(month + 1).padStart(2, "0")}`;
    daysWithData = await invoke("get_days_with_data", { yearMonth });
  } catch (e) { console.error(e); }

  // If a newer loadCalendar() started while we were awaiting, bail out.
  if (gen !== calendarGen) return;

  const daysContainer = document.getElementById("calendar-days");
  daysContainer.innerHTML = "";

  for (let i = 0; i < startingDayOfWeek; i++) {
    const empty = document.createElement("div");
    empty.className = "cal-day empty";
    daysContainer.appendChild(empty);
  }

  const today = new Date();
  const todayStr = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}-${String(today.getDate()).padStart(2, "0")}`;

  for (let i = 1; i <= numDays; i++) {
    const dayStr = `${year}-${String(month + 1).padStart(2, "0")}-${String(i).padStart(2, "0")}`;
    const el = document.createElement("div");
    el.className = "cal-day";
    el.textContent = i;
    if (dayStr === todayStr) el.classList.add("today");
    if (daysWithData.includes(dayStr)) el.classList.add("has-data");
    if (dayStr === selectedDateStr) el.classList.add("selected");
    el.addEventListener("click", () => {
      selectedDateStr = dayStr;
      // Just toggle the .selected class — rebuilding the whole grid
      // was the other source of the duplicate-calendar race.
      daysContainer.querySelectorAll(".cal-day").forEach(c => c.classList.remove("selected"));
      el.classList.add("selected");
      loadHistoryForDay(dayStr);
    });
    daysContainer.appendChild(el);
  }
}

async function loadHistoryForDay(dateStr) {
  const gen = ++dayLoadGen;
  ++dayDetailGen;
  const label = document.getElementById("selected-date-label");
  label.textContent = `Data for ${dateStr}`;
  const netList = document.getElementById("history-day-list");
  const detail = document.getElementById("history-day-detail");
  netList.innerHTML = '<div class="net-empty">Loading…</div>';
  detail.classList.add("hidden");
  detail.innerHTML = "";
  daySelectedNet = "__all__";
  dayAppsCache = [];

  try {
    const s = await invoke("get_state");
    allProcesses = s.processes;
  } catch (e) {}

  let nets;
  try {
    nets = await invoke("get_history_day_ssids", { date: dateStr });
  } catch (e) {
    if (gen === dayLoadGen) netList.innerHTML = '<div class="net-empty" style="color:var(--danger)">Failed to load networks for this day.</div>';
    return;
  }
  if (gen !== dayLoadGen || selectedDateStr !== dateStr) return;

  dayNetsCache = nets || [];
  renderDayNetList();
  selectDayNetwork("__all__");
}

function renderDayNetList() {
  const wrap = document.getElementById("history-day-list");
  if (!wrap) return;
  const nets = dayNetsCache;
  const allIn = nets.reduce((a, n) => a + n.bytes_in, 0);
  const allOut = nets.reduce((a, n) => a + n.bytes_out, 0);
  const firstTs = nets.length ? Math.min(...nets.map(n => n.first_ts)) : 0;
  const lastTs = nets.length ? Math.max(...nets.map(n => n.last_ts)) : 0;
  const sel = daySelectedNet;
  const head = `<div class="day-section-head">
      <span class="panel-title">Wi-Fi Networks on This Day</span>
      <span class="day-count-badge">${nets.length ? `${nets.length} network${nets.length === 1 ? "" : "s"}` : "No Wi-Fi recorded"}</span>
    </div>`;
  if (nets.length === 0) {
    wrap.innerHTML = head + `<div class="net-empty">No Wi-Fi network name was recorded on this day. Combined per-app usage is shown below.</div>`;
    return;
  }
  const row = (key, icon, name, dl, ul, f, l, isAll) => `
    <div class="day-net-row ${sel === key ? "active" : ""} ${isAll ? "all-row" : ""}" data-net="${escapeHtml(key)}" title="${escapeHtml(name)}">
      ${svgIcon(icon, "icon icon-sm")}
      <span class="day-net-name">${escapeHtml(name)}</span>
      <span class="down-col">${svgIcon("download", "icon icon-xs")}${fmtBytes(dl)}</span>
      <span class="up-col">${svgIcon("upload", "icon icon-xs")}${fmtBytes(ul)}</span>
      <span class="tot-col mono">${fmtBytes(dl + ul)}</span>
      <span class="day-net-time">${fmtClock(f)} – ${fmtClock(l)}</span>
    </div>`;
  wrap.innerHTML = head +
    `<div class="day-net-headrow">
       <span></span><span>Network</span><span>Download</span><span>Upload</span><span>Total</span><span>Active</span>
     </div>
     <div class="day-net-rows">
       ${row("__all__", "globe", "All networks", allIn, allOut, firstTs, lastTs, true)}
       ${nets.map(n => row(n.ssid, "wifi", n.ssid, n.bytes_in, n.bytes_out, n.first_ts, n.last_ts, false)).join("")}
     </div>`;
  wrap.querySelectorAll(".day-net-row").forEach(el => {
    el.addEventListener("click", () => selectDayNetwork(el.dataset.net));
  });
}

async function selectDayNetwork(key) {
  const gen = ++dayDetailGen;
  daySelectedNet = key;
  renderDayNetList();
  const detail = document.getElementById("history-day-detail");
  if (!detail) return;
  detail.classList.remove("hidden");
  detail.innerHTML = '<div class="net-empty">Loading apps…</div>';

  try {
    let apps;
    if (key === "__all__") {
      apps = await invoke("get_history_day", { date: selectedDateStr });
    } else {
      apps = await invoke("get_history_day_processes", { ssid: key, date: selectedDateStr });
    }
    if (gen !== dayDetailGen || daySelectedNet !== key) return;
    dayAppsCache = apps || [];
    renderDayDetail(key);
    pollDayIcons(key, gen);
  } catch (e) {
    console.error(e);
    if (gen === dayDetailGen) detail.innerHTML = '<div class="net-empty" style="color:var(--danger)">Failed to load per-app usage for this network.</div>';
  }
}

function renderDayDetail(key) {
  const detail = document.getElementById("history-day-detail");
  if (!detail) return;
  const apps = dayAppsCache;
  const isAll = key === "__all__";
  const net = isAll ? null : dayNetsCache.find(n => n.ssid === key);
  const dl = apps.reduce((a, p) => a + p.bytes_in, 0);
  const ul = apps.reduce((a, p) => a + p.bytes_out, 0);
  const firstTs = net ? net.first_ts : (dayNetsCache.length ? Math.min(...dayNetsCache.map(n => n.first_ts)) : 0);
  const lastTs = net ? net.last_ts : (dayNetsCache.length ? Math.max(...dayNetsCache.map(n => n.last_ts)) : 0);
  const title = isAll ? "All Networks" : key;
  const metaBits = [
    `<b>${escapeHtml(selectedDateStr || "")}</b>`,
    firstTs ? `Active <b>${fmtClock(firstTs)} – ${fmtClock(lastTs)}</b> <span class="dim">(${escapeHtml(fmtDuration(lastTs - firstTs))})</span>` : "",
    `<b>${apps.length}</b> app${apps.length === 1 ? "" : "s"}`,
  ].filter(Boolean);

  let html = `
    <div class="day-detail-head">
      <div class="net-report-icon">${isAll ? svgIcon("globe", "icon") : svgIcon("wifi", "icon")}</div>
      <div class="net-report-title-text">
        <div class="net-report-name">${escapeHtml(title)}</div>
        <div class="net-report-meta">${metaBits.join('<span class="meta-sep">•</span>')}</div>
      </div>
    </div>
    <div class="ssid-summary-stats day-stats">
      <div class="ssid-stat-card is-total">
        <div class="ssid-stat-label">Total Usage</div>
        <div class="ssid-stat-total mono">${fmtBytes(dl + ul)}</div>
        <div class="ssid-stat-splits mono">
          <span class="down-col">${svgIcon("download", "icon icon-xs")}${fmtBytes(dl)}</span>
          <span class="up-col">${svgIcon("upload", "icon icon-xs")}${fmtBytes(ul)}</span>
        </div>
      </div>
      <div class="ssid-stat-card">
        <div class="ssid-stat-label">Download</div>
        <div class="ssid-stat-total mono down-col">${fmtBytes(dl)}</div>
      </div>
      <div class="ssid-stat-card">
        <div class="ssid-stat-label">Upload</div>
        <div class="ssid-stat-total mono up-col">${fmtBytes(ul)}</div>
      </div>
    </div>
    <div class="rules-section-title net-section-title">
      <span>${isAll ? "All Apps on This Day" : `Apps on ${escapeHtml(title)}`}</span>
      <span class="day-app-hint">Click an app for its hourly graph</span>
    </div>`;

  if (!apps.length) {
    html += `<div class="net-empty">No app traffic recorded${isAll ? "" : " on this network"} for this day.</div>`;
  } else {
    const grand = dl + ul || 1;
    html += `<div class="day-app-list">` + apps.map((p, i) => {
      const iconB64 = p.icon_b64 || getIconFromLive(p.process_name);
      const iconHtml = iconB64
        ? `<img class="history-app-icon" src="data:image/png;base64,${iconB64}" />`
        : `<div class="history-app-avatar">${avatarSvg(p.process_name)}</div>`;
      const total = p.bytes_in + p.bytes_out;
      const pct = Math.max(0, Math.min(100, (total / grand) * 100));
      return `<div class="history-day-row net-app-row day-app-row" data-name="${escapeHtml(p.process_name)}" title="${escapeHtml(p.process_name)} — click for hourly graph">
        <span class="col-num">${i + 1}</span>
        ${iconHtml}
        <span class="net-app-name">${escapeHtml(p.process_name)}</span>
        <span class="down-col">${svgIcon("download", "icon icon-xs")}${fmtBytes(p.bytes_in)}</span>
        <span class="up-col">${svgIcon("upload", "icon icon-xs")}${fmtBytes(p.bytes_out)}</span>
        <span class="net-app-share">
          <span class="net-app-bar"><span class="net-app-bar-fill" style="width:${pct.toFixed(1)}%"></span></span>
          <span class="mono net-app-pct">${pct >= 10 ? pct.toFixed(0) : pct.toFixed(1)}%</span>
        </span>
      </div>`;
    }).join("") + `</div>`;
  }
  detail.innerHTML = html;
  detail.querySelectorAll(".day-app-row").forEach(el => {
    el.addEventListener("click", () => {
      const name = el.dataset.name;
      const rec = dayAppsCache.find(p => p.process_name === name) || {};
      const icon = rec.icon_b64 || getIconFromLive(name) || null;
      const ssid = daySelectedNet === "__all__" ? null : daySelectedNet;
      showHistoryGraph(name, selectedDateStr, icon, ssid);
    });
  });
}

function pollDayIcons(key, gen) {
  const names = [...new Set(dayAppsCache
    .filter(p => !p.icon_b64 && !getIconFromLive(p.process_name))
    .map(p => p.process_name))];
  if (!names.length) return;
  let attempts = 0;
  const poll = setInterval(async () => {
    attempts++;
    if (attempts > 8 || gen !== dayDetailGen || daySelectedNet !== key) { clearInterval(poll); return; }
    try {
      const icons = await invoke("get_icons_for_names", { names });
      let updated = false;
      dayAppsCache.forEach(p => {
        if (!p.icon_b64 && icons[p.process_name]) { p.icon_b64 = icons[p.process_name]; updated = true; }
      });
      if (updated) renderDayDetail(key);
      if (!dayAppsCache.some(p => !p.icon_b64 && !getIconFromLive(p.process_name))) clearInterval(poll);
    } catch (e) { clearInterval(poll); }
  }, 500);
}

async function loadHistorySummary(mode) {
  const list = document.getElementById("history-summary-list");
  list.innerHTML = '<div style="padding:20px; color:var(--text-dim)">Loading...</div>';
  document.getElementById("summary-period-label").textContent = mode === "monthly" ? "Monthly Summary" : "Yearly Summary";
  try {
    const rows = await invoke("get_history", { kind: mode, limit: 10000 });
    if (!rows || rows.length === 0) {
      list.innerHTML = '<div style="padding:20px; color:var(--text-dim)">No data recorded yet.</div>';
      return;
    }
    const summary = {};
    rows.forEach(r => {
      if (!summary[r.period]) summary[r.period] = { in: 0, out: 0 };
      summary[r.period].in += r.bytes_in;
      summary[r.period].out += r.bytes_out;
    });
    const sortedPeriods = Object.keys(summary).sort().reverse();
    let html = "";
    sortedPeriods.forEach(p => {
      const s = summary[p];
      html += `
        <div class="history-day-row summary-row" data-period="${escapeHtml(p)}">
          <span></span>
          <span style="font-weight: 700;">${escapeHtml(p)}</span>
          <span class="down-col" style="text-align: right;">${svgIcon("download", "icon icon-sm")} ${fmtBytes(s.in)}</span>
          <span class="up-col" style="text-align: right;">${svgIcon("upload", "icon icon-sm")} ${fmtBytes(s.out)}</span>
        </div>
      `;
    });
    list.innerHTML = html;
  } catch (e) {
    console.error(e);
    list.innerHTML = '<div style="padding:20px; color:var(--danger)">Failed to load summary.</div>';
  }
}

document.getElementById("cal-prev").addEventListener("click", () => {
  currentCalDate.setMonth(currentCalDate.getMonth() - 1);
  loadCalendar();
});
document.getElementById("cal-next").addEventListener("click", () => {
  currentCalDate.setMonth(currentCalDate.getMonth() + 1);
  loadCalendar();
});

/* ---------- Network (Wi-Fi / SSID) profile reports ---------- */
const SSID_MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
function pad2(n) { return String(n).padStart(2, "0"); }
function localDateStr(d) {
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
}
function fmtClock(ts) {
  const d = new Date(ts * 1000);
  return `${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}
function fmtDateTime(ts) {
  if (!ts) return "—";
  const d = new Date(ts * 1000);
  return `${SSID_MONTHS[d.getMonth()]} ${d.getDate()}, ${d.getFullYear()} · ${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}
function fmtRelDay(ts) {
  if (!ts) return "—";
  const d = new Date(ts * 1000);
  const now = new Date();
  const dayStart = (x) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const diff = Math.round((dayStart(now) - dayStart(d)) / 86400000);
  if (diff === 0) return `Today ${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
  if (diff === 1) return `Yesterday ${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
  if (d.getFullYear() === now.getFullYear()) return `${SSID_MONTHS[d.getMonth()]} ${d.getDate()}`;
  return `${SSID_MONTHS[d.getMonth()]} ${d.getDate()}, ${d.getFullYear()}`;
}
function fmtDuration(secs) {
  secs = Math.max(0, Math.round(secs || 0));
  if (secs < 60) return `${secs}s`;
  const m = Math.floor(secs / 60);
  if (m < 60) return `${m}m`;
  const h = Math.floor(m / 60);
  if (h < 24) return `${h}h ${m % 60}m`;
  return `${Math.floor(h / 24)}d ${h % 24}h`;
}
function shortDayLabel(dateStr) {
  const parts = String(dateStr || "").split("-");
  if (parts.length !== 3) return dateStr || "";
  const mi = parseInt(parts[1], 10) - 1;
  return `${SSID_MONTHS[mi] || parts[1]} ${parseInt(parts[2], 10)}`;
}

async function loadSsids(silent = false) {
  const list = document.getElementById("ssid-list");
  if (!list) return;
  if (!silent) list.innerHTML = '<div class="net-empty">Loading…</div>';
  try {
    const profiles = await invoke("get_ssid_profiles");
    ssidProfiles = profiles || [];
    const countEl = document.getElementById("ssid-count");
    if (countEl) countEl.textContent = ssidProfiles.length ? `${ssidProfiles.length} profile${ssidProfiles.length === 1 ? "" : "s"}` : "";
    if (ssidProfiles.length === 0) {
      list.innerHTML = '<div class="net-empty">No network profiles yet. Connect to Wi-Fi or a wired network and let the app collect traffic — a profile is created automatically for every network name.</div>';
      document.getElementById("ssid-summary-title").textContent = "No networks yet";
      document.getElementById("ssid-meta").textContent = "Profiles are created automatically from the network this PC is connected to.";
      document.getElementById("ssid-summary-stats").innerHTML = "";
      document.getElementById("ssid-daily-table").innerHTML = "";
      document.getElementById("ssid-process-list").innerHTML = "";
      document.getElementById("ssid-current-badge").classList.add("hidden");
      ssidDailyData = [];
      drawSsidDailyChart([]);
      return;
    }
    const want = selectedSsid || currentSsid;
    const target = (want && ssidProfiles.some(p => p.ssid === want)) ? want : ssidProfiles[0].ssid;
    renderSsidList();
    if (!silent || target !== selectedSsid) loadSsidDetail(target, silent);
    else loadSsidDetail(target, true);
  } catch (e) {
    console.error(e);
    if (!silent) list.innerHTML = '<div class="net-empty" style="color:var(--danger)">Failed to load network profiles.</div>';
  }
}

function renderSsidList() {
  const list = document.getElementById("ssid-list");
  if (!list) return;
  const sel = selectedSsid || currentSsid;
  list.innerHTML = ssidProfiles.map(p => {
    const total = p.all_in + p.all_out;
    return `<div class="ssid-row ${p.ssid === sel ? "active" : ""} ${p.is_current ? "is-current" : ""}" data-ssid="${escapeHtml(p.ssid)}" title="${escapeHtml(p.ssid)}">
      <div class="ssid-row-top">
        <span class="ssid-row-name">${svgIcon("wifi", "icon icon-sm")}<span class="ssid-row-text">${escapeHtml(p.ssid)}</span></span>
        ${p.is_current ? '<span class="ssid-live"><span class="ssid-live-dot"></span>Live</span>' : ""}
      </div>
      <div class="ssid-row-meta">
        <span class="ssid-row-total mono">${fmtBytes(total)}</span>
        <span class="ssid-row-dot">·</span>
        <span class="ssid-row-when">${escapeHtml(fmtRelDay(p.last_seen))}</span>
      </div>
      <div class="ssid-row-split mono">
        <span class="down-col">${svgIcon("download", "icon icon-xs")}${fmtBytes(p.all_in)}</span>
        <span class="up-col">${svgIcon("upload", "icon icon-xs")}${fmtBytes(p.all_out)}</span>
      </div>
    </div>`;
  }).join("");
  list.querySelectorAll(".ssid-row").forEach(el => {
    el.addEventListener("click", () => loadSsidDetail(el.dataset.ssid));
  });
}

async function loadSsidDetail(ssid, silent = false) {
  const gen = ++ssidDetailGen;
  selectedSsid = ssid;
  document.querySelectorAll(".ssid-row").forEach(el => {
    el.classList.toggle("active", el.dataset.ssid === ssid);
  });

  document.getElementById("ssid-summary-title").textContent = ssid;
  const metaEl = document.getElementById("ssid-meta");
  const badgeEl = document.getElementById("ssid-current-badge");
  const stats = document.getElementById("ssid-summary-stats");
  const dayTable = document.getElementById("ssid-daily-table");
  const procList = document.getElementById("ssid-process-list");
  if (!silent) {
    stats.innerHTML = '<div class="net-empty">Loading…</div>';
    dayTable.innerHTML = "";
    procList.innerHTML = "";
    metaEl.textContent = "";
  }

  try {
    const [sum, daily] = await Promise.all([
      invoke("get_ssid_summary", { ssid }),
      invoke("get_ssid_daily", { ssid }),
    ]);
    if (gen !== ssidDetailGen) return;

    const prof = ssidProfiles.find(p => p.ssid === ssid);
    badgeEl.classList.toggle("hidden", !(prof && prof.is_current));
    if (!sum) {
      metaEl.textContent = "No recorded traffic for this profile.";
      stats.innerHTML = '<div class="net-empty">No data.</div>';
      dayTable.innerHTML = "";
      ssidDailyData = [];
      drawSsidDailyChart([]);
      procList.innerHTML = "";
      return;
    }
    metaEl.innerHTML = `First used <b>${escapeHtml(fmtDateTime(sum.first_seen))}</b><span class="meta-sep">•</span>Last used <b>${escapeHtml(fmtDateTime(sum.last_seen))}</b><span class="meta-sep">•</span><b>${sum.days_active}</b> active day${sum.days_active === 1 ? "" : "s"}`;

    const cards = [
      ["Today", sum.today_in, sum.today_out],
      ["Last 7 Days", sum.week_in, sum.week_out],
      ["This Month", sum.month_in, sum.month_out],
      ["This Year", sum.year_in, sum.year_out],
      ["All Time", sum.all_in, sum.all_out],
    ];
    stats.innerHTML = cards.map(([label, dl, ul]) => `
      <div class="ssid-stat-card ${label === "All Time" ? "is-total" : ""}">
        <div class="ssid-stat-label">${label}</div>
        <div class="ssid-stat-total mono">${fmtBytes(dl + ul)}</div>
        <div class="ssid-stat-splits mono">
          <span class="down-col">${svgIcon("download", "icon icon-xs")}${fmtBytes(dl)}</span>
          <span class="up-col">${svgIcon("upload", "icon icon-xs")}${fmtBytes(ul)}</span>
        </div>
      </div>`).join("");

    ssidDailyData = daily || [];
    drawSsidDailyChart(ssidDailyData, !silent);
    renderSsidDailyTable(ssidDailyData);

    loadSsidProcesses(ssid, silent);
  } catch (e) {
    console.error(e);
    if (gen === ssidDetailGen) {
      stats.innerHTML = '<div class="net-empty" style="color:var(--danger)">Failed to load network profile.</div>';
    }
  }
}

function renderSsidDailyTable(days) {
  const wrap = document.getElementById("ssid-daily-table");
  if (!wrap) return;
  if (!days || days.length === 0) {
    wrap.innerHTML = '<div class="net-empty">No daily records for this profile.</div>';
    return;
  }
  const todayStr = localDateStr(new Date());
  const rows = [...days].reverse();
  wrap.innerHTML = rows.map(d => {
    const total = d.bytes_in + d.bytes_out;
    const isToday = d.date === todayStr;
    return `<div class="net-day-row ${isToday ? "is-today" : ""}">
      <span class="net-day-date">${escapeHtml(d.date)}${isToday ? '<span class="net-today-tag">Today</span>' : ""}</span>
      <span class="down-col">${svgIcon("download", "icon icon-xs")}${fmtBytes(d.bytes_in)}</span>
      <span class="up-col">${svgIcon("upload", "icon icon-xs")}${fmtBytes(d.bytes_out)}</span>
      <span class="mono net-day-total">${fmtBytes(total)}</span>
      <span class="dim net-day-time" title="Active for ${escapeHtml(fmtDuration(d.last_ts - d.first_ts))}">${fmtClock(d.first_ts)} – ${fmtClock(d.last_ts)}</span>
    </div>`;
  }).join("");
}

/* Daily stacked bar chart: download (grass green) at the bottom, upload
   (sky blue) stacked on top; bars are solid-filled and animate in. */
let ssidDailyRaf = 0;
function drawSsidDailyChart(days, animate = false) {
  const canvas = document.getElementById("ssid-daily-chart");
  if (!canvas) return;
  const wrap = canvas.parentElement;
  const w = wrap ? wrap.clientWidth : 0;
  const h = wrap ? wrap.clientHeight : 0;
  if (w < 10 || h < 10) return;
  const dpr = window.devicePixelRatio || 1;
  canvas.width = Math.round(w * dpr);
  canvas.height = Math.round(h * dpr);
  const ctx = canvas.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);

  if (ssidDailyRaf) { cancelAnimationFrame(ssidDailyRaf); ssidDailyRaf = 0; }
  if (!days || days.length === 0) {
    ctx.fillStyle = COLORS.axis;
    ctx.font = "11px 'Segoe UI', sans-serif";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText("No daily data yet", w / 2, h / 2);
    return;
  }

  const leftPad = 54, rightPad = 10, topPad = 10, bottomPad = 22;
  const chartW = Math.max(1, w - leftPad - rightPad);
  const chartH = Math.max(1, h - topPad - bottomPad);
  const baseY = topPad + chartH;
  const n = days.length;
  const max = Math.max(...days.map(d => d.bytes_in + d.bytes_out), 1);
  const slot = chartW / n;
  const barW = Math.max(2, Math.min(22, slot * 0.62));
  const t0 = performance.now();
  const DUR = 560;

  const paint = (now) => {
    const p = animate ? Math.min(1, Math.max(0, (now - t0) / DUR)) : 1;
    const e = easeOutCubic(p);
    ctx.clearRect(0, 0, w, h);

    ctx.font = "10px 'JetBrains Mono', Consolas, monospace";
    ctx.textAlign = "right";
    ctx.textBaseline = "middle";
    for (let g = 0; g <= 2; g++) {
      const y = Math.round(topPad + (g / 2) * chartH) + 0.5;
      ctx.strokeStyle = COLORS.grid;
      ctx.lineWidth = 1;
      ctx.setLineDash(g === 2 ? [] : [3, 4]);
      ctx.beginPath();
      ctx.moveTo(leftPad, y);
      ctx.lineTo(w - rightPad, y);
      ctx.stroke();
      ctx.fillStyle = COLORS.axis;
      ctx.fillText(fmtBytes(max * (1 - g / 2)), leftPad - 6, y);
    }
    ctx.setLineDash([]);

    for (let i = 0; i < n; i++) {
      const d = days[i];
      const dlH = (d.bytes_in / max) * chartH * e;
      const ulH = (d.bytes_out / max) * chartH * e;
      const totalH = dlH + ulH;
      if (totalH <= 0.3) continue;
      const x = leftPad + i * slot + (slot - barW) / 2;
      const r = Math.min(4, barW / 2);
      if (ulH > 0.6) {
        ctx.fillStyle = COLORS.down;
        ctx.fillRect(x, baseY - dlH, barW, dlH);
        ctx.fillStyle = COLORS.up;
        roundRectTop(ctx, x, baseY - totalH, barW, ulH, r);
        ctx.fill();
      } else {
        ctx.fillStyle = COLORS.down;
        roundRectTop(ctx, x, baseY - totalH, barW, totalH, r);
        ctx.fill();
      }
    }

    ctx.fillStyle = COLORS.axis;
    ctx.font = "10px 'JetBrains Mono', Consolas, monospace";
    ctx.textAlign = "center";
    ctx.textBaseline = "top";
    const step = Math.max(1, Math.ceil(n / Math.max(1, Math.floor(chartW / 72))));
    for (let i = 0; i < n; i += step) {
      ctx.fillText(shortDayLabel(days[i].date), leftPad + i * slot + slot / 2, baseY + 6);
    }
    if (!animate || p >= 1) { ssidDailyRaf = 0; return; }
    ssidDailyRaf = requestAnimationFrame(paint);
  };
  if (animate) ssidDailyRaf = requestAnimationFrame(paint);
  else paint(performance.now());
}

function redrawSsidChart() {
  const netLayout = document.getElementById("history-network-layout");
  if (!netLayout || netLayout.classList.contains("hidden")) return;
  drawSsidDailyChart(ssidDailyData, false);
}

function sinceForSsidPeriod(period) {
  const now = new Date();
  if (period === "today") return Math.floor(new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime() / 1000);
  if (period === "week") return Math.floor(now.getTime() / 1000) - 7 * 86400;
  if (period === "month") return Math.floor(new Date(now.getFullYear(), now.getMonth(), 1).getTime() / 1000);
  return null;
}

async function loadSsidProcesses(ssid, silent = false) {
  const gen = ++ssidPeriodGen;
  const list = document.getElementById("ssid-process-list");
  if (!list) return;
  if (!silent) list.innerHTML = '<div class="net-empty">Loading…</div>';
  try {
    const procs = await invoke("get_ssid_processes_cmd", { ssid, since: sinceForSsidPeriod(ssidPeriod) });
    if (gen !== ssidPeriodGen || selectedSsid !== ssid) return;
    ssidProcsCache = procs || [];
    renderSsidProcesses();
    pollSsidIcons(ssid, gen);
  } catch (e) {
    console.error(e);
    if (gen === ssidPeriodGen) list.innerHTML = '<div class="net-empty" style="color:var(--danger)">Failed to load per-app usage.</div>';
  }
}

function renderSsidProcesses() {
  const list = document.getElementById("ssid-process-list");
  if (!list) return;
  const procs = ssidProcsCache;
  if (!procs.length) {
    const label = { all: "all time", today: "today", week: "the last 7 days", month: "this month" }[ssidPeriod] || "this period";
    list.innerHTML = `<div class="net-empty">No app traffic recorded on this network for ${label}.</div>`;
    return;
  }
  const grand = procs.reduce((a, p) => a + p.bytes_in + p.bytes_out, 0) || 1;
  list.innerHTML = procs.map((p, i) => {
    const iconHtml = p.icon_b64
      ? `<img class="history-app-icon" src="data:image/png;base64,${p.icon_b64}" />`
      : `<div class="history-app-avatar">${avatarSvg(p.process_name)}</div>`;
    const total = p.bytes_in + p.bytes_out;
    const pct = Math.max(0, Math.min(100, (total / grand) * 100));
    return `<div class="history-day-row net-app-row" data-name="${escapeHtml(p.process_name)}" title="${escapeHtml(p.process_name)}">
      <span class="col-num">${i + 1}</span>
      ${iconHtml}
      <span class="net-app-name">${escapeHtml(p.process_name)}</span>
      <span class="down-col">${svgIcon("download", "icon icon-xs")}${fmtBytes(p.bytes_in)}</span>
      <span class="up-col">${svgIcon("upload", "icon icon-xs")}${fmtBytes(p.bytes_out)}</span>
      <span class="net-app-share">
        <span class="net-app-bar"><span class="net-app-bar-fill" style="width:${pct.toFixed(1)}%"></span></span>
        <span class="mono net-app-pct">${pct >= 10 ? pct.toFixed(0) : pct.toFixed(1)}%</span>
      </span>
    </div>`;
  }).join("");
}

function pollSsidIcons(ssid, gen) {
  const names = [...new Set(ssidProcsCache.filter(p => !p.icon_b64).map(p => p.process_name))];
  if (!names.length) return;
  let attempts = 0;
  const poll = setInterval(async () => {
    attempts++;
    if (attempts > 8) { clearInterval(poll); return; }
    if (gen !== ssidPeriodGen || selectedSsid !== ssid) { clearInterval(poll); return; }
    try {
      const icons = await invoke("get_icons_for_names", { names });
      let updated = false;
      ssidProcsCache.forEach(p => {
        if (!p.icon_b64 && icons[p.process_name]) { p.icon_b64 = icons[p.process_name]; updated = true; }
      });
      if (updated) renderSsidProcesses();
      if (!ssidProcsCache.some(p => !p.icon_b64)) clearInterval(poll);
    } catch (e) { clearInterval(poll); }
  }, 500);
}

const ssidPeriodEl = document.getElementById("ssid-period-select");
if (ssidPeriodEl) {
  ssidPeriodEl.value = ssidPeriod;
  ssidPeriodEl.addEventListener("change", (e) => {
    ssidPeriod = e.target.value;
    if (selectedSsid) loadSsidProcesses(selectedSsid);
  });
}

setInterval(() => {
  // Keep the open network report fresh (live profile keeps growing).
  if (currentView === "history" && !document.hidden && !document.querySelector(".modal:not(.hidden)")) {
    const netLayout = document.getElementById("history-network-layout");
    if (netLayout && !netLayout.classList.contains("hidden")) loadSsids(true);
  }
}, 15000);

window.showHistoryGraph = async (processName, date, iconB64, ssid = null) => {
  document.getElementById("hg-title").textContent = processName;
  document.getElementById("hg-date").textContent = ssid ? `Date: ${date} · Network: ${ssid}` : `Date: ${date}`;
  const iconEl = document.getElementById("hg-icon");
  const avatarEl = document.getElementById("hg-avatar");
  if (iconB64) {
    iconEl.src = "data:image/png;base64," + iconB64;
    iconEl.classList.remove("hidden");
    avatarEl.classList.add("hidden");
  } else {
    iconEl.classList.add("hidden");
    avatarEl.classList.remove("hidden");
    avatarEl.innerHTML = avatarSvg(processName);
  }
  document.getElementById("history-graph-modal").classList.remove("hidden");
  await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));

  const canvas = document.getElementById("history-graph-canvas");
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.clientWidth, h = canvas.clientHeight;
  if (w < 10 || h < 10) return;
  canvas.width = Math.round(w * dpr);
  canvas.height = Math.round(h * dpr);
  const ctx = canvas.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);

  try {
    const data = await invoke("get_history_daily_graph", { processName, date, ssid: ssid || null });
    if (!data || data.length === 0) {
      ctx.fillStyle = COLORS.axis;
      ctx.font = "14px sans-serif";
      ctx.textAlign = "center";
      ctx.fillText("No data for this day.", w / 2, h / 2);
      document.getElementById("hg-dl").textContent = "0 B";
      document.getElementById("hg-ul").textContent = "0 B";
      return;
    }
    let totalDl = 0, totalUl = 0;
    const N = 24;
    const dlArr = new Array(N).fill(0);
    const ulArr = new Array(N).fill(0);
    data.forEach(d => {
      const hr = Math.min(23, Math.max(0, d[0] | 0));
      dlArr[hr] = d[1]; ulArr[hr] = d[2];
      totalDl += d[1]; totalUl += d[2];
    });
    document.getElementById("hg-dl").textContent = fmtBytes(totalDl);
    document.getElementById("hg-ul").textContent = fmtBytes(totalUl);
    const max = Math.max(...dlArr, ...ulArr, 1);
    const leftPad = 8, rightPad = 8, topPad = 14, bottomPad = 26;
    const chartW = w - leftPad - rightPad;
    const chartH = h - topPad - bottomPad;
    const baseY = topPad + chartH;

    if (window._hgRaf) cancelAnimationFrame(window._hgRaf);
    const t0 = performance.now();
    const DUR = 640;
    const paint = (now) => {
      const p = Math.min(1, Math.max(0, (now - t0) / DUR));
      const e = easeOutCubic(p);
      ctx.clearRect(0, 0, w, h);

      ctx.strokeStyle = COLORS.grid;
      ctx.lineWidth = 1;
      ctx.setLineDash([4, 5]);
      for (let g = 1; g <= 4; g++) {
        const y = Math.round(topPad + (g / 5) * chartH) + 0.5;
        ctx.beginPath(); ctx.moveTo(leftPad, y); ctx.lineTo(w - rightPad, y); ctx.stroke();
      }
      ctx.setLineDash([]);
      ctx.strokeStyle = COLORS.grid;
      ctx.beginPath(); ctx.moveTo(leftPad, baseY + 0.5); ctx.lineTo(w - rightPad, baseY + 0.5); ctx.stroke();

      const slot = chartW / N;
      const barW = Math.max(3, Math.min(9, slot * 0.3));
      const gap = Math.max(1.5, Math.min(3, slot * 0.08));
      for (let i = 0; i < N; i++) {
        const cx = leftPad + i * slot + slot / 2;
        const xDl = cx - barW - gap / 2;
        const xUl = cx + gap / 2;
        const hDl = (dlArr[i] / max) * chartH * e;
        const hUl = (ulArr[i] / max) * chartH * e;
        if (hDl > 0.3) {
          const gd = ctx.createLinearGradient(0, baseY - hDl, 0, baseY);
          gd.addColorStop(0, COLORS.down);
          gd.addColorStop(1, COLORS.downFill);
          ctx.fillStyle = gd;
          roundRectTop(ctx, xDl, baseY - hDl, barW, hDl, Math.min(3, barW / 2));
          ctx.fill();
        }
        if (hUl > 0.3) {
          const gu = ctx.createLinearGradient(0, baseY - hUl, 0, baseY);
          gu.addColorStop(0, COLORS.up);
          gu.addColorStop(1, COLORS.upFill);
          ctx.fillStyle = gu;
          roundRectTop(ctx, xUl, baseY - hUl, barW, hUl, Math.min(3, barW / 2));
          ctx.fill();
        }
      }
      ctx.fillStyle = COLORS.axis;
      ctx.font = "9.5px 'JetBrains Mono', Consolas, monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "top";
      // All 24 hours of the day, in order (00 .. 23).
      for (let i = 0; i < N; i++) {
        ctx.fillText(i.toString().padStart(2, "0"), leftPad + i * slot + slot / 2, baseY + 8);
      }
      window._hgRaf = p < 1 ? requestAnimationFrame(paint) : 0;
    };
    window._hgRaf = requestAnimationFrame(paint);
  } catch (e) { console.error(e); }
};
function closeHistoryGraph() { document.getElementById("history-graph-modal").classList.add("hidden"); }
window.closeHistoryGraph = closeHistoryGraph;

/* ---------- PROTECT ---------- */
async function loadProtect(silent = false) {
  try {
    const [resp, rulesData, profileData, settingsData, blocklistData] = await Promise.all([
      invoke("list_protect_apps"),
      invoke("list_rules"),
      invoke("list_profiles"),
      invoke("get_settings"),
      invoke("get_blocklist"),
    ]);

    protectApps = resp.apps;
    activeProfile = resp.active_profile;
    currentProfiles = profileData[0] || [];
    appSettings = settingsData;
    updateBlockAllBanner(resp.block_all);
    document.getElementById("btn-block-all").textContent = resp.block_all ? "Unblock All" : "Block All";
    document.getElementById("btn-block-all").style.background = resp.block_all ? "var(--success)" : "";

    const profileSel = document.getElementById("profile-select");
    if (document.activeElement !== profileSel) {
      profileSel.innerHTML = currentProfiles.map(p =>
        `<option value="${escapeHtml(p)}" ${p === activeProfile ? "selected" : ""}>${escapeHtml(p)}</option>`
      ).join("");
    }

    const blocklistInput = document.getElementById("blocklist-input");
    if (document.activeElement !== blocklistInput) {
      blocklistInput.value = (blocklistData || []).join("\n");
    }

    renderProtectApps();
    renderManualRules(rulesData);
  } catch (e) {
    console.error("loadProtect", e);
    if (!silent) showToast("Failed to load Protect data", "error");
  }
}

document.getElementById("btn-refresh-protect").addEventListener("click", () => loadProtect());

function filterApps(apps, filter) {
  const q = protectSearch.trim().toLowerCase();
  let out = apps.filter(a => a.is_active);
  if (filter !== "all") {
    out = out.filter(a => {
      if (filter === "blocked") return a.blocked_in || a.blocked_out;
      if (filter === "blocked-in") return a.blocked_in;
      if (filter === "blocked-out") return a.blocked_out;
      if (filter === "no-rule") return !a.blocked_in && !a.blocked_out;
      return true;
    });
  }
  if (q) {
    out = out.filter(a =>
      (a.name || "").toLowerCase().includes(q) ||
      (a.path || "").toLowerCase().includes(q) ||
      String(a.pid || "").includes(q)
    );
  }
  return out;
}

function sortProtectApps(list) {
  return list.slice().sort((a, b) => {
    const n = (a.name || "").localeCompare(b.name || "", undefined, { sensitivity: "base" });
    if (n !== 0) return n;
    return (a.pid || 0) - (b.pid || 0);
  });
}

function renderProtectApps() {
  // Order is locked: apps stay alphabetically in place instead of jumping
  // around as their traffic changes.
  const activeApps = sortProtectApps(protectApps.filter(a => a.is_active));
  const inactiveApps = sortProtectApps(protectApps.filter(a => !a.is_active));

  const filteredActive = filterApps(activeApps, protectFilter);
  const activeList = document.getElementById("apps-list");
  if (filteredActive.length === 0) {
    activeList.innerHTML = '<div style="padding:20px; color:var(--text-dim)">No apps matching filter.</div>';
  } else {
    activeList.innerHTML = filteredActive.map((a, i) => renderAppRow(a, i)).join("");
    wireAppRows(activeList);
  }

  const inactiveList = document.getElementById("inactive-list");
  document.getElementById("inactive-count").textContent = `(${inactiveApps.length})`;
  if (inactiveApps.length === 0) {
    inactiveList.innerHTML = '<div style="padding:20px; color:var(--text-dim)">No inactive apps.</div>';
  } else {
    inactiveList.innerHTML = inactiveApps.map((a, i) => renderAppRow(a, i)).join("");
    wireAppRows(inactiveList);
  }

  document.getElementById("select-all-apps").checked = filteredActive.length > 0 && filteredActive.every(a => selectedAppPaths.has(a.path || ''));
  document.getElementById("select-all-inactive").checked = inactiveApps.length > 0 && inactiveApps.every(a => selectedAppPaths.has(a.path || ''));

  updateBulkBar();
}

function renderAppRow(a, idx = 0) {
  const iconHtml = a.icon_b64
    ? `<img class="proc-icon" src="data:image/png;base64,${a.icon_b64}" />`
    : `<div class="proc-avatar">${avatarSvg(a.name)}</div>`;
  const checked = selectedAppPaths.has(a.path || '') ? "checked" : "";
  const path = a.path || '';
  const isBlocked = a.blocked_in || a.blocked_out;
  const blockedBadge = isBlocked ? '<span class="blocked-badge">BLOCKED</span>' : '';
  const warningHtml = a.warning ? `<span class="warn-icon" title="${escapeHtml(a.warning)}">${svgIcon("alert", "icon icon-sm")}</span>` : '';

  const servicesRaw = a.services && a.services.length
    ? a.services.slice(0,2).join(", ") + (a.services.length > 2 ? "…" : "")
    : `PID ${a.pid || "—"}`;
  const servicesHtml = `<span class="dim small" title="${escapeHtml(servicesRaw)}">${escapeHtml(truncateText(servicesRaw, 22))}</span>`;

  const portsRaw = a.ports && a.ports.length
    ? a.ports.slice(0,3).map(p => p[1] + ":" + p[0]).join(", ") + (a.ports.length > 3 ? "…" : "")
    : "—";
  const portsHtml = `<span class="dim small" title="${escapeHtml(portsRaw)}">${escapeHtml(truncateText(portsRaw, 22))}</span>`;

  const versionRaw = a.version || "—";
  const versionHtml = `<span class="dim small" title="${escapeHtml(versionRaw)}">${escapeHtml(truncateText(versionRaw, 22))}</span>`;

  let lastSeenHtml = '';
  if (!a.is_active) {
    if (a.last_seen > 0) {
      const dt = new Date(a.last_seen * 1000);
      lastSeenHtml = `<span class="dim small">${dt.toLocaleDateString()}</span>`;
    } else {
      lastSeenHtml = `<span class="dim small">unknown</span>`;
    }
  }

  const trafficHtml = a.is_active
    ? `<span class="mono small down-col">${svgIcon("download", "icon icon-xs")}${fmtBytes(a.traffic_in)}</span> <span class="mono small up-col">${svgIcon("upload", "icon icon-xs")}${fmtBytes(a.traffic_out)}</span>`
    : `<span class="dim small">—</span>`;

  const inToggle = a.is_active
    ? `<label class="switch tiny block-switch" title="Block/allow inbound"><input type="checkbox" data-app-toggle="in" data-path="${escapeHtml(path)}" data-pid="${a.pid}" ${a.blocked_in ? "checked" : ""}><span class="slider round"></span></label>`
    : `<span class="dim small">${a.blocked_in ? "Blocked" : "—"}</span>`;
  const outToggle = a.is_active
    ? `<label class="switch tiny block-switch" title="Block/allow outbound"><input type="checkbox" data-app-toggle="out" data-path="${escapeHtml(path)}" data-pid="${a.pid}" ${a.blocked_out ? "checked" : ""}><span class="slider round"></span></label>`
    : `<span class="dim small">${a.blocked_out ? "Blocked" : "—"}</span>`;

  const actionsHtml = `
    <button class="btn-secondary btn-tiny btn-icon-tiny" data-action="open-loc" data-path="${escapeHtml(path)}" title="Open file location">${svgIcon("folder", "icon icon-sm")}</button>
    ${isBlocked ? `<button class="btn-danger btn-tiny btn-icon-tiny" data-action="remove" data-path="${escapeHtml(path)}" data-pid="${a.pid}" title="Remove all rules">${svgIcon("trash", "icon icon-sm")}</button>` : ''}
  `;

  return `
    <div class="rule-row protect-row" data-path="${escapeHtml(path)}" data-pid="${a.pid}">
      <div class="mono col-num">${idx + 1}</div>
      <div><input type="checkbox" class="app-check" data-path="${escapeHtml(path)}" ${checked} ${a.is_active ? '' : 'disabled'}/></div>
      <div class="proc-cell" title="${escapeHtml(path)}">
        ${iconHtml}
        <span title="${escapeHtml(a.name)}">${escapeHtml(truncateText(a.name, 32))}</span>${blockedBadge}${warningHtml}
      </div>
      <div>${a.is_active ? servicesHtml : lastSeenHtml}</div>
      <div>${versionHtml}</div>
      <div>${a.is_active ? portsHtml : '<span class="dim small">—</span>'}</div>
      <div>${trafficHtml}</div>
      <div>${inToggle}</div>
      <div>${outToggle}</div>
      <div class="row-actions">${actionsHtml}</div>
    </div>`;
}

function wireAppRows(container) {
  container.querySelectorAll(".app-check").forEach(cb => {
    cb.addEventListener("change", (e) => {
      const path = cb.dataset.path;
      if (e.target.checked) selectedAppPaths.add(path);
      else selectedAppPaths.delete(path);
      updateBulkBar();
    });
  });
  container.querySelectorAll("[data-app-toggle]").forEach(cb => {
    cb.addEventListener("change", async (e) => {
      const dir = cb.dataset.appToggle;
      const path = cb.dataset.path;
      const pid = parseInt(cb.dataset.pid);
      try {
        if (e.target.checked) {
          await invoke("block_process", { pid, path, direction: dir });
          showToast(`Blocked ${dir}bound successfully`, "success");
        } else {
          await invoke("unblock_process", { pid, direction: dir, path });
          showToast(`Allowed ${dir}bound successfully`, "success");
        }
        loadProtect(true);
      } catch (err) {
        showToast("Failed to change firewall state: " + err, "error");
        e.target.checked = !e.target.checked;
      }
    });
  });
  container.querySelectorAll("[data-action='remove']").forEach(btn => {
    btn.addEventListener("click", async (e) => {
      e.stopPropagation();
      const path = btn.dataset.path;
      try {
        const b = await invoke("list_quick_blocks");
        const entry = b.find(x => x.path === path);
        if (entry?.inbound) await invoke("unblock_path", { path, direction: "in" });
        if (entry?.outbound) await invoke("unblock_path", { path, direction: "out" });
        showToast("Firewall rules removed", "success");
        loadProtect(true);
      } catch (err) {
        showToast("Failed to remove rules: " + err, "error");
      }
    });
  });
  container.querySelectorAll("[data-action='open-loc']").forEach(btn => {
    btn.addEventListener("click", async (e) => {
      e.stopPropagation();
      const path = btn.dataset.path;
      try {
        await invoke("open_file_location_cmd", { path });
      } catch (err) {
        showToast("Failed to open location: " + err, "error");
      }
    });
  });
}

function updateBulkBar() {
  const count = document.getElementById("bulk-count");
  const applyBtn = document.getElementById("btn-apply-bulk");
  const n = selectedAppPaths.size;
  count.textContent = n === 0 ? "0 apps selected — check boxes to select" : `${n} app(s) selected`;
  applyBtn.disabled = n === 0;
}

document.getElementById("select-all-apps").addEventListener("change", (e) => {
  const filteredActive = filterApps(protectApps.filter(a => a.is_active), protectFilter);
  if (e.target.checked) filteredActive.forEach(a => { if (a.path) selectedAppPaths.add(a.path); });
  else filteredActive.forEach(a => { if (a.path) selectedAppPaths.delete(a.path); });
  renderProtectApps();
});
document.getElementById("select-all-inactive").addEventListener("change", (e) => {
  const inactiveApps = protectApps.filter(a => !a.is_active);
  if (e.target.checked) inactiveApps.forEach(a => { if (a.path) selectedAppPaths.add(a.path); });
  else inactiveApps.forEach(a => { if (a.path) selectedAppPaths.delete(a.path); });
  renderProtectApps();
});

document.getElementById("filter-select").addEventListener("change", (e) => {
  protectFilter = e.target.value;
  renderProtectApps();
});

document.getElementById("inactive-toggle").addEventListener("click", () => {
  document.getElementById("inactive-wrap").classList.toggle("hidden");
});

document.getElementById("btn-apply-bulk").addEventListener("click", async () => {
  const actionVal = document.getElementById("bulk-action").value;
  const [action, dirRaw] = actionVal.split("-");
  const dir = dirRaw || "both";
  const items = [];
  for (const path of selectedAppPaths) {
    const app = protectApps.find(a => a.path === path);
    if (!app) continue;
    items.push({ pid: app.pid || null, path: app.path, name: app.name });
  }
  if (items.length === 0) return;
  if (!confirm(`Apply "${actionVal}" to ${items.length} app(s)?`)) return;
  try {
    const okCount = await invoke("bulk_action", { items, action, direction: dir });
    if (okCount === items.length) {
      showToast(`Bulk action "${actionVal}" completed successfully for all ${items.length} apps`, "success");
    } else if (okCount > 0) {
      showToast(`Bulk action partially succeeded: ${okCount} of ${items.length} apps`, "info");
    } else {
      showToast(`Bulk action failed for all ${items.length} apps`, "error");
    }
    selectedAppPaths.clear();
    loadProtect(true);
  } catch (e) {
    showToast("Bulk action failed: " + e, "error");
  }
});
document.getElementById("bulk-clear").addEventListener("click", () => {
  selectedAppPaths.clear();
  renderProtectApps();
});

document.getElementById("profile-select").addEventListener("change", async (e) => {
  try {
    await invoke("switch_profile", { name: e.target.value });
    showToast(`Switched to profile '${e.target.value}'`, "success");
    loadProtect(true);
  } catch (err) {
    showToast("Switch failed: " + err, "error");
    e.target.value = activeProfile;
  }
});
document.getElementById("btn-save-profile").addEventListener("click", () => {
  document.getElementById("save-profile-modal").classList.remove("hidden");
  document.getElementById("profile-name-input").value = "";
  document.getElementById("profile-name-input").focus();
});
document.getElementById("btn-delete-profile").addEventListener("click", async () => {
  if (activeProfile === "Default") { alert("Cannot delete Default profile"); return; }
  if (!confirm(`Delete profile '${activeProfile}'?`)) return;
  const removed = activeProfile;
  try {
    const ok = await invoke("delete_profile", { name: removed });
    if (!ok) {
      showToast(`Profile '${removed}' could not be deleted`, "error");
      return;
    }
    activeProfile = "";
    showToast(`Profile '${removed}' deleted`, "success");
    loadProtect(true);
  } catch (e) {
    showToast("Failed: " + e, "error");
  }
});
function closeSaveProfile() { document.getElementById("save-profile-modal").classList.add("hidden"); }
window.closeSaveProfile = closeSaveProfile;
async function confirmSaveProfile() {
  const name = document.getElementById("profile-name-input").value.trim();
  if (!name) { alert("Enter a profile name"); return; }
  try {
    await invoke("save_profile", { name });
    showToast(`Profile '${name}' saved`, "success");
    closeSaveProfile();
    loadProtect(true);
  } catch (e) { showToast("Failed: " + e, "error"); }
}
window.confirmSaveProfile = confirmSaveProfile;

document.getElementById("btn-save-blocklist").addEventListener("click", async () => {
  const raw = document.getElementById("blocklist-input").value;
  const ips = raw.split(/\r?\n/).map(s => s.trim()).filter(Boolean);
  try {
    await invoke("set_blocklist", { ips });
    showToast("Blocklist saved successfully", "success");
  } catch (e) {
    showToast("Save failed: " + e, "error");
  }
});
document.getElementById("btn-reload-blocklist").addEventListener("click", async () => {
  try {
    const ips = await invoke("get_blocklist");
    document.getElementById("blocklist-input").value = (ips || []).join("\n");
  } catch (e) { console.error(e); }
});

document.getElementById("btn-add-rule").addEventListener("click", () => {
  document.getElementById("rule-form").classList.toggle("hidden");
});
document.getElementById("btn-cancel-rule").addEventListener("click", () => {
  document.getElementById("rule-form").classList.add("hidden");
});
document.getElementById("btn-save-rule").addEventListener("click", async () => {
  const name = document.getElementById("rf-name").value.trim();
  const program = document.getElementById("rf-program").value.trim();
  const direction = document.getElementById("rf-direction").value;
  const action = document.getElementById("rf-action").value;
  if (!name) return alert("Name is required");
  const rule = {
    id: 0, name, enabled: true, program: program || null, service_name: null,
    direction, protocol: "any",
    local_port_start: null, local_port_end: null,
    remote_port_start: null, remote_port_end: null,
    remote_ip: null, local_ip: null, interface_alias: null,
    action, logic: "and", group: null, inherit: false, priority: 0,
  };
  try {
    await invoke("add_rule", { rule });
    showToast("Rule added successfully", "success");
    document.getElementById("rule-form").classList.add("hidden");
    document.getElementById("rf-name").value = "";
    document.getElementById("rf-program").value = "";
    loadProtect(true);
  } catch (e) {
    showToast("Failed to add rule: " + e, "error");
  }
});

function renderManualRules(rules) {
  const list = document.getElementById("rules-list");
  let html = `
    <div class="rules-header">
      <span>Enabled</span>
      <span>Name</span>
      <span>Target</span>
      <span>Action</span>
      <span></span>
    </div>`;
  if (!rules || rules.length === 0) {
    html += '<div style="padding:20px; color:var(--text-dim)">No manual rules defined yet.</div>';
  } else {
    html += rules.map(r => `
      <div class="rule-row">
        <div><input type="checkbox" ${r.enabled ? "checked" : ""} onchange="toggleRule(${r.id}, this.checked)" /></div>
        <div title="${escapeHtml(r.name)}">${escapeHtml(truncateText(r.name, 32))}</div>
        <div style="font-family:monospace; font-size:12px" title="${escapeHtml(r.program || '')}">${escapeHtml(truncateText(r.program || "Any Program", 48))}</div>
        <div><span class="rule-action ${r.action}">${r.action}</span></div>
        <div><button class="btn-danger btn-tiny" onclick="deleteRule(${r.id})">Delete</button></div>
      </div>
    `).join("");
  }
  list.innerHTML = html;
}

window.toggleRule = async (id, enabled) => {
  try {
    const ok = await invoke("toggle_rule", { id, enabled });
    if (ok) showToast(`Rule ${enabled ? "enabled" : "disabled"}`, "success");
    else showToast("Failed to toggle rule", "error");
  } catch (e) {
    showToast("Failed to toggle rule: " + e, "error");
  }
  loadProtect(true);
};
window.deleteRule = async (id) => {
  if (!confirm("Delete?")) return;
  try {
    const ok = await invoke("delete_rule", { id });
    if (ok) showToast("Rule deleted successfully", "success");
    else showToast("Failed to delete rule", "error");
  } catch (e) {
    showToast("Failed to delete rule: " + e, "error");
  }
  loadProtect(true);
};

document.getElementById("btn-pick-process").addEventListener("click", openProcessPicker);

async function openProcessPicker() {
  document.getElementById("process-picker-modal").classList.remove("hidden");
  document.getElementById("pp-search").value = "";
  const list = document.getElementById("pp-list");
  list.innerHTML = '<div style="padding:20px; color:var(--text-dim)">Loading processes...</div>';

  try {
    const procs = await invoke("list_all_processes");
    window._pickerProcesses = procs;
    renderPicker(procs);
    let attempts = 0;
    const poll = setInterval(async () => {
      attempts++;
      if (attempts > 8) { clearInterval(poll); return; }
      try {
        const updated = await invoke("list_all_processes");
        const oldCount = (window._pickerProcesses || []).filter(p => p.icon_b64).length;
        const newCount = updated.filter(p => p.icon_b64).length;
        if (newCount > oldCount) {
          window._pickerProcesses = updated;
          const q = document.getElementById("pp-search").value.toLowerCase();
          const filtered = updated.filter(p => p.name.toLowerCase().includes(q) || (p.path && p.path.toLowerCase().includes(q)));
          renderPicker(filtered);
        }
        if (newCount === updated.length) clearInterval(poll);
      } catch (e) {}
    }, 500);
  } catch (e) {
    list.innerHTML = '<div style="padding:20px; color:var(--danger)">Failed to load processes.</div>';
  }
}

function renderPicker(procs) {
  const list = document.getElementById("pp-list");
  if (!procs || procs.length === 0) {
    list.innerHTML = '<div style="padding:20px; color:var(--text-dim)">No processes found.</div>';
    return;
  }
  list.innerHTML = procs.map(p => {
    const iconHtml = p.icon_b64
      ? `<img class="proc-icon" src="data:image/png;base64,${p.icon_b64}" />`
      : `<div class="proc-avatar">${avatarSvg(p.name)}</div>`;
    const cls = p.path ? "pp-row" : "pp-row pp-disabled";
    const netBadge = p.has_network_activity
      ? '<span class="rule-action allow" style="font-size:9px">NET</span>'
      : '<span class="rule-action" style="font-size:9px; background:var(--overlay-hover); color:var(--text-faint)">idle</span>';
    return `
      <div class="${cls}" data-path="${escapeHtml(p.path || "")}" data-name="${escapeHtml(p.name)}">
        ${iconHtml}
        <div class="pp-name">${escapeHtml(p.name)} ${netBadge}</div>
        <div class="pp-path" title="${escapeHtml(p.path || '')}">${escapeHtml(p.path || "(no path — can't firewall)")}</div>
      </div>`;
  }).join("");

  list.querySelectorAll(".pp-row:not(.pp-disabled)").forEach(row => {
    row.addEventListener("click", () => {
      const path = row.dataset.path;
      if (!path) return;
      document.getElementById("rf-program").value = path;
      if (!document.getElementById("rf-name").value.trim()) {
        document.getElementById("rf-name").value = row.dataset.name + " Rule";
      }
      closeProcessPicker();
    });
  });
}

document.getElementById("pp-search").addEventListener("input", (e) => {
  const q = e.target.value.toLowerCase();
  const procs = (window._pickerProcesses || []).filter(p => p.name.toLowerCase().includes(q) || (p.path && p.path.toLowerCase().includes(q)));
  renderPicker(procs);
});

function closeProcessPicker() { document.getElementById("process-picker-modal").classList.add("hidden"); }
window.closeProcessPicker = closeProcessPicker;

/* ---------- FIREWALL TAB ---------- */
const CAT_LABELS = {
  "quick-block": "Quick Block",
  "manual-rule": "Manual Rule",
  "block-all": "Block All",
  "block-all-exempt": "Defender Exempt",
  "blocklist": "IP Blocklist",
  "other": "Other",
};

async function loadFirewall(silent = false) {
  const list = document.getElementById("firewall-list");
  if (!silent || firewallRules.length === 0) {
    list.innerHTML = '<div style="padding:20px; color:var(--text-dim)">Loading firewall rules...</div>';
  }
  try {
    firewallRules = await invoke("list_firewall_rules");
    renderFirewall();
  } catch (e) {
    console.error(e);
    if (!silent) {
      list.innerHTML = '<div style="padding:20px; color:var(--danger)">Failed to load firewall rules.</div>';
    } else {
      showToast("Failed to refresh firewall rules", "error");
    }
  }
}

function renderFirewall() {
  const list = document.getElementById("firewall-list");
  const catFilter = document.getElementById("fw-filter").value;
  const dirFilter = document.getElementById("fw-dir-filter").value;

  let filtered = firewallRules;
  if (catFilter !== "all") filtered = filtered.filter(r => r.category === catFilter);
  if (dirFilter !== "all") filtered = filtered.filter(r => r.direction === dirFilter);
  const q = fwSearch.trim().toLowerCase();
  if (q) {
    filtered = filtered.filter(r =>
      (r.app_name || "").toLowerCase().includes(q) ||
      (r.display_name || "").toLowerCase().includes(q) ||
      (r.program || "").toLowerCase().includes(q)
    );
  }

  document.getElementById("fw-status").textContent = `${filtered.length} / ${firewallRules.length} rules`;

  if (filtered.length === 0) {
    list.innerHTML = '<div style="padding:20px; color:var(--text-dim)">No firewall rules match the filter.</div>';
    return;
  }

  list.innerHTML = filtered.map(r => {
    const iconHtml = r.icon_b64
      ? `<img class="proc-icon" src="data:image/png;base64,${r.icon_b64}" />`
      : `<div class="proc-avatar">${avatarSvg(r.app_name || "?")}</div>`;

    const appRaw = r.app_name || (r.program && r.program.length > 0 ? "?" : "—");
    const appShort = truncateText(appRaw, 28);
    const displayShort = truncateText(r.display_name, 44);

    const catClass = r.category;
    const catLabel = CAT_LABELS[r.category] || r.category;
    const dirClass = r.direction.toLowerCase();
    const actionClass = r.action.toLowerCase();
    const enabledStr = r.enabled
      ? svgIcon("check", "icon icon-sm")
      : svgIcon("x", "icon icon-sm");
    const enabledColor = r.enabled ? "var(--success)" : "var(--text-faint)";

    return `
      <div class="rule-row fw-row">
        <div class="proc-cell" title="${escapeHtml(r.program || "")}">
          ${iconHtml}
          <span title="${escapeHtml(appRaw)}">${escapeHtml(appShort)}</span>
        </div>
        <div class="mono small dim" title="${escapeHtml(r.display_name)}" style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;min-width:0">${escapeHtml(displayShort)}</div>
        <div><span class="fw-dir ${dirClass}">${escapeHtml(r.direction)}</span></div>
        <div><span class="rule-action ${actionClass}">${escapeHtml(r.action)}</span></div>
        <div><span class="cat-badge ${catClass}">${escapeHtml(catLabel)}</span></div>
        <div style="color:${enabledColor};display:flex;align-items:center;justify-content:center">${enabledStr}</div>
        <div class="row-actions">
          <button class="btn-danger btn-tiny btn-icon-tiny" data-fw-remove="${escapeHtml(r.display_name)}" title="Remove this firewall rule">${svgIcon("trash", "icon icon-sm")}</button>
        </div>
      </div>`;
  }).join("");

  list.querySelectorAll("[data-fw-remove]").forEach(btn => {
    btn.addEventListener("click", async () => {
      const name = btn.getAttribute("data-fw-remove");
      if (!confirm(`Remove firewall rule "${name}"?`)) return;
      try {
        await invoke("remove_firewall_rule", { name });
        showToast("Firewall rule removed successfully", "success");
        loadFirewall(true);
        // Also refresh the other views so the toggles don't stay stale.
        if (typeof loadProtect === "function") loadProtect(true);
        if (currentView === "live") refreshFast();
      } catch (e) {
        showToast("Failed to remove rule: " + e, "error");
      }
    });
  });
}

document.getElementById("btn-refresh-firewall").addEventListener("click", () => loadFirewall());
document.getElementById("fw-filter").addEventListener("change", () => renderFirewall());
document.getElementById("fw-dir-filter").addEventListener("change", () => renderFirewall());

/* ---------- toolbar search filters ---------- */
const protectSearchEl = document.getElementById("protect-search");
if (protectSearchEl) {
  protectSearchEl.addEventListener("input", (e) => {
    protectSearch = e.target.value || "";
    renderProtectApps();
  });
}
const fwSearchEl = document.getElementById("fw-search");
if (fwSearchEl) {
  fwSearchEl.addEventListener("input", (e) => {
    fwSearch = e.target.value || "";
    renderFirewall();
  });
}

/* ---------- Network (LAN device) view ---------- */
async function loadNetworkDevices(silent = true) {
  const list = document.getElementById("network-devices-list");
  const status = document.getElementById("net-scan-status");
  if (!list) return;
  if (!silent) {
    netScanning = true;
    list.innerHTML = '<div style="padding:20px; color:var(--text-dim)">Scanning local network (ARP table)…</div>';
    if (status) status.textContent = "Scanning…";
  }
  try {
    netDevices = await invoke("get_scanned_devices");
    renderNetworkDevices();
    if (status) {
      const n = netDevices.length;
      status.textContent = n
        ? `${n} device${n === 1 ? "" : "s"} found — last scan ${new Date().toLocaleTimeString()}`
        : "No devices in the ARP table yet. Browse the network or click Scan again.";
    }
  } catch (e) {
    console.error("get_scanned_devices", e);
    if (!silent) {
      list.innerHTML = '<div style="padding:20px; color:var(--danger)">Failed to scan the local network.</div>';
      if (status) status.textContent = "Scan failed";
    }
  } finally {
    netScanning = false;
  }
}

function renderNetworkDevices() {
  const list = document.getElementById("network-devices-list");
  if (!list) return;
  if (!netDevices || netDevices.length === 0) {
    list.innerHTML = '<div style="padding:20px; color:var(--text-dim)">No devices discovered yet.</div>';
    return;
  }
  const rows = [...netDevices].sort((a, b) => {
    const na = a.ip.split(".").map(Number), nb = b.ip.split(".").map(Number);
    for (let i = 0; i < 4; i++) {
      if ((na[i] || 0) !== (nb[i] || 0)) return (na[i] || 0) - (nb[i] || 0);
    }
    return 0;
  });
  list.innerHTML = rows.map(d => {
    const isSelf = !!(d.ip && d.ip.endsWith(".1"));
    const label = d.vendor && d.vendor !== "Unknown" ? d.vendor : (d.name || "Device");
    return `<div class="rule-row net-row">
      <div class="net-host">
        <span class="net-host-name">${escapeHtml(label)}${isSelf ? '<span class="net-self-tag">GATEWAY</span>' : ""}</span>
        <span class="net-host-ip">${escapeHtml(d.ip)}</span>
      </div>
      <div class="mono net-mac">${escapeHtml(d.mac)}</div>
      <div class="net-vendor" title="${escapeHtml(d.vendor || "")}">${escapeHtml(d.vendor || "Unknown")}</div>
    </div>`;
  }).join("");
}

const scanNetBtn = document.getElementById("btn-scan-network");
if (scanNetBtn) {
  scanNetBtn.addEventListener("click", async () => {
    if (netScanning) return;
    scanNetBtn.disabled = true;
    await loadNetworkDevices(false);
    scanNetBtn.disabled = false;
  });
}

/* ---------- Usage quotas & alerts ---------- */
function quotaPct(used, quota) { return quota > 0 ? (used / quota) * 100 : 0; }
function quotaLevel(used, quota, alertPct) {
  if (!quota || quota <= 0) return 0;
  if (used >= quota) return 2;
  return (used * 100 >= quota * (alertPct || 80)) ? 1 : 0;
}
function fmtGb(bytes) {
  const gb = (bytes || 0) / (1024 ** 3);
  return (gb >= 100 ? gb.toFixed(1) : gb.toFixed(2)) + " GB";
}

let pollQuotaInFlight = false;
async function pollQuota() {
  if (pollQuotaInFlight) return;
  pollQuotaInFlight = true;
  try {
    const q = await invoke("get_quota_status");
    quotaStatus = q;
    updateQuotaUI();
    const modal = document.getElementById("quota-modal");
    if (modal && !modal.classList.contains("hidden")) renderQuotaModalUsage();
  } catch (e) { /* backend not ready yet */ }
  finally { pollQuotaInFlight = false; }
}

function updateQuotaUI() {
  const q = quotaStatus;
  const box = document.getElementById("quota-box");
  const fill = document.getElementById("quota-mini-fill");
  const label = document.getElementById("quota-mini-label");
  const val = document.getElementById("quota-mini-val");
  const banner = document.getElementById("quota-banner-global");
  const bannerText = document.getElementById("quota-banner-text");
  if (!q || !box) return;
  const dq = q.daily_quota_bytes || 0, mq = q.monthly_quota_bytes || 0;
  const alertPct = q.alert_pct || 80;
  const dPct = quotaPct(q.today_used, dq), mPct = quotaPct(q.month_used, mq);
  const dLevel = quotaLevel(q.today_used, dq, alertPct), mLevel = quotaLevel(q.month_used, mq, alertPct);
  const worst = Math.max(dLevel, mLevel);

  box.classList.remove("warn", "danger");
  if (dq <= 0 && mq <= 0) {
    label.textContent = "Quota";
    val.textContent = "Off";
    fill.style.width = "0%";
    box.title = "No usage quota configured — click to configure";
  } else {
    const useDay = dq > 0 && (mq <= 0 || dPct >= mPct);
    const used = useDay ? q.today_used : q.month_used;
    const quota = useDay ? dq : mq;
    const pct = useDay ? dPct : mPct;
    label.textContent = useDay ? "Daily quota" : "Monthly quota";
    val.textContent = `${fmtGb(used)} / ${fmtGb(quota)} (${pct.toFixed(0)}%)`;
    fill.style.width = Math.min(100, pct).toFixed(1) + "%";
    if (worst === 2) box.classList.add("danger");
    else if (worst === 1) box.classList.add("warn");
    const bits = [];
    if (dq > 0) bits.push(`Today ${fmtGb(q.today_used)} of ${fmtGb(dq)} (${dPct.toFixed(0)}%)`);
    if (mq > 0) bits.push(`This month ${fmtGb(q.month_used)} of ${fmtGb(mq)} (${mPct.toFixed(0)}%)`);
    box.title = bits.join(" · ") + " — click to configure";
  }

  if (banner && bannerText) {
    const msgs = [];
    if (dLevel === 2) msgs.push(`Daily quota exceeded — ${fmtGb(q.today_used)} of ${fmtGb(dq)} used today (${dPct.toFixed(0)}%)`);
    else if (dLevel === 1) msgs.push(`Daily quota at ${dPct.toFixed(0)}% — ${fmtGb(q.today_used)} of ${fmtGb(dq)} used today`);
    if (mLevel === 2) msgs.push(`Monthly quota exceeded — ${fmtGb(q.month_used)} of ${fmtGb(mq)} used this month (${mPct.toFixed(0)}%)`);
    else if (mLevel === 1) msgs.push(`Monthly quota at ${mPct.toFixed(0)}% — ${fmtGb(q.month_used)} of ${fmtGb(mq)} used this month`);
    if (msgs.length) {
      bannerText.textContent = msgs.join(" · ");
      banner.classList.remove("hidden");
      banner.classList.toggle("banner-danger", worst === 2);
      banner.classList.toggle("banner-warn", worst !== 2);
    } else {
      banner.classList.add("hidden");
    }
  }

  // Toast only when a threshold is newly crossed after the first poll.
  if (quotaPrevLevels === null) {
    quotaPrevLevels = { day: dLevel, month: mLevel };
  } else {
    const fired = [];
    if (dLevel > quotaPrevLevels.day) {
      fired.push({
        level: dLevel,
        msg: dLevel === 2
          ? `Daily quota exceeded: ${fmtGb(q.today_used)} of ${fmtGb(dq)} used today`
          : `Daily quota warning: ${dPct.toFixed(0)}% used (${fmtGb(q.today_used)} of ${fmtGb(dq)})`,
      });
    }
    if (mLevel > quotaPrevLevels.month) {
      fired.push({
        level: mLevel,
        msg: mLevel === 2
          ? `Monthly quota exceeded: ${fmtGb(q.month_used)} of ${fmtGb(mq)} used this month`
          : `Monthly quota warning: ${mPct.toFixed(0)}% used (${fmtGb(q.month_used)} of ${fmtGb(mq)})`,
      });
    }
    quotaPrevLevels = { day: dLevel, month: mLevel };
    fired.forEach(f => showToast(f.msg, f.level === 2 ? "error" : "info", 8000));
  }
}

function renderQuotaModalUsage() {
  const q = quotaStatus;
  if (!q) return;
  const alertPct = q.alert_pct || 80;
  const cards = [
    { prefix: "qm-today", used: q.today_used, quota: q.daily_quota_bytes || 0, unit: "today", card: "qm-today-card", name: "daily" },
    { prefix: "qm-month", used: q.month_used, quota: q.monthly_quota_bytes || 0, unit: "this month", card: "qm-month-card", name: "monthly" },
  ];
  cards.forEach(c => {
    const pct = quotaPct(c.used, c.quota);
    const lvl = quotaLevel(c.used, c.quota, alertPct);
    const usedEl = document.getElementById(c.prefix + "-used");
    const subEl = document.getElementById(c.prefix + "-sub");
    const pctEl = document.getElementById(c.prefix + "-pct");
    const barEl = document.getElementById(c.prefix + "-bar");
    const cardEl = document.getElementById(c.card);
    if (usedEl) usedEl.textContent = fmtBytes(c.used);
    if (c.quota > 0) {
      if (subEl) subEl.textContent = `of ${fmtGb(c.quota)} quota ${c.unit}`;
      if (pctEl) pctEl.textContent = pct.toFixed(0) + "%";
      if (barEl) barEl.style.width = Math.min(100, pct).toFixed(1) + "%";
    } else {
      if (subEl) subEl.textContent = `no ${c.name} quota set`;
      if (pctEl) pctEl.textContent = "—";
      if (barEl) barEl.style.width = "0%";
    }
    if (cardEl) {
      cardEl.classList.toggle("warn", lvl === 1);
      cardEl.classList.toggle("danger", lvl === 2);
    }
  });
}

async function openQuotaModal() {
  let s = appSettings;
  try { s = await invoke("get_settings"); appSettings = s; } catch (e) {}
  document.getElementById("qm-daily").value = s.quota_daily_gb > 0 ? s.quota_daily_gb : "";
  document.getElementById("qm-monthly").value = s.quota_monthly_gb > 0 ? s.quota_monthly_gb : "";
  document.getElementById("qm-warn").value = s.quota_alert_pct || 80;
  document.getElementById("qm-email-enabled").checked = !!s.quota_email_enabled;
  document.getElementById("qm-smtp-host").value = s.smtp_host || "";
  document.getElementById("qm-smtp-port").value = s.smtp_port || 587;
  document.getElementById("qm-smtp-user").value = s.smtp_user || "";
  document.getElementById("qm-smtp-pass").value = s.smtp_pass || "";
  document.getElementById("qm-smtp-from").value = s.smtp_from || "";
  document.getElementById("qm-smtp-to").value = s.quota_email_to || "";
  document.getElementById("qm-test-status").textContent = "";
  document.getElementById("settings-menu").classList.add("hidden");
  document.getElementById("quota-modal").classList.remove("hidden");
  await pollQuota();
  renderQuotaModalUsage();
}
window.openQuotaModal = openQuotaModal;
function closeQuotaModal() { document.getElementById("quota-modal").classList.add("hidden"); }
window.closeQuotaModal = closeQuotaModal;

function readQuotaForm() {
  const num = (id, def) => {
    const v = parseFloat(String(document.getElementById(id).value || "").trim().replace(",", "."));
    return Number.isFinite(v) ? v : def;
  };
  return {
    quota_daily_gb: Math.max(0, num("qm-daily", 0)),
    quota_monthly_gb: Math.max(0, num("qm-monthly", 0)),
    quota_alert_pct: Math.min(99, Math.max(1, Math.round(num("qm-warn", 80)))),
    quota_email_enabled: document.getElementById("qm-email-enabled").checked,
    smtp_host: document.getElementById("qm-smtp-host").value.trim(),
    smtp_port: Math.min(65535, Math.max(1, Math.round(num("qm-smtp-port", 587)))),
    smtp_user: document.getElementById("qm-smtp-user").value.trim(),
    smtp_pass: document.getElementById("qm-smtp-pass").value,
    smtp_from: document.getElementById("qm-smtp-from").value.trim(),
    quota_email_to: document.getElementById("qm-smtp-to").value.trim(),
  };
}

document.getElementById("btn-open-quota").addEventListener("click", openQuotaModal);
document.getElementById("btn-quota-banner-open").addEventListener("click", openQuotaModal);
document.getElementById("quota-box").addEventListener("click", openQuotaModal);

document.getElementById("qm-save").addEventListener("click", async () => {
  const cfg = readQuotaForm();
  const btn = document.getElementById("qm-save");
  btn.disabled = true;
  try {
    for (const [key, value] of Object.entries(cfg)) {
      await invoke("set_setting", { key, value });
      appSettings[key] = value;
    }
    document.getElementById("qm-daily").value = cfg.quota_daily_gb > 0 ? cfg.quota_daily_gb : "";
    document.getElementById("qm-monthly").value = cfg.quota_monthly_gb > 0 ? cfg.quota_monthly_gb : "";
    document.getElementById("qm-warn").value = cfg.quota_alert_pct;
    showToast("Quota settings saved", "success");
    closeQuotaModal();
    await pollQuota();
  } catch (e) {
    showToast("Failed to save quota settings: " + e, "error");
  } finally {
    btn.disabled = false;
  }
});

document.getElementById("qm-test-email").addEventListener("click", async () => {
  const cfg = readQuotaForm();
  const statusEl = document.getElementById("qm-test-status");
  const btn = document.getElementById("qm-test-email");
  btn.disabled = true;
  statusEl.textContent = "Saving & sending…";
  statusEl.style.color = "";
  try {
    for (const [key, value] of Object.entries(cfg)) {
      await invoke("set_setting", { key, value });
      appSettings[key] = value;
    }
    await invoke("send_test_email");
    statusEl.textContent = "Test email sent.";
    statusEl.style.color = "var(--success)";
  } catch (e) {
    statusEl.textContent = "Failed: " + e;
    statusEl.style.color = "var(--danger)";
  } finally {
    btn.disabled = false;
  }
});

/* ---------- about ---------- */
async function loadAppVersion() {
  try {
    const v = await window.__TAURI__.app.getVersion();
    if (!v) return;
    const pretty = String(v).replace(/\.0$/, "");
    const verEl = document.getElementById("about-version");
    if (verEl) verEl.textContent = "ver " + pretty;
    const inline = document.getElementById("about-ver-inline");
    if (inline) inline.textContent = "ver " + pretty;
  } catch (e) {}
}

function closeAboutModal() { document.getElementById("about-modal").classList.add("hidden"); }
window.closeAboutModal = closeAboutModal;

document.getElementById("btn-open-about").addEventListener("click", () => {
  document.getElementById("settings-menu").classList.add("hidden");
  document.getElementById("about-modal").classList.remove("hidden");
  loadAppVersion();
});

/* ---------- Live sockets (Connections view) ---------- */
function connIsListen(c) {
  return (c.proto === "TCP" && c.state === "Listen") || (c.proto === "UDP" && !c.remote_port);
}

function connMatchesFilter(c, proto, state, q) {
  if (proto !== "all" && c.proto !== proto) return false;
  const listen = connIsListen(c);
  if (state === "active" && listen) return false;
  if (state === "listen" && !listen) return false;
  if (q) {
    const hay = `${c.name} ${c.pid} ${c.local_ip} ${c.local_port} ${c.remote_ip} ${c.remote_port} ${c.state}`.toLowerCase();
    if (!hay.includes(q)) return false;
  }
  return true;
}

function renderConnections() {
  const list = document.getElementById("conns-list");
  const status = document.getElementById("conn-status");
  if (!list) return;
  const proto = (document.getElementById("conn-proto")?.value) || "all";
  const state = (document.getElementById("conn-state")?.value) || "all";
  const q = (document.getElementById("conn-search")?.value || "").trim().toLowerCase();
  const all = liveConnections || [];
  const rows = all.filter(c => connMatchesFilter(c, proto, state, q));
  const appCount = new Set(rows.map(c => c.pid)).size;
  if (status) {
    status.textContent = `${all.length} socket${all.length === 1 ? "" : "s"} · showing ${rows.length} · ${appCount} app${appCount === 1 ? "" : "s"} · refreshes every 2 s`;
  }
  if (all.length === 0) {
    setHtmlIfChanged(list, '<div style="padding:20px; color:var(--text-dim)">No live sockets found.</div>');
    return;
  }
  if (rows.length === 0) {
    setHtmlIfChanged(list, '<div style="padding:20px; color:var(--text-dim)">No sockets match the current filter.</div>');
    return;
  }
  rows.sort((a, b) => {
    const n = a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
    if (n !== 0) return n;
    if (a.proto !== b.proto) return a.proto < b.proto ? -1 : 1;
    const al = (a.state === "Listen" || a.state === "Open") ? 1 : 0;
    const bl = (b.state === "Listen" || b.state === "Open") ? 1 : 0;
    if (al !== bl) return al - bl;
    return (b.remote_port - a.remote_port) || (b.local_port - a.local_port);
  });
  const html = rows.map(c => {
    const listen = connIsListen(c);
    const local = fmtEndpoint(c.local_ip, c.local_port);
    const remote = c.remote_port ? fmtEndpoint(c.remote_ip, c.remote_port) : (c.remote_ip === "*" ? "*" : fmtEndpoint(c.remote_ip, 0));
    const lan = !!(c.remote_port && isPrivateIp(c.remote_ip));
    return `<div class="rule-row conn-row" data-pid="${c.pid}" data-name="${escapeHtml(c.name)}" title="Click to open app details">
      <div class="conn-app"><span>${escapeHtml(c.name)}</span></div>
      <div class="mono" style="text-align:center">${c.pid || "—"}</div>
      <div class="mono" style="text-align:center">${escapeHtml(c.proto)}</div>
      <div class="conn-ep" title="${escapeHtml(local)}">${escapeHtml(local)}</div>
      <div class="conn-ep remote ${lan ? "lan" : ""}" title="${escapeHtml(remote)}">${escapeHtml(remote)}</div>
      <div class="conn-state ${listen ? "listen" : ""}" style="text-align:center">${escapeHtml(c.state || "")}</div>
    </div>`;
  }).join("");
  setHtmlIfChanged(list, html);
}

async function loadConnections(silent = true) {
  if (connsInFlight) return;
  connsInFlight = true;
  try {
    liveConnections = await invoke("get_live_connections");
    renderConnections();
  } catch (e) {
    console.error("get_live_connections", e);
    if (!silent) {
      const list = document.getElementById("conns-list");
      if (list) list.innerHTML = '<div style="padding:20px; color:var(--danger)">Failed to read live sockets.</div>';
    }
  } finally {
    connsInFlight = false;
  }
}

document.getElementById("conn-proto").addEventListener("change", renderConnections);
document.getElementById("conn-state").addEventListener("change", renderConnections);
document.getElementById("conn-search").addEventListener("input", renderConnections);
document.getElementById("conns-list").addEventListener("click", (e) => {
  const row = e.target.closest(".conn-row");
  if (!row) return;
  const pid = parseInt(row.dataset.pid);
  const name = row.dataset.name || null;
  if (pid > 0) openDetail(pid, name);
});

/* ---------- init ---------- */
async function init() {
  refreshColors();
  // Kick the first history fetch off immediately so the chart is stable from
  // the first paint instead of flashing a live-buffer fallback.
  if (!isLiveBufferRange(currentTimeFilter)) reloadHistoryGraph();
  await loadSettingsIntoUI();
  await checkBlockAllStatus();
  loadAppVersion();

  try {
    const m = await invoke("get_mini_mode");
    const sel = document.getElementById("mini-mode");
    if (sel && m) sel.value = m;
  } catch (e) {}

  window.addEventListener("resize", () => {
    if (currentView === "live") drawChart();
    redrawSsidChart();
  });
  setInterval(refreshFast, 250);
  refreshFast();
  pollQuota();
  setInterval(pollQuota, 4000);
  setInterval(() => {
    if (currentView === "connections" && !document.hidden) loadConnections(true);
  }, 2000);
}
init();