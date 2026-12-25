import "./style.css";
import { lineChart } from "./chart";
import {
  api, br, C, clean, climbText, esc, gameText, kd, live, mapPicture, mmss, nth, num, plural, readyLow, stillUp, tierChip, tierShort, tierState, tierStateOfLabel, tierWord, vname, wrongWith,
  type FeedLine, type Heat, type Lineup, type LineupEntry, type MapFrame, type MapSummary, type Medal, type MedalStat, type Note, type Perf, type Result, type ResultFrom,
  type Snapshot, type SpotsView, type TeamTop, type Threat, type Tier, type UpdateInfo,
} from "./common";
import { drawHeat, Past } from "./past";
import { flag } from "./flags";
import { nationsHtml, type Nations } from "./nations";
import { Prints, recognise } from "./prints";
import { progressHtml, type Progress } from "./progress";
import { Replay } from "./replay";
import { TacMap } from "./tacmap";
import { pickVoice, say } from "./voice";

const app = document.getElementById("app")!;
const TITLES: Record<string, string> = { live: "Live", stats: "Stats", matches: "Matches", progress: "Progress", perf: "Test flights", settings: "Settings" };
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
type Info = { version: string; lan_url: string | null; is_local: boolean; data_dir: string; replay_dir: string | null };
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
    if (x.dataset.tab !== tab) { x.removeAttribute("aria-current"); return; }
    x.setAttribute("aria-current", "page");
    // On a phone the menu is one line that scrolls: keep the open tab in sight.
    for (let row = x.parentElement; row; row = row.parentElement) {
      const [r, b] = [row.getBoundingClientRect(), x.getBoundingClientRect()];
      if (row.scrollWidth > row.clientWidth + 1 && getComputedStyle(row).overflowX === "auto") row.scrollLeft += b.left - r.left - (r.width - b.width) / 2;
    }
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
  if (h.tab !== tab) setTab(h.tab);
  else if (tab === "matches") { window.scrollTo(0, 0); renderMatches(); }
});
// Closing or reloading the window with unsaved settings asks first too.
window.addEventListener("beforeunload", (e) => { if (settingsDirty) e.preventDefault(); });
document.getElementById("rail")!.addEventListener("click", (e) => {
  const b = (e.target as HTMLElement).closest<HTMLElement>("[data-tab]");
  if (!b) return;
  // The menu leads to the list, also from an open battle.
  if (b.dataset.tab === "matches" && tab === "matches" && pendingMatch) { location.hash = "matches"; return; }
  if (b.dataset.tab !== tab) pendingMatch = null;
  setTab(b.dataset.tab!);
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
  setTimeout(() => nameMaps().catch(() => {}), 2000);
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

/** Name the maps of your history that ThunderSpots didn't recognise, by their saved
 *  picture. Once per map: what has no name today is not looked at again. */
async function nameMaps() {
  if (!info?.is_local) return;
  const KEY = "unnamedMaps";
  let tried: string[] = [];
  try { tried = JSON.parse(localStorage.getItem(KEY) ?? "[]"); } catch { /* start over */ }
  const maps = await api<MapSummary[]>("/api/maps");
  for (const m of maps.filter((x) => !x.name && x.has_image && !tried.includes(x.key))) {
    // Not while a battle needs the computer.
    if (snap?.in_battle) return;
    const img = new Image();
    img.src = mapPicture(m.key);
    try { await img.decode(); } catch { continue; }
    const found = recognise(img, { ...m.frame, key: m.key, generation: null, objects: [] });
    if (found) await api(`/api/maps/${m.key}/describe`, { method: "POST", body: JSON.stringify({ found: found.name }) });
    else tried.push(m.key);
  }
  try { localStorage.setItem(KEY, JSON.stringify(tried.slice(-500))); } catch { /* storage unavailable */ }
}

live(
  (s) => {
    snap = s;
    renderStatus(s);
    renderUpdate(s);
    renderVersion(s);
    if (tab === "live") renderLive();
    if (tab === "perf") renderPerfLive();
    if (s.replay_results !== replayResults) {
      if (replayResults != null) void resultsAgain();
      replayResults = s.replay_results;
    }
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
  else if (tab === "progress") renderProgress();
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
  <div class="mine" id="lv-mine" role="group" aria-label="Your lineup" hidden></div>
  <section class="alertbar" id="lv-alerts" role="alert" hidden></section>
  <section class="now" id="lv-now" aria-label="Right now" hidden></section>
  <div class="live" id="lv">
    <div class="stack">
    <section class="plate"><div class="head"><h2 class="h"><span id="lv-battle-h">This battle</span></h2><span id="lv-battle-more"></span></div><div class="in" id="lv-battle"></div></section>
    <section class="plate spots" id="lv-spots" hidden>
      <div id="lv-spots-top"></div>
      <a class="spotmap" id="lv-spotmap-link" href="/map" target="_blank" hidden><canvas id="lv-spotmap" role="img" aria-label="Map"></canvas><span class="open">Open full map</span></a>
      <div class="below" id="lv-spots-below"></div>
      <div class="past" id="lv-past"></div>
      <div class="prints" id="lv-prints"></div>
      <div class="guide" id="lv-guide"></div>
    </section>
    <section class="plate" id="lv-flight" hidden></section>
    </div>
    <div class="stack">
    <section class="plate" id="lv-threats-s" hidden>
      <div class="head"><h2 class="h">Enemy air and anti-air</h2><span class="count" id="lv-threats-n"></span></div>
      <div id="lv-threats"></div>
    </section>
    <section class="plate">
      <div class="head"><h2 class="h">Players</h2><span class="count" id="lv-count"></span>
        <div class="seg" id="lv-seg" role="group" aria-label="Filter by team">
          <button data-f="all">All</button><button data-f="friendly">Your team</button><button data-f="enemy">Enemy</button>
        </div>
      </div>
      <div class="sides" id="lv-sides"></div>
      <div id="lv-tower"></div>
    </section>
    <section class="plate" id="lv-met-s" hidden>
      <div class="head"><h2 class="h">Met before</h2><span class="count" id="lv-met-n"></span></div>
      <div id="lv-met"></div>
    </section>
    <section class="plate"><div class="head"><h2 class="h">Kill feed</h2></div><ul class="feed" id="lv-feed"></ul></section>
    <section class="plate"><div class="head"><h2 class="h">Chat</h2></div><ul class="feed" id="lv-chat"></ul></section>
    </div>
  </div>`;
  document.getElementById("lv-past")!.addEventListener("click", (e) => { if ((e.target as HTMLElement).closest("[data-past]")) past.toggle(); });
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
  threats: Threat[]; medals: Medal[];
};

function viewOf(s: Snapshot): LiveView {
  if (s.in_battle) {
    return {
      kind: s.session === "test_drive" ? "test" : "battle", tier: s.tier, lineup: s.lineup, killfeed: s.killfeed,
      kills: s.my_kills, deaths: s.my_deaths, time: s.battle_time_s, vehicle: s.vehicle?.name ?? null,
      matchId: s.match_id, endedAt: null, killedBy: [], spots: s.spots, threats: s.threats, medals: s.medals,
    };
  }
  const lb = s.last_battle;
  if (lb) {
    return {
      kind: "last", tier: lb.tier, lineup: lb.lineup, killfeed: lb.killfeed, kills: lb.my_kills, deaths: lb.my_deaths,
      time: lb.duration_s, vehicle: lb.vehicles.at(-1)?.name ?? null, matchId: lb.match_id, endedAt: lb.ended_at,
      killedBy: lb.killed_by, spots: lb.spots, threats: [], medals: lb.medals,
    };
  }
  return {
    kind: "idle", tier: s.tier, lineup: { friendly: [], enemy: [], unknown: [] }, killfeed: [], kills: 0, deaths: 0,
    time: 0, vehicle: null, matchId: null, endedAt: null, killedBy: [], spots: null, threats: [], medals: [],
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
      return `${h ? vname(h.vehicle) : "A vehicle"} at ${br(h?.br)} is in this battle, ${t.status === "uptier" ? `at least ${t.uptier.toFixed(1)}` : "a full 1.0"} above your ${br(t.my_br)}.${note}`;
    case "likely_top_tier":
      return `${t.seen} vehicles seen, none above ${br(t.my_br)}${t.seen_far_below ? `, ${t.seen_far_below} far below you` : ""}. ${Math.round(t.confidence * 100)}% sure.${note}`;
    case "too_early": {
      const range = t.top_min != null && t.top_max != null ? ` The top BR here is between ${br(t.top_min)} and ${br(t.top_max)}.` : "";
      return `An uptier means facing vehicles with a higher BR than yours. ${t.seen ? `${plural(t.seen, "vehicle")} seen so far, none above ${br(t.my_br)}.` : "Nothing seen yet."}${range}`;
    }
    default:
      return "Your BR isn't known yet. Spawn in a vehicle, or set your lineup BR in Settings.";
  }
}

const VERDICT_TONE = { part: "warn", up: "warn", full: "bad", down: "good", wait: "" };
/** The note that compares a battle with your average; on Live it is part of the headline. */
const aboutUsual = (n: Note) => n.text.includes("battles average");

function renderVerdict(s: Snapshot, v: LiveView) {
  const t = v.tier;
  const el = document.getElementById("lv-verdict")!;
  const shows = v.kind === "battle" || v.kind === "last";
  // A finished battle is about how you did; its verdict is one of the figures.
  const state = v.kind === "battle" ? tierState(t) : "wait";
  if (el.dataset.state !== state) el.dataset.state = state;
  let head: string, proof: string;
  if (v.kind === "test") {
    head = "Test drive";
    proof = "AI targets only. It isn't a battle, so nothing here is recorded or counted in your stats.";
  } else if (v.kind === "battle") {
    head = tierShort(t);
    proof = proofLine(t);
  } else if (v.kind === "last") {
    head = `${plural(v.kills, "kill")}, ${plural(v.deaths, "death")}`;
    const usual = finishedOf(v.matchId)?.notes.find(aboutUsual);
    proof = `${usual ? `${esc(usual.text)} ` : ""}Last battle, ended ${ago(v.endedAt ?? 0)} after ${mmss(v.time)}.`;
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
      <div title="The highest BR in the battle, as far as the kill feed shows"><span class="lab">Top BR</span><span class="fig">${top}</span></div>
      ${v.kind === "last"
        ? `<div title="${esc(t.label)}"><span class="lab">Matchmaking</span><span class="fig ${VERDICT_TONE[tierState(t)]}">${t.status === "too_early" ? "No verdict" : esc(tierShort(t))}</span></div>`
        : `<div title="Vehicles in the kill feed of the same type as yours, with a known BR. Only these count towards the verdict."><span class="lab">Seen</span><span class="fig">${shows ? `${t.seen} <small>${t.seen === 1 ? "vehicle" : "vehicles"}</small>` : "—"}</span></div>`}
    </div>`);
}

/** What the app takes for your lineup, highest BR first. One click corrects it, since the
 *  game says what you took only once the battle is over. */
function renderMine(s: Snapshot, v: LiveView) {
  const el = document.getElementById("lv-mine")!;
  const list = v.kind === "battle" ? s.my_lineup : [];
  el.hidden = !list.length;
  const can = !!info?.is_local;
  // Drawing the list again would take the keyboard's place in it away.
  const at = el.contains(document.activeElement) ? (document.activeElement as HTMLElement).dataset.taken : undefined;
  patch("lv-mine", list.length
    ? `<span class="lab">Your lineup</span>${list.map((t) => {
        const words = `<i></i><span>${vname(t.name)}${t.guided ? ", guided weapons" : ""}</span> <b>${br(t.br)}</b>`;
        const why = t.counts ? "Counts towards your BR" : "Doesn't count towards your BR";
        return can
          ? `<button type="button" aria-pressed="${t.counts}" data-taken="${esc(t.key)}" title="${why}. Click if that's wrong.">${words}</button>`
          : `<span class="t" data-on="${t.counts}" title="${why}">${words}</span>`;
      }).join("")}${can ? `<span class="how">click what's wrong</span>` : ""}`
    : "");
  if (at) [...el.querySelectorAll<HTMLElement>("[data-taken]")].find((b) => b.dataset.taken === at)?.focus();
}

document.addEventListener("click", async (e) => {
  const b = (e.target as HTMLElement).closest<HTMLButtonElement>("[data-taken]");
  if (!b) return;
  const key = b.dataset.taken!, counts = b.getAttribute("aria-pressed") !== "true";
  try {
    await api("/api/lineup", { method: "POST", body: JSON.stringify({ key, counts }) });
  } catch (err) {
    toast(`Couldn't change your lineup (${(err as Error).message}). Check that WT Companion is still running, then try again.`, 8000);
  }
});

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

/** Seconds the last killer stays on screen: the time you choose the next vehicle. */
const KILLER_FOR_S = 60;
/** One line right under the headline in a ground battle: what is broken, what flies
 *  over you, and what got you last. It keeps its place when there is nothing to say,
 *  so the page doesn't jump. */
function renderNow(s: Snapshot, v: LiveView) {
  const on = v.kind === "battle" && s.army !== "air";
  document.getElementById("lv-now")!.hidden = !on;
  if (!on) { patch("lv-now", ""); return; }
  const items: [string, string][] = s.tank ? wrongWith(s.tank) : [];
  const air = stillUp(v.threats, false), aa = stillUp(v.threats, true);
  if (air) items.push([`Enemy air up: ${air}`, "bad"]);
  if (aa && s.flying) items.push([`Enemy anti-air up: ${aa}`, "bad"]);
  const d = s.last_death;
  if (d && s.battle_time_s - d.t < KILLER_FOR_S) {
    items.push([`Killed by ${clean(d.vehicle)}${d.before ? ` · ${nth(d.before + 1)} time it got you` : ""}`, ""]);
  }
  const calm = s.flying ? "No enemy aircraft or anti-air seen yet." : s.tank ? "Nothing is broken. No enemy aircraft seen." : "";
  patch("lv-now", items.length
    ? `<ul class="cond">${items.map(([text, cls]) => `<li class="${cls}">${esc(text)}</li>`).join("")}</ul>`
    : `<p class="calm">${calm}</p>`);
}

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
      ${f.heli ? "" : f.climb ? ((c) => cell(c.label, num(f.climb!.ias_kmh), c.unit, c.off ? "warn" : ""))(climbText(f.climb)) : cell("Climb at", "—", "learning")}
      ${cell("Energy rate", num(f.energy_rate_ms, 1), "m/s", f.energy_rate_ms != null && f.energy_rate_ms < 0 ? "bad" : "")}
      ${cell("Turn", num(f.turn_rate_dps, 1), "°/s")}
      ${cell("G load", num(f.ny, 1))}
      ${cell("WEP", f.wep_active ? mmss(f.wep_elapsed_s) : "Off", f.wep_active && f.wep_limit_s ? `/ ${mmss(f.wep_limit_s)}` : "", f.wep_active ? "warn" : "")}
      ${cell("Water / oil", `${num(f.water_c)} / ${num(f.oil_c)}`, "°C")}
      ${cell(`To base · ${num(f.base_distance_km, 1)} km`, num(f.time_to_base_min, 1), "min")}
    </div></div>`);
  } else if (k) {
    patch("lv-flight", `<div class="head"><h2 class="h">Vehicle</h2></div><div class="in"><div class="figs">
      ${k.ready_max ? cell("Ready ammo", String(k.ready), `/ ${k.ready_max}`, readyLow(k) ? "warn" : "") : ""}
      ${cell("Crew", k.crew_current == null ? "—" : String(k.crew_current), k.crew_total ? `/ ${k.crew_total}` : "", k.crew_total && k.crew_current != null && k.crew_current < k.crew_total ? "warn" : "")}
      ${cell("Speed", num(k.speed_kmh), "km/h")}
      ${cell("Engine", num(k.rpm), "rpm")}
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
  const seen = (rows: LineupEntry[]) => `<small>seen, ${plural(rows.reduce((n, r) => n + r.kills, 0), "kill")}</small>`;
  patch("lv-sides", shown && all.length
    ? `<div class="half"><i class="tick f"></i><span>Your team ${seen(L.friendly)}</span><b>${L.friendly.length}</b></div><div class="half"><i class="tick e"></i><span>Enemy ${seen(L.enemy)}</span><b>${L.enemy.length}</b></div>${L.unknown.length ? `<p class="unk">${L.unknown.length} not placed on a side yet: sides are worked out from who killed whom.</p>` : ""}`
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
        <td class="pl">${r.is_me ? "[you] " : ""}${vname(r.player)}${r.met ? ` <span class="muted" title="${esc(metWords(r.met))}">met ${r.met.battles}×</span>` : ""}</td>
        <td class="fig num">${br(r.br)}${r.br_ambiguous ? `<span title="Several vehicles share this name; showing the lowest BR">*</span>` : ""}</td>
        <td class="fig num">${r.is_me || nc ? "—" : gap(r.br)}</td>
        <td class="fig num kd">${r.kills}</td><td class="fig num kd">${r.deaths}</td>
      </tr>`;
    }).join("")}</tbody></table>
    <p class="legend">Gap is their BR minus yours. Anyone above your BR proves an uptier.</p>`;
  patch("lv-tower", html);
}

/** What you and they did to each other in earlier battles. */
const metWords = (m: NonNullable<LineupEntry["met"]>) => {
  const did = [m.killed_you ? `killed you ${m.killed_you}×` : "", m.you_killed ? `you killed them ${m.you_killed}×` : ""].filter(Boolean).join(", ");
  return `${plural(m.battles, "earlier battle")}${did ? `: ${did}` : ""}`;
};

/** Players of this battle who killed you, or whom you killed, in earlier ones. */
function renderMet(v: LiveView) {
  const shown = v.kind === "battle" || v.kind === "last";
  const L = v.lineup;
  const list = (shown ? [...L.enemy.map((r) => ({ ...r, side: "e" })), ...L.friendly.map((r) => ({ ...r, side: "f" })), ...L.unknown.map((r) => ({ ...r, side: "" }))] : [])
    .flatMap((r) => (r.met && r.met.killed_you + r.met.you_killed ? [{ ...r, met: r.met }] : []))
    .sort((a, b) => b.met.killed_you - a.met.killed_you || b.met.you_killed - a.met.you_killed);
  document.getElementById("lv-met-s")!.hidden = !list.length;
  patch("lv-met-n", String(list.length || ""));
  patch("lv-met", list.length ? `<table><tbody>${list.map((r) => {
    return `<tr><td class="tk"><i class="tick ${r.side}"></i><span class="sr">${r.side === "e" ? "Enemy" : r.side === "f" ? "Your team" : "Side unknown"}</span></td>
      <td class="veh">${vname(r.player)} <span class="muted">now ${vname(r.vehicle)}</span></td>
      <td class="num">${[r.met.killed_you ? `<span class="bad">killed you ${r.met.killed_you}×</span>` : "", r.met.you_killed ? `you killed them ${r.met.you_killed}×` : ""].filter(Boolean).join(", ")}</td></tr>`;
  }).join("")}</tbody></table>` : "");
}

const KIND: Record<Threat["kind"], string> = { plane: "Plane", heli: "Helicopter", drone: "Drone", anti_air: "Anti-air" };
/** What a tank looks up for (and a pilot dives away from), from the kill feed. */
function renderThreats(v: LiveView) {
  const list = v.kind === "battle" ? v.threats : [];
  document.getElementById("lv-threats-s")!.hidden = !list.length;
  const up = list.filter((t) => !t.down);
  // Those that went down fold into one line: they only matter if they come back.
  const down = new Map<string, number>();
  for (const t of list) if (t.down) down.set(vname(t.vehicle), (down.get(vname(t.vehicle)) ?? 0) + 1);
  patch("lv-threats-n", list.length ? (up.length ? `${up.length} still up` : "none up") : "");
  patch("lv-threats", (up.length ? `<table><thead><tr><th>Type</th><th>Vehicle</th><th class="num">BR</th><th class="num">Kills</th><th class="num">Seen</th></tr></thead>
    <tbody>${up.map((t) => `<tr><td class="${t.kind === "anti_air" ? "" : "bad"}">${KIND[t.kind]}</td>
      <td class="veh" title="${vname(t.player)}">${vname(t.vehicle)}</td><td class="fig num">${br(t.br)}</td><td class="fig num">${t.kills}</td>
      <td class="fig num">${mmss(Math.max(0, v.time - t.t))} ago</td></tr>`).join("")}</tbody></table>` : "")
    + (down.size ? `<p class="legend">Down, but they can come back: ${[...down].map(([n, c]) => (c > 1 ? `${n} ×${c}` : n)).join(", ")}</p>` : ""));
}

/** Notes, medals and result of a finished battle, asked for once. */
/** `asking`: you left before the end, and the game's server hasn't said yet who won. */
type Finished = { result: Result; result_from: ResultFrom; asking: boolean; map_name: string | null; notes: Note[]; medals: MedalStat[] };
const finished = new Map<number, Finished>();
const asked = new Set<number>();
function finishedOf(id: number | null): Finished | null {
  if (id == null) return null;
  const f = finished.get(id);
  if (f) return f;
  if (!asked.has(id)) {
    asked.add(id);
    api<Finished>(`/api/matches/${id}/notes`).then((x) => { finished.set(id, x); if (tab === "live") renderLive(); }).catch(() => {});
  }
  return null;
}
const notesHtml = (list: Note[]) => list.length ? `<ul class="notes">${list.map((n) => `<li data-tone="${n.tone}">${esc(clean(n.text))}</li>`).join("")}</ul>` : "";
/** Read from the game's replay, or its server when you left before the end, or yours to say.
 *  What stands before the buttons never changes, so a second click lands where the first did. */
const saidBy = ({ result: r, result_from: from, asking }: Finished) =>
  r && from === "replay" ? "From the game's replay" : r && from === "server" ? "From the game's server" : !r && asking ? "Waiting for the game's server" : "";
const resultHtml = (id: number, f: Finished) => info?.is_local
  ? `<div class="outcome" role="group" aria-label="How the battle ended"><span class="lab">How did it end?</span>${resultButtons(id, f.result, ["Won", "Lost"], "btn small")}${saidBy(f) ? `<span class="muted">${saidBy(f)}</span>` : ""}</div>`
  : f.result ? `<p class="killed"><span class="lab">Result</span> ${f.result === "won" ? "Won" : "Lost"}</p>` : "";
const resultButtons = (id: number, r: Result, words: [string, string], cls: string, of = "") => (["won", "lost"] as const).map((x, i) =>
  `<button type="button" class="${cls}${r === x ? " primary" : ""}" data-result="${x}" data-id="${id}" aria-pressed="${r === x}"${of ? ` title="${i ? "Lost" : "Won"}" aria-label="${i ? "Lost" : "Won"}, ${of}"` : ""}>${words[i]}</button>`).join("");

document.addEventListener("click", async (e) => {
  const b = (e.target as HTMLElement).closest<HTMLElement>("[data-result]");
  if (!b) return;
  const id = Number(b.dataset.id);
  // Pressing the marked one again takes the mark away.
  const result = (b.getAttribute("aria-pressed") === "true" ? null : b.dataset.result) as Result;
  const focused = document.activeElement === b;
  try {
    await api(`/api/matches/${id}/result`, { method: "POST", body: JSON.stringify({ result }) });
    const from: ResultFrom = result ? "you" : null;
    const f = finished.get(id);
    if (f) Object.assign(f, { result, result_from: from, asking: false });
    const row = battles.find((m) => m.id === id);
    if (row) Object.assign(row, { result, result_from: from });
    const cell = document.querySelector(`tr[data-id="${id}"] td.res`);
    if (cell && row) cell.outerHTML = resCell(row);
    const box = document.getElementById("mt-result");
    if (box && f) box.innerHTML = resultHtml(id, f);
    if (tab === "live") renderLive();
    // The button was drawn again: keep the keyboard on it.
    if (focused) document.querySelector<HTMLElement>(`[data-result="${b.dataset.result}"][data-id="${id}"]`)?.focus();
  } catch (err) { toast(`Couldn't save that (${(err as Error).message}). Check that WT Companion is still running, then try again.`, 6000); }
});

/** `replay_results` of the last snapshot. */
let replayResults: number | null = null;
/** The game's replays just said how some battles ended: show it where you are. */
async function resultsAgain() {
  try {
    await Promise.all([...finished.keys()].map(async (id) => { finished.set(id, await api<Finished>(`/api/matches/${id}/notes`)); }));
    if (tab === "live") renderLive();
    if (tab !== "matches") return;
    battles = await api<MatchRow[]>(ALL_BATTLES);
    if (document.getElementById("mt-list")) listBattles();
    const box = document.getElementById("mt-result"), id = pendingMatch;
    const f = id == null ? null : finished.get(id);
    if (box && f && id != null && !liveMatch(id)) box.innerHTML = resultHtml(id, f);
  } catch { /* they show the next time the page opens */ }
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
  patch("lv-battle-more", v.kind === "last" && v.matchId != null ? `<a class="ext" href="#matches/${v.matchId}">Replay and kill feed</a>` : "");
  const killedBy = v.killedBy.length
    ? `<p class="killed"><span class="lab">Killed by</span> ${collapse(v.killedBy)}</p>`
    : "";
  const t = s.session_totals;
  const totals = !s.in_battle && t.battles
    ? `<p class="session"><span class="lab">This session</span> ${t.battles} battle${t.battles === 1 ? "" : "s"} · ${t.kills} K / ${t.deaths} D (K/D ${kd(t.kills, t.deaths)})${t.uptiers ? ` · ${t.uptiers} uptier${t.uptiers === 1 ? "" : "s"}${t.full_uptiers ? ` (${t.full_uptiers} full)` : ""}` : ""}${t.top_or_down ? ` · ${t.top_or_down} top tier` : ""}</p>`
    : "";
  const medals = v.medals.length ? `<p class="killed"><span class="lab">Medals</span> ${collapse(v.medals.map((m) => m.name))}</p>` : "";
  const done = v.kind === "last" ? finishedOf(v.matchId) : null;
  // After a battle the headline says these three.
  const figs = v.kind === "last" ? "" : `<div class="figs big three">
      ${cell("Kills", has ? String(v.kills) : "—")}
      ${cell("Deaths", has ? String(v.deaths) : "—")}
      ${cell("Time", has ? mmss(v.time) : "—")}
    </div>`;
  patch("lv-battle", `${figs}${done ? notesHtml(done.notes.filter((n) => !aboutUsual(n))) : ""}${killedBy}${medals}${done && v.matchId != null ? resultHtml(v.matchId, done) : ""}${totals}`);
  renderSpots(s, v);
  const kills = v.killfeed.filter((k) => k.action !== "achievement");
  patch("lv-feed", kills.length
    ? kills.map((k) => `<li class="${k.by_me ? "by-me" : k.on_me ? "on-me" : minorLine(k.text) ? "minor" : ""}"><span class="t">${mmss(k.t)}</span>${gameText(k.text)}</li>`).join("")
    : `<li class="muted">Kills and losses show here as the game reports them.</li>`);
  const chatNote = s.chat_note ? `<li class="muted">Not translated: ${esc(s.chat_note)}. Fix it or turn the translator off in <a href="#" data-goto="settings">Settings</a>.</li>` : "";
  patch("lv-chat", chatNote + (s.chat.length
    ? s.chat.slice().reverse().map((c) => `<li><span class="who ${c.enemy ? "e" : ""}">${vname(c.sender)}</span> <span class="lab">${esc(c.mode)}</span> ${gameText(c.text)}${c.translated ? `<span class="tr">${gameText(c.translated)}</span>` : ""}</li>`).join("")
    : chatNote ? "" : `<li class="muted">Battle chat shows here, translated when a translator is set up in Settings.</li>`));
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
const past = new Past(() => { if (tab === "live") { renderLive(); spotMap?.draw(); } });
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
    past.update(s);
    const cv = document.getElementById("lv-spotmap") as HTMLCanvasElement;
    if (spotMap?.canvas !== cv) spotMap = new TacMap(cv, { compact: true, lockFit: true, overlay: (ctx, P) => { past.draw(ctx, P); if (snap?.prints) prints.draw(ctx, P); } });
    spotMap.update(s);
    const d = spotMap.describe();
    if (cv.getAttribute("aria-label") !== d) cv.setAttribute("aria-label", d);
  }
  renderPrints(s, v, sp?.name ?? null);
  patch("lv-past", showMap ? past.html() : "");
  if (!sp) {
    const name = s.prints && prints.has(s.match_id) ? prints.name : past.name;
    patch("lv-spots-top", showMap
      ? `<div class="head"><h2 class="h">Map</h2><a class="ext" href="/map" target="_blank">Open full map <span aria-hidden="true">↗</span></a></div>
        <div class="in">${name ? `<p class="mapname"><b>${esc(name)}</b></p>` : ""}${s.spots_note ? `<p class="lab">${esc(s.spots_note)}</p>` : ""}</div>`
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
  const top = sp.teams[0]?.spots[0];
  // The picture first, then what to read about it.
  patch("lv-spots-top", `<div class="head"><h2 class="h">Map</h2><a class="ext" data-external href="${esc(sp.url)}" target="_blank" rel="noopener">Open on ThunderSpots <span aria-hidden="true">↗</span></a></div>
    <div class="in"><p class="mapname"><b>${esc(sp.name)}</b> ${esc(sp.mode)}${sp.side_label ? ` · you spawn ${esc(sp.side_label)}` : ""}</p></div>`);
  patch("lv-spots-below", `${sp.teams.length
    ? `${known ? "" : `<p class="dim">Your spawn isn't recognised yet, so both sides are shown.</p>`}<div class="tops">${sp.teams.map(team).join("")}</div>`
    : `<p class="dim">No spots for this map yet; open it on ThunderSpots.</p>`}
    <p class="credit">Squares where players score most in their first life.${top && top.gain_pct > 0 ? ` +${top.gain_pct}% means ${top.gain_pct}% more points than the average player on that side.` : ""} From ${sp.replays ? `${sp.replays} replays collected by` : ""} ThunderSpots (Narzgel WT).</p>`);
}

function renderLive() {
  const s = snap;
  if (!s) { app.innerHTML = loading(); liveBuilt = false; return; }
  if (!liveBuilt || !document.getElementById("lv-verdict")) buildLive();
  patch("lv-notice", s.player_name_set ? "" : `<div class="notice"><p>Set your in-game nickname so the kill feed knows which kills are yours and which team is which.</p><button class="btn primary" data-goto="settings">Open Settings</button></div>`);
  const v = viewOf(s);
  renderVerdict(s, v);
  renderMine(s, v);
  renderAlerts(s);
  renderNow(s, v);
  renderFlight(s);
  renderThreats(v);
  renderTower(v);
  renderMet(v);
  renderSide(s, v);
}

// ------------------------------------------------------------------ stats
/** Rows after the first `n` start hidden, with this button after the table or list. */
const moreRows = (n: number, all: number) => all > n ? `<p class="session"><button type="button" class="btn" data-rows>Show all ${all}</button></p>` : "";
app.addEventListener("click", (e) => {
  const b = (e.target as HTMLElement).closest<HTMLElement>("[data-rows]");
  if (!b) return;
  b.closest(".part, .plate")!.querySelectorAll<HTMLElement>("tr[hidden], li[hidden]").forEach((row) => { row.hidden = false; });
  b.parentElement!.remove();
});

/** The nation open in Stats; the most played one until you pick. */
let nation = "", nations: Nations | null = null;
const renderNations = () => patch("st-nations", nations ? nationsHtml(nations, nation, moreRows) : `<div class="head"><h2 class="h">Nations</h2></div><p class="empty">Couldn't load your nations. Open Stats again to retry.</p>`);
app.addEventListener("click", (e) => {
  const b = (e.target as HTMLElement).closest<HTMLElement>("[data-nation]");
  if (!b) return;
  nation = b.dataset.nation!;
  renderNations();
  document.querySelector<HTMLElement>(`[data-nation="${nation}"]`)?.focus({ preventScroll: true });
});
// No internet, or a vehicle the wiki has no picture of: the words are enough.
app.addEventListener("error", (e) => {
  const img = e.target as HTMLElement;
  if (img.dataset?.flag) img.outerHTML = flag(img.dataset.flag);
  else if (img.matches?.(".slot img")) img.style.visibility = "hidden";
}, true);

async function renderStats() {
  app.innerHTML = loading();
  type K = { name: string; count: number; vehicle: string | null };
  let s: {
    matches: number; total_minutes: number; kills: number; deaths: number;
    per_vehicle: { vehicle: string; matches: number; kills: number; deaths: number; kd: number }[];
    top_killers: K[]; top_killer_vehicles: K[]; victims_vehicles: K[];
    by_br: { army: string; br: number; played: number; kills: number; deaths: number; won: number; lost: number; battles: number; uptiered: number; full: number }[];
  };
  let ms: MatchRow[] = [];
  try {
    [s, ms, nations] = await Promise.all([api<typeof s>("/api/stats"), api<MatchRow[]>(ALL_BATTLES).catch(() => []), api<Nations>("/api/nations").catch(() => null)]);
  } catch (e) { app.innerHTML = failed("your stats", e); return; }
  if (tab !== "stats") return;
  // Totals count finished battles.
  ms = ms.filter((m) => !liveMatch(m.id));
  const junk = (n: string) => /dummy|^\w+_\w+$/i.test(n);
  const ranked = (title: string, rows: K[], withVehicle = false) => {
    const r2 = rows.filter((r) => !junk(r.name));
    return `<section class="plate">
    <div class="head"><h2 class="h">${title}</h2></div>
    ${r2.length
      ? `<table class="ranked"><tbody>${r2.slice(0, 10).map((r, i) => `<tr><td class="num pos">${i + 1}</td><td class="veh">${vname(r.name)}${withVehicle && r.vehicle ? ` <span class="muted">${vname(r.vehicle)}</span>` : ""}</td><td class="fig num">${r.count}</td></tr>`).join("")}</tbody></table>`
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
  const perVeh = new Map<string, { b: number; up: number; won: number; ended: number }>();
  ms.forEach((m, i) => {
    for (const v of new Set((m.vehicles || "").split(",").map(clean))) {
      if (!v) continue;
      const e = perVeh.get(v) ?? { b: 0, up: 0, won: 0, ended: 0 };
      if (states[i] !== "wait") e.b++;
      if (states[i] === "part" || states[i] === "up" || states[i] === "full") e.up++;
      if (m.result) e.ended++;
      if (m.result === "won") e.won++;
      perVeh.set(v, e);
    }
  });
  const ended = ms.filter((m) => m.result), won = ended.filter((m) => m.result === "won").length;
  const vehicles = s.per_vehicle.filter((v) => v.matches > 0 && !junk(v.vehicle));
  caption(`${s.matches} battle${s.matches === 1 ? "" : "s"} on record`);
  app.innerHTML = `<div class="stack">
    <section class="plate nation" id="st-nations"></section>
    <div class="cols two">
      <section class="plate"><div class="head"><h2 class="h">Career</h2></div><div class="in"><div class="figs big three">
        ${cell("Battles", String(s.matches))}
        ${cell("Hours", (s.total_minutes / 60).toFixed(1))}
        ${cell("K/D", kd(s.kills, s.deaths))}
      </div><p class="session">${s.kills} kills, ${s.deaths} deaths. ${ended.length ? `Won ${won} of the ${plural(ended.length, "battle")} with a result (${Math.round((won / ended.length) * 100)}%). The others are yours to mark.` : "Your win rate shows here once a battle has a result."}</p></div></section>
      <section class="plate"><div class="head"><h2 class="h">Matchmaking</h2></div>
        ${called
          ? `<div class="in"><div class="figs big three">${cell("Uptiered", pct(upAll), "%")}${cell("Full uptier", pct(n("full")), "%", n("full") ? "bad" : "")}${cell("Not uptiered", pct(n("down")), "%", n("down") ? "good" : "")}</div>
             <p class="session">Out of ${called} battle${called === 1 ? "" : "s"} with a verdict${states.length > called ? ` (${states.length - called} had too little proof)` : ""}.</p></div>`
          : `<p class="empty"><b>No verdicts yet.</b> Each battle's verdict is saved when it ends; the rates show here.</p>`}
      </section>
    </div>
    <section class="plate scrollx"><div class="head"><h2 class="h">By battle rating</h2></div>
      ${s.by_br.length
        ? `<table><thead><tr><th>BR</th><th></th><th class="num">Battles</th><th class="num">K/D</th>${ended.length ? `<th class="num">Won</th>` : ""}<th class="num">Uptiered</th><th class="num">Full uptier</th></tr></thead>
          <tbody>${s.by_br.map((b) => {
            // Under 20 battles luck decides more than the BR does, so those figures stay quiet.
            const quiet = (n: number) => (n < 20 ? " muted" : "");
            const rate = (k: number) => `<td class="fig num${quiet(b.battles)}">${b.battles ? `${Math.round((k / b.battles) * 100)}%<small class="muted"> of ${b.battles}</small>` : "—"}</td>`;
            return `<tr><td class="fig">${br(b.br)}</td><td class="muted">${b.army === "tank" ? "Tanks" : b.army === "air" ? "Planes" : "Ships"}</td><td class="fig num">${b.played}</td><td class="fig num${quiet(b.played)}">${kd(b.kills, b.deaths)}</td>${ended.length ? `<td class="fig num">${b.won + b.lost ? `${b.won}<small class="muted"> of ${b.won + b.lost}</small>` : "—"}</td>` : ""}${rate(b.uptiered)}${rate(b.full)}</tr>`;
          }).join("")}</tbody></table>
          <p class="session">By the highest BR you spawned in each battle. Something higher left unused in your lineup counts for the matchmaker but doesn't show here. Grey means under 20 battles: too few to compare.</p>`
        : `<p class="empty"><b>No battles yet.</b> Play with the companion running to see at which BR you do best and which gets uptiered most.</p>`}
    </section>
    <section class="plate scrollx"><div class="head"><h2 class="h">By vehicle</h2><span class="count">${vehicles.length || ""}</span></div>
      ${vehicles.length
        ? `<table><thead><tr><th>Vehicle</th><th class="num">Battles</th><th class="num">Kills</th><th class="num">Deaths</th><th class="num">K/D</th>${ended.length ? `<th class="num">Won</th>` : ""}<th class="num">Uptiered</th></tr></thead>
          <tbody>${vehicles.map((v, i) => {
            const u = perVeh.get(clean(v.vehicle));
            return `<tr${i < 12 ? "" : " hidden"}><td class="veh">${vname(v.vehicle)}</td><td class="fig num">${v.matches}</td><td class="fig num">${v.kills}</td><td class="fig num">${v.deaths}</td><td class="fig num">${kd(v.kills, v.deaths)}</td>${ended.length ? `<td class="fig num">${u?.ended ? `${u.won}<small class="muted"> of ${u.ended}</small>` : "—"}</td>` : ""}<td class="fig num">${u?.b ? `${Math.round((u.up / u.b) * 100)}%<small class="muted"> of ${u.b}</small>` : "—"}</td></tr>`;
          }).join("")}</tbody></table>
          ${moreRows(12, vehicles.length)}`
        : `<p class="empty"><b>No battles recorded yet.</b> Play one with the companion running and your vehicles show up here.</p>`}
    </section>
    <section class="plate heat" id="st-maps"><div class="head"><h2 class="h">Your maps</h2></div><p class="empty">Loading…</p></section>
    <div class="cols">
      ${ranked("Who kills you most", s.top_killers, true)}
      ${ranked("Vehicles that kill you most", s.top_killer_vehicles)}
      ${ranked("Vehicles you destroy most", s.victims_vehicles)}
    </div>
  </div>`;
  renderNations();
  const wanted = mapToName;
  mapToName = null;
  await renderMapsPlate(wanted ?? undefined);
  if (wanted && tab === "stats") {
    document.getElementById("st-maps")?.scrollIntoView();
    document.getElementById("st-name")?.focus({ preventScroll: true });
  }
}
/** A map to open in Stats, from the "Name this map" button of a battle. */
let mapToName: string | null = null;
document.addEventListener("click", (e) => {
  const b = (e.target as HTMLElement).closest<HTMLElement>("[data-name-map]");
  if (!b) return;
  mapToName = b.dataset.nameMap!;
  pendingMatch = null;
  setTab("stats");
});

// Your maps: where you drive, score and die on each map, from your own battles.
async function renderMapsPlate(first?: string) {
  let el = document.getElementById("st-maps");
  if (!el) return;
  let maps: MapSummary[];
  try { maps = await api<MapSummary[]>("/api/maps"); } catch { maps = []; }
  if (tab !== "stats" || !document.getElementById("st-maps")) return;
  const head = `<div class="head"><h2 class="h">Your maps</h2><span class="count">${maps.length || ""}</span></div>`;
  if (!maps.length) {
    el.innerHTML = `${head}<p class="empty"><b>No maps yet.</b> Battles you play from now on are placed on their map: where you drove, where you scored and where you died.</p>`;
    return;
  }
  const won = maps.some((m) => m.won + m.lost);
  const km = (m: MapSummary) => `${Math.round((m.frame.grid_size?.[0] ?? m.frame.map_max[0] - m.frame.map_min[0]) / 100) / 10} km`;
  const title = (m: MapSummary) => m.name ? esc(m.name) : `Map ${m.number}`;
  // Flying in a ground battle has a map of its own, many times wider, with the same name.
  const wide = (m: MapSummary) => m.frame.map_max[0] - m.frame.map_min[0];
  const which = (m: MapSummary) => {
    const same = maps.filter((x) => m.name && x.name === m.name).map(wide);
    return Math.max(...same) > 2 * Math.min(...same) ? (wide(m) > 2 * Math.min(...same) ? "in the air, " : "on the ground, ") : "";
  };
  // A fresh element: the listeners of the last list go with it.
  const old = el;
  el = old.cloneNode(false) as HTMLElement;
  old.replaceWith(el);
  const box = el;
  box.innerHTML = `${head}
    <div class="heatgrid">
      <div><table class="maplist"><thead><tr><th>Map</th><th class="num">Battles</th>${won ? `<th class="num">Won</th>` : ""}<th class="num">Hours</th></tr></thead><tbody>
        ${maps.map((m, i) => `<tr data-key="${m.key}"${i < 16 || m.key === first ? "" : " hidden"}><td><button class="rowlink" data-map="${m.key}" aria-controls="st-heat">${title(m)}</button> <span class="muted">${which(m)}${km(m)}${m.name ? "" : `<span class="when"> · last ${esc(new Date(m.last_seen).toLocaleDateString())}</span>`}</span></td><td class="fig num">${m.battles}</td>${won ? `<td class="fig num">${m.won + m.lost ? `${m.won} of ${m.won + m.lost}` : "—"}</td>` : ""}<td class="fig num">${(m.minutes / 60).toFixed(1)}</td></tr>`).join("")}
      </tbody></table>${moreRows(16, maps.length)}</div>
      <div class="heatview">
        <canvas id="st-heat" role="img" aria-label="Heatmap"></canvas>
        <p class="legend"><span class="li"><span class="k you"></span>Where you went, brighter is longer</span><span class="li"><span class="k kill"></span>Your kills</span><span class="li"><span class="k death"></span>Where you died</span></p>
        <p class="session" id="st-heat-sum" aria-live="polite"></p>
        ${info?.is_local ? `<form class="mapnote" id="st-note" autocomplete="off">
          <label for="st-name">Name</label><input id="st-name" maxlength="60" spellcheck="false">
          <label for="st-text">Note to yourself</label><textarea id="st-text" maxlength="2000" rows="3" placeholder="Shown under the map in your next battle here"></textarea>
          <button class="btn" type="submit">Save</button>
        </form>` : ""}
      </div>
    </div>`;
  let open: MapSummary | null = null;
  const show = async (key: string) => {
    box.querySelectorAll("tr[data-key]").forEach((r) => r.classList.toggle("on", (r as HTMLElement).dataset.key === key));
    let h: Heat;
    try { h = await api<Heat>(`/api/maps/${key}`); } catch (e) { document.getElementById("st-heat-sum")!.textContent = `Couldn't load this map: ${(e as Error).message}`; return; }
    const cv = document.getElementById("st-heat") as HTMLCanvasElement | null;
    if (!cv) return;
    const heatMap = new TacMap(cv, {
      compact: true, lockFit: true, emptyText: () => "",
      imageUrl: () => mapPicture(key),
      overlay: (ctx, P, S) => drawHeat(h, ctx, P, S),
    });
    const fake = { connected: true, spots: null, map: { ...h.map.frame, generation: parseInt(key.slice(-6), 16), objects: [] } } as unknown as Snapshot;
    heatMap.update(fake);
    const i = maps.findIndex((m) => m.key === key);
    const name = maps[i] ? title(maps[i]).replace(/&amp;/g, "&") : "this map";
    open = h.map;
    const [nameIn, noteIn] = ["st-name", "st-text"].map((id) => document.getElementById(id) as HTMLInputElement | null);
    if (nameIn) { nameIn.value = h.map.name ?? ""; nameIn.placeholder = `Map ${h.map.number}`; }
    if (noteIn) noteIn.value = h.map.note;
    const list = (word: string, q: Heat["best"]) => (q.length ? ` ${word} ${q.map((x) => `${x.sq} (${x.count})`).join(", ")}.` : "");
    const sum = `${h.map.battles} battle${h.map.battles === 1 ? "" : "s"} on ${name}: ${h.kills.length} kill${h.kills.length === 1 ? "" : "s"} and ${h.deaths.length} death${h.deaths.length === 1 ? "" : "s"} placed on the map.${list("You die most in", h.worst)}${list("You score most in", h.best)}`;
    document.getElementById("st-heat-sum")!.textContent = sum + (h.map.has_image ? "" : " The map picture is saved in your next battle on it.");
    cv.setAttribute("aria-label", `Heatmap of ${name}. ${sum}`);
  };
  box.addEventListener("click", (e) => {
    const b = (e.target as HTMLElement).closest<HTMLElement>("[data-map]");
    if (!b) return;
    show(b.dataset.map!);
    // Where the list sits under its map, bring the map back in sight.
    document.getElementById("st-heat")!.scrollIntoView({ block: "nearest" });
  });
  document.getElementById("st-note")?.addEventListener("submit", async (e) => {
    e.preventDefault();
    if (!open) return;
    const name = (document.getElementById("st-name") as HTMLInputElement).value.trim();
    const note = (document.getElementById("st-text") as HTMLTextAreaElement).value.trim();
    // The name that was already there stays the site's, not yours.
    const renamed = name !== (open.name ?? "");
    try {
      await api(`/api/maps/${open.key}/describe`, { method: "POST", body: JSON.stringify({ note, ...(renamed ? { name } : {}) }) });
      toast("Saved.");
      if (renamed) await renderMapsPlate(open.key); else open.note = note;
    } catch (err) { toast(`Couldn't save it (${(err as Error).message}). Check that WT Companion is still running, then try again.`, 6000); }
  });
  show(maps.some((m) => m.key === first) ? first! : maps[0].key);
}

// ------------------------------------------------------------------ matches
type MatchRow = {
  id: number; started_at: string; duration_s: number | null; army: string | null; vehicles: string; kills: number; deaths: number;
  tier_label: string | null; result: Result; result_from: ResultFrom; medals: number; map: string | null; map_name: string | null;
};
const ALL_BATTLES = "/api/matches?limit=5000";
/** Battles listed before "Show all". */
const FIRST_ROWS = 100;
let battles: MatchRow[] = [];
const shown = { army: "all", res: "any", q: "", all: false };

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
/** Two lengths of the same words: a phone has room for the short one. */
const fits = (long: string, short: string) => `<span class="long">${esc(long)}</span><span class="short">${esc(short)}</span>`;
const chipOf = (m: MatchRow) => liveMatch(m.id)
  ? `<span class="chip" data-state="wait">${fits("In progress", "now")}</span>`
  : `<span class="chip" data-state="${tierStateOfLabel(m.tier_label)}" title="${esc(m.tier_label ?? "")}">${fits(tierChip(m.tier_label), tierWord(m.tier_label))}</span>`;
/** The result, or the two buttons to mark it. */
const resCell = (m: MatchRow) => `<td class="res">${info?.is_local && !liveMatch(m.id)
  ? resultButtons(m.id, m.result, ["W", "L"], "wl", `battle of ${when(m.started_at)}`)
  : m.result === "won" ? `<span class="good">Won</span>` : m.result === "lost" ? `<span class="bad">Lost</span>` : "—"}</td>`;

/** Where the list was scrolled to when a battle was opened from it. */
let listTop = 0;

async function renderMatches() {
  if (pendingMatch) { showMatch(pendingMatch); return; }
  openBattle?.abort();
  document.getElementById("title")!.textContent = TITLES.matches;
  app.innerHTML = loading();
  try { battles = await api<MatchRow[]>(ALL_BATTLES); } catch (e) { app.innerHTML = failed("your battles", e); return; }
  if (tab !== "matches" || pendingMatch) return;
  if (!battles.length) {
    caption("");
    app.innerHTML = `<div class="stack"><section class="plate"><div class="head"><h2 class="h">Battles</h2></div>
      <p class="empty"><b>No battles recorded yet.</b> Every battle you play with the companion running is saved here with its track, speed and kill feed.</p></section></div>`;
    return;
  }
  app.innerHTML = `<div class="stack">
    <section class="plate"><div class="head"><h2 class="h">Battles</h2><span class="count" id="mt-n"></span>
      <div class="seg" id="mt-army" role="group" aria-label="Filter by type"><button type="button" data-a="all">All</button><button type="button" data-a="tank">Tanks</button><button type="button" data-a="air">Planes</button></div>
      <div class="seg" id="mt-res" role="group" aria-label="Filter by result"><button type="button" data-r="any">Any result</button><button type="button" data-r="won">Won</button><button type="button" data-r="lost">Lost</button><button type="button" data-r="none">No result</button></div>
      <input id="mt-q" type="search" placeholder="Vehicle or map" aria-label="Find battles by vehicle or map" autocomplete="off" spellcheck="false" value="${esc(shown.q)}"></div>
    <div id="mt-list" class="wide"></div>
    </section></div>`;
  listBattles();
  document.getElementById("mt-army")!.addEventListener("click", (e) => {
    const b = (e.target as HTMLElement).closest<HTMLElement>("[data-a]");
    if (b) { shown.army = b.dataset.a!; listBattles(); }
  });
  document.getElementById("mt-res")!.addEventListener("click", (e) => {
    const b = (e.target as HTMLElement).closest<HTMLElement>("[data-r]");
    if (b) { shown.res = b.dataset.r!; listBattles(); }
  });
  document.getElementById("mt-q")!.addEventListener("input", (e) => { shown.q = (e.target as HTMLInputElement).value; listBattles(); });
  // The time is a real link (keyboard and screen readers); the rest of the row
  // is a bigger mouse target for the same link.
  document.getElementById("mt-list")!.addEventListener("click", (e) => {
    const t = e.target as HTMLElement;
    if (t.closest("[data-all]")) { shown.all = true; listBattles(); return; }
    // Marking a result stays in the list, also when a click lands beside a button.
    if (t.closest("td.res")) return;
    const tr = t.closest<HTMLElement>("tr.click");
    if (!tr) return;
    listTop = window.scrollY;
    if (!t.closest("a")) location.hash = `matches/${tr.dataset.id}`;
  });
  if (listTop) { window.scrollTo(0, listTop); listTop = 0; }
}

function listBattles() {
  document.querySelectorAll<HTMLElement>("#mt-army button, #mt-res button").forEach((b) => {
    const on = b.dataset.a ? b.dataset.a === shown.army : b.dataset.r === shown.res;
    b.classList.toggle("on", on);
    b.setAttribute("aria-pressed", String(on));
  });
  const words = shown.q.toLowerCase().split(/\s+/).filter(Boolean);
  const hits = battles.filter((m) => {
    if (shown.army !== "all" && m.army !== shown.army) return false;
    if (shown.res !== "any" && (liveMatch(m.id) || (m.result ?? "none") !== shown.res)) return false;
    const hay = `${clean(m.vehicles)} ${m.map_name ?? ""}`.toLowerCase();
    return words.every((w) => hay.includes(w));
  });
  const rows = shown.all ? hits : hits.slice(0, FIRST_ROWS);
  const k = hits.reduce((n, m) => n + m.kills, 0), d = hits.reduce((n, m) => n + m.deaths, 0);
  caption(`${plural(battles.length, "battle")} on record, newest first`);
  document.getElementById("mt-n")!.textContent = hits.length === battles.length ? "" : `${hits.length} · K/D ${kd(k, d)}`;
  const days = rows.map((m) => dayOf(m.started_at));
  const dayRow = (i: number) => i > 0 && days[i - 1] === days[i] ? ""
    : `<tr class="grp"><td colspan="9"><span class="g">${days[i]} <em>${days.filter((x) => x === days[i]).length}</em></span></td></tr>`;
  document.getElementById("mt-list")!.innerHTML = rows.length
    ? `<table class="battles"><thead><tr><th>Time</th><th>Vehicles</th><th class="map">Map</th><th class="num">K</th><th class="num">D</th><th class="num md">Medals</th><th class="num len">Length</th><th class="res">Result</th><th class="mm">${fits("Matchmaking", "BR gap")}</th></tr></thead>
        <tbody>${rows.map((m, i) => `${dayRow(i)}<tr class="click" data-id="${m.id}">
          <td class="time"><a class="rowlink" href="#matches/${m.id}" aria-label="Battle of ${when(m.started_at)}">${clock(m.started_at)}</a></td>
          <td class="veh" title="${esc(clean(m.vehicles))}"><span class="tr-name">${m.vehicles ? vname(m.vehicles) : "—"}</span></td>
          <td class="map">${m.map_name ? esc(m.map_name) : "—"}</td><td class="fig num">${m.kills}</td><td class="fig num">${m.deaths}</td><td class="fig num md">${m.medals || "—"}</td>
          <td class="fig num len">${m.duration_s ? mmss(m.duration_s) : liveMatch(m.id) ? "now" : "—"}</td>
          ${resCell(m)}<td>${chipOf(m)}</td></tr>`).join("")}</tbody></table>
        ${rows.length < hits.length ? `<p class="session"><button type="button" class="btn" data-all>Show all ${hits.length}</button></p>` : ""}`
    : `<p class="empty"><b>No battle matches.</b> Try another vehicle or map name, All, or Any result.</p>`;
}

/** Ends the listeners of the battle that was open before. */
let openBattle: AbortController | null = null;

async function showMatch(id: number) {
  type S = { t: number; x: number | null; y: number | null; alt: number | null; tas: number | null; energy: number | null; throttle: number | null; map: string | null };
  type E = { t: number; action: string; actor: string; actor_vehicle: string; target: string | null; target_vehicle: string | null; raw: string; by_me: boolean; on_me: boolean };
  openBattle?.abort();
  const gone = openBattle = new AbortController();
  const el = app;
  document.getElementById("title")!.textContent = "Battle";
  caption("");
  el.innerHTML = loading();
  let d: { match: MatchRow; samples: S[]; events: E[]; maps: Record<string, MapFrame> }, f: Finished;
  try {
    [d, f, battles] = await Promise.all([api<typeof d>(`/api/matches/${id}`), api<Finished>(`/api/matches/${id}/notes`), api<MatchRow[]>(ALL_BATTLES)]);
  } catch (e) {
    if (gone.signal.aborted || tab !== "matches") return;
    el.innerHTML = `<p class="crumbs"><a class="btn" href="#matches">All battles</a></p>${String(e).includes("404") ? `<div class="notice"><p>This battle isn't in your history any more.</p></div>` : failed("this battle", e)}`;
    return;
  }
  if (gone.signal.aborted || tab !== "matches") return;
  finished.set(id, f);
  const air = d.match.army === "air";
  const m = d.match;
  const feed = d.events.filter((e) => e.action !== "achievement");
  const track = d.samples.some((s) => s.x != null);
  // The same counting as everywhere: players only, and a crash is a death.
  const isKill = (e: E) => (e.action === "destroyed" || e.action === "shot_down") && e.by_me && !e.on_me && !!e.target_vehicle;
  const isDeath = (e: E) => ((e.action === "destroyed" || e.action === "shot_down") && e.on_me) || ((e.action === "crashed" || e.action === "wrecked") && e.by_me);
  const at = battles.findIndex((x) => x.id === id);
  const step = (i: number, word: string) => battles[i] ? `<a class="btn" href="#matches/${battles[i].id}">${word}</a>` : `<span class="btn" aria-disabled="true">${word}</span>`;
  caption([when(m.started_at), clean(m.vehicles), f.map_name].filter(Boolean).join(" · "));
  el.innerHTML = `<nav class="crumbs" aria-label="Battles"><a class="btn" href="#matches">All battles</a><span class="grow"></span>${step(at + 1, "Older")}${step(at - 1, "Newer")}</nav>
  <div class="stack">
    <section class="plate"><div class="head"><h2 class="h">How it went</h2>${chipOf(m)}</div>
      <div class="in"><div class="figs big three">${cell("Kills", String(m.kills))}${cell("Deaths", String(m.deaths))}${cell("Length", m.duration_s ? mmss(m.duration_s) : "—")}</div>
      ${notesHtml(f.notes)}
      ${f.medals.length ? `<p class="killed"><span class="lab">Medals</span> ${f.medals.map((x) => `${vname(x.name)}${x.count > 1 ? ` <span class="muted">×${x.count}</span>` : ""}`).join(", ")}</p>` : ""}
      ${m.tier_label ? `<p class="killed"><span class="lab">Verdict</span> ${esc(clean(m.tier_label))}</p>` : ""}
      <div id="mt-result">${liveMatch(id) ? "" : resultHtml(id, f)}</div></div>
    </section>
    <section class="plate"><div class="head"><h2 class="h">${track ? "Replay" : "Kill feed"}</h2>${info?.is_local && m.map && /^Map \d+$/.test(f.map_name ?? "") ? `<button type="button" class="btn small" data-name-map="${m.map}">Name this map</button>` : ""}</div><div class="in">
      ${track ? "" : `<p class="dim">No positions were recorded in this battle, so there is no replay.</p>`}
      <div class="${track ? "detail" : ""}">
      ${track ? `<div class="replay" id="replay"></div>` : ""}
      <ul class="feed" id="mt-feed" tabindex="0" aria-label="Kill feed of this battle">${feed.map((e) => `<li class="${e.by_me ? "by-me" : e.on_me ? "on-me" : minorLine(e.raw) ? "minor" : ""}" data-t="${e.t}">${track ? `<button type="button" class="t" data-seek="${e.t}" title="Go to this moment">${mmss(e.t)}</button>` : `<span class="t">${mmss(e.t)}</span>`}${gameText(e.raw)}</li>`).join("") || `<li class="muted">No kill-feed events in this battle.</li>`}</ul>
      </div></div>
    </section>
    <section class="plate"><div class="head"><h2 class="h">${air ? "Height, speed and energy" : "Speed"}</h2></div>
      <div class="chartbox"><canvas class="chart" id="ch" role="img" aria-label="${air ? "Altitude, speed and energy" : "Speed"} over the battle, with your kills and deaths marked"></canvas><i class="playhead" id="ph" hidden></i></div>
    </section>
    ${info?.is_local && !liveMatch(id) ? `<p class="crumbs end"><button class="btn danger" id="del">Delete battle</button></p>` : ""}
  </div>`;

  const markers = d.events.filter((e) => isKill(e) || isDeath(e)).map((e) => ({
    x: e.t,
    color: isKill(e) ? C.yellow : C.red,
    label: isKill(e) ? `Kill: ${clean(e.target_vehicle)}` : e.on_me ? `Killed by ${clean(e.actor_vehicle)}` : "Crashed",
  }));
  const chart = document.getElementById("ch") as HTMLCanvasElement, head = document.getElementById("ph")!;
  let scale: ReturnType<typeof lineChart> = null;
  const drawChart = () => {
    scale = lineChart(chart, d.samples.map((s) => s.t), air
      ? [
          { name: "Altitude", color: C.blue, values: d.samples.map((s) => s.alt), unit: "m" },
          { name: "Speed", color: C.fg, values: d.samples.map((s) => s.tas), unit: "km/h" },
          { name: "Energy", color: C.green, values: d.samples.map((s) => s.energy), unit: "m" },
        ]
      : [{ name: "Speed", color: C.fg, values: d.samples.map((s) => s.tas), unit: "km/h" }], markers);
  };
  drawChart();

  if (track) {
    const list = document.getElementById("mt-feed")!;
    const lines = [...list.querySelectorAll<HTMLElement>("li[data-t]")];
    let reached = -1;
    const replay = new Replay(document.getElementById("replay")!, d.samples, d.events.filter((e) => isKill(e) || isDeath(e)).map((e) => ({ t: e.t, kill: isKill(e) })),
      m.duration_s ?? 0, d.maps, m.map, (t, whole) => {
        head.hidden = whole || !scale;
        if (scale) head.style.translate = `${scale.px(t)}px 0`;
        // What hasn't happened yet is dimmed, and the feed follows the clock.
        const n = whole ? lines.length : lines.filter((l) => Number(l.dataset.t) <= t).length;
        if (n === reached) return;
        lines.forEach((l, i) => l.classList.toggle("later", i >= n));
        if (!whole && reached >= 0) list.scrollTop = Math.max(0, (lines[n - 1]?.offsetTop ?? 0) - list.clientHeight / 2);
        reached = n;
      });
    list.addEventListener("click", (e) => {
      const b = (e.target as HTMLElement).closest<HTMLElement>("[data-seek]");
      if (b) { replay.stop(); replay.seek(Number(b.dataset.seek)); }
    });
    chart.addEventListener("click", (e) => { if (scale) { replay.stop(); replay.seek(scale.at(e.offsetX)); } });
    chart.classList.add("seekable");
    window.addEventListener("resize", () => { drawChart(); replay.redraw(); replay.seek(replay.t); }, { signal: gone.signal });
  } else window.addEventListener("resize", drawChart, { signal: gone.signal });

  document.getElementById("del")?.addEventListener("click", async () => {
    if (!confirm("Delete this battle from your history? This can't be undone.")) return;
    try {
      await api(`/api/matches/${id}/delete`, { method: "POST" });
      toast("Battle deleted.");
      location.hash = "matches";
    } catch (e) { toast(`Couldn't delete it (${(e as Error).message}). Check that WT Companion is still running, then try again.`, 6000); }
  });
}

// ------------------------------------------------------------------ progress
async function renderProgress() {
  app.innerHTML = loading();
  let p: Progress, rows: MatchRow[];
  try { [p, rows] = await Promise.all([api<Progress>("/api/progress"), api<MatchRow[]>(ALL_BATTLES)]); } catch (e) { app.innerHTML = failed("your progress", e); return; }
  if (tab !== "progress") return;
  caption("From your own recorded battles");
  app.innerHTML = progressHtml(p, rows.filter((m) => !liveMatch(m.id)));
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
    field("lineup_br_override", "Lineup BR override", "number", "Leave empty: the companion works it out from what you spawn and your last lineup, and in a battle you can correct it with a click under the verdict. A number here is used in every battle.", [], { min: 1, max: 15, step: 0.1 }),
  ]],
  ["Overlay", [
    field("overlay.show_tier", "Matchmaking verdict", "check"),
    field("overlay.show_alerts", "Alerts", "check"),
    field("overlay.show_tank", "Tank damage and repairs", "check", "Only while something is wrong: parts out, repair time, lost crew, ready ammo running low."),
    field("overlay.show_flight", "Energy, turn and WEP", "check"),
    field("overlay.show_fuel", "Fuel and time to base", "check"),
    field("overlay.show_lineup", "Enemy lineup", "check", "The strongest enemies seen, beside the column so they stay off the game's chat."),
    field("overlay.show_chat", "Translated chat", "check"),
    field("overlay.show_spots", "Best spots (first 90 seconds)", "check"),
    field("overlay.anchor", "Screen edge", "select", "The widgets stack in one column on this edge, with the enemy lineup beside it. Ctrl+Shift+O hides or shows the overlay; to place a widget anywhere, choose Move overlay widgets in the tray menu.", [["left", "Left"], ["right", "Right"]]),
    field("overlay.top_pct_ground", "Column height in tanks and ships (% from top)", "number", "Where the column starts. On the left edge 6 keeps it above the active order and the chat; on the right edge try 50, below the hit camera.", [], { min: 0, max: 85, step: 1 }),
    field("overlay.top_pct_air", "Column height in aircraft (% from top)", "number", "Used whenever you fly, also in ground battles. 60 keeps it below the flight instruments and the active order.", [], { min: 0, max: 85, step: 1 }),
    field("overlay.scale", "Scale", "number", "1 is normal size; 1.25 makes every widget a quarter bigger.", [], { min: 0.5, max: 2, step: 0.05 }),
    field("overlay.opacity", "Background opacity", "number", "0.6 to 1. Lower lets more of the game show through; below 0.6 text gets hard to read over bright sky.", [], { min: 0.6, max: 1, step: 0.05 }),
  ]],
  ["Voice", [
    field("voice.enabled", "Say it out loud", "check", "The overlay reads new information to you with a Windows voice, so you can keep your eyes on the sight. It speaks English and works while the overlay is on."),
    field("voice.verdict", "The verdict, when it changes", "check"),
    field("voice.alerts", "Alerts", "check"),
    field("voice.volume", "Volume", "number", "0 to 1. Save to use it in battle.", [], { min: 0, max: 1, step: 0.1 }),
  ]],
  ["App", [
    field("open_dashboard_on_start", "Open the dashboard when the app starts", "check", "Off: the app starts in the tray. Click the tray icon to open the dashboard."),
    field("start_with_windows", "Start with Windows", "check", "Starts in the tray when you sign in to Windows."),
    field("auto_update", "Update by itself", "check", "Installs a new version when you open the app or close the game, never during a battle. Off: the app only tells you, with a button to install it."),
    field("thunderspots", "Map tips from ThunderSpots", "check", "In Ground RB, recognises the map and shows the best spot for your spawn from thunderspots.com (a fan project by Narzgel WT). Downloads that site's small map data; nothing about you is sent."),
    field("prints", "In-game pictures from WarDevOps", "check", "In Ground RB, shows what good positions look like on the maps WarDevOps has pictures for. They load from wardevops.github.io (about 1.5 MB each, only the ones on screen); nothing about you is sent."),
    field("vehicle_pictures", "Vehicle pictures from the War Thunder Wiki", "check", "In Stats, shows the game's nation flags and a picture of each vehicle you drove. They load from warthunder.com's wiki (about 0.1 MB each, only the ones on screen); only the vehicle's name is sent."),
    field("replay_results", "Results and lineups from the game's replays", "check", "When a battle ends, reads from the replay the game saved who won, which lineup you took and the battle's highest BR. Who won is only there if you stayed to the end. It never changes the files, or a result you marked."),
    field("server_results", "Who won the battles you leave early", "check", "The replay on this PC stops when you leave. Once the battle is over, asks the game's own server who won (wt-game-replays.warthunder.com, a few MB per battle, never while you are in one). Only the battle's number is sent. Needs the switch above."),
  ]],
  ["Alerts", [
    field("alerts.water_temp_warn_c", "Water temp limit (°C)", "number", "Piston engines. The game's own warnings set it per aircraft; this is the start.", [], { min: 50, max: 150, step: 1 }),
    field("alerts.oil_temp_warn_c", "Oil temp limit (°C)", "number", "Piston engines only: jets and helicopters run their oil hotter than this all the time.", [], { min: 50, max: 150, step: 1 }),
    field("alerts.wep_warn_s", "Default WEP limit (s)", "number", "Piston aircraft without a test-flight measurement. An afterburner has no time limit.", [], { min: 10, max: 1800, step: 5 }),
    field("alerts.fuel_margin", "Fuel safety factor", "number", "Warn when fuel time is less than time to base times this.", [], { min: 1, max: 3, step: 0.1 }),
    field("alerts.enemy_air", "Enemy plane or helicopter, in a tank", "check", "When the kill feed first names one in a ground battle, or one you saw go down is back."),
    field("alerts.tank", "Tank on fire, ready ammo running low", "check"),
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
    field("translator.api_key", "API key", "password", "libretranslate.com and DeepL both need one. DeepL gives it for free."),
    field("translator.target", "Translate into", "text", "Language code, for example en or pt."),
  ], "fold-int"],
  ["Connection", [
    field("replay_dir", "Replay folder", "text", "Leave empty and the companion finds it. Fill it in if the game is somewhere else: its folder, or the Replays folder in it."),
    field("game_url", "Game API URL", "url", "Normally http://127.0.0.1:8111"),
    field("server_port", "Companion port", "number", "Restart the app after changing.", [], { min: 1024, max: 65535, step: 1 }),
    field("lan_access", "Allow phone and tablet on Wi-Fi", "check", "Restart the app after changing. Settings stay editable only on this PC."),
    field("raw_capture", "Raw capture (for bug reports)", "check", "Saves every raw game API response during battles to the captures folder, to replay with wt-mock --replay and turn into tests. Roughly 2 MB per minute of battle."),
  ], "fold-adv"],
];

/** Raw captures add up to gigabytes; this is where you see it and clear them. */
async function renderCaptures() {
  const box = document.getElementById("set-caps");
  if (!box) return;
  let u: { count: number; bytes: number };
  try { u = await api("/api/captures"); } catch { return; }
  const size = u.bytes >= 1e9 ? `${(u.bytes / 1e9).toFixed(1)} GB` : `${Math.round(u.bytes / 1e6)} MB`;
  box.innerHTML = `<div class="fld"><label>Saved captures</label><div><button class="btn danger" type="button" id="capdel" ${u.count ? "" : "disabled"}>Delete captures</button></div>
    <div class="hint">${u.count ? `${plural(u.count, "battle")}, ${size}. Only needed to report a bug. Your battle history, stats and maps are kept apart and stay.` : "None saved."}</div></div>`;
  document.getElementById("capdel")!.addEventListener("click", async (e) => {
    if (!confirm(`Delete ${plural(u.count, "saved capture")} (${size})? Your battle history stays. This can't be undone.`)) return;
    (e.currentTarget as HTMLButtonElement).disabled = true;
    try {
      const r = await api<{ deleted: number }>("/api/captures/delete", { method: "POST" });
      toast(`${plural(r.deleted, "capture")} deleted, ${size} free again.`);
    } catch (err) { toast(`Couldn't delete them all (${(err as Error).message}).`, 6000); }
    renderCaptures();
  });
}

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
        const found = f.path === "replay_dir" ? ` placeholder="${esc(info?.replay_dir ?? "Not found")}"` : "";
        input = `<input id="${id}" name="${f.path}"${hintId} type="${f.type}"${lim}${plain}${found}${req ? " required" : ""} value="${esc(Array.isArray(v) ? v.join(", ") : v ?? "")}">`;
      }
      return `<div class="fld ${f.type === "check" ? "check" : ""}"><label for="${id}">${f.label}${req ? ` <span class="req">Required</span>` : ""}</label><div>${input}</div>${f.hint ? `<div class="hint" id="${id}_h">${esc(f.hint)}</div>` : ""}</div>`;
    }).join("")}</fieldset>`;
  const group = (k?: string) => FIELDS.filter((g) => g[2] === k).map(fieldset).join("");
  app.innerHTML = `<form class="settings" id="f" novalidate>
    ${group(undefined).replace(`<h2 class="h">App</h2></legend>`, `$&<div id="set-ver"></div>`)
      .replace(/(<label for="f_voice_volume">.*?<div>)(.*?)(<\/div>)/s, `$1$2<button class="btn" type="button" id="vtest">Test</button>$3`)}
    <details class="fold"><summary><h2 class="h">Discord, lights and chat translation</h2><span class="dim">Optional extras</span></summary><div class="stack">${group("fold-int")}</div></details>
    <details class="fold"><summary><h2 class="h">Connection and troubleshooting</h2><span class="dim">Only if something doesn't connect</span></summary><div class="stack">${group("fold-adv")}<div id="set-caps"></div></div></details>
    <div class="savebar">
      <button class="btn primary" type="submit">Save settings</button>
      <span class="dirty" id="dirty" hidden>Unsaved changes</span>
      <button class="btn" type="button" id="dtest">Save and send Discord test</button>
      <button class="btn" type="button" id="brref">Update BR data</button>
      <span class="path" title="${esc(info?.data_dir ?? "")}">Data folder ${esc(info?.data_dir ?? "")}</span>
    </div>
  </form>`;
  cache.delete("set-ver");
  renderCaptures();
  document.getElementById("vtest")!.addEventListener("click", () => {
    const v = pickVoice();
    if (!v) { toast("Windows has no voice installed. Add one in Windows Settings, Time & language, Speech.", 8000); return; }
    say("Uptier, plus 0.7", Number((document.getElementById("f_voice_volume") as HTMLInputElement).value || 0.8), true);
    toast(/^en/i.test(v.lang) ? `Voice: ${v.name}` : `Voice: ${v.name}. For clear English, add an English voice in Windows Settings, Time & language, Speech.`, 7000);
  });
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
