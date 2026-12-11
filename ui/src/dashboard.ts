import "./style.css";
import { lineChart, trackChart } from "./chart";
import {
  api, br, esc, gameText, live, mmss, num, tierShort, tierState, tierStateOfLabel,
  type FeedLine, type Lineup, type LineupEntry, type Perf, type Snapshot, type SpotView, type SpotsView, type Tier,
} from "./common";

const app = document.getElementById("app")!;
let tab = "live";
let snap: Snapshot | null = null;
let info: { lan_url: string | null; is_local: boolean; data_dir: string } | null = null;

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
function setTab(t: string) {
  tab = t;
  document.querySelectorAll<HTMLButtonElement>("#tabs button").forEach((x) => {
    const on = x.dataset.tab === t;
    x.classList.toggle("active", on);
    if (on) x.setAttribute("aria-current", "page"); else x.removeAttribute("aria-current");
  });
  cache.clear();
  render();
}
document.getElementById("tabs")!.addEventListener("click", (e) => {
  const b = (e.target as HTMLElement).closest("button");
  if (b?.dataset.tab) setTab(b.dataset.tab);
});
document.querySelector("#tabs .active")?.setAttribute("aria-current", "page");
app.addEventListener("click", (e) => {
  const g = (e.target as HTMLElement).closest<HTMLElement>("[data-goto]");
  if (g) { e.preventDefault(); setTab(g.dataset.goto!); }
  // In the desktop app, outside links open in your normal browser.
  const x = (e.target as HTMLElement).closest<HTMLAnchorElement>("a[data-external]");
  if (x && info?.is_local) {
    e.preventDefault();
    api("/api/open-url", { method: "POST", body: JSON.stringify({ url: x.href }) }).catch(() => window.open(x.href, "_blank"));
  }
});

function toast(msg: string) {
  const t = document.createElement("div");
  t.className = "toast";
  t.setAttribute("role", "status");
  t.textContent = msg;
  document.body.append(t);
  setTimeout(() => t.remove(), 3500);
}

const loading = (n = 2) => `<div class="stack">${`<div class="skel"></div>`.repeat(n)}</div>`;
const failed = (what: string, err: unknown) =>
  `<div class="notice"><p>Couldn't load ${what}: ${esc(err)}. Check that WT Companion is still running, then open this tab again.</p></div>`;

api<typeof info>("/api/info").then((i) => { info = i; if (tab === "live") renderLive(); }).catch(() => {});

function renderStatus(s: Snapshot) {
  const dot = document.getElementById("conn")!;
  dot.className = "sq " + (s.in_battle ? "battle" : s.connected ? "on" : "");
  const txt = s.in_battle
    ? `${s.session === "test_drive" ? "Test drive" : "In battle"} · ${mmss(s.battle_time_s)}`
    : s.connected ? "In hangar" : "Game not running";
  const el = document.getElementById("connText")!;
  if (el.textContent !== txt) el.textContent = txt;
  const rec = s.capture_dir ? `<span class="rec" title="Raw capture is recording this battle"><span class="sq"></span>REC</span>` : "";
  const r = document.getElementById("rec")!;
  if (r.innerHTML !== rec) r.innerHTML = rec;
}

live(
  (s) => {
    snap = s;
    renderStatus(s);
    if (tab === "live") renderLive();
    if (tab === "perf") renderPerfLive();
  },
  (up) => {
    if (up) return;
    document.getElementById("conn")!.className = "sq";
    document.getElementById("connText")!.textContent = "Companion offline";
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
  app.innerHTML = `
  <div id="lv-notice"></div>
  <div class="live">
    <div class="stack">
      <section class="verdict" id="lv-verdict" data-state="wait" aria-live="polite"></section>
      <section class="plate">
        <div class="head"><h2 class="h">Players</h2><span class="count" id="lv-count"></span>
          <div class="seg" id="lv-seg" role="group" aria-label="Filter by team">
            <button data-f="all">All</button><button data-f="friendly">Your team</button><button data-f="enemy">Enemy</button>
          </div>
        </div>
        <div class="sides" id="lv-sides"></div>
        <div id="lv-tower"></div>
      </section>
    </div>
    <div class="stack">
      <section class="plate"><div class="head"><h2 class="h" id="lv-battle-h">This battle</h2></div><div id="lv-battle"></div></section>
      <section class="plate spots" id="lv-spots" hidden></section>
      <section class="plate" id="lv-flight" hidden></section>
      <section class="plate"><div class="head"><h2 class="h">Kill feed</h2></div><ul class="feed" id="lv-feed"></ul></section>
      <section class="plate"><div class="head"><h2 class="h">Chat</h2></div><ul class="feed" id="lv-chat"></ul></section>
      <section class="plate devices" id="lv-devices"></section>
    </div>
  </div>`;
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
      return `${t.status === "uptier" ? `At least +${t.uptier.toFixed(1)}: proven` : "Proven"} by ${esc(h?.vehicle ?? "a vehicle")} at ${br(h?.br)} in the kill feed.${note}`;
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
  let head: string, proof: string;
  if (v.kind === "test") {
    head = "Test drive";
    proof = "AI targets only. It isn't a battle, so nothing here is recorded or counted in your stats.";
  } else if (v.kind === "battle") {
    head = tierShort(t);
    proof = proofLine(t);
  } else if (v.kind === "last") {
    head = tierShort(t);
    proof = `Last battle, ended ${ago(v.endedAt ?? 0)} after ${mmss(v.time)}. ${t.status === "too_early" ? "Not enough vehicles were seen to call it." : proofLine(t)}`;
  } else if (!s.connected) {
    head = "Game not running";
    proof = "Start War Thunder. The companion connects by itself as soon as the game's local API answers.";
  } else {
    head = "In hangar";
    proof = "The verdict appears when the next battle starts and the kill feed shows vehicles.";
  }
  const top = t.top_min == null || !shows ? "—" : t.top_min === t.top_max ? br(t.top_min) : `${br(t.top_min)}–${br(t.top_max)}`;
  const src = t.my_br_note ? (t.my_br_note.startsWith("your lineup") ? " · LINEUP" : " · SET") : "";
  const brTitle = t.my_br_note ? `From ${t.my_br_note}: the matchmaker uses your lineup's highest BR` : "Your highest BR spawned this battle";
  patch("lv-verdict", `
    <div class="v">${esc(head)}</div>
    <p class="proof">${proof}</p>
    <div class="block">
      <div class="vcell"><span class="lab">Your vehicle</span><span class="fig">${esc(shows ? v.vehicle ?? "—" : "—")}</span></div>
      <div title="${esc(brTitle)}"><span class="lab">Your BR</span><span class="fig">${shows ? br(t.my_br) : "—"} <small>${esc((MODE_SHORT[s.mode] ?? s.mode) + src)}</small></span></div>
      <div><span class="lab">Match top</span><span class="fig">${top}</span></div>
      <div><span class="lab">Vehicles seen</span><span class="fig">${shows ? t.seen : "—"}</span></div>
    </div>`);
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
    patch("lv-flight", `<div class="head"><h2 class="h">Flight</h2></div><div class="figs">
      ${cell("TAS", num(f.tas_kmh), "km/h")}
      ${cell("Altitude", num(f.alt_m), "m")}
      ${cell("Climb", num(f.vy_ms, 1), "m/s")}
      ${cell("Energy height", num(f.energy_height_m), "m")}
      ${cell("Energy rate", num(f.energy_rate_ms, 1), "m/s", f.energy_rate_ms != null && f.energy_rate_ms < 0 ? "bad" : "")}
      ${cell("Turn", num(f.turn_rate_dps, 1), "°/s")}
      ${cell("G load", num(f.ny, 1))}
      ${cell("WEP", f.wep_active ? mmss(f.wep_elapsed_s) : "Off", f.wep_active && f.wep_limit_s ? `/ ${mmss(f.wep_limit_s)}` : "", f.wep_active ? "warn" : "")}
      ${cell("Water / oil", `${num(f.water_c)} / ${num(f.oil_c)}`, "°C")}
      ${cell("Fuel left", num(f.fuel_minutes, 1), "min")}
      ${cell(`To base · ${num(f.base_distance_km, 1)} km`, num(f.time_to_base_min, 1), "min")}
    </div>`);
  } else if (k) {
    patch("lv-flight", `<div class="head"><h2 class="h">Vehicle</h2></div><div class="figs">
      ${cell("Speed", num(k.speed_kmh), "km/h")}
      ${cell("Engine", num(k.rpm), "rpm")}
      ${cell("Crew", k.crew_current == null ? "—" : `${k.crew_current}${k.crew_total ? ` / ${k.crew_total}` : ""}`)}
    </div>`);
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
  patch("lv-sides", shown && all.length
    ? `<div class="half f"><span>Your team</span><b>${L.friendly.length}</b></div><div class="half e"><b>${L.enemy.length}</b><span>Enemy</span></div>${L.unknown.length ? `<p class="unk">${L.unknown.length} not placed on a side yet</p>` : ""}`
    : "");
  const rows = all
    .filter((r) => filter === "all" || (filter === "friendly" ? r.side === "f" : r.side === "e"))
    .sort((a, b) => (b.br ?? -1) - (a.br ?? -1) || Number(b.is_me) - Number(a.is_me));

  if (v.kind === "test") {
    patch("lv-tower", `<p class="empty"><b>Test drive.</b> The AI targets aren't players, so there is no lineup to rank.</p>`);
    return;
  }
  if (!shown || !all.length) {
    patch("lv-tower", `<p class="empty"><b>Nobody seen yet.</b> Vehicles appear here as the kill feed proves them, ranked by BR, with the gap to yours. Anything above your yellow row proves an uptier.</p>`);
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
  const html = `<table>
    <thead><tr><th class="num">#</th><th aria-label="Side"></th><th>Vehicle</th><th class="pl">Player</th><th class="num">BR</th><th class="num">Gap</th><th class="num kd">K</th><th class="num kd">D</th></tr></thead>
    <tbody>${rows.map((r, i) => {
      const below = !r.is_me && r.br != null && mine != null && r.br < mine - 0.05;
      const cls = [r.is_me ? "me" : "", below ? "below" : "", fresh.has(keyOf(r)) ? "new" : ""].filter(Boolean).join(" ");
      const others = r.vehicles_used.filter((v) => v !== r.vehicle).length;
      const more = others ? ` <span class="muted">+${others}</span>` : "";
      return `<tr class="${cls}">
        <td class="fig num pos">${i + 1}</td>
        <td class="tk"><i class="tick ${r.side === "u" ? "" : r.side}" title="${r.side === "f" ? "Your team" : r.side === "e" ? "Enemy" : "Side unknown"}"></i></td>
        <td class="veh" title="${esc(r.vehicles_used.join(", "))}">${esc(r.vehicle)}${more}</td>
        <td class="pl">${esc(r.player)}${r.is_me ? " · you" : ""}</td>
        <td class="fig num">${br(r.br)}${r.br_ambiguous ? `<span title="Several vehicles share this name; showing the highest BR">*</span>` : ""}</td>
        <td class="fig num">${r.is_me ? "—" : gap(r.br)}</td>
        <td class="fig num kd">${r.kills}</td><td class="fig num kd">${r.deaths}</td>
      </tr>`;
    }).join("")}</tbody></table>`;
  patch("lv-tower", html);
}

function renderSide(s: Snapshot, v: LiveView) {
  const has = v.kind !== "idle";
  patch("lv-battle-h", v.kind === "last" ? "Last battle" : v.kind === "test" ? "Test drive" : "This battle");
  const killedBy = v.killedBy.length
    ? `<p class="killed"><span class="lab">Killed by</span> ${v.killedBy.map((k) => gameText(k)).join(", ")}</p>`
    : "";
  const alerts = s.alerts.length
    ? `<div class="alerts">${s.alerts.map((a) => `<div class="alert ${a.level}">${esc(a.text)}</div>`).join("")}</div>`
    : v.kind === "battle" || v.kind === "test"
      ? `<p class="empty" style="padding:16px 0 0">No alerts. Engine heat, WEP time and fuel warnings show here.</p>`
      : "";
  const t = s.session_totals;
  const totals = !s.in_battle && t.battles
    ? `<p class="session"><span class="lab">This session</span> ${t.battles} battle${t.battles === 1 ? "" : "s"} · ${t.kills} K / ${t.deaths} D${t.uptiers ? ` · ${t.uptiers} uptier${t.uptiers === 1 ? "" : "s"}${t.full_uptiers ? ` (${t.full_uptiers} full)` : ""}` : ""}${t.top_or_down ? ` · ${t.top_or_down} top tier` : ""}</p>`
    : "";
  patch("lv-battle", `<div class="figs big">
      ${cell("Kills", has ? String(v.kills) : "—")}
      ${cell("Deaths", has ? String(v.deaths) : "—")}
      ${cell(v.kind === "last" ? "Length" : "Time", has ? mmss(v.time) : "—")}
    </div>${killedBy}${totals}${alerts}`);
  renderSpots(v);
  const kills = v.killfeed.filter((k) => k.action !== "achievement");
  patch("lv-feed", kills.length
    ? kills.map((k) => `<li class="${k.by_me ? "by-me" : k.on_me ? "on-me" : ""}"><span class="t">${mmss(k.t)}</span>${gameText(k.text)}</li>`).join("")
    : `<li class="muted">Kills and losses show here as the game reports them.</li>`);
  patch("lv-chat", s.chat.length
    ? s.chat.slice().reverse().map((c) => `<li><span class="who ${c.enemy ? "e" : ""}">${esc(c.sender)}</span> <span class="lab">${esc(c.mode)}</span> ${gameText(c.text)}${c.translated ? `<span class="tr">${gameText(c.translated)}</span>` : ""}</li>`).join("")
    : `<li class="muted">Battle chat shows here, translated when a translator is set up in Settings.</li>`);
  const lan = info?.lan_url;
  const lights = s.lights.wooting_connected ? "Wooting connected" : s.lights.wooting_error ? `Wooting: ${esc(s.lights.wooting_error)}` : "Lights off";
  patch("lv-devices", `${lan
      ? `Phone map <a href="${esc(lan)}map" target="_blank">${esc(lan)}map</a><br>Gauges <a href="${esc(lan)}gauges" target="_blank">${esc(lan)}gauges</a>`
      : `Turn on phone access in <a href="#" data-goto="settings">Settings</a> to open the map on a phone or tablet.`}
    <br>${lights} · BR data ${esc(s.db_generated || "bundled")}, ${s.db_vehicles} vehicles`);
}

/** ThunderSpots: the map, your side's best square and the enemy side's. */
function renderSpots(v: LiveView) {
  const el = document.getElementById("lv-spots")!;
  const sp = v.kind === "battle" || v.kind === "last" ? v.spots : null;
  el.hidden = !sp;
  if (!sp) { patch("lv-spots", ""); return; }
  const spot = (label: string, x: SpotView | null, cls: string) => x
    ? `<div class="${cls}"><span class="lab">${label}</span><span class="fig">${esc(x.sq)}<small>+${x.gain_pct}%</small></span></div>`
    : "";
  patch("lv-spots", `<div class="head"><h2 class="h">Map</h2><a class="ext" data-external href="${esc(sp.url)}" target="_blank" rel="noopener">ThunderSpots ↗</a></div>
    <p class="mapname"><b>${esc(sp.name)}</b> ${esc(sp.mode)}${sp.side_label ? ` · you spawn ${esc(sp.side_label)}` : ""}</p>
    ${sp.best || sp.enemy_best
      ? `<div class="figs">${spot("Your best spot", sp.best, "you")}${spot(`${sp.enemy_label ?? "Enemy"} best spot`, sp.enemy_best, "foe")}</div>`
      : `<p class="dim">Your spawn wasn't recognised; open the map on ThunderSpots for both sides.</p>`}
    <p class="credit">Squares where first lives scored the most points${sp.replays ? `, from ${sp.replays} Ground RB replays` : ""}. Data: ThunderSpots by Narzgel WT. Routes, kill heatmaps and sniping spots by BR are on the site.</p>`);
}

function renderLive() {
  const s = snap;
  if (!s) { app.innerHTML = loading(3); liveBuilt = false; return; }
  if (!liveBuilt || !document.getElementById("lv-verdict")) buildLive();
  patch("lv-notice", s.player_name_set ? "" : `<div class="notice"><p>Set your in-game nickname so the kill feed knows which kills are yours and which team is which.</p><button class="btn primary" data-goto="settings">Open Settings</button></div>`);
  const v = viewOf(s);
  renderVerdict(s, v);
  renderFlight(s);
  renderTower(v);
  renderSide(s, v);
}

// ------------------------------------------------------------------ stats
async function renderStats() {
  app.innerHTML = loading(3);
  type K = { name: string; count: number; vehicle: string | null };
  let s: {
    matches: number; total_minutes: number; kills: number; deaths: number;
    per_vehicle: { vehicle: string; matches: number; kills: number; deaths: number; kd: number }[];
    top_killers: K[]; top_killer_vehicles: K[]; victims_vehicles: K[];
  };
  try { s = await api("/api/stats"); } catch (e) { app.innerHTML = failed("your stats", e); return; }
  if (tab !== "stats") return;
  const ranked = (title: string, rows: K[], withVehicle = false) => `<section class="plate">
    <div class="head"><h2 class="h">${title}</h2></div>
    ${rows.length
      ? `<table><tbody>${rows.map((r, i) => `<tr><td class="fig num pos">${i + 1}</td><td class="veh">${esc(r.name)}${withVehicle && r.vehicle ? ` <span class="muted">${esc(r.vehicle)}</span>` : ""}</td><td class="fig num">${r.count}</td></tr>`).join("")}</tbody></table>`
      : `<p class="empty">Nothing yet. This fills in as you play.</p>`}
  </section>`;
  app.innerHTML = `<div class="stack">
    <section class="plate"><div class="head"><h2 class="h">Career</h2></div><div class="figs big">
      ${cell("Battles", String(s.matches))}
      ${cell("Hours", (s.total_minutes / 60).toFixed(1))}
      ${cell("Kills", String(s.kills))}
      ${cell("Deaths", String(s.deaths))}
      ${cell("K/D", (s.deaths ? s.kills / s.deaths : s.kills).toFixed(2))}
    </div></section>
    <section class="plate scrollx"><div class="head"><h2 class="h">By vehicle</h2><span class="count">${s.per_vehicle.length || ""}</span></div>
      ${s.per_vehicle.length
        ? `<table><thead><tr><th>Vehicle</th><th class="num">Battles</th><th class="num">Kills</th><th class="num">Deaths</th><th class="num">K/D</th></tr></thead>
          <tbody>${s.per_vehicle.map((v) => `<tr><td class="veh">${esc(v.vehicle)}</td><td class="fig num">${v.matches}</td><td class="fig num">${v.kills}</td><td class="fig num">${v.deaths}</td><td class="fig num">${v.kd.toFixed(2)}</td></tr>`).join("")}</tbody></table>`
        : `<p class="empty"><b>No battles recorded yet.</b> Play one with the companion running and your vehicles show up here.</p>`}
    </section>
    <div class="cols">
      ${ranked("Who kills you most", s.top_killers, true)}
      ${ranked("Vehicles that kill you most", s.top_killer_vehicles)}
      ${ranked("Vehicles you destroy most", s.victims_vehicles)}
    </div>
  </div>`;
}

// ------------------------------------------------------------------ matches
type MatchRow = { id: number; started_at: string; duration_s: number | null; army: string | null; vehicles: string; kills: number; deaths: number; tier_label: string | null };

const chipText = (label: string | null): string => {
  const st = tierStateOfLabel(label);
  if (st === "full") return "Full uptier +1.0";
  if (st === "up") return `Uptier ${(label ?? "").match(/\+\d+(\.\d+)?/)?.[0] ?? ""}`.trim();
  if (st === "down") return /downtier/i.test(label ?? "") ? "Downtier" : "Top tier";
  return "No verdict";
};
const when = (iso: string) => new Date(iso).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

async function renderMatches() {
  app.innerHTML = loading(2);
  let rows: MatchRow[];
  try { rows = await api<MatchRow[]>("/api/matches?limit=200"); } catch (e) { app.innerHTML = failed("your battles", e); return; }
  if (tab !== "matches") return;
  app.innerHTML = `<div class="stack">
    <section class="plate scrollx"><div class="head"><h2 class="h">Recorded battles</h2><span class="count">${rows.length || ""}</span></div>
    ${rows.length
      ? `<table><thead><tr><th>When</th><th>Type</th><th>Vehicles</th><th class="num">K</th><th class="num">D</th><th class="num">Length</th><th>Matchmaking</th></tr></thead>
        <tbody>${rows.map((m) => `<tr class="click" data-id="${m.id}" tabindex="0">
          <td class="dim">${when(m.started_at)}</td><td class="dim">${esc((m.army ?? "?").replace(/^./, (c) => c.toUpperCase()))}</td>
          <td class="veh">${esc(m.vehicles || "—")}</td><td class="fig num">${m.kills}</td><td class="fig num">${m.deaths}</td>
          <td class="fig num">${m.duration_s ? mmss(m.duration_s) : "—"}</td>
          <td><span class="chip" data-state="${tierStateOfLabel(m.tier_label)}" title="${esc(m.tier_label ?? "")}">${esc(chipText(m.tier_label))}</span></td></tr>`).join("")}</tbody></table>`
      : `<p class="empty"><b>No battles recorded yet.</b> Every battle you play with the companion running is saved here with its track, speed and kill feed.</p>`}
    </section><div id="detail"></div></div>`;
  app.querySelectorAll<HTMLElement>("tr.click").forEach((tr) => {
    const open = () => {
      app.querySelectorAll("tr.sel").forEach((x) => x.classList.remove("sel"));
      tr.classList.add("sel");
      showMatch(+tr.dataset.id!);
    };
    tr.addEventListener("click", open);
    tr.addEventListener("keydown", (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); open(); } });
  });
}

async function showMatch(id: number) {
  type S = { t: number; x: number | null; y: number | null; alt: number | null; tas: number | null; energy: number | null; throttle: number | null };
  type E = { t: number; action: string; actor: string; actor_vehicle: string; target: string | null; target_vehicle: string | null; raw: string; by_me: boolean; on_me: boolean };
  const el = document.getElementById("detail")!;
  el.innerHTML = loading(1);
  let d: { match: MatchRow; samples: S[]; events: E[] };
  try { d = await api(`/api/matches/${id}`); } catch (e) { el.innerHTML = failed("this battle", e); return; }
  const air = d.match.army === "air";
  el.innerHTML = `<section class="plate">
    <div class="head"><h2 class="h">Battle ${id}</h2><span class="dim">${esc(d.match.vehicles)} · ${when(d.match.started_at)}</span>
      <span class="grow"></span>${info?.is_local ? `<button class="btn danger small" id="del">Delete battle</button>` : ""}</div>
    <canvas class="chart" id="ch"></canvas>
    <div class="detail">
      <canvas class="track" id="track"></canvas>
      <ul class="feed" style="max-height:none">${d.events.filter((e) => e.action !== "achievement").map((e) => `<li class="${e.by_me ? "by-me" : e.on_me ? "on-me" : ""}"><span class="t">${mmss(e.t)}</span>${esc(e.raw)}</li>`).join("") || `<li class="muted">No kill-feed events in this battle.</li>`}</ul>
    </div></section>`;
  const xs = d.samples.map((s) => s.t);
  const markers = d.events
    .filter((e) => (e.action === "destroyed" || e.action === "shot_down") && (e.by_me || e.on_me))
    .map((e) => ({
      x: e.t,
      color: e.by_me ? "#f2c230" : "#e5533f",
      label: e.by_me ? `Kill: ${e.target_vehicle ?? e.target}` : `Killed by ${e.actor_vehicle}`,
    }));
  lineChart(
    document.getElementById("ch") as HTMLCanvasElement,
    xs,
    air
      ? [
          { name: "Altitude", color: "#4a95e6", values: d.samples.map((s) => s.alt), unit: "m" },
          { name: "Speed", color: "#e4e6df", values: d.samples.map((s) => s.tas), unit: "km/h" },
          { name: "Energy", color: "#4cc77f", values: d.samples.map((s) => s.energy), unit: "m" },
        ]
      : [{ name: "Speed", color: "#e4e6df", values: d.samples.map((s) => s.tas), unit: "km/h" }],
    markers,
  );
  trackChart(document.getElementById("track") as HTMLCanvasElement, d.samples);
  document.getElementById("del")?.addEventListener("click", async () => {
    if (!confirm("Delete this battle from your history? This can't be undone.")) return;
    try {
      await api(`/api/matches/${id}/delete`, { method: "POST" });
      toast(`Battle ${id} deleted.`);
      renderMatches();
    } catch (e) { toast(`Couldn't delete: ${e}`); }
  });
  el.scrollIntoView({ behavior: "smooth", block: "start" });
}

// ------------------------------------------------------------------ perf
function perfTable(p: Perf) {
  const bands = Object.values(p.bands).sort((a, b) => a.alt_m - b.alt_m);
  return `<div class="figs" style="margin-bottom:18px">
    ${cell(`Top speed · ${num(p.top_speed_alt_m)} m`, num(p.top_speed_kmh), "km/h")}
    ${cell("Best turn", num(p.best_turn_time_s, 1), "s")}
    ${cell("Longest WEP", p.wep_longest_s != null ? mmss(p.wep_longest_s) : "—")}
    ${Object.entries(p.time_to_alt_s).slice(0, 6).map(([a, t]) => cell(`To ${(+a / 1000).toFixed(0)} km`, mmss(t))).join("")}
  </div>
  <table><thead><tr><th>Altitude band</th><th class="num">Max TAS (km/h)</th><th class="num">Sustained climb (m/s)</th></tr></thead>
  <tbody>${bands.map((b) => `<tr><td class="fig">${b.alt_m.toFixed(0)}–${(b.alt_m + 500).toFixed(0)} m</td><td class="fig num">${num(b.max_tas_kmh)}</td><td class="fig num">${num(b.best_climb_ms, 1)}</td></tr>`).join("")}</tbody></table>`;
}

function renderPerfLive() {
  const el = document.getElementById("perfLive");
  if (!el || !snap) return;
  const btn = document.getElementById("testBtn") as HTMLButtonElement | null;
  if (btn) {
    btn.textContent = snap.test_mode ? "Stop test mode" : "Start test mode";
    btn.classList.toggle("primary", !snap.test_mode);
  }
  const html = snap.test_mode
    ? snap.test_perf ? perfTable(snap.test_perf) : `<p class="empty"><b>Test mode is on.</b> Spawn in an aircraft (a test flight is ideal) and fly: climb on WEP, run level at a few altitudes, then hold one full sustained turn.</p>`
    : "";
  if (el.dataset.h !== html) { el.dataset.h = html; el.innerHTML = html; }
}

async function renderPerf() {
  app.innerHTML = loading(2);
  let all: { vehicle_id: string; vehicle_name: string; updated_at: string; data: Perf }[];
  try { all = await api("/api/perf"); } catch (e) { app.innerHTML = failed("test-flight results", e); return; }
  if (tab !== "perf") return;
  app.innerHTML = `<div class="stack">
    <section class="plate"><div class="head"><h2 class="h">Test-flight analyzer</h2><span class="grow"></span>
      ${info?.is_local ? `<button class="btn primary" id="testBtn">Start test mode</button>` : ""}</div>
      <p class="intro">While test mode is on, every flight measures top speed and sustained climb per 500 m band, best turn time, time to altitude and how long WEP lasts. Results are merged per aircraft, and the WEP time feeds the in-battle WEP warning.</p>
      <div id="perfLive"></div>
    </section>
    ${all.length
      ? `<div class="cols two">${all.map((p) => `<section class="plate"><div class="head"><h2 class="h">${esc(p.vehicle_name)}</h2><span class="dim">${new Date(p.updated_at).toLocaleDateString()}</span></div>${perfTable(p.data)}</section>`).join("")}</div>`
      : `<section class="plate"><p class="empty" style="padding:0"><b>No aircraft measured yet.</b> Start test mode, fly a test flight, and the results for that aircraft land here.</p></section>`}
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
const field = (path: string, label: string, type: "text" | "number" | "check" | "select" | "password" = "text", hint = "", opts: [string, string][] = []) => ({ path, label, type, hint, opts });
const FIELDS: [string, ReturnType<typeof field>[]][] = [
  ["You", [
    field("player_name", "In-game nickname", "text", "Exactly as in the kill feed, without squadron tag."),
    field("friends", "Friends and squadmates", "text", "Comma-separated. Always counted as your team."),
    field("mode", "Game mode", "select", "Which BR column to use.", [["arcade", "Arcade"], ["realistic", "Realistic"], ["simulator", "Simulator"]]),
    field("lineup_br_override", "Lineup BR override", "number", "Leave empty: the companion uses the highest of what you spawn and what your recent battles with the same vehicles say your lineup is. Set it only if that is wrong."),
  ]],
  ["App", [
    field("open_dashboard_on_start", "Open the dashboard when the app starts", "check", "Off: the app starts in the tray. Click the tray icon to open the dashboard."),
    field("start_with_windows", "Start with Windows", "check", "Starts in the tray when you sign in to Windows."),
    field("thunderspots", "Map tips from ThunderSpots", "check", "In Ground RB, recognises the map and shows the best spot for your spawn from thunderspots.com (a fan project by Narzgel WT). Downloads that site's small map data; nothing about you is sent."),
  ]],
  ["Connection", [
    field("game_url", "Game API URL", "text", "Normally http://127.0.0.1:8111"),
    field("server_port", "Companion port", "number", "Restart the app after changing."),
    field("lan_access", "Allow phone and tablet on Wi-Fi", "check", "Restart the app after changing. Settings stay editable only on this PC."),
    field("raw_capture", "Raw capture (debug)", "check", "Saves every raw game API response during battles to the captures folder, to replay with wt-mock --replay and turn into tests. Roughly 2 MB per minute of battle."),
  ]],
  ["Alerts", [
    field("alerts.water_temp_warn_c", "Water temp limit (°C)", "number"),
    field("alerts.oil_temp_warn_c", "Oil temp limit (°C)", "number"),
    field("alerts.wep_warn_s", "Default WEP limit (s)", "number", "Used when no test-flight measurement exists for the aircraft."),
    field("alerts.fuel_margin", "Fuel safety factor", "number", "Warn when fuel time is less than time to base times this."),
    field("alerts.sound", "Sound on critical alerts (overlay)", "check"),
  ]],
  ["Discord", [
    field("discord.enabled", "Post match summaries", "check"),
    field("discord.webhook_url", "Webhook URL", "password", "Server Settings → Integrations → Webhooks → New Webhook → Copy URL."),
    field("discord.bot_name", "Bot name", "text"),
  ]],
  ["Lights", [
    field("lights.wooting", "Wooting keyboard RGB", "check", "Needs wooting-rgb-sdk.dll next to the app, or a full path below."),
    field("lights.wooting_dll", "Wooting SDK DLL", "text"),
    field("lights.webhook", "Smart-light webhook", "check", 'POSTs {"state": "hit|overheat|low_fuel|wep|idle"}, for example to a Home Assistant webhook.'),
    field("lights.webhook_url", "Webhook URL", "text"),
  ]],
  ["Chat translator", [
    field("translator.provider", "Provider", "select", "", [["none", "Off"], ["libretranslate", "LibreTranslate"], ["deepl", "DeepL"]]),
    field("translator.url", "LibreTranslate URL", "text"),
    field("translator.api_key", "API key", "password"),
    field("translator.target", "Translate into", "text", "Language code, for example en or pt."),
  ]],
  ["Overlay", [
    field("overlay.show_tier", "Matchmaking verdict", "check"),
    field("overlay.show_alerts", "Alerts", "check"),
    field("overlay.show_flight", "Energy, turn and WEP", "check"),
    field("overlay.show_fuel", "Fuel and time to base", "check"),
    field("overlay.show_lineup", "Enemy lineup", "check"),
    field("overlay.show_chat", "Translated chat", "check"),
    field("overlay.show_spots", "Best spots (first 90 seconds)", "check"),
    field("overlay.anchor", "Screen edge", "select", "The widgets stack in one column on this edge. To place a widget anywhere, choose Move overlay widgets in the tray menu.", [["left", "Left"], ["right", "Right"]]),
    field("overlay.top_pct", "Column starts at (% from top)", "number", "38 keeps it clear of the corners and the top-centre score."),
    field("overlay.scale", "Scale", "number", "1 is normal size; 1.25 makes every widget a quarter bigger."),
    field("overlay.opacity", "Background opacity", "number", "0.3 (see-through) to 1 (solid). Text stays fully readable."),
  ]],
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
  app.innerHTML = loading(3);
  let cfg: Cfg;
  try { cfg = await api<Cfg>("/api/config"); } catch (e) { app.innerHTML = failed("settings", e); return; }
  if (tab !== "settings") return;
  app.innerHTML = `<form class="settings" id="f">
    ${FIELDS.map(([legend, fs]) => `<fieldset><legend><h2 class="h">${legend}</h2></legend>${fs.map((f) => {
      const v = getPath(cfg, f.path);
      const id = `f_${f.path.replace(/\./g, "_")}`;
      let input = "";
      if (f.type === "check") input = `<input type="checkbox" id="${id}" ${v ? "checked" : ""}>`;
      else if (f.type === "select") input = `<select id="${id}">${f.opts.map(([k, l]) => `<option value="${k}" ${v === k ? "selected" : ""}>${l}</option>`).join("")}</select>`;
      else input = `<input id="${id}" type="${f.type === "number" ? "number" : f.type}" step="any" value="${esc(Array.isArray(v) ? v.join(", ") : v ?? "")}">`;
      return `<div class="fld ${f.type === "check" ? "check" : ""}"><label for="${id}">${f.label}</label><div>${input}</div>${f.hint ? `<div class="hint">${esc(f.hint)}</div>` : ""}</div>`;
    }).join("")}</fieldset>`).join("")}
    <div class="savebar">
      <button class="btn primary" type="submit">Save settings</button>
      <button class="btn" type="button" id="dtest">Send Discord test</button>
      <button class="btn" type="button" id="brref">Update BR data</button>
      <span class="path">Data folder ${esc(info?.data_dir ?? "")}</span>
    </div>
  </form>`;
  const form = document.getElementById("f") as HTMLFormElement;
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
      try {
        await api("/api/config", { method: "PUT", body: JSON.stringify(collect()) });
        toast("Settings saved.");
      } catch (err) { toast(`Couldn't save: ${err}`); }
    });
  });
  const dtest = document.getElementById("dtest") as HTMLButtonElement;
  dtest.addEventListener("click", () => busy(dtest, async () => {
    try {
      await api("/api/config", { method: "PUT", body: JSON.stringify(collect()) });
      await api("/api/discord/test", { method: "POST" });
      toast("Test message sent to Discord.");
    } catch (err) { toast(`Discord didn't accept it: ${err}`); }
  }));
  const brref = document.getElementById("brref") as HTMLButtonElement;
  brref.addEventListener("click", () => busy(brref, async () => {
    toast("Downloading the latest BR data…");
    try {
      const r = await api<{ vehicles: number }>("/api/brdb/refresh", { method: "POST" });
      toast(`BR data updated: ${r.vehicles} vehicles.`);
    } catch (err) { toast(`Couldn't update BR data: ${err}`); }
  }));
}

render();
