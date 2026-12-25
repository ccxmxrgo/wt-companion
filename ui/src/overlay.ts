// Transparent in-game overlay. Runs in the Tauri overlay window (click-through)
// or in any browser source (OBS, a second monitor). Widgets only use data the
// game's own API exposes about you or the kill feed — no ESP.
//
// Layout: the widgets stack in one column on a screen edge (Settings → Overlay),
// away from the game's own HUD: on the left edge, from the bottom up, the damage
// panel, the chat and the active order; at the top centre the score. The enemy
// list, the only long one, stands beside the column: under it, it would run into
// those. A widget dragged in layout mode keeps its own place.

import "./fonts.css";
import { br, C, FONT, MONO, esc, gameText, live, mmss, num, readyLow, tierShort, tierState, vname, wrongWith, type Snapshot, climbText } from "./common";
import { Callouts } from "./voice";

const PLATE = "10 10 10";
const css = `
body.overlay { margin: 0; font: 400 13px/18px ${MONO}; color: ${C.fg}; --bg: .8; }
.col { position: absolute; display: grid; gap: 4px; justify-items: start; }
.col.right { justify-items: end; }
.col .part { display: grid; gap: 4px; justify-items: start; }
.col.right .part { justify-items: end; }
.col .beside { display: flex; gap: 4px; align-items: flex-start; }
.col.right .beside { flex-direction: row-reverse; }
.col .part:empty { display: none; }
/* Square black plates with a hairline, light enough to find their edge over
   dark ground too. */
.w { padding: 8px 12px; border: 1px solid rgb(245 245 245 / .22); background: rgb(${PLATE} / var(--bg)); white-space: nowrap; user-select: none; text-shadow: 0 1px 2px rgb(0 0 0 / .75); }
.w.free { position: absolute; }
.edit .w { outline: 2px dashed ${C.fg}; outline-offset: 2px; cursor: move; }
.edit::before { content: "Drag a widget to give it its own place, double-click it to put it back in the column. Choose Lock overlay in the tray menu when done.";
  position: fixed; top: 12px; left: 50%; transform: translateX(-50%); background: ${C.fg}; color: ${C.bg};
  padding: 10px 16px; white-space: nowrap; }
.fig { font-family: ${FONT}; font-weight: 600; font-variant-numeric: tabular-nums; }
.lab { font-size: 12px; line-height: 18px; color: #c4c4c4; }
/* The verdict, as on the dashboard: white words, and the square full stop and the
   edge in the state colour (--vc). An uptier colours its number, a full uptier
   everything. These plates ignore the opacity setting: coloured text needs the
   dark behind it. */
.w.tier { --vc: #a0a0a0; background: rgb(${PLATE}); border-color: var(--vc); }
.w.tier[data-state="wait"] { background: rgb(${PLATE} / var(--bg)); border-color: rgb(245 245 245 / .22); }
.w.tier[data-state="part"], .w.tier[data-state="up"] { --vc: ${C.yellow}; }
.w.tier[data-state="full"] { --vc: ${C.red}; }
.w.tier[data-state="down"] { --vc: ${C.green}; }
.w.tier[data-state="full"] { box-shadow: inset 0 0 0 1px var(--vc); }
.tier .v { font: 700 26px/28px ${FONT}; letter-spacing: -.02em; text-transform: lowercase; }
.tier .dot { display: inline-block; width: .2em; height: .2em; margin-left: .08em; background: var(--vc); }
.tier[data-state="part"] .dot { background: none; box-shadow: inset 0 0 0 .05em var(--vc); }
.tier[data-state="up"] .n, .tier[data-state="full"] .v { color: var(--vc); }
.tier .sub { margin-top: 2px; font-size: 12px; line-height: 18px; color: #c4c4c4; }
.w.tier.mini { padding: 3px 9px 4px; }
.tier.mini .v { font-size: 15px; line-height: 18px; letter-spacing: 0; }
.tier.mini .sub { display: none; }
/* Alerts keep a solid fill: they have to be caught in the middle of a fight. */
.w.alerts { padding: 0; border: 0; background: none; display: grid; gap: 4px; justify-items: inherit; text-shadow: none; }
.alert { padding: 7px 12px; border: 1px solid rgb(245 245 245 / .22); font: 700 17px/20px ${FONT}; background: rgb(${PLATE} / var(--bg)); }
.alert.warn { background: ${C.yellow}; border-color: ${C.yellow}; color: ${C.bg}; }
.alert.critical { background: ${C.red}; border-color: ${C.red}; color: ${C.bg}; animation: blink .9s steps(2) infinite; }
@keyframes blink { 50% { opacity: .45; } }
.grid2 { display: grid; grid-template-columns: auto auto; gap: 1px 16px; align-items: baseline; }
.grid2 .fig { font-size: 16px; line-height: 20px; text-align: right; }
.grid2 .fig small { font: 400 12px/18px ${MONO}; color: #c4c4c4; margin-left: 4px; }
.grid2 .wep { color: ${C.yellow}; }
.grid2 .neg { color: #ff8080; }
.w.tank { display: grid; gap: 1px; font: 600 16px/20px ${FONT}; font-variant-numeric: tabular-nums; }
.tank .bad { color: #ff8080; }
.tank .warn { color: ${C.yellow}; }
.lineup .hd { display: flex; justify-content: space-between; gap: 16px; margin-bottom: 2px; }
.lineup .r { display: grid; grid-template-columns: 8px 34px auto; gap: 8px; align-items: center; line-height: 20px; }
.lineup .r i { width: 8px; height: 8px; background: ${C.red}; }
.lineup .r .fig { font-size: 14px; text-align: right; }
.lineup .r.below { color: #c4c4c4; }
.lineup .r.below i { background: none; box-shadow: inset 0 0 0 1.5px ${C.red}; }
.w.chat { max-width: 460px; white-space: normal; display: grid; gap: 3px; }
.spots .r { display: flex; gap: 14px; align-items: baseline; }
.spots .fig { font-size: 20px; line-height: 24px; margin-right: 4px; }
.spots .fig.sub { font-size: 15px; }
.spots .r .lab { min-width: 40px; }
.spots .you { color: ${C.yellow}; }
.spots .foe { color: #ff8080; }
.chat .s { color: ${C.blue}; }
@media (prefers-reduced-motion: reduce) { .alert.critical { animation: none; } }
`;
const style = document.createElement("style");
style.textContent = css;
document.head.append(style);

const root = document.getElementById("root")!;
const box = (cls: string, parent: HTMLElement) => {
  const el = document.createElement("div");
  el.className = cls;
  parent.append(el);
  return el;
};
const col = box("col", root);
// What is wrong right now, over the whole width; then the column with the enemy
// list beside it; then the chat.
const above = box("part", col), beside = box("beside", col), stack = box("part", beside), below = box("part", col);

// Alerts first: a new engine or fuel warning outranks a verdict you have already read.
const ORDER = ["alerts", "tank", "tier", "spots", "flight", "fuel", "lineup", "chat"] as const;
const HOME: Record<typeof ORDER[number], HTMLElement> = {
  alerts: above, tank: above, tier: stack, spots: stack, flight: stack, fuel: stack, lineup: beside, chat: below,
};
/** How far down the enemy list may reach, in screen heights from where the column
 *  starts. In a tank the active order can begin a little under that. */
const LIST_REACH = 0.14, LIST_REACH_AIR = 0.1;
/** The game's radar in an anti-air vehicle: the top left corner, this much of the
 *  screen height across at most, its frame included. */
const RADAR = 0.44;
/** Its frame and heading, and one row (px). */
const LIST_HEAD = 38, LIST_ROW = 20;
/** Below this the plates let bright sky through the labels. */
const MIN_OPACITY = 0.6;
/** The setting, moved halfway to solid: the plates are black first, and only the
 *  brightest sky shows through a little. */
const plateAlpha = (opacity: number) => 0.5 + Math.min(1, Math.max(MIN_OPACITY, opacity)) / 2;
/** The best-spot widget is for planning your first drive, then it goes away. */
const SPOTS_FOR_S = 90;

// Only widgets the player dragged have a position of their own; the rest stack in
// the column. (The old key stored a position for every widget, so it is not reused.)
type Pos = { x: number; y: number };
const POS_KEY = "overlayPos2";
function loadPos(): Record<string, Pos> {
  try { return JSON.parse(localStorage.getItem(POS_KEY) ?? "{}"); } catch { return {}; }
}
const pos = loadPos();
const savePos = () => { try { localStorage.setItem(POS_KEY, JSON.stringify(pos)); } catch { /* storage unavailable */ } };

// Simple beep for critical alerts (only on rising edge).
let audio: AudioContext | null = null;
let lastCritical = "";
function beep() {
  try {
    audio ??= new AudioContext();
    const o = audio.createOscillator();
    const g = audio.createGain();
    o.frequency.value = 880;
    g.gain.value = 0.08;
    o.connect(g).connect(audio.destination);
    o.start();
    o.stop(audio.currentTime + 0.18);
  } catch { /* autoplay blocked */ }
}

const callouts = new Callouts();
let soundOn = true;
fetch("/api/config").then((r) => r.ok ? r.json() : null).then((c) => { if (c) soundOn = !!c.alerts?.sound; }).catch(() => {});

// Widgets persist between snapshots and only change when their content does,
// so state colours and the critical-alert blink are not restarted every tick.
const els = new Map<string, HTMLDivElement>();
const last = new Map<string, string>();
function clearWidgets() { els.forEach((el) => el.remove()); els.clear(); last.clear(); }

function place(id: string, el: HTMLDivElement) {
  const p = pos[id];
  if (p) {
    if (el.parentElement !== root) root.append(el);
    el.classList.add("free");
    el.style.left = `${p.x}px`;
    el.style.top = `${p.y}px`;
  } else if (el.parentElement !== HOME[id as typeof ORDER[number]]) {
    const home = HOME[id as typeof ORDER[number]];
    el.classList.remove("free");
    el.style.left = el.style.top = "";
    // Keep the column in ORDER without moving widgets that are already in place
    // (moving a node restarts its animations).
    const after = ORDER.slice(ORDER.indexOf(id as typeof ORDER[number]) + 1);
    const next = [...home.children].find((c) => after.includes((c as HTMLElement).dataset.id as typeof ORDER[number]));
    home.insertBefore(el, next ?? null);
  }
}

function widget(id: string, html: string, edit: boolean, state?: string, cls = "") {
  let el = els.get(id);
  if (!html && !edit) { el?.remove(); els.delete(id); last.delete(id); return; }
  if (!el) {
    el = document.createElement("div");
    el.dataset.id = id;
    els.set(id, el);
  }
  const className = `w ${id}${cls ? ` ${cls}` : ""}${pos[id] ? " free" : ""}`;
  if (el.className !== className) el.className = className;
  place(id, el);
  if (state && el.dataset.state !== state) el.dataset.state = state;
  const h = html || `<span class="lab">${id[0].toUpperCase()}${id.slice(1)}</span>`;
  if (last.get(id) !== h) { last.set(id, h); el.innerHTML = h; }
}

// The verdict matters most when it first appears or changes; after that it
// shrinks to a chip so it doesn't sit in the corner of your eye all battle.
const SHRINK_AFTER_MS = 40_000;
let tierKey = "";
let tierSince = 0;

function render(s: Snapshot) {
  const o = s.overlay;
  const edit = s.overlay_edit;
  document.body.classList.toggle("edit", edit);
  const scale = o.scale || 1;
  document.body.style.zoom = String(scale);
  document.body.style.setProperty("--bg", String(plateAlpha(o.opacity ?? 0.8)));
  const right = o.anchor === "right";
  col.classList.toggle("right", right);
  // Each HUD leaves another part of this edge free, so each has its own height.
  const topPct = s.flying ? o.top_pct_air ?? 60 : o.top_pct_ground ?? 6;
  const radar = s.anti_air && !right && topPct < RADAR * 100;
  // The zoom above also stretches vh.
  col.style.left = right ? "" : radar ? `${RADAR * 100 / scale}vh` : "20px";
  col.style.right = right ? "20px" : "";
  col.style.top = `${Math.min(85, Math.max(0, topPct)) / scale}vh`;
  const show = s.in_battle || edit;
  if (!show) { clearWidgets(); tierKey = ""; callouts.update(s, s.voice); return; }

  const t = s.tier;
  const state = tierState(t);
  // A test drive is recognised ~12 s in (no spawn points on the map); until a
  // session is known, hold the verdict back rather than flash one on a test drive.
  const testDrive = s.session === "test_drive" || (s.session === "unknown" && s.battle_time_s < 15);
  let tierHtml = "";
  let mini = false;
  if (o.show_tier && !testDrive && t.status !== "unknown") {
    const top = t.top_min == null ? "?" : t.top_min === t.top_max ? br(t.top_min) : `${br(t.top_min)}–${br(t.top_max)}`;
    const head = tierShort(t);
    const sub = t.status === "too_early" ? `You ${br(t.my_br)} · top ${top} · ${t.seen} seen` : `You ${br(t.my_br)} · top ${t.status === "uptier" ? `≥ ${br(t.top_min)}` : top} · ${t.seen} seen`;
    const words = head.split(" "), end = words.pop()!;
    tierHtml = `<div class="v">${esc(words.join(" "))} <span class="n">${esc(end)}<i class="dot"></i></span></div><div class="sub">${esc(sub)}</div>`;
    const key = `${s.match_id}|${state}|${head}`;
    if (key !== tierKey) { tierKey = key; tierSince = Date.now(); }
    mini = !edit && Date.now() - tierSince > SHRINK_AFTER_MS;
  }

  const alerts = o.show_alerts ? s.alerts.map((a) => `<div class="alert ${a.level}">${esc(a.text)}</div>`).join("") : "";
  const crit = s.alerts.filter((a) => a.level === "critical").map((a) => a.code).join(",");
  // The voice says what is wrong; the beep is for when it doesn't.
  const spoken = callouts.update(s, s.voice);
  if (crit && crit !== lastCritical && soundOn && !spoken) beep();
  lastCritical = crit;

  const f = s.flight;
  const v = (x: string, unit = "", cls = "") => `<span class="fig ${cls}">${x}${unit ? `<small>${unit}</small>` : ""}</span>`;
  // Nothing while the tank is whole: the game's own damage panel shows the rest.
  const broken = o.show_tank && s.tank ? wrongWith(s.tank) : [];
  if (broken.length && s.tank && !s.tank.out && readyLow(s.tank)) broken.push([`Ready ammo ${s.tank.ready} of ${s.tank.ready_max}`, "warn"]);
  const tank = broken.map(([text, cls]) => `<div class="${cls}">${esc(text)}</div>`).join("");
  // What to do with your speed and height, only while it matters: the climb speed
  // while you climb, the turn while you turn. Nothing of it applies to a helicopter.
  const rate = f?.energy_rate_ms ?? 0;
  const rows = f ? [
    f.heli ? "" : `<span class="lab">Energy</span>${v(num(f.energy_height_m), `m · ${Math.abs(rate) < 1 ? "steady" : `${rate < 0 ? "losing" : "gaining"} ${num(Math.abs(rate))} m/s`}`, rate <= -1 ? "neg" : "")}`,
    f.climb?.hint ? ((c) => `<span class="lab">${c.label}</span>${v(num(f.climb!.ias_kmh), c.unit, c.off ? "wep" : "")}`)(climbText(f.climb)) : "",
    !f.heli && f.turn_time_s ? `<span class="lab">Full turn</span>${v(num(f.turn_time_s, 0), "s")}` : "",
    f.wep_active ? `<span class="lab">WEP</span>${v(mmss(f.wep_elapsed_s) + (f.wep_limit_s ? ` / ${mmss(f.wep_limit_s)}` : ""), "", "wep")}` : "",
  ].join("") : "";
  const flight = o.show_flight && rows ? `<div class="grid2">${rows}</div>` : "";
  const fuel = o.show_fuel && f && (f.fuel_minutes != null || f.time_to_base_min != null)
    ? `<div class="grid2"><span class="lab">Fuel</span>${v(num(f.fuel_minutes, 1), "min")}<span class="lab">Base · ${num(f.base_distance_km, 1)} km</span>${v(num(f.time_to_base_min, 1), "min")}</div>`
    : "";
  widget("alerts", alerts, edit && o.show_alerts);
  widget("tank", tank, edit && o.show_tank);
  // The strongest first, as many as fit above what the game has under them. A list
  // you dragged somewhere else has the room for all eight.
  const mine = t.my_br;
  const room = (window.innerHeight * (s.flying ? LIST_REACH_AIR : LIST_REACH)) / scale - above.offsetHeight - LIST_HEAD;
  const fit = pos.lineup ? 8 : Math.min(8, Math.max(3, Math.floor(room / LIST_ROW)));
  const enemies = s.lineup.enemy.slice().sort((a, b) => (b.br ?? -1) - (a.br ?? -1)).slice(0, fit);
  const lineup = o.show_lineup && !testDrive && enemies.length
    ? `<div class="hd"><span class="lab">Enemy</span><span class="lab">${s.lineup.enemy.length} seen</span></div>${enemies.map((e) => `<div class="r ${mine != null && e.br != null && e.br < mine - 0.05 ? "below" : ""}"><i></i><span class="fig">${br(e.br)}</span><span>${vname(e.vehicle)}</span></div>`).join("")}`
    : "";
  const chat = o.show_chat
    ? s.chat.filter((c) => c.translated).slice(-3).map((c) => `<div class="l"><span class="s">${vname(c.sender)}</span> ${gameText(c.translated)}</div>`).join("")
    : "";

  const sp = s.spots;
  // Each side's top 3 squares, best first: a row for yours, a row for the enemy's.
  const spots = o.show_spots && sp && sp.teams.length && s.battle_time_s < SPOTS_FOR_S
    ? `<div class="lab">${esc(sp.name)}${sp.side_label ? ` · you: ${esc(sp.side_label)}` : ""}</div>${sp.teams.map((t) =>
        `<div class="r"><span class="lab">${t.yours == null ? esc(t.label) : t.yours ? "Yours" : "Enemy"}</span>${t.spots.map((r) =>
          `<span class="fig ${t.yours == null ? "" : t.yours ? "you" : "foe"}${r.rank > 1 ? " sub" : ""}">${esc(r.sq)}</span>`).join("")}</div>`).join("")}`
    : "";

  widget("tier", tierHtml, edit && o.show_tier, state, mini ? "mini" : "");
  widget("spots", spots, edit && o.show_spots);
  widget("flight", flight, edit && o.show_flight);
  widget("fuel", fuel, edit && o.show_fuel);
  widget("lineup", lineup, edit && o.show_lineup);
  widget("chat", chat, edit && o.show_chat);
}

// Drag widgets in layout mode; double-click puts one back in the column.
let drag: { id: string; dx: number; dy: number } | null = null;
root.addEventListener("pointerdown", (e) => {
  if (!document.body.classList.contains("edit")) return;
  const w = (e.target as HTMLElement).closest<HTMLElement>(".w");
  if (!w) return;
  const r = w.getBoundingClientRect();
  const z = Number(document.body.style.zoom) || 1;
  drag = { id: w.dataset.id!, dx: e.clientX / z - r.left / z, dy: e.clientY / z - r.top / z };
});
window.addEventListener("pointermove", (e) => {
  if (!drag) return;
  const z = Number(document.body.style.zoom) || 1;
  pos[drag.id] = { x: Math.max(0, e.clientX / z - drag.dx), y: Math.max(0, e.clientY / z - drag.dy) };
  const w = els.get(drag.id);
  if (w) place(drag.id, w);
});
window.addEventListener("pointerup", () => { if (drag) { savePos(); drag = null; } });
root.addEventListener("dblclick", (e) => {
  if (!document.body.classList.contains("edit")) return;
  const w = (e.target as HTMLElement).closest<HTMLElement>(".w");
  if (!w?.dataset.id) return;
  delete pos[w.dataset.id];
  savePos();
  place(w.dataset.id, w as HTMLDivElement);
});

live((s) => { if (!drag) render(s); });
