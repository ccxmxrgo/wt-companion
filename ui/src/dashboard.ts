import "./style.css";
import { lineChart, trackChart } from "./chart";
import {
  api, br, C, clean, esc, gameText, live, mmss, num, tierChip, tierShort, tierState, tierStateOfLabel, vname,
  type FeedLine, type Heat, type Lineup, type MapSummary, type LineupEntry, type Perf, type Snapshot, type SpotsView, type TeamTop, type Tier, type UpdateInfo, climbText } from "./common";
import { TacMap } from "./tacmap";
import { Prints } from "./prints";

const app = document.getElementById("app")!;
const TITLES: Record<string, string> = { live: "Live", stats: "Stats", matches: "Matches", perf: "Test flights", settings: "Settings" };
const TABS = Object.keys(TITLES);
/** The URL hash names the tab (#stats) and an open battle (#matches/123), so a
 *  reload keeps your place and a phone can be sent a link to it. */
function fromHash(): { tab: string; match: number | null } {
  const [t, id] = location.hash.slice(1).split("/");
  return { tab: TABS.includes(t) ? t : "live", match: t === "matches" && id ? Number(id) || null : null };
}
let tab = fromHash().tab;
let pendingMatch = fromHash().match;
let snap: Snapshot | null = null;
type Info = { version: string; lan_url: string | null; is_local: boolean; data_dir: string };
let info: Info | null = null;

// Region cache: a region's HTML is only replaced when it changed, so hover,
// selection and row animations survive the 200 ms snapshot stream.
const cache = new Map<string, string>();
function patch(id: string, html: string) {
  if (cache.get(id) === html) return;
  const el = document.getElementById(id);
  if (!el) return;
  cache.set(id, html);
  el.innerHTML = html;
}

// ------------------------------------------------------------------ tabs
/** Unsaved edits on the Settings tab; leaving it asks first. */
let settingsDirty = false;

function setTab(t: string) {
  if (t === tab) return;
  if (tab === "settings" && settingsDirty && !confirm("You have unsaved settings. Leave without saving them?")) return;
  settingsDirty = false;
  tab = t;
  markTab();
  const h = t === "live" ? "" : `#${t}${t === "matches" && pendingMatch ? `/${pendingMatch}` : ""}`;
  if (location.hash !== h) history.replaceState(null, "", h || location.pathname);
  cache.clear();
  window.scrollTo(0, 0);
  render();
}
function markTab() {
  document.querySelectorAll<HTMLButtonElement>("#rail [data-tab]").forEach((x) => {
    if (x.dataset.tab === tab) x.setAttribute("aria-current", "page"); else x.removeAttribute("aria-current");
  });
  // On Live the verdict is the headline.
  document.getElementById("hero")!.hidden = tab === "live";
  document.getElementById("lv-devices")!.hidden = tab !== "live";
  document.getElementById("title")!.textContent = TITLES[tab];
  // Play the entrance again for the new page.
  const h1 = document.querySelector<HTMLElement>("#hero h1")!;
  h1.style.animation = "none"; void h1.offsetWidth; h1.style.animation = "";
  caption("");
}
/** The line under the page's headline. */
function caption(text: string) {
  document.getElementById("cap")!.textContent = text || "\u00a0";
}
markTab();
window.addEventListener("hashchange", () => {
  // In-page anchors (the skip link) are not routes.
  const t = location.hash.slice(1).split("/")[0];
  if (t && !TABS.includes(t)) return;
  const h = fromHash();
  pendingMatch = h.match;
  if (h.tab !== tab) { setTab(h.tab); return; }
  if (tab === "matches" && h.match) openMatch(h.match);
});
// Closing or reloading the window with unsaved settings asks first too.
window.addEventListener("beforeunload", (e) => { if (settingsDirty) e.preventDefault(); });
document.getElementById("rail")!.addEventListener("click", (e) => {
  const b = (e.target as HTMLElement).closest<HTMLElement>("[data-tab]");
  if (b) setTab(b.dataset.tab!);
});

// The menu can shrink to its drawings, whose names then show on the mouse.
const slim = document.getElementById("slim")!;
function paintSlim() {
  const on = document.documentElement.hasAttribute("data-slim");
  slim.title = on ? "Widen the menu" : "Narrow the menu";
  slim.setAttribute("aria-pressed", String(on));
  document.querySelectorAll<HTMLElement>("#rail li > *, #rail .m-foot button").forEach((x) => { x.title = on ? x.textContent!.trim() : ""; });
}
paintSlim();
slim.addEventListener("click", () => {
  const on = document.documentElement.toggleAttribute("data-slim");
  try { localStorage.setItem("slim", on ? "1" : ""); } catch { /* storage unavailable */ }
  paintSlim();
  // The map and the charts are drawn to the width they have.
  window.dispatchEvent(new Event("resize"));
});

document.addEventListener("click", (e) => {
  const g = (e.target as HTMLElement).closest<HTMLElement>("[data-goto]");
  if (g) { e.preventDefault(); setTab(g.dataset.goto!); }
  // In the desktop app, outside links open in your normal browser.
  const x = (e.target as HTMLElement).closest<HTMLAnchorElement>("a[data-external]");
  if (x && info?.is_local) {
    e.preventDefault();
    api("/api/open-url", { method: "POST", body: JSON.stringify({ url: x.href }) }).catch(() => window.open(x.href, "_blank"));
  }
});

// One live region that exists from the start, so screen readers announce every toast.
const toasts = document.createElement("div");
toasts.className = "toasts";
toasts.setAttribute("role", "status");
document.body.append(toasts);
function toast(msg: string, ms = 3500) {
  const t = document.createElement("div");
  t.className = "toast";
  t.textContent = msg;
  toasts.append(t);
  setTimeout(() => t.remove(), ms);
}

const loading = () => `<div class="wait"><span class="sr">Loading</span><i class="dots"></i></div>`;
const failed = (what: string, err: unknown) =>
  `<div class="notice"><p>Couldn't load ${what}. Check that WT Companion is still running, then open this tab again.</p><details><summary>Details</summary><code>${esc(err)}</code></details></div>`;

api<Info>("/api/info").then((i) => {
  info = i;
  if (snap) { renderUpdate(snap); renderVersion(snap); }
  // Say once that it happened: the app updates while nobody is looking.
  try {
    const before = localStorage.getItem("version");
    if (before && before !== i.version) toast(`WT Companion updated itself to ${i.version}.`, 8000);
    localStorage.setItem("version", i.version);
  } catch { /* storage unavailable */ }
}).catch(() => {});

function renderStatus(s: Snapshot) {
  const dot = document.getElementById("conn")!;
  dot.className = "st " + (s.in_battle ? "battle" : s.connected ? "on" : "off");
  // The state is a live region; the clock beside it is not, so a screen reader
  // hears "In battle" once instead of every second.
  const txt = s.in_battle ? (s.session === "test_drive" ? "Test drive" : "In battle") : s.connected ? "In hangar" : "Game not running";
  const el = document.getElementById("connText")!;
  if (el.textContent !== txt) el.textContent = txt;
  const time = s.in_battle ? `${mmss(s.battle_time_s)}${s.vehicle ? ` · ${clean(s.vehicle.name)}` : ""}` : s.connected ? "Waiting for a battle" : "Start War Thunder";
  const tl = document.getElementById("connSub")!;
  if (tl.textContent !== time) tl.textContent = time;
  const rec = s.capture_dir ? `<span class="rec" title="Raw capture is recording this battle"><span class="sq"></span>rec</span>` : "";
  const r = document.getElementById("rec")!;
  if (r.innerHTML !== rec) r.innerHTML = rec;
}

// ------------------------------------------------------------------ updates
/** What the app is doing about a new version, on a card at the foot of the menu
 *  (on top of the page where the menu is one row). It stays away during a
 *  battle, where the verdict is the only news. */
function renderUpdate(s: Snapshot) {
  const u = s.update, local = !!info?.is_local;
  const v = esc(u.version ?? "");
  let html = "";
  if (u.version && (!s.in_battle || u.step === "installing")) {
    const card = (title: string, text: string, foot = "", bad = false) =>
      `<div class="m-card"${bad ? " data-bad" : ""}><b>${title}</b><p>${text}</p>${foot}</div>`;
    const now = local ? `<button class="btn" data-update>${u.step === "failed" ? "Try again" : "Update now"}</button>` : "";
    const dots = `<i class="dots"></i>`;
    if (u.step === "installing") html = card(`Updating to ${v}`, "The app closes and opens again by itself in a few seconds.", dots);
    else if (u.step === "downloading") html = card(`Getting ${v}`, "You don't have to do anything.", dots);
    else if (u.step === "ready" && u.by_itself) html = card(`${v} is ready`, "It goes in by itself when you close the game.", now);
    else if (u.step === "failed") html = card(`${v} didn't install`, u.by_itself ? "The app tries again by itself within half an hour." : "Check your internet connection.", now, true);
    else html = card(`${v} is out`, "One click: the app closes, updates and opens again by itself.", now);
  }
  patch("upd", html);
  patch("upd-top", html);
}

/** The version, and whether it is the latest: under the menu and in Settings. */
function renderVersion(s: Snapshot) {
  const u = s.update;
  const state: Record<UpdateInfo["step"], string> = {
    off: "",
    checking: "Looking for updates…",
    current: "Up to date",
    available: `${u.version} is out`,
    downloading: `Getting ${u.version}…`,
    ready: `${u.version} is ready`,
    installing: `Updating to ${u.version}…`,
    failed: u.version ? `${u.version} didn't install` : "Couldn't look for updates",
  };
  const may = !!info?.is_local && (u.step === "current" || (u.step === "failed" && !u.version));
  const v = info ? `Version ${esc(info.version)}` : "";
  patch("ver", `<span>${v}</span>${may ? `<button data-check title="Look for an update now">${state[u.step]}</button>` : `<span>${state[u.step]}</span>`}`);
  patch("set-ver", `<div class="fld"><label>${v}</label><div>${may ? `<button class="btn" type="button" data-check>Check for updates</button>` : u.version && info?.is_local && (u.step === "available" || u.step === "ready" || u.step === "failed") ? `<button class="btn primary" type="button" data-update>Update now</button>` : ""}</div><div class="hint">${state[u.step] || "Only the desktop app updates itself."}</div></div>`);
}

document.addEventListener("click", async (e) => {
  const b = (e.target as HTMLElement).closest<HTMLButtonElement>("[data-update], [data-check]");
  if (!b) return;
  b.disabled = true;
  try {
    await api(b.dataset.update != null ? "/api/app/update" : "/api/app/check-update", { method: "POST" });
  } catch (err) {
    b.disabled = false;
    toast(`Couldn't do that (${(err as Error).message}). Check that WT Companion is still running, then try again.`, 8000);
  }
});

live(
  (s) => {
    snap = s;
    renderStatus(s);
    renderUpdate(s);
    renderVersion(s);
    if (tab === "live") renderLive();
    if (tab === "perf") renderPerfLive();
  },
  (up) => {
    if (up) return;
    document.getElementById("conn")!.className = "st off";
    document.getElementById("connText")!.textContent = "Companion offline";
    document.getElementById("connSub")!.textContent = "Start the app again";
  },
);

function render() {
  if (tab === "live") { liveBuilt = false; renderLive(); }
  else if (tab === "stats") renderStats();
  else if (tab === "matches") renderMatches();
  else if (tab === "perf") renderPerf();
  else renderSettings();
}

// ------------------------------------------------------------------ live
let liveBuilt = false;
let filter: "all" | "friendly" | "enemy" = "all";
let seenKeys = new Set<string>();
let towerPrimed = false;
let towerMatch: number | null = null;

function buildLive() {
  liveBuilt = true;
  towerPrimed = false;
  // In reading order: what is happening to you, then who is in the match. On a
  // wide screen the two halves are the two columns.
  app.innerHTML = `
  <div id="lv-notice"></div>
  <p class="sr" id="lv-say" aria-live="polite"></p>
  <section class="verdict" id="lv-verdict" data-state="wait" aria-labelledby="lv-say"></section>
  <section class="alertbar" id="lv-alerts" role="alert" hidden></section>
  <div class="live" id="lv">
    <div class="stack">
    <section class="plate"><div class="head"><h2 class="h"><span id="lv-battle-h">This battle</span></h2></div><div class="in" id="lv-battle"></div></section>
    <section class="plate spots" id="lv-spots" hidden>
      <div id="lv-spots-top"></div>
      <a class="spotmap" id="lv-spotmap-link" href="/map" target="_blank" hidden><canvas id="lv-spotmap" role="img" aria-label="Map"></canvas><span class="open">Open full map</span></a>
      <div class="below" id="lv-spots-below"></div>
      <div class="prints" id="lv-prints"></div>
      <div class="guide" id="lv-guide"></div>
    </section>
    <section class="plate" id="lv-flight" hidden></section>
    </div>
    <div class="stack">
    <section class="plate">
      <div class="head"><h2 class="h">Players</h2><span class="count" id="lv-count"></span>
        <div class="seg" id="lv-seg" role="group" aria-label="Filter by team">
          <button data-f="all">All</button><button data-f="friendly">Your team</button><button data-f="enemy">Enemy</button>
        </div>
      </div>
      <div class="sides" id="lv-sides"></div>
      <div id="lv-tower"></div>
    </section>
    <section class="plate"><div class="head"><h2 class="h">Kill feed</h2></div><ul class="feed" id="lv-feed"></ul></section>
    <section class="plate"><div class="head"><h2 class="h">Chat</h2></div><ul class="feed" id="lv-chat"></ul></section>
    </div>
  </div>`;
  const shots = document.getElementById("lv-prints")!;
  shots.addEventListener("click", (e) => prints.click(e.target as HTMLElement));
  const point = (t: EventTarget | null) => { if (prints.point(t as HTMLElement | null)) spotMap?.draw(); };
  shots.addEventListener("pointerover", (e) => point(e.target));
  shots.addEventListener("pointerleave", () => point(null));
  shots.addEventListener("focusin", (e) => point(e.target));
  shots.addEventListener("focusout", () => point(null));
  // A picture that no longer loads leaves instead of showing a broken frame.
  shots.addEventListener("error", (e) => (e.target as HTMLElement).closest(".shot")?.remove(), true);
  const seg = document.getElementById("lv-seg")!;
  const paintSeg = () => seg.querySelectorAll<HTMLButtonElement>("button").forEach((b) => {
    b.classList.toggle("on", b.dataset.f === filter);
    b.setAttribute("aria-pressed", String(b.dataset.f === filter));
  });
  paintSeg();
  seg.addEventListener("click", (e) => {
    const b = (e.target as HTMLElement).closest("button");
    if (!b?.dataset.f) return;
    filter = b.dataset.f as typeof filter;
    paintSeg();
    cache.delete("lv-tower");
    renderLive();
  });
}

/** What the Live tab shows: the battle now, a test drive, or (in the hangar) the
 *  battle that just ended, so the result stays on screen after the match. */
type LiveView = {
  kind: "battle" | "test" | "last" | "idle";
  tier: Tier; lineup: Lineup; killfeed: FeedLine[];
  kills: number; deaths: number; time: number; vehicle: string | null;
  matchId: number | null; endedAt: number | null; killedBy: string[]; spots: SpotsView | null;
};

function viewOf(s: Snapshot): LiveView {
  if (s.in_battle) {
    return {
      kind: s.session === "test_drive" ? "test" : "battle", tier: s.tier, lineup: s.lineup, killfeed: s.killfeed,
      kills: s.my_kills, deaths: s.my_deaths, time: s.battle_time_s, vehicle: s.vehicle?.name ?? null,
      matchId: s.match_id, endedAt: null, killedBy: [], spots: s.spots,
    };
  }
  const lb = s.last_battle;
  if (lb) {
    return {
      kind: "last", tier: lb.tier, lineup: lb.lineup, killfeed: lb.killfeed, kills: lb.my_kills, deaths: lb.my_deaths,
      time: lb.duration_s, vehicle: lb.vehicles.at(-1)?.name ?? null, matchId: lb.match_id, endedAt: lb.ended_at,
      killedBy: lb.killed_by, spots: lb.spots,
    };
  }
  return {
    kind: "idle", tier: s.tier, lineup: { friendly: [], enemy: [], unknown: [] }, killfeed: [], kills: 0, deaths: 0,
    time: 0, vehicle: null, matchId: null, endedAt: null, killedBy: [], spots: null,
  };
}

const MODE_SHORT: Record<string, string> = { arcade: "AB", realistic: "RB", simulator: "SB" };

function ago(unix: number): string {
  const m = Math.max(0, Math.round((Date.now() / 1000 - unix) / 60));
  return m < 1 ? "just now" : m === 1 ? "a minute ago" : m < 60 ? `${m} minutes ago` : `${Math.floor(m / 60)} h ${m % 60} min ago`;
}

function proofLine(t: Tier): string {
  const note = t.label.includes(" — ") ? ` ${t.label.split(" — ")[1].replace(/^./, (c) => c.toUpperCase())}.` : "";
  const h = t.highest_seen;
  switch (t.status) {
    case "full_uptier":
    case "uptier":
      return `${t.status === "uptier" ? `At least +${t.uptier.toFixed(1)}: proven` : "Proven"} by ${h ? vname(h.vehicle) : "a vehicle"} at ${br(h?.br)} in the kill feed.${note}`;
    case "likely_top_tier":
      return `${t.seen} vehicles seen, none above ${br(t.my_br)}${t.seen_far_below ? `, ${t.seen_far_below} far below you` : ""}. ${Math.round(t.confidence * 100)}% sure.${note}`;
    case "too_early": {
      const range = t.top_min != null && t.top_max != null ? `Match top is between ${br(t.top_min)} and ${br(t.top_max)}. ` : "";
      return `${range}${t.seen ? `${t.seen} seen so far, none above ${br(t.my_br)}.` : "Nothing seen yet."} Any vehicle above you proves an uptier.`;
    }
    default:
      return "Your BR isn't known yet. Spawn in a vehicle, or set your lineup BR in Settings.";
  }
}

function renderVerdict(s: Snapshot, v: LiveView) {
  const t = v.tier;
  const el = document.getElementById("lv-verdict")!;
  const shows = v.kind === "battle" || v.kind === "last";
  const state = shows ? tierState(t) : "wait";
  if (el.dataset.state !== state) el.dataset.state = state;
  // A finished battle is a record, not an alarm: only its full stop keeps the colour.
  el.classList.toggle("ended", v.kind === "last");
  let head: string, proof: string;
  if (v.kind === "test") {
    head = "Test drive";
    proof = "AI targets only. It isn't a battle, so nothing here is recorded or counted in your stats.";
  } else if (v.kind === "battle") {
    head = tierShort(t);
    proof = proofLine(t);
  } else if (v.kind === "last") {
    head = t.status === "too_early" ? "No verdict" : tierShort(t);
    proof = `Last battle, ended ${ago(v.endedAt ?? 0)} after ${mmss(v.time)}. ${t.status === "too_early" ? "Not enough vehicles were seen to call it." : proofLine(t)}`;
  } else if (!s.connected) {
    head = "Game not running";
    proof = "Start War Thunder. The companion connects by itself as soon as the game's local API answers.";
  } else {
    head = "In hangar";
    proof = "The verdict appears when the next battle starts and the kill feed shows vehicles.";
  }
  const top = t.top_min == null || !shows ? "—" : t.top_min === t.top_max ? br(t.top_min) : `${br(t.top_min)}–${br(t.top_max)}`;
  const src = t.my_br_note ? (t.my_br_note.startsWith("your lineup") ? ", from lineup" : ", set by you") : "";
  const brTitle = t.my_br_note ? `From ${t.my_br_note}: the matchmaker uses your lineup's highest BR` : "Your highest BR spawned this battle";
  const say = document.getElementById("lv-say")!;
  if (say.textContent !== head) say.textContent = head;
  // The number stays on one line with the square full stop that carries the state.
  const words = esc(head).split(" "), end = words.pop();
  patch("lv-verdict", `<div class="v" aria-hidden="true">${words.join(" ")} <span class="n">${end}<i class="dot"></i></span></div>
    <p class="proof">${proof}</p>
    <div class="block">
      <div><span class="lab">Your vehicle</span><span class="fig">${shows && v.vehicle ? vname(v.vehicle) : "—"}</span></div>
      <div title="${esc(brTitle)}"><span class="lab">Your BR</span><span class="fig">${shows ? br(t.my_br) : "—"} <small>${esc((MODE_SHORT[s.mode] ?? s.mode) + src)}</small></span></div>
      <div><span class="lab">Match top</span><span class="fig">${top}</span></div>
      <div title="Vehicles in the kill feed of the same type as yours, with a known BR. Only these count towards the verdict."><span class="lab">Counted</span><span class="fig">${shows ? t.seen : "—"}</span></div>
    </div>`);
}

/** Alerts get their own strip under the verdict: in a battle they are the second
 *  thing to read, and they must not depend on the side column fitting the screen. */
function renderAlerts(s: Snapshot) {
  const el = document.getElementById("lv-alerts")!;
  const on = s.in_battle && s.alerts.length > 0;
  el.hidden = !on;
  patch("lv-alerts", on ? s.alerts.map((a) => `<div class="alert ${a.level}">${esc(a.text)}</div>`).join("") : "");
}

const cell = (label: string, v: string, unit = "", cls = "") =>
  `<div><span class="lab">${label}</span><span class="fig ${cls}">${v}${unit ? `<small>${unit}</small>` : ""}</span></div>`;

function renderFlight(s: Snapshot) {
  const el = document.getElementById("lv-flight")!;
  const f = s.flight, k = s.tank;
  const show = s.in_battle && (f || k);
  el.hidden = !show;
  if (!show) { patch("lv-flight", ""); return; }
  if (f) {
    // Four figures that decide a fight, then the supporting ones smaller.
    patch("lv-flight", `<div class="head"><h2 class="h">Flight</h2></div><div class="in"><div class="figs">
      ${cell("Speed (TAS)", num(f.tas_kmh), "km/h")}
      ${cell("Altitude", num(f.alt_m), "m")}
      ${cell("Energy", num(f.energy_height_m), "m")}
      ${cell("Fuel left", num(f.fuel_minutes, 1), "min")}
    </div><div class="figs sm">
      ${cell("Climb", num(f.vy_ms, 1), "m/s")}
      ${f.climb ? ((c) => cell(c.label, num(f.climb!.ias_kmh), c.unit, c.off ? "warn" : ""))(climbText(f.climb)) : cell("Climb at", "—", "learning")}
      ${cell("Energy rate", num(f.energy_rate_ms, 1), "m/s", f.energy_rate_ms != null && f.energy_rate_ms < 0 ? "bad" : "")}
      ${cell("Turn", num(f.turn_rate_dps, 1), "°/s")}
      ${cell("G load", num(f.ny, 1))}
      ${cell("WEP", f.wep_active ? mmss(f.wep_elapsed_s) : "Off", f.wep_active && f.wep_limit_s ? `/ ${mmss(f.wep_limit_s)}` : "", f.wep_active ? "warn" : "")}
      ${cell("Water / oil", `${num(f.water_c)} / ${num(f.oil_c)}`, "°C")}
      ${cell(`To base · ${num(f.base_distance_km, 1)} km`, num(f.time_to_base_min, 1), "min")}
    </div></div>`);
  } else if (k) {
    patch("lv-flight", `<div class="head"><h2 class="h">Vehicle</h2></div><div class="in"><div class="figs">
      ${cell("Speed", num(k.speed_kmh), "km/h")}
      ${cell("Engine", num(k.rpm), "rpm")}
      ${cell("Crew", k.crew_current == null ? "—" : `${k.crew_current}${k.crew_total ? ` / ${k.crew_total}` : ""}`)}
    </div></div>`);
  }
}

type Side = "f" | "e" | "u";
const keyOf = (r: LineupEntry) => `${r.player}|${r.vehicle}`;

function renderTower(v: LiveView) {
  if (v.matchId !== towerMatch) { towerMatch = v.matchId; seenKeys = new Set(); towerPrimed = false; }
  const L = v.lineup;
  const mine = v.tier.my_br;
  const shown = v.kind === "battle" || v.kind === "last";
  // Your own row sits at your matchmaking BR (every gap is measured from it), named
  // after the vehicle you are in now; the other vehicles you used stay in "+N".
  const meFix = (r: LineupEntry): LineupEntry => r.is_me
    ? { ...r, vehicle: v.vehicle ?? r.vehicle, br: mine ?? r.br, br_ambiguous: false }
    : r;
  const all: (LineupEntry & { side: Side })[] = [
    ...L.friendly.map((r) => ({ ...meFix(r), side: "f" as Side })),
    ...L.enemy.map((r) => ({ ...meFix(r), side: "e" as Side })),
    ...L.unknown.map((r) => ({ ...meFix(r), side: "u" as Side })),
  ];
  patch("lv-count", shown && all.length ? String(all.length) : "");
  // Counts of players seen so far, never a team size: the API doesn't say how
  // big the teams are.
  patch("lv-sides", shown && all.length
    ? `<div class="half"><i class="tick f"></i><span>Your team <small>seen</small></span><b>${L.friendly.length}</b></div><div class="half"><i class="tick e"></i><span>Enemy <small>seen</small></span><b>${L.enemy.length}</b></div>${L.unknown.length ? `<p class="unk">${L.unknown.length} not placed on a side yet: sides are worked out from who killed whom.</p>` : ""}`
    : "");
  // Once your BR is known the ranking falls into groups: what proves an uptier
  // comes first, what doesn't count towards the verdict last.
  const groupOf = (r: LineupEntry): number => {
    if (mine == null) return 0;
    if (r.is_me) return 1;
    if (!r.counted || r.br == null) return 3;
    return r.br > mine + 0.05 ? 0 : r.br < mine - 0.05 ? 2 : 1;
  };
  const rows = all
    .filter((r) => filter === "all" || (filter === "friendly" ? r.side === "f" : r.side === "e"))
    .sort((a, b) => groupOf(a) - groupOf(b) || (b.br ?? -1) - (a.br ?? -1) || Number(b.is_me) - Number(a.is_me));

  if (v.kind === "test") {
    patch("lv-tower", `<p class="empty"><b>Test drive.</b> The AI targets aren't players, so there is no lineup to rank.</p>`);
    return;
  }
  if (!shown || !all.length) {
    patch("lv-tower", `<p class="empty"><b>Nobody seen yet.</b> Vehicles appear here as the kill feed proves them, ranked by BR, with the gap to yours. Anyone above your BR proves an uptier.</p>`);
    return;
  }
  if (!rows.length) {
    patch("lv-tower", `<p class="empty">No one on this side yet. Sides are worked out from who killed whom.</p>`);
    return;
  }
  const fresh = new Set<string>();
  for (const r of rows) if (towerPrimed && !seenKeys.has(keyOf(r))) fresh.add(keyOf(r));
  all.forEach((r) => seenKeys.add(keyOf(r)));
  towerPrimed = true;

  const gap = (b: number | null) => {
    if (b == null || mine == null) return "—";
    const d = Math.round((b - mine) * 10) / 10;
    return d === 0 ? "=" : d > 0 ? `+${d.toFixed(1)}` : `−${Math.abs(d).toFixed(1)}`;
  };
  const sideName = (s: Side) => (s === "f" ? "Your team" : s === "e" ? "Enemy" : "Side unknown");
  const GROUPS = ["Above your BR", "Your BR", "Below your BR", "Not counted"];
  const groupRow = (i: number) => {
    const g = groupOf(rows[i]);
    if (mine == null || (i > 0 && groupOf(rows[i - 1]) === g)) return "";
    const name = GROUPS[g];
    const why = g === 3 ? "A different type of vehicle from yours, or its BR isn't known, so it doesn't count towards the verdict" : "";
    return `<tr class="grp"><td colspan="8"${why ? ` title="${why}"` : ""}><span class="g">${name} <em>${rows.filter((x) => groupOf(x) === g).length}</em></span></td></tr>`;
  };
  const html = `<table>
    <caption class="sr">Players seen in the kill feed, ranked by battle rating</caption>
    <thead><tr><th class="num">#</th><th><span class="sr">Side</span></th><th>Vehicle</th><th class="pl">Player</th><th class="num">BR</th><th class="num">Gap</th><th class="num kd">K</th><th class="num kd">D</th></tr></thead>
    <tbody>${rows.map((r, i) => {
      const nc = !r.is_me && !r.counted;
      const below = !r.is_me && r.br != null && mine != null && r.br < mine - 0.05;
      const cls = [r.is_me ? "me" : "", below || nc ? "below" : "", fresh.has(keyOf(r)) ? "new" : ""].filter(Boolean).join(" ");
      const others = r.vehicles_used.filter((v) => v !== r.vehicle).length;
      const more = others ? ` <span class="muted">+${others}</span>` : "";
      return `${groupRow(i)}<tr class="${cls}">
        <td class="num pos">${i + 1}</td>
        <td class="tk"><i class="tick ${r.side === "u" ? "" : r.side}" title="${sideName(r.side)}"></i><span class="sr">${sideName(r.side)}</span></td>
        <td class="veh" title="${esc(r.vehicles_used.map(clean).join(", "))}">${vname(r.vehicle)}${more}</td>
        <td class="pl">${r.is_me ? "[you] " : ""}${vname(r.player)}</td>
        <td class="fig num">${br(r.br)}${r.br_ambiguous ? `<span title="Several vehicles share this name; showing the lowest BR">*</span>` : ""}</td>
        <td class="fig num">${r.is_me || nc ? "—" : gap(r.br)}</td>
        <td class="fig num kd">${r.kills}</td><td class="fig num kd">${r.deaths}</td>
      </tr>`;
    }).join("")}</tbody></table>
    <p class="legend">Gap is their BR minus yours. Anyone above your BR proves an uptier.</p>`;
  patch("lv-tower", html);
}

/** "A (T-72), A (T-72), B" → "A (T-72) ×2, B". */
function collapse(names: string[]): string {
  const counts = new Map<string, number>();
  for (const n of names) counts.set(clean(n), (counts.get(clean(n)) ?? 0) + 1);
  return [...counts].map(([n, c]) => `${esc(n)}${c > 1 ? ` <span class="muted">×${c}</span>` : ""}`).join(", ");
}

/** AI kills and disconnects are noise next to player kills. */
const minorLine = (text: string) => /\[ai\]|has disconnected|has left the game/i.test(text);

function renderSide(s: Snapshot, v: LiveView) {
  const has = v.kind !== "idle";
  patch("lv-battle-h", v.kind === "last" ? "Last battle" : v.kind === "test" ? "Test drive" : "This battle");
  const killedBy = v.killedBy.length
    ? `<p class="killed"><span class="lab">Killed by</span> ${collapse(v.killedBy)}</p>`
    : "";
  const t = s.session_totals;
  const kd = t.deaths ? (t.kills / t.deaths).toFixed(2) : t.kills ? String(t.kills) : "—";
  const totals = !s.in_battle && t.battles
    ? `<p class="session"><span class="lab">This session</span> ${t.battles} battle${t.battles === 1 ? "" : "s"} · ${t.kills} K / ${t.deaths} D (K/D ${kd})${t.uptiers ? ` · ${t.uptiers} uptier${t.uptiers === 1 ? "" : "s"}${t.full_uptiers ? ` (${t.full_uptiers} full)` : ""}` : ""}${t.top_or_down ? ` · ${t.top_or_down} top tier` : ""}</p>`
    : "";
  patch("lv-battle", `<div class="figs big three">
      ${cell("Kills", has ? String(v.kills) : "—")}
      ${cell("Deaths", has ? String(v.deaths) : "—")}
      ${cell(v.kind === "last" ? "Length" : "Time", has ? mmss(v.time) : "—")}
    </div>${killedBy}${totals}`);
  renderSpots(s, v);
  const kills = v.killfeed.filter((k) => k.action !== "achievement");
  patch("lv-feed", kills.length
    ? kills.map((k) => `<li class="${k.by_me ? "by-me" : k.on_me ? "on-me" : minorLine(k.text) ? "minor" : ""}"><span class="t">${mmss(k.t)}</span>${gameText(k.text)}</li>`).join("")
    : `<li class="muted">Kills and losses show here as the game reports them.</li>`);
  patch("lv-chat", s.chat.length
    ? s.chat.slice().reverse().map((c) => `<li><span class="who ${c.enemy ? "e" : ""}">${vname(c.sender)}</span> <span class="lab">${esc(c.mode)}</span> ${gameText(c.text)}${c.translated ? `<span class="tr">${gameText(c.translated)}</span>` : ""}</li>`).join("")
    : `<li class="muted">Battle chat shows here, translated when a translator is set up in Settings.</li>`);
  // Housekeeping stays out of the way during a battle.
  const devices = document.getElementById("lv-devices")!;
  devices.hidden = s.in_battle || tab !== "live";
  const lan = info?.lan_url;
  const lights = s.lights.wooting_connected ? "Wooting connected" : s.lights.wooting_error ? "Wooting not connected (see Settings)" : "Lights off";
  patch("lv-devices", `${lan
      ? `On your phone: map <a href="${esc(lan)}map" target="_blank">${esc(lan)}map</a>, gauges <a href="${esc(lan)}gauges" target="_blank">${esc(lan)}gauges</a>`
      : `Turn on phone access in <a href="#" data-goto="settings">Settings</a> to open the map on a phone or tablet.`}
    <br>${lights}. BR data ${esc(s.db_generated || "bundled")}, ${s.db_vehicles} vehicles`);
}

/** The live map, plus ThunderSpots' best squares for both sides when it knows
 *  the map. It sits right under "This battle" for the whole battle. */

let spotMap: TacMap | null = null;

/** WarDevOps' MapTactic: routes and positions for every ground map, with in-game
 *  pictures on some, which show under the map (prints.ts). */
const GUIDE = "https://wardevops.github.io/";
const prints = new Prints(() => { renderLive(); spotMap?.draw(); });
function renderPrints(s: Snapshot, v: LiveView, name: string | null) {
  // For tanks only: the site covers ground battles.
  const on = s.prints && (v.kind === "battle" ? !!s.map && s.army !== "air" : v.kind === "last" && prints.has(v.matchId));
  if (on && v.kind === "battle") prints.update(s, spotMap?.picture ?? null);
  patch("lv-prints", on ? prints.html() : "");
  const map = (on && prints.name) || name;
  const slug = (on && prints.slug) || (map === "Test Site" ? "test-site-2271" : map?.toLowerCase().replace(/[^a-z0-9]+/g, "-"));
  const guide = v.kind === "battle" ? !!s.map && s.army !== "air" : !!name;
  patch("lv-guide", guide ? `<a class="btn" data-external href="${GUIDE}${slug ? `maps/${slug}/` : ""}" target="_blank" rel="noopener">Map guide <span aria-hidden="true">↗</span></a>
    <span class="dim">${on && prints.none ? "WarDevOps has no in-game pictures for this map yet. " : ""}${slug ? "Its routes and positions are on WarDevOps." : "Routes and positions are on WarDevOps. Pick the map there."}</span>` : "");
}

function renderSpots(s: Snapshot, v: LiveView) {
  const el = document.getElementById("lv-spots")!;
  const sp = v.kind === "battle" || v.kind === "last" ? v.spots : null;
  // The map picture needs the game's live map, so only in battle. It shows
  // on every map; ThunderSpots adds the best squares when it knows the map.
  const showMap = v.kind === "battle" && !!s.map;
  el.hidden = !sp && !showMap;
  const link = document.getElementById("lv-spotmap-link")!;
  link.hidden = !showMap;
  if (showMap) {
    const cv = document.getElementById("lv-spotmap") as HTMLCanvasElement;
    if (spotMap?.canvas !== cv) spotMap = new TacMap(cv, { compact: true, lockFit: true, overlay: (ctx, P) => { if (snap?.prints) prints.draw(ctx, P); } });
    spotMap.update(s);
    const d = spotMap.describe();
    if (cv.getAttribute("aria-label") !== d) cv.setAttribute("aria-label", d);
  }
  renderPrints(s, v, sp?.name ?? null);
  if (!sp) {
    patch("lv-spots-top", showMap
      ? `<div class="head"><h2 class="h">Map</h2><a class="ext" href="/map" target="_blank">Open full map <span aria-hidden="true">↗</span></a></div>
        <div class="in">${s.prints && prints.has(s.match_id) ? `<p class="mapname"><b>${esc(prints.name!)}</b></p>` : ""}${s.spots_note ? `<p class="lab">${esc(s.spots_note)}</p>` : ""}</div>`
      : "");
    patch("lv-spots-below", "");
    return;
  }
  // Each side's top 3 squares in two columns: yours, then the enemy's.
  const team = (t: TeamTop) => {
    const cls = t.yours == null ? "" : t.yours ? "you" : "foe";
    const head = t.yours == null ? `${esc(t.label)} spawn` : t.yours ? `Your side · ${esc(t.label)}` : `Enemy · ${esc(t.label)}`;
    return `<div class="team ${cls}"><span class="lab">${head}</span><ol>${t.spots.map((r) =>
      `<li><span class="rk">${r.rank}</span><span class="fig">${esc(r.sq)}<small>${r.gain_pct >= 0 ? "+" : ""}${r.gain_pct}%</small></span>${r.near ? `<span class="near">${esc(r.near)}</span>` : ""}</li>`).join("")}</ol></div>`;
  };
  const known = sp.teams.some((t) => t.yours != null);
  // The picture first, then what to read about it.
  patch("lv-spots-top", `<div class="head"><h2 class="h">Map</h2><a class="ext" data-external href="${esc(sp.url)}" target="_blank" rel="noopener">Open on ThunderSpots <span aria-hidden="true">↗</span></a></div>
    <div class="in"><p class="mapname"><b>${esc(sp.name)}</b> ${esc(sp.mode)}${sp.side_label ? ` · you spawn ${esc(sp.side_label)}` : ""}</p></div>`);
  patch("lv-spots-below", `${sp.teams.length
    ? `${known ? "" : `<p class="dim">Your spawn isn't recognised yet, so both sides are shown.</p>`}<div class="tops">${sp.teams.map(team).join("")}</div>`
    : `<p class="dim">No spots for this map yet; open it on ThunderSpots.</p>`}
    <p class="credit">Where first lives score most${sp.replays ? `, from ${sp.replays} replays` : ""}. Data: ThunderSpots by Narzgel WT.</p>`);
}

function renderLive() {
  const s = snap;
  if (!s) { app.innerHTML = loading(); liveBuilt = false; return; }
  if (!liveBuilt || !document.getElementById("lv-verdict")) buildLive();
  patch("lv-notice", s.player_name_set ? "" : `<div class="notice"><p>Set your in-game nickname so the kill feed knows which kills are yours and which team is which.</p><button class="btn primary" data-goto="settings">Open Settings</button></div>`);
  const v = viewOf(s);
  renderVerdict(s, v);
  renderAlerts(s);
  renderFlight(s);
  renderTower(v);
  renderSide(s, v);
}

// ------------------------------------------------------------------ stats
async function renderStats() {
  app.innerHTML = loading();
  type K = { name: string; count: number; vehicle: string | null };
  let s: {
    matches: number; total_minutes: number; kills: number; deaths: number;
    per_vehicle: { vehicle: string; matches: number; kills: number; deaths: number; kd: number }[];
    top_killers: K[]; top_killer_vehicles: K[]; victims_vehicles: K[];
    by_br: { army: string; br: number; battles: number; uptiered: number; full: number }[];
  };
  let ms: MatchRow[] = [];
  try {
    [s, ms] = await Promise.all([api<typeof s>("/api/stats"), api<MatchRow[]>("/api/matches?limit=200").catch(() => [])]);
  } catch (e) { app.innerHTML = failed("your stats", e); return; }
  if (tab !== "stats") return;
  const junk = (n: string) => /dummy|^\w+_\w+$/i.test(n);
  const kdOf = (k: number, d: number) => (d ? (k / d).toFixed(2) : k ? String(k) : "—");
  const ranked = (title: string, rows: K[], withVehicle = false) => {
    const r2 = rows.filter((r) => !junk(r.name));
    return `<section class="plate">
    <div class="head"><h2 class="h">${title}</h2></div>
    ${r2.length
      ? `<table><tbody>${r2.slice(0, 10).map((r, i) => `<tr><td class="num pos">${i + 1}</td><td class="veh">${vname(r.name)}${withVehicle && r.vehicle ? ` <span class="muted">${vname(r.vehicle)}</span>` : ""}</td><td class="fig num">${r.count}</td></tr>`).join("")}</tbody></table>`
      : `<p class="empty">Nothing yet. This fills in as you play.</p>`}
  </section>`;
  };
  // Matchmaking: the question the app exists for. Counted from the verdict
  // stored with each battle; battles without one are left out of the rate.
  const states = ms.map((m) => tierStateOfLabel(m.tier_label));
  const n = (st: string) => states.filter((x) => x === st).length;
  const called = states.filter((x) => x !== "wait").length;
  const pct = (k: number) => (called ? `${Math.round((k / called) * 100)}` : "—");
  const upAll = n("part") + n("up") + n("full");
  const perVeh = new Map<string, { b: number; up: number }>();
  ms.forEach((m, i) => {
    if (states[i] === "wait") return;
    for (const raw of (m.vehicles || "").split(",")) {
      const v = clean(raw);
      if (!v) continue;
      const e = perVeh.get(v) ?? { b: 0, up: 0 };
      e.b++;
      if (states[i] === "part" || states[i] === "up" || states[i] === "full") e.up++;
      perVeh.set(v, e);
    }
  });
  const vehicles = s.per_vehicle.filter((v) => v.matches > 0 && !junk(v.vehicle));
  caption(`${s.matches} battle${s.matches === 1 ? "" : "s"} on record`);
  app.innerHTML = `<div class="stack">
    <div class="cols two">
      <section class="plate"><div class="head"><h2 class="h">Career</h2></div><div class="in"><div class="figs big three">
        ${cell("Battles", String(s.matches))}
        ${cell("Hours", (s.total_minutes / 60).toFixed(1))}
        ${cell("K/D", kdOf(s.kills, s.deaths))}
      </div><p class="session">${s.kills} kills, ${s.deaths} deaths.</p></div></section>
      <section class="plate"><div class="head"><h2 class="h">Matchmaking</h2></div>
        ${called
          ? `<div class="in"><div class="figs big three">${cell("Uptiered", pct(upAll), "%")}${cell("Full uptier", pct(n("full")), "%", n("full") ? "bad" : "")}${cell("Top or down", pct(n("down")), "%", n("down") ? "good" : "")}</div>
             <p class="session">Out of ${called} battle${called === 1 ? "" : "s"} with a verdict${states.length > called ? ` (${states.length - called} had too little proof)` : ""}.</p></div>`
          : `<p class="empty"><b>No verdicts yet.</b> Each battle's verdict is saved when it ends; the rates show here.</p>`}
      </section>
    </div>
    <section class="plate scrollx"><div class="head"><h2 class="h">By battle rating</h2></div>
      ${s.by_br.length
        ? `<table><thead><tr><th>BR</th><th></th><th class="num">Battles</th><th class="num">Uptiered</th><th class="num">Full uptier</th></tr></thead>
          <tbody>${s.by_br.map((b) => {
            // Under 20 battles luck decides more than the BR does, so those rates stay quiet.
            const rate = (k: number) => `<td class="fig num${b.battles < 20 ? " muted" : ""}">${Math.round((k / b.battles) * 100)}%</td>`;
            return `<tr><td class="fig">${br(b.br)}</td><td class="muted">${b.army === "tank" ? "Tanks" : b.army === "air" ? "Planes" : "Ships"}</td><td class="fig num">${b.battles}</td>${rate(b.uptiered)}${rate(b.full)}</tr>`;
          }).join("")}</tbody></table>
          <p class="session">By the highest BR you spawned in each battle. Something higher left unused in your lineup counts for the matchmaker but doesn't show here. Rates are grey under 20 battles: too few to compare.</p>`
        : `<p class="empty"><b>No verdicts yet.</b> Play with the companion running to see which BR gets uptiered most.</p>`}
    </section>
    <section class="plate scrollx"><div class="head"><h2 class="h">By vehicle</h2><span class="count">${vehicles.length || ""}</span></div>
      ${vehicles.length
        ? `<table><thead><tr><th>Vehicle</th><th class="num">Battles</th><th class="num">Kills</th><th class="num">Deaths</th><th class="num">K/D</th><th class="num">Uptiered</th></tr></thead>
          <tbody>${vehicles.map((v) => {
            const u = perVeh.get(clean(v.vehicle));
            return `<tr><td class="veh">${vname(v.vehicle)}</td><td class="fig num">${v.matches}</td><td class="fig num">${v.kills}</td><td class="fig num">${v.deaths}</td><td class="fig num">${kdOf(v.kills, v.deaths)}</td><td class="fig num">${u?.b ? `${Math.round((u.up / u.b) * 100)}%<small class="muted"> of ${u.b}</small>` : "—"}</td></tr>`;
          }).join("")}</tbody></table>`
        : `<p class="empty"><b>No battles recorded yet.</b> Play one with the companion running and your vehicles show up here.</p>`}
    </section>
    <section class="plate heat" id="st-maps"><div class="head"><h2 class="h">Your maps</h2></div><p class="empty">Loading…</p></section>
    <div class="cols">
      ${ranked("Who kills you most", s.top_killers, true)}
      ${ranked("Vehicles that kill you most", s.top_killer_vehicles)}
      ${ranked("Vehicles you destroy most", s.victims_vehicles)}
    </div>
  </div>`;
  renderMapsPlate();
}

// Your maps: where you drive, score and die on each map, from your own battles.
async function renderMapsPlate() {
  const el = document.getElementById("st-maps");
  if (!el) return;
  let maps: MapSummary[];
  try { maps = await api<MapSummary[]>("/api/maps"); } catch { maps = []; }
  if (tab !== "stats" || !document.getElementById("st-maps")) return;
  const head = `<div class="head"><h2 class="h">Your maps</h2><span class="count">${maps.length || ""}</span></div>`;
  if (!maps.length) {
    el.innerHTML = `${head}<p class="empty"><b>No maps yet.</b> Battles you play from now on are placed on their map: where you drove, where you scored and where you died.</p>`;
    return;
  }
  const km = (m: MapSummary) => `${Math.round((m.frame.grid_size?.[0] ?? m.frame.map_max[0] - m.frame.map_min[0]) / 100) / 10} km`;
  const title = (m: MapSummary) => m.name ? esc(m.name) : `Map ${m.number}`;
  el.innerHTML = `${head}
    <div class="heatgrid">
      <table class="maplist"><thead><tr><th>Map</th><th class="num">Battles</th><th class="num">Hours</th></tr></thead><tbody>
        ${maps.map((m) => `<tr data-key="${m.key}"><td><button class="rowlink" data-map="${m.key}" aria-controls="st-heat">${title(m)}</button> <span class="muted">${km(m)}${m.name ? "" : `<span class="when"> · last ${esc(new Date(m.last_seen).toLocaleDateString())}</span>`}</span></td><td class="fig num">${m.battles}</td><td class="fig num">${(m.minutes / 60).toFixed(1)}</td></tr>`).join("")}
      </tbody></table>
      <div class="heatview">
        <canvas id="st-heat" role="img" aria-label="Heatmap"></canvas>
        <p class="legend"><span class="li"><span class="k you"></span>Where you went, brighter is longer</span><span class="li"><span class="k kill"></span>Your kills</span><span class="li"><span class="k death"></span>Where you died</span></p>
        <p class="session" id="st-heat-sum" aria-live="polite"></p>
      </div>
    </div>`;
  const show = async (key: string) => {
    el.querySelectorAll("tr[data-key]").forEach((r) => r.classList.toggle("on", (r as HTMLElement).dataset.key === key));
    let h: Heat;
    try { h = await api<Heat>(`/api/maps/${key}`); } catch (e) { document.getElementById("st-heat-sum")!.textContent = `Couldn't load this map: ${(e as Error).message}`; return; }
    const cv = document.getElementById("st-heat") as HTMLCanvasElement | null;
    if (!cv) return;
    const max = Math.max(1, ...h.cells);
    const heatMap = new TacMap(cv, {
      compact: true, lockFit: true,
      imageUrl: () => `/api/maps/${key}/img`,
      emptyText: () => "",
      overlay: (ctx, P, S) => {
        const cell = S / h.n;
        ctx.save();
        ctx.filter = `blur(${Math.max(2, cell * 0.6)}px)`;
        h.cells.forEach((c, i) => {
          if (!c) return;
          const [X, Y] = P((i % h.n) / h.n, Math.floor(i / h.n) / h.n);
          ctx.fillStyle = `rgba(242,201,76,${(0.18 + 0.6 * Math.sqrt(c / max)).toFixed(3)})`;
          ctx.fillRect(X, Y, cell + 0.5, cell + 0.5);
        });
        ctx.restore();
        ctx.lineWidth = 2;
        for (const [x, y] of h.kills) {
          const [X, Y] = P(x, y);
          ctx.fillStyle = C.yellow; ctx.strokeStyle = C.bg;
          ctx.fillRect(X - 4, Y - 4, 8, 8); ctx.strokeRect(X - 4, Y - 4, 8, 8);
        }
        for (const [x, y] of h.deaths) {
          const [X, Y] = P(x, y);
          ctx.strokeStyle = C.bg; ctx.lineWidth = 5;
          ctx.beginPath(); ctx.moveTo(X - 5, Y - 5); ctx.lineTo(X + 5, Y + 5); ctx.moveTo(X + 5, Y - 5); ctx.lineTo(X - 5, Y + 5); ctx.stroke();
          ctx.strokeStyle = C.red; ctx.lineWidth = 2.5; ctx.stroke();
        }
      },
    });
    const fake = { connected: true, spots: null, map: { ...h.map.frame, generation: parseInt(key.slice(-6), 16), objects: [] } } as unknown as Snapshot;
    heatMap.update(fake);
    const i = maps.findIndex((m) => m.key === key);
    const name = maps[i] ? title(maps[i]).replace(/&amp;/g, "&") : "this map";
    const sum = `${h.map.battles} battle${h.map.battles === 1 ? "" : "s"} on ${name}: ${h.kills.length} kill${h.kills.length === 1 ? "" : "s"} and ${h.deaths.length} death${h.deaths.length === 1 ? "" : "s"} placed on the map.`;
    document.getElementById("st-heat-sum")!.textContent = sum + (h.map.has_image ? "" : " The map picture is saved in your next battle on it.");
    cv.setAttribute("aria-label", `Heatmap of ${name}. ${sum}`);
  };
  el.addEventListener("click", (e) => {
    const b = (e.target as HTMLElement).closest<HTMLElement>("[data-map]");
    if (b) show(b.dataset.map!);
  });
  show(maps[0].key);
}

// ------------------------------------------------------------------ matches
type MatchRow = { id: number; started_at: string; duration_s: number | null; army: string | null; vehicles: string; kills: number; deaths: number; tier_label: string | null };

const when = (iso: string) => new Date(iso).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
const clock = (iso: string) => new Date(iso).toLocaleTimeString(undefined, { timeStyle: "short" });
/** The day a battle is listed under. */
const dayOf = (iso: string) => {
  const d = new Date(iso), start = new Date();
  start.setHours(0, 0, 0, 0);
  const back = Math.ceil((start.getTime() - d.getTime()) / 86_400_000);
  return back <= 0 ? "Today" : back === 1 ? "Yesterday" : d.toLocaleDateString(undefined, { dateStyle: "medium" });
};
const liveMatch = (id: number) => !!snap?.in_battle && snap.match_id === id;
const chipOf = (m: MatchRow) => liveMatch(m.id)
  ? `<span class="chip" data-state="wait">In progress</span>`
  : `<span class="chip" data-state="${tierStateOfLabel(m.tier_label)}" title="${esc(m.tier_label ?? "")}">${esc(tierChip(m.tier_label))}</span>`;

async function renderMatches() {
  app.innerHTML = loading();
  let rows: MatchRow[];
  try { rows = await api<MatchRow[]>("/api/matches?limit=200"); } catch (e) { app.innerHTML = failed("your battles", e); return; }
  if (tab !== "matches") return;
  caption(rows.length ? `${rows.length} battle${rows.length === 1 ? "" : "s"}, newest first` : "");
  const days = rows.map((m) => dayOf(m.started_at));
  const dayRow = (i: number) => i > 0 && days[i - 1] === days[i] ? ""
    : `<tr class="grp"><td colspan="7"><span class="g">${days[i]} <em>${days.filter((d) => d === days[i]).length}</em></span></td></tr>`;
  app.innerHTML = `<div class="stack">
    <section class="plate scrollx"><div class="head"><h2 class="h">Battles</h2></div>
    ${rows.length
      ? `<table class="battles"><thead><tr><th>Time</th><th>Type</th><th>Vehicles</th><th class="num">K</th><th class="num">D</th><th class="num">Length</th><th>Matchmaking</th></tr></thead>
        <tbody>${rows.map((m, i) => `${dayRow(i)}<tr class="click" data-id="${m.id}">
          <td class="time"><a class="rowlink" href="#matches/${m.id}" aria-controls="detail" aria-label="Battle of ${when(m.started_at)}">${clock(m.started_at)}</a></td><td class="dim">${esc((m.army ?? "?").replace(/^./, (c) => c.toUpperCase()))}</td>
          <td class="veh" title="${esc(clean(m.vehicles))}"><span class="tr-name">${m.vehicles ? vname(m.vehicles) : "—"}</span></td><td class="fig num">${m.kills}</td><td class="fig num">${m.deaths}</td>
          <td class="fig num">${m.duration_s ? mmss(m.duration_s) : liveMatch(m.id) ? "now" : "—"}</td>
          <td>${chipOf(m)}</td></tr>`).join("")}</tbody></table>`
      : `<p class="empty"><b>No battles recorded yet.</b> Every battle you play with the companion running is saved here with its track, speed and kill feed.</p>`}
    </section><div id="detail"></div></div>`;
  // The date is a real link (keyboard and screen readers); the rest of the row
  // is a bigger mouse target for the same link.
  app.querySelectorAll<HTMLElement>("tr.click").forEach((tr) => {
    tr.addEventListener("click", (e) => {
      if ((e.target as HTMLElement).closest("a")) return;
      location.hash = `matches/${tr.dataset.id}`;
    });
  });
  if (pendingMatch) openMatch(pendingMatch);
}

function openMatch(id: number) {
  app.querySelectorAll("tr.sel").forEach((x) => x.classList.remove("sel"));
  app.querySelectorAll("a.rowlink[aria-current]").forEach((x) => x.removeAttribute("aria-current"));
  const tr = app.querySelector<HTMLElement>(`tr.click[data-id="${id}"]`);
  if (!tr) return;
  tr.classList.add("sel");
  tr.querySelector("a.rowlink")?.setAttribute("aria-current", "true");
  showMatch(id);
}

async function showMatch(id: number) {
  type S = { t: number; x: number | null; y: number | null; alt: number | null; tas: number | null; energy: number | null; throttle: number | null };
  type E = { t: number; action: string; actor: string; actor_vehicle: string; target: string | null; target_vehicle: string | null; raw: string; by_me: boolean; on_me: boolean };
  const el = document.getElementById("detail")!;
  el.innerHTML = loading();
  let d: { match: MatchRow; samples: S[]; events: E[] };
  try { d = await api(`/api/matches/${id}`); } catch (e) { el.innerHTML = failed("this battle", e); return; }
  const air = d.match.army === "air";
  const m = d.match;
  el.innerHTML = `<section class="plate">
    <div class="head"><h2 class="h">${when(m.started_at)}</h2>${chipOf(m)}<span class="dim">${m.vehicles ? vname(m.vehicles) : ""} · ${m.kills} K / ${m.deaths} D${m.duration_s ? ` · ${mmss(m.duration_s)}` : ""}</span>
      <span class="grow"></span>${info?.is_local ? `<button class="btn danger small" id="del">Delete battle</button>` : ""}</div>
    <div class="in">
    ${m.tier_label ? `<p class="session">${esc(clean(m.tier_label))}</p>` : ""}
    <canvas class="chart" id="ch" role="img" aria-label="${air ? "Altitude, speed and energy" : "Speed"} over the battle, with your kills and deaths marked"></canvas>
    <div class="detail">
      <canvas class="track" id="track" role="img" aria-label="The path you drove or flew on the map"></canvas>
      <ul class="feed" style="max-height:none">${d.events.filter((e) => e.action !== "achievement").map((e) => `<li class="${e.by_me ? "by-me" : e.on_me ? "on-me" : minorLine(e.raw) ? "minor" : ""}"><span class="t">${mmss(e.t)}</span>${gameText(e.raw)}</li>`).join("") || `<li class="muted">No kill-feed events in this battle.</li>`}</ul>
    </div></div></section>`;
  const xs = d.samples.map((s) => s.t);
  const markers = d.events
    .filter((e) => (e.action === "destroyed" || e.action === "shot_down") && (e.by_me || e.on_me))
    .map((e) => ({
      x: e.t,
      color: e.by_me ? C.yellow : C.red,
      label: e.by_me ? `Kill: ${clean(e.target_vehicle ?? e.target)}` : `Killed by ${clean(e.actor_vehicle)}`,
    }));
  lineChart(
    document.getElementById("ch") as HTMLCanvasElement,
    xs,
    air
      ? [
          { name: "Altitude", color: C.blue, values: d.samples.map((s) => s.alt), unit: "m" },
          { name: "Speed", color: C.fg, values: d.samples.map((s) => s.tas), unit: "km/h" },
          { name: "Energy", color: C.green, values: d.samples.map((s) => s.energy), unit: "m" },
        ]
      : [{ name: "Speed", color: C.fg, values: d.samples.map((s) => s.tas), unit: "km/h" }],
    markers,
  );
  trackChart(document.getElementById("track") as HTMLCanvasElement, d.samples);
  document.getElementById("del")?.addEventListener("click", async () => {
    if (!confirm("Delete this battle from your history? This can't be undone.")) return;
    try {
      await api(`/api/matches/${id}/delete`, { method: "POST" });
      toast("Battle deleted.");
      pendingMatch = null;
      history.replaceState(null, "", "#matches");
      renderMatches();
    } catch (e) { toast(`Couldn't delete it (${e}). Check that WT Companion is still running, then try again.`, 6000); }
  });
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  el.scrollIntoView({ behavior: calm ? "auto" : "smooth", block: "start" });
}

// ------------------------------------------------------------------ perf
/** Best climb speed per 1000 m, from every flight in this aircraft. */
function climbTable(p: Perf) {
  const rows = Object.entries(p.climb ?? {}).map(([band, row]) => {
    const pts = Object.entries(row).map(([ias, c]) => [+ias, c] as const).sort((a, b) => a[0] - b[0]);
    const [best, rate] = pts.reduce((m, x) => (x[1] > m[1] ? x : m));
    const sure = pts.length >= 3 && pts.some(([i]) => i < best - 5 && i >= best - 50) && pts.some(([i]) => i > best + 5 && i <= best + 50);
    return { km: +band, best, rate, sure, span: `${pts[0][0]}–${pts[pts.length - 1][0]}` };
  }).sort((a, b) => a.km - b.km);
  if (!rows.length) return "";
  return `<table><thead><tr><th>Altitude</th><th class="num">Climb at <small>IAS km/h</small></th><th class="num">Rate <small>m/s</small></th><th class="num">Tried</th></tr></thead>
  <tbody>${rows.map((r) => `<tr><td class="fig">${r.km}–${r.km + 1} km</td><td class="fig num">${r.best}${r.sure ? "" : ` <span class="lab">learning</span>`}</td><td class="fig num">${num(r.rate, 1)}</td><td class="fig num">${r.span}</td></tr>`).join("")}</tbody></table>`;
}

function perfTable(p: Perf) {
  const bands = Object.values(p.bands).sort((a, b) => a.alt_m - b.alt_m);
  const heat = (p.water_overheat_c != null ? cell("Water limit", num(p.water_overheat_c), "°C") : "")
    + (p.oil_overheat_c != null ? cell("Oil limit", num(p.oil_overheat_c), "°C") : "");
  // Learned in a battle only: no test flight yet, so just the limits.
  if (!bands.length) return `${heat ? `<div class="in"><div class="figs">${heat}</div></div>` : ""}${climbTable(p)}
    <p class="empty">No test flight in this aircraft yet. These come from your battles: overheat limits from the game's own warnings, climb speeds from your steady full-power climbs.</p>`;
  return `<div class="in"><div class="figs">
    ${cell(`Top speed · ${num(p.top_speed_alt_m)} m`, num(p.top_speed_kmh), "km/h")}
    ${cell("Best turn", num(p.best_turn_time_s, 1), "s")}
    ${cell("Longest WEP", p.wep_longest_s != null ? mmss(p.wep_longest_s) : "—")}
    ${Object.entries(p.time_to_alt_s).slice(0, 6).map(([a, t]) => cell(`To ${(+a / 1000).toFixed(0)} km`, mmss(t))).join("")}
    ${heat}
  </div></div>
  ${climbTable(p)}
  <table><thead><tr><th>Altitude band</th><th class="num">Max TAS (km/h)</th><th class="num">Sustained climb (m/s)</th></tr></thead>
  <tbody>${bands.map((b) => `<tr><td class="fig">${b.alt_m.toFixed(0)}–${(b.alt_m + 500).toFixed(0)} m</td><td class="fig num">${num(b.max_tas_kmh)}</td><td class="fig num">${num(b.best_climb_ms, 1)}</td></tr>`).join("")}</tbody></table>`;
}

function renderPerfLive() {
  const el = document.getElementById("perfLive");
  if (!el || !snap) return;
  const btn = document.getElementById("testBtn") as HTMLButtonElement | null;
  if (btn) {
    btn.textContent = snap.test_mode ? "Stop test mode" : "Start test mode";
    // Filled only when it's the obvious next step: in the hangar, not mid-battle.
    btn.classList.toggle("primary", !snap.test_mode && !snap.in_battle);
  }
  const html = snap.test_mode
    ? snap.test_perf ? perfTable(snap.test_perf) : `<p class="empty"><b>Test mode is on.</b> Spawn in an aircraft (a test flight is ideal) and fly: climb on WEP, run level at a few altitudes, then hold one full sustained turn.</p>`
    : "";
  if (el.dataset.h !== html) { el.dataset.h = html; el.innerHTML = html; }
}

async function renderPerf() {
  app.innerHTML = loading();
  let all: { vehicle_id: string; vehicle_name: string; updated_at: string; data: Perf }[];
  try { all = await api("/api/perf"); } catch (e) { app.innerHTML = failed("test-flight results", e); return; }
  if (tab !== "perf") return;
  caption(`${all.length} aircraft measured`);
  app.innerHTML = `<div class="stack">
    <section class="plate"><div class="head"><h2 class="h">Test-flight analyzer</h2><span class="grow"></span>
      ${info?.is_local ? `<button class="btn" id="testBtn">Start test mode</button>` : ""}</div>
      <div class="in"><p class="intro">For aircraft. While test mode is on, every flight measures top speed and sustained climb per 500 m band, best turn time, time to altitude and how long WEP lasts. Results are kept per aircraft, and the WEP time feeds the in-battle WEP warning. In every flight, test or battle, steady full-power climbs teach the best climb speed for each 1000 m, shown live as "Climb at", and the game's overheat warnings set the engine alerts.</p></div>
      <div id="perfLive"></div>
    </section>
    ${all.length
      ? `<div class="cols two perf">${all.map((p) => `<section class="plate"><div class="head"><h2 class="h">${esc(p.vehicle_name)}</h2><span class="count">${new Date(p.updated_at).toLocaleDateString()}</span></div>${perfTable(p.data)}</section>`).join("")}</div>`
      : `<section class="plate"><p class="empty"><b>No aircraft measured yet.</b> Start test mode, fly a test flight, and the results for that aircraft land here.</p></section>`}
  </div>`;
  document.getElementById("testBtn")?.addEventListener("click", async (e) => {
    const b = e.currentTarget as HTMLButtonElement;
    b.disabled = true;
    try { await api("/api/test-mode", { method: "POST", body: JSON.stringify({ on: !snap?.test_mode }) }); }
    catch (err) { toast(`Couldn't switch test mode: ${err}`); }
    finally { b.disabled = false; }
  });
  renderPerfLive();
}

// ------------------------------------------------------------------ settings
type Cfg = Record<string, any>;
type Num = { min?: number; max?: number; step?: number };
const field = (path: string, label: string, type: "text" | "url" | "number" | "check" | "select" | "password" = "text", hint = "", opts: [string, string][] = [], num: Num = {}) => ({ path, label, type, hint, opts, num });
/** Groups in reading order. "fold" groups sit behind a disclosure: most players
 *  never touch them, and they shouldn't stand between a first-timer and Save. */
const FIELDS: [string, ReturnType<typeof field>[], ("fold-int" | "fold-adv")?][] = [
  ["You", [
    field("player_name", "In-game nickname", "text", "Required. Exactly as in the kill feed, without squadron tag."),
    field("mode", "Game mode", "select", "The mode you play. The verdict uses this mode's BRs, so a wrong mode gives wrong verdicts.", [["arcade", "Arcade"], ["realistic", "Realistic"], ["simulator", "Simulator"]]),
    field("friends", "Friends and squadmates", "text", "Comma-separated. Always counted as your team."),
    field("lineup_br_override", "Lineup BR override", "number", "Leave empty: the companion uses the highest of what you spawn and what your recent battles with the same vehicles say your lineup is. Set it only if that is wrong.", [], { min: 1, max: 15, step: 0.1 }),
  ]],
  ["Overlay", [
    field("overlay.show_tier", "Matchmaking verdict", "check"),
    field("overlay.show_alerts", "Alerts", "check"),
    field("overlay.show_flight", "Energy, turn and WEP", "check"),
    field("overlay.show_fuel", "Fuel and time to base", "check"),
    field("overlay.show_lineup", "Enemy lineup", "check"),
    field("overlay.show_chat", "Translated chat", "check"),
    field("overlay.show_spots", "Best spots (first 90 seconds)", "check"),
    field("overlay.anchor", "Screen edge", "select", "The widgets stack in one column on this edge. Ctrl+Shift+O hides or shows the overlay; to place a widget anywhere, choose Move overlay widgets in the tray menu.", [["left", "Left"], ["right", "Right"]]),
    field("overlay.top_pct", "Column height in tanks and ships (% from top)", "number", "Where the column starts. 50 keeps it above the chat.", [], { min: 0, max: 85, step: 1 }),
    field("overlay.top_pct_air", "Column height in aircraft (% from top)", "number", "Used whenever you fly, also in ground battles. 60 keeps it below the flight instruments.", [], { min: 0, max: 85, step: 1 }),
    field("overlay.scale", "Scale", "number", "1 is normal size; 1.25 makes every widget a quarter bigger.", [], { min: 0.5, max: 2, step: 0.05 }),
    field("overlay.opacity", "Background opacity", "number", "0.6 to 1. Lower lets more of the game show through; below 0.6 text gets hard to read over bright sky.", [], { min: 0.6, max: 1, step: 0.05 }),
  ]],
  ["App", [
    field("open_dashboard_on_start", "Open the dashboard when the app starts", "check", "Off: the app starts in the tray. Click the tray icon to open the dashboard."),
    field("start_with_windows", "Start with Windows", "check", "Starts in the tray when you sign in to Windows."),
    field("auto_update", "Update by itself", "check", "Installs a new version when you open the app or close the game, never during a battle. Off: the app only tells you, with a button to install it."),
    field("thunderspots", "Map tips from ThunderSpots", "check", "In Ground RB, recognises the map and shows the best spot for your spawn from thunderspots.com (a fan project by Narzgel WT). Downloads that site's small map data; nothing about you is sent."),
    field("prints", "In-game pictures from WarDevOps", "check", "In Ground RB, shows what good positions look like on the maps WarDevOps has pictures for. They load from wardevops.github.io (about 1.5 MB each, only the ones on screen); nothing about you is sent."),
  ]],
  ["Alerts", [
    field("alerts.water_temp_warn_c", "Water temp limit (°C)", "number", "", [], { min: 50, max: 150, step: 1 }),
    field("alerts.oil_temp_warn_c", "Oil temp limit (°C)", "number", "", [], { min: 50, max: 150, step: 1 }),
    field("alerts.wep_warn_s", "Default WEP limit (s)", "number", "Used when no test-flight measurement exists for the aircraft.", [], { min: 10, max: 1800, step: 5 }),
    field("alerts.fuel_margin", "Fuel safety factor", "number", "Warn when fuel time is less than time to base times this.", [], { min: 1, max: 3, step: 0.1 }),
    field("alerts.sound", "Sound on critical alerts (overlay)", "check"),
  ]],
  ["Discord", [
    field("discord.enabled", "Post match summaries", "check"),
    field("discord.webhook_url", "Webhook URL", "password", "Server Settings → Integrations → Webhooks → New Webhook → Copy URL."),
    field("discord.bot_name", "Bot name", "text"),
  ], "fold-int"],
  ["Lights", [
    field("lights.wooting", "Wooting keyboard RGB", "check", "Needs wooting-rgb-sdk.dll next to the app, or a full path below."),
    field("lights.wooting_dll", "Wooting SDK DLL", "text"),
    field("lights.webhook", "Smart-light webhook", "check", 'POSTs {"state": "hit|overheat|low_fuel|wep|idle"}, for example to a Home Assistant webhook.'),
    field("lights.webhook_url", "Webhook URL", "url"),
  ], "fold-int"],
  ["Chat translator", [
    field("translator.provider", "Provider", "select", "", [["none", "Off"], ["libretranslate", "LibreTranslate"], ["deepl", "DeepL"]]),
    field("translator.url", "LibreTranslate URL", "url"),
    field("translator.api_key", "API key", "password"),
    field("translator.target", "Translate into", "text", "Language code, for example en or pt."),
  ], "fold-int"],
  ["Connection", [
    field("game_url", "Game API URL", "url", "Normally http://127.0.0.1:8111"),
    field("server_port", "Companion port", "number", "Restart the app after changing.", [], { min: 1024, max: 65535, step: 1 }),
    field("lan_access", "Allow phone and tablet on Wi-Fi", "check", "Restart the app after changing. Settings stay editable only on this PC."),
    field("raw_capture", "Raw capture (for bug reports)", "check", "Saves every raw game API response during battles to the captures folder, to replay with wt-mock --replay and turn into tests. Roughly 2 MB per minute of battle."),
  ], "fold-adv"],
];

const getPath = (o: Cfg, p: string): any => p.split(".").reduce<any>((a, k) => a?.[k], o);
const setPath = (o: Cfg, p: string, v: unknown) => {
  const ks = p.split(".");
  const last = ks.pop()!;
  ks.reduce((a, k) => (a[k] ??= {}), o)[last] = v;
};

async function renderSettings() {
  if (info && !info.is_local) {
    app.innerHTML = `<div class="notice"><p>Settings can only be changed on the PC running WT Companion.</p></div>`;
    return;
  }
  app.innerHTML = loading();
  let cfg: Cfg;
  try { cfg = await api<Cfg>("/api/config"); } catch (e) { app.innerHTML = failed("settings", e); return; }
  if (tab !== "settings") return;
  caption("Kept on this PC");
  const fieldset = ([legend, fs]: (typeof FIELDS)[number]) => `<fieldset><legend><h2 class="h">${legend}</h2></legend>${fs.map((f) => {
      const v = getPath(cfg, f.path);
      const id = `f_${f.path.replace(/\./g, "_")}`;
      const hintId = f.hint ? ` aria-describedby="${id}_h"` : "";
      const req = f.path === "player_name";
      let input = "";
      if (f.type === "check") input = `<input type="checkbox" id="${id}" name="${f.path}"${hintId} ${v ? "checked" : ""}>`;
      else if (f.type === "select") input = `<select id="${id}" name="${f.path}"${hintId}>${f.opts.map(([k, l]) => `<option value="${k}" ${v === k ? "selected" : ""}>${l}</option>`).join("")}</select>`;
      else {
        const lim = f.type === "number" ? ` step="${f.num.step ?? "any"}"${f.num.min != null ? ` min="${f.num.min}"` : ""}${f.num.max != null ? ` max="${f.num.max}"` : ""}` : "";
        // Nothing here is a login: keep the browser's password manager and spellchecker out of it.
        const plain = f.type === "number" ? "" : ` autocomplete="off" spellcheck="false" autocapitalize="off"`;
        input = `<input id="${id}" name="${f.path}"${hintId} type="${f.type}"${lim}${plain}${req ? " required" : ""} value="${esc(Array.isArray(v) ? v.join(", ") : v ?? "")}">`;
      }
      return `<div class="fld ${f.type === "check" ? "check" : ""}"><label for="${id}">${f.label}${req ? ` <span class="req">Required</span>` : ""}</label><div>${input}</div>${f.hint ? `<div class="hint" id="${id}_h">${esc(f.hint)}</div>` : ""}</div>`;
    }).join("")}</fieldset>`;
  const group = (k?: string) => FIELDS.filter((g) => g[2] === k).map(fieldset).join("");
  app.innerHTML = `<form class="settings" id="f" novalidate>
    ${group(undefined).replace(`<h2 class="h">App</h2></legend>`, `$&<div id="set-ver"></div>`)}
    <details class="fold"><summary><h2 class="h">Discord, lights and chat translation</h2><span class="dim">Optional extras</span></summary><div class="stack">${group("fold-int")}</div></details>
    <details class="fold"><summary><h2 class="h">Connection and troubleshooting</h2><span class="dim">Only if something doesn't connect</span></summary><div class="stack">${group("fold-adv")}</div></details>
    <div class="savebar">
      <button class="btn primary" type="submit">Save settings</button>
      <span class="dirty" id="dirty" hidden>Unsaved changes</span>
      <button class="btn" type="button" id="dtest">Save and send Discord test</button>
      <button class="btn" type="button" id="brref">Update BR data</button>
      <span class="path" title="${esc(info?.data_dir ?? "")}">Data folder ${esc(info?.data_dir ?? "")}</span>
    </div>
  </form>`;
  cache.delete("set-ver");
  if (snap) renderVersion(snap);
  const form = document.getElementById("f") as HTMLFormElement;
  const dirtyEl = document.getElementById("dirty")!;
  const setDirty = (d: boolean) => { settingsDirty = d; dirtyEl.hidden = !d; };
  form.addEventListener("input", () => setDirty(true));
  form.addEventListener("change", () => setDirty(true));
  const collect = () => {
    for (const [, fs] of FIELDS) for (const f of fs) {
      const el = document.getElementById(`f_${f.path.replace(/\./g, "_")}`) as HTMLInputElement;
      let v: unknown;
      if (f.type === "check") v = el.checked;
      else if (f.type === "number") v = el.value === "" ? null : Number(el.value);
      else v = el.value;
      if (f.path === "friends") v = String(v).split(",").map((x) => x.trim()).filter(Boolean);
      if (f.path === "server_port" && v == null) v = 8112;
      setPath(cfg, f.path, v);
    }
    return cfg;
  };
  const busy = async (b: HTMLButtonElement, fn: () => Promise<void>) => {
    b.disabled = true;
    try { await fn(); } finally { b.disabled = false; }
  };
  form.addEventListener("submit", (e) => {
    e.preventDefault();
    busy(form.querySelector<HTMLButtonElement>("button[type=submit]")!, async () => {
      const nick = document.getElementById("f_player_name") as HTMLInputElement;
      const nickHint = document.getElementById("f_player_name_h")!;
      if (!nick.value.trim()) {
        nick.setAttribute("aria-invalid", "true");
        nickHint.classList.add("err");
        nickHint.textContent = "Enter your nickname exactly as the kill feed shows it, without squadron tag. The companion needs it to tell your team from the enemy.";
        nick.focus();
        return;
      }
      nick.removeAttribute("aria-invalid");
      nickHint.classList.remove("err");
      nickHint.textContent = "Required. Exactly as in the kill feed, without squadron tag.";
      try {
        await api("/api/config", { method: "PUT", body: JSON.stringify(collect()) });
        setDirty(false);
        toast("Settings saved.");
      } catch (err) { toast(`Couldn't save (${err}). Check the highlighted values, then save again.`, 6000); }
    });
  });
  const dtest = document.getElementById("dtest") as HTMLButtonElement;
  dtest.addEventListener("click", () => busy(dtest, async () => {
    try {
      await api("/api/config", { method: "PUT", body: JSON.stringify(collect()) });
      setDirty(false);
      await api("/api/discord/test", { method: "POST" });
      toast("Test message sent to Discord.");
    } catch (err) { toast(`Discord didn't accept it (${err}). Copy the webhook URL again from Discord, then retry.`, 6000); }
  }));
  const brref = document.getElementById("brref") as HTMLButtonElement;
  brref.addEventListener("click", () => busy(brref, async () => {
    toast("Downloading the latest BR data…");
    try {
      const r = await api<{ vehicles: number }>("/api/brdb/refresh", { method: "POST" });
      toast(`BR data updated: ${r.vehicles} vehicles.`);
    } catch (err) { toast(`Couldn't update BR data (${err}). Check your internet connection, then try again; the bundled data stays in use.`, 6000); }
  }));
}

render();
