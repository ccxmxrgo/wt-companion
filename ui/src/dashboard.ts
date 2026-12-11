import "./style.css";
import { lineChart, trackChart } from "./chart";
import {
  api, br, esc, live, mmss, num, tierClass, type LineupEntry, type Perf, type Snapshot,
} from "./common";

const app = document.getElementById("app")!;
let tab = "live";
let snap: Snapshot | null = null;
let info: { lan_url: string | null; is_local: boolean; data_dir: string } | null = null;

// ------------------------------------------------------------------ tabs
document.getElementById("tabs")!.addEventListener("click", (e) => {
  const b = (e.target as HTMLElement).closest("button");
  if (!b) return;
  tab = b.dataset.tab!;
  document.querySelectorAll("#tabs button").forEach((x) => x.classList.toggle("active", x === b));
  render();
});

function toast(msg: string) {
  const t = document.createElement("div");
  t.className = "toast";
  t.textContent = msg;
  document.body.append(t);
  setTimeout(() => t.remove(), 3500);
}

api<typeof info>("/api/info").then((i) => { info = i; if (tab === "live") render(); }).catch(() => {});

live(
  (s) => {
    snap = s;
    const dot = document.getElementById("conn")!;
    dot.className = "dot " + (s.in_battle ? "battle" : s.connected ? "on" : "");
    document.getElementById("connText")!.textContent = s.in_battle
      ? `In battle · ${mmss(s.battle_time_s)}${s.capture_dir ? " · ● REC" : ""}`
      : s.connected ? "Game connected · in hangar" : "Game not running";
    if (tab === "live") renderLive();
    if (tab === "perf") renderPerfLive();
  },
  (up) => { if (!up) document.getElementById("connText")!.textContent = "Companion offline"; },
);

function render() {
  if (tab === "live") renderLive();
  else if (tab === "stats") renderStats();
  else if (tab === "matches") renderMatches();
  else if (tab === "perf") renderPerf();
  else renderSettings();
}

// ------------------------------------------------------------------ live
function lineupTable(rows: LineupEntry[]) {
  if (!rows.length) return `<p class="muted small">Nobody seen yet.</p>`;
  return `<table><tr><th>Player</th><th>Vehicle</th><th class="num">BR</th><th class="num">K</th><th class="num">D</th></tr>
  ${rows.map((r) => `<tr class="${r.is_me ? "me" : ""}">
    <td>${esc(r.player)}</td>
    <td title="${esc(r.vehicles_used.join(", "))}">${esc(r.vehicle)}${r.vehicles_used.length > 1 ? ` <span class="muted">+${r.vehicles_used.length - 1}</span>` : ""}</td>
    <td class="num">${br(r.br)}${r.br_ambiguous ? "*" : ""}</td>
    <td class="num">${r.kills}</td><td class="num">${r.deaths}</td></tr>`).join("")}</table>`;
}

function renderLive() {
  const s = snap;
  if (!s) { app.innerHTML = `<p class="muted">Waiting for the companion…</p>`; return; }
  const t = s.tier;
  const f = s.flight;
  const lan = info?.lan_url;
  app.innerHTML = `
  ${!s.player_name_set ? `<div class="banner">Set your in-game nickname in <b>Settings</b> — it's how the kill feed knows which kills are yours and which team is which.</div>` : ""}
  ${!s.connected ? `<div class="banner">Can't reach War Thunder at its local API. Start the game (any battle or test flight) and this will connect automatically.</div>` : ""}
  <div class="grid">
    <section class="card span-4">
      <h2>Matchmaking</h2>
      <div class="tier-big ${tierClass(t)}">${esc(t.label)}</div>
      <dl class="kv" style="margin-top:10px">
        <dt>Your BR</dt><dd>${br(t.my_br)} <span class="muted">(${s.mode})</span></dd>
        <dt>Match top</dt><dd>${t.top_min == null ? "—" : t.top_min === t.top_max ? br(t.top_min) : `${br(t.top_min)} – ${br(t.top_max)}`}</dd>
        <dt>Vehicles seen</dt><dd>${t.seen}</dd>
        <dt>Highest seen</dt><dd>${t.highest_seen ? `${esc(t.highest_seen.vehicle)} (${br(t.highest_seen.br)})` : "—"}</dd>
        ${t.confidence > 0 && t.confidence < 1 ? `<dt>Confidence</dt><dd>${Math.round(t.confidence * 100)}%</dd>` : ""}
      </dl>
      <p class="small muted">Built from the kill feed: every vehicle above your BR proves an uptier. Matchmaking uses your lineup's highest BR — set it in Settings if you carry a higher vehicle than you spawn in.</p>
    </section>

    <section class="card span-4">
      <h2>This battle</h2>
      <div class="stats">
        <div class="stat"><div class="k">Vehicle</div><div class="v" style="font-size:15px">${esc(s.vehicle?.name ?? "—")}</div></div>
        <div class="stat"><div class="k">BR</div><div class="v">${br(s.vehicle?.br)}</div></div>
        <div class="stat"><div class="k">Kills</div><div class="v good">${s.my_kills}</div></div>
        <div class="stat"><div class="k">Deaths</div><div class="v bad">${s.my_deaths}</div></div>
        <div class="stat"><div class="k">Time</div><div class="v">${s.in_battle ? mmss(s.battle_time_s) : "—"}</div></div>
      </div>
      <div style="margin-top:10px">${s.alerts.map((a) => `<div class="alert ${a.level}">${esc(a.text)}</div>`).join("") || `<span class="muted small">No alerts.</span>`}</div>
    </section>

    <section class="card span-4">
      <h2>Second screen</h2>
      <p class="small">Open on your phone or tablet (same Wi-Fi):</p>
      ${lan ? `<p class="mono">${esc(lan)}map<br>${esc(lan)}gauges</p>` : `<p class="muted small">Turn on LAN access in Settings to use the phone map.</p>`}
      <p class="small muted">Lights: ${s.lights.wooting_connected ? "Wooting connected" : s.lights.wooting_error ? `Wooting: ${esc(s.lights.wooting_error)}` : "off"} · BR data ${esc(s.db_generated || "bundled")} (${s.db_vehicles} vehicles)</p>
    </section>

    ${f ? `<section class="card span-12">
      <h2>Flight</h2>
      <div class="stats">
        <div class="stat"><div class="k">TAS</div><div class="v">${num(f.tas_kmh)}<span class="small muted"> km/h</span></div></div>
        <div class="stat"><div class="k">Altitude</div><div class="v">${num(f.alt_m)}<span class="small muted"> m</span></div></div>
        <div class="stat"><div class="k">Climb</div><div class="v">${num(f.vy_ms, 1)}<span class="small muted"> m/s</span></div></div>
        <div class="stat"><div class="k">Energy height</div><div class="v">${num(f.energy_height_m)}<span class="small muted"> m</span></div></div>
        <div class="stat"><div class="k">Energy rate</div><div class="v ${f.energy_rate_ms != null && f.energy_rate_ms < 0 ? "bad" : "good"}">${num(f.energy_rate_ms, 1)}</div></div>
        <div class="stat"><div class="k">Turn</div><div class="v">${num(f.turn_rate_dps, 1)}<span class="small muted"> °/s</span></div></div>
        <div class="stat"><div class="k">G</div><div class="v">${num(f.ny, 1)}</div></div>
        <div class="stat"><div class="k">WEP</div><div class="v ${f.wep_active ? "warn" : ""}">${f.wep_active ? mmss(f.wep_elapsed_s) : "off"}${f.wep_limit_s ? `<span class="small muted"> / ${mmss(f.wep_limit_s)}</span>` : ""}</div></div>
        <div class="stat"><div class="k">Water / Oil</div><div class="v">${num(f.water_c)} / ${num(f.oil_c)}</div></div>
        <div class="stat"><div class="k">Fuel left</div><div class="v">${num(f.fuel_minutes, 1)}<span class="small muted"> min</span></div></div>
        <div class="stat"><div class="k">To base · ${num(f.base_distance_km, 1)} km</div><div class="v">${num(f.time_to_base_min, 1)}<span class="small muted"> min</span></div></div>
      </div>
    </section>` : ""}

    <section class="card span-6"><h2>Your team ${s.lineup.friendly.length ? `<span class="pill">${s.lineup.friendly.length}</span>` : ""}</h2>${lineupTable(s.lineup.friendly)}</section>
    <section class="card span-6"><h2>Enemy team ${s.lineup.enemy.length ? `<span class="pill">${s.lineup.enemy.length}</span>` : ""}</h2>${lineupTable(s.lineup.enemy)}</section>
    ${s.lineup.unknown.length ? `<section class="card span-12"><h2>Team not known yet</h2>${lineupTable(s.lineup.unknown)}<p class="small muted">Sides are worked out from who killed whom. These players aren't linked to you or a friend yet.</p></section>` : ""}

    <section class="card span-6"><h2>Kill feed</h2>
      <ul class="feed">${s.killfeed.map((k) => `<li class="${k.by_me ? "by-me" : k.on_me ? "on-me" : ""}">${esc(k.text)}</li>`).join("") || `<li class="muted">—</li>`}</ul>
    </section>
    <section class="card span-6 chat"><h2>Chat</h2>
      <ul class="feed">${s.chat.slice().reverse().map((c) => `<li><b class="${c.enemy ? "bad" : ""}">${esc(c.sender)}</b> <span class="muted small">[${esc(c.mode)}]</span> ${esc(c.text)}${c.translated ? `<span class="tr">→ ${esc(c.translated)}</span>` : ""}</li>`).join("") || `<li class="muted">—</li>`}</ul>
    </section>
  </div>`;
}

// ------------------------------------------------------------------ stats
async function renderStats() {
  app.innerHTML = `<p class="muted">Loading…</p>`;
  type K = { name: string; count: number; vehicle: string | null };
  const s = await api<{
    matches: number; total_minutes: number; kills: number; deaths: number;
    per_vehicle: { vehicle: string; matches: number; kills: number; deaths: number; kd: number }[];
    top_killers: K[]; top_killer_vehicles: K[]; victims_vehicles: K[];
  }>("/api/stats");
  const list = (rows: K[], withVehicle = false) =>
    rows.length
      ? `<table>${rows.map((r) => `<tr><td>${esc(r.name)}${withVehicle && r.vehicle ? ` <span class="muted small">(${esc(r.vehicle)})</span>` : ""}</td><td class="num">${r.count}</td></tr>`).join("")}</table>`
      : `<p class="muted small">No data yet.</p>`;
  app.innerHTML = `<div class="grid">
    <section class="card span-12"><h2>Totals</h2><div class="stats">
      <div class="stat"><div class="k">Battles</div><div class="v">${s.matches}</div></div>
      <div class="stat"><div class="k">Hours</div><div class="v">${(s.total_minutes / 60).toFixed(1)}</div></div>
      <div class="stat"><div class="k">Kills</div><div class="v good">${s.kills}</div></div>
      <div class="stat"><div class="k">Deaths</div><div class="v bad">${s.deaths}</div></div>
      <div class="stat"><div class="k">K/D</div><div class="v">${(s.deaths ? s.kills / s.deaths : s.kills).toFixed(2)}</div></div>
    </div></section>
    <section class="card span-12"><h2>By vehicle</h2>
      ${s.per_vehicle.length ? `<table><tr><th>Vehicle</th><th class="num">Battles</th><th class="num">Kills</th><th class="num">Deaths</th><th class="num">K/D</th></tr>
      ${s.per_vehicle.map((v) => `<tr><td>${esc(v.vehicle)}</td><td class="num">${v.matches}</td><td class="num">${v.kills}</td><td class="num">${v.deaths}</td><td class="num">${v.kd.toFixed(2)}</td></tr>`).join("")}</table>` : `<p class="muted small">Play a battle to start collecting stats.</p>`}
    </section>
    <section class="card span-4"><h2>Who kills you most</h2>${list(s.top_killers, true)}</section>
    <section class="card span-4"><h2>Vehicles that kill you most</h2>${list(s.top_killer_vehicles)}</section>
    <section class="card span-4"><h2>Vehicles you destroy most</h2>${list(s.victims_vehicles)}</section>
  </div>`;
}

// ------------------------------------------------------------------ matches
type MatchRow = { id: number; started_at: string; duration_s: number | null; army: string | null; vehicles: string; kills: number; deaths: number; tier_label: string | null };

async function renderMatches() {
  app.innerHTML = `<p class="muted">Loading…</p>`;
  const rows = await api<MatchRow[]>("/api/matches?limit=200");
  app.innerHTML = `<div class="grid">
    <section class="card span-12"><h2>Recorded battles</h2>
    ${rows.length ? `<table><tr><th>When</th><th>Type</th><th>Vehicles</th><th class="num">K</th><th class="num">D</th><th class="num">Length</th><th>Matchmaking</th></tr>
    ${rows.map((m) => `<tr class="click" data-id="${m.id}"><td>${new Date(m.started_at).toLocaleString()}</td><td>${esc(m.army ?? "?")}</td><td>${esc(m.vehicles || "—")}</td><td class="num">${m.kills}</td><td class="num">${m.deaths}</td><td class="num">${m.duration_s ? mmss(m.duration_s) : "—"}</td><td class="small">${esc(m.tier_label ?? "")}</td></tr>`).join("")}</table>` : `<p class="muted small">No battles recorded yet.</p>`}
    </section><div id="detail" class="span-12"></div></div>`;
  app.querySelectorAll<HTMLElement>("tr.click").forEach((tr) => tr.addEventListener("click", () => showMatch(+tr.dataset.id!)));
}

async function showMatch(id: number) {
  type S = { t: number; x: number | null; y: number | null; alt: number | null; tas: number | null; energy: number | null; throttle: number | null };
  type E = { t: number; action: string; actor: string; actor_vehicle: string; target: string | null; target_vehicle: string | null; raw: string; by_me: boolean; on_me: boolean };
  const d = await api<{ match: MatchRow; samples: S[]; events: E[] }>(`/api/matches/${id}`);
  const el = document.getElementById("detail")!;
  const air = d.match.army === "air";
  el.innerHTML = `<section class="card">
    <div class="row"><h2 class="grow" style="margin:0">Battle #${id} · ${esc(d.match.vehicles)}</h2>
    ${info?.is_local ? `<button class="danger" id="del">Delete</button>` : ""}</div>
    <canvas class="chart" id="ch"></canvas>
    <div class="grid" style="margin-top:12px">
      <div class="span-4"><canvas id="track" style="width:100%;aspect-ratio:1;border-radius:8px"></canvas></div>
      <div class="span-8"><ul class="feed">${d.events.filter((e) => e.action !== "achievement").map((e) => `<li class="${e.by_me ? "by-me" : e.on_me ? "on-me" : ""}"><span class="mono muted">${mmss(e.t)}</span> ${esc(e.raw)}</li>`).join("") || "<li class=muted>No kill-feed events.</li>"}</ul></div>
    </div></section>`;
  const xs = d.samples.map((s) => s.t);
  const markers = d.events
    .filter((e) => (e.action === "destroyed" || e.action === "shot_down") && (e.by_me || e.on_me))
    .map((e) => ({
      x: e.t,
      color: e.by_me ? "#44c97a" : "#ff5a4f",
      label: e.by_me ? `kill: ${e.target_vehicle ?? e.target}` : `killed by ${e.actor_vehicle}`,
    }));
  lineChart(
    document.getElementById("ch") as HTMLCanvasElement,
    xs,
    air
      ? [
          { name: "Altitude", color: "#4d8dff", values: d.samples.map((s) => s.alt), unit: "m" },
          { name: "Speed", color: "#f2b134", values: d.samples.map((s) => s.tas), unit: "km/h" },
          { name: "Energy", color: "#a27cff", values: d.samples.map((s) => s.energy), unit: "m" },
        ]
      : [{ name: "Speed", color: "#f2b134", values: d.samples.map((s) => s.tas), unit: "km/h" }],
    markers,
  );
  trackChart(document.getElementById("track") as HTMLCanvasElement, d.samples);
  document.getElementById("del")?.addEventListener("click", async () => {
    if (!confirm("Delete this battle from your history?")) return;
    await api(`/api/matches/${id}/delete`, { method: "POST" });
    renderMatches();
  });
  el.scrollIntoView({ behavior: "smooth" });
}

// ------------------------------------------------------------------ perf
function perfTable(p: Perf) {
  const bands = Object.values(p.bands).sort((a, b) => a.alt_m - b.alt_m);
  return `<div class="stats" style="margin-bottom:10px">
    <div class="stat"><div class="k">Top speed @ ${num(p.top_speed_alt_m)} m</div><div class="v">${num(p.top_speed_kmh)}<span class="small muted"> km/h</span></div></div>
    <div class="stat"><div class="k">Best turn</div><div class="v">${num(p.best_turn_time_s, 1)}<span class="small muted"> s</span></div></div>
    <div class="stat"><div class="k">Longest WEP</div><div class="v">${p.wep_longest_s != null ? mmss(p.wep_longest_s) : "—"}</div></div>
    ${Object.entries(p.time_to_alt_s).slice(0, 6).map(([a, t]) => `<div class="stat"><div class="k">To ${(+a / 1000).toFixed(0)} km</div><div class="v">${mmss(t)}</div></div>`).join("")}
  </div>
  <table><tr><th>Altitude</th><th class="num">Max TAS (km/h)</th><th class="num">Sustained climb (m/s)</th></tr>
  ${bands.map((b) => `<tr><td>${b.alt_m.toFixed(0)}–${(b.alt_m + 500).toFixed(0)} m</td><td class="num">${num(b.max_tas_kmh)}</td><td class="num">${num(b.best_climb_ms, 1)}</td></tr>`).join("")}</table>`;
}

function renderPerfLive() {
  const el = document.getElementById("perfLive");
  if (!el || !snap) return;
  const btn = document.getElementById("testBtn") as HTMLButtonElement | null;
  if (btn) btn.textContent = snap.test_mode ? "Stop test mode" : "Start test mode";
  el.innerHTML = snap.test_mode
    ? snap.test_perf ? perfTable(snap.test_perf) : `<p class="muted small">Test mode is on. Spawn in an aircraft (a test flight is ideal) and fly: climb on WEP, run level at different altitudes, do a full sustained turn.</p>`
    : `<p class="muted small">Test mode is off.</p>`;
}

async function renderPerf() {
  const all = await api<{ vehicle_id: string; vehicle_name: string; updated_at: string; data: Perf }[]>("/api/perf");
  app.innerHTML = `<div class="grid">
    <section class="card span-12"><div class="row"><h2 class="grow" style="margin:0">Test-flight analyzer</h2>
      ${info?.is_local ? `<button class="primary" id="testBtn">…</button>` : ""}</div>
      <p class="small muted">While test mode is on, every flight measures top speed and sustained climb per 500 m band, best turn time, time to altitude and how long WEP lasts. Results are merged per aircraft, and the WEP time feeds the in-battle WEP warning.</p>
      <div id="perfLive"></div>
    </section>
    ${all.map((p) => `<section class="card span-6"><h2>${esc(p.vehicle_name)} <span class="muted small">· ${new Date(p.updated_at).toLocaleDateString()}</span></h2>${perfTable(p.data)}</section>`).join("")}
  </div>`;
  document.getElementById("testBtn")?.addEventListener("click", async () => {
    await api("/api/test-mode", { method: "POST", body: JSON.stringify({ on: !snap?.test_mode }) });
  });
  renderPerfLive();
}

// ------------------------------------------------------------------ settings
type Cfg = Record<string, any>;
const field = (path: string, label: string, type: "text" | "number" | "check" | "select" | "password" = "text", hint = "", opts: [string, string][] = []) => ({ path, label, type, hint, opts });
const FIELDS: [string, ReturnType<typeof field>[]][] = [
  ["You", [
    field("player_name", "In-game nickname", "text", "Exactly as in the kill feed, without squadron tag."),
    field("friends", "Friends / squadmates", "text", "Comma-separated. Always counted as your team."),
    field("mode", "Game mode", "select", "Which BR column to use.", [["arcade", "Arcade"], ["realistic", "Realistic"], ["simulator", "Simulator"]]),
    field("lineup_br_override", "Lineup BR override", "number", "Leave empty to use the highest vehicle you spawn in. Set it if your lineup has a higher BR than what you fly/drive."),
  ]],
  ["Connection", [
    field("game_url", "Game API URL", "text", "Normally http://127.0.0.1:8111"),
    field("server_port", "Companion port", "number", "Restart the app after changing."),
    field("lan_access", "Allow phone / tablet on Wi-Fi", "check", "Restart the app after changing. Settings stay editable only on this PC."),
    field("raw_capture", "Raw capture (debug)", "check", "Saves every raw game API response during battles to the captures folder, to replay with wt-mock --replay and turn into tests. Roughly 2 MB per minute of battle."),
  ]],
  ["Alerts", [
    field("alerts.water_temp_warn_c", "Water temp limit (°C)", "number"),
    field("alerts.oil_temp_warn_c", "Oil temp limit (°C)", "number"),
    field("alerts.wep_warn_s", "Default WEP limit (s)", "number", "Used when no test-flight measurement exists for the aircraft."),
    field("alerts.fuel_margin", "Fuel safety factor", "number", "Warn when fuel time < time to base × this."),
    field("alerts.sound", "Sound on critical alerts (overlay)", "check"),
  ]],
  ["Discord", [
    field("discord.enabled", "Post match summaries", "check"),
    field("discord.webhook_url", "Webhook URL", "password", "Server Settings → Integrations → Webhooks → New Webhook → Copy URL."),
    field("discord.bot_name", "Bot name", "text"),
  ]],
  ["Lights", [
    field("lights.wooting", "Wooting keyboard RGB", "check", "Needs wooting-rgb-sdk.dll next to the app (or a full path below)."),
    field("lights.wooting_dll", "Wooting SDK DLL", "text"),
    field("lights.webhook", "Smart-light webhook", "check", 'POSTs {"state": "hit|overheat|low_fuel|wep|idle"}, e.g. to a Home Assistant webhook.'),
    field("lights.webhook_url", "Webhook URL", "text"),
  ]],
  ["Chat translator", [
    field("translator.provider", "Provider", "select", "", [["none", "Off"], ["libretranslate", "LibreTranslate"], ["deepl", "DeepL"]]),
    field("translator.url", "LibreTranslate URL", "text"),
    field("translator.api_key", "API key", "password"),
    field("translator.target", "Translate into", "text", "Language code, e.g. en or pt."),
  ]],
  ["Overlay", [
    field("overlay.show_tier", "Tier badge", "check"),
    field("overlay.show_alerts", "Alerts", "check"),
    field("overlay.show_flight", "Energy / turn / WEP", "check"),
    field("overlay.show_fuel", "Fuel & time to base", "check"),
    field("overlay.show_lineup", "Enemy lineup", "check"),
    field("overlay.show_chat", "Translated chat", "check"),
    field("overlay.scale", "Scale", "number"),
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
    app.innerHTML = `<div class="banner">Settings can only be changed on the PC running WT Companion.</div>`;
    return;
  }
  const cfg = await api<Cfg>("/api/config");
  app.innerHTML = `<form class="settings" id="f">
    ${FIELDS.map(([legend, fs]) => `<fieldset><legend>${legend}</legend>${fs.map((f) => {
      const v = getPath(cfg, f.path);
      const id = `f_${f.path.replace(/\./g, "_")}`;
      let input = "";
      if (f.type === "check") input = `<input type="checkbox" id="${id}" ${v ? "checked" : ""}>`;
      else if (f.type === "select") input = `<select id="${id}">${f.opts.map(([k, l]) => `<option value="${k}" ${v === k ? "selected" : ""}>${l}</option>`).join("")}</select>`;
      else input = `<input id="${id}" type="${f.type === "number" ? "number" : f.type}" step="any" value="${esc(Array.isArray(v) ? v.join(", ") : v ?? "")}">`;
      return `<label class="${f.type === "check" ? "check" : ""}">${f.label}${input}</label>${f.hint ? `<div class="hint">${esc(f.hint)}</div>` : ""}`;
    }).join("")}</fieldset>`).join("")}
    <div class="row">
      <button class="primary" type="submit">Save</button>
      <button type="button" id="dtest">Send Discord test</button>
      <button type="button" id="brref">Update BR data</button>
      <span class="small muted">Data folder: <span class="mono">${esc(info?.data_dir ?? "")}</span></span>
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
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    try {
      const c = collect();
      await api("/api/config", { method: "PUT", body: JSON.stringify(c) });
      toast("Saved.");
    } catch (err) { toast(`Save failed: ${err}`); }
  });
  document.getElementById("dtest")!.addEventListener("click", async () => {
    try {
      await api("/api/config", { method: "PUT", body: JSON.stringify(collect()) });
      await api("/api/discord/test", { method: "POST" });
      toast("Test message sent to Discord.");
    } catch (err) { toast(`Discord failed: ${err}`); }
  });
  document.getElementById("brref")!.addEventListener("click", async () => {
    toast("Downloading the latest BR data…");
    try {
      const r = await api<{ vehicles: number }>("/api/brdb/refresh", { method: "POST" });
      toast(`BR data updated: ${r.vehicles} vehicles.`);
    } catch (err) { toast(`Update failed: ${err}`); }
  });
}

render();
