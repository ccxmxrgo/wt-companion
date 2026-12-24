// Transparent in-game overlay. Runs in the Tauri overlay window (click-through)
// or in any browser source (OBS, a second monitor). Widgets only use data the
// game's own API exposes about you or the kill feed — no ESP.
//
// Layout: the widgets stack in one column on a screen edge (Settings → Overlay),
// away from the game's own HUD in the corners, the top-centre score and the
// bottom-centre weapons. A widget dragged in layout mode keeps its own place.

import { br, C, FONT, esc, gameText, live, mmss, num, tierShort, tierState, vname, type Snapshot, climbText } from "./common";

const css = `
body.overlay { margin: 0; font: 500 14px/1.3 ${FONT}; color: ${C.ink}; -webkit-font-smoothing: antialiased; --bg: .8; }
.col { position: absolute; display: grid; gap: 6px; justify-items: start; }
.col.right { justify-items: end; }
.w { padding: 8px 11px; border-radius: 10px; border: 1px solid rgba(255,255,255,.14); background: rgba(15,16,17,var(--bg)); white-space: nowrap; user-select: none; text-shadow: 0 1px 2px rgba(0,0,0,.75); }
.w.free { position: absolute; }
.edit .w { outline: 2px dashed ${C.lavInk}; outline-offset: 2px; cursor: move; }
.edit::before { content: "Drag a widget to give it its own place, double-click it to put it back in the column. Choose Lock overlay in the tray menu when done.";
  position: fixed; top: 12px; left: 50%; transform: translateX(-50%); background: ${C.lav}; color: #fff;
  padding: 10px 16px; border-radius: 10px; font: 500 14px/1.2 ${FONT}; white-space: nowrap; }
.fig { font-weight: 600; font-variant-numeric: tabular-nums; letter-spacing: -.01em; }
.lab { font: 400 13px/1.2 ${FONT}; color: ${C.ink2}; }
/* The verdict: --vc is the state colour. A partial uptier is framed, the others
   also tint the plate, so the grade reads before the words do. These
   plates ignore the opacity setting: coloured text needs the dark behind it. */
.w.tier { --vc: ${C.ink3}; }
.w.tier[data-state="part"], .w.tier[data-state="up"] { --vc: ${C.yellow}; }
.w.tier[data-state="full"] { --vc: ${C.red}; }
.w.tier[data-state="down"] { --vc: ${C.green}; }
.w.tier[data-state="part"] { border-color: var(--vc); background: rgba(15,16,17,.92); }
.w.tier[data-state="up"], .w.tier[data-state="full"], .w.tier[data-state="down"] { border-color: var(--vc);
  background: color-mix(in srgb, color-mix(in srgb, var(--vc) 18%, ${C.s1}) 92%, transparent); }
.w.tier[data-state="full"] { box-shadow: inset 0 0 0 1px var(--vc); }
.tier .v { display: flex; align-items: center; gap: 8px; font-size: 22px; line-height: 1.1; font-weight: 600; letter-spacing: -.02em; }
.tier .v::before { content: ""; flex: none; box-sizing: border-box; width: 12px; height: 12px; border-radius: 50%; border: 2px solid var(--vc); }
.tier[data-state="up"] .v::before, .tier[data-state="full"] .v::before, .tier[data-state="down"] .v::before { background: var(--vc); }
.tier[data-state="part"] .v, .tier[data-state="up"] .v { color: ${C.yellow}; }
.tier[data-state="full"] .v { color: #ff9090; }
.tier[data-state="down"] .v { color: #7be396; }
.tier .sub { margin-top: 4px; font-size: 13px; line-height: 1.2; font-variant-numeric: tabular-nums; color: ${C.ink2}; }
.w.tier.mini { padding: 4px 10px 4px 8px; border-radius: 999px; }
.tier.mini .v { gap: 7px; font-size: 14px; line-height: 1.25; letter-spacing: -.01em; }
.tier.mini .v::before { width: 9px; height: 9px; }
.tier.mini .sub { display: none; }
/* Alerts keep a solid fill: they have to be caught in the middle of a fight. */
.w.alerts { padding: 0; border: 0; border-radius: 0; background: none; display: grid; gap: 6px; justify-items: inherit; text-shadow: none; }
.alert { padding: 7px 12px; border-radius: 10px; border: 1px solid rgba(255,255,255,.14); font: 600 16px/1.2 ${FONT}; letter-spacing: -.01em; background: rgba(15,16,17,var(--bg)); }
.alert.warn { background: ${C.yellow}; border-color: ${C.yellow}; color: ${C.onColor}; }
.alert.critical { background: ${C.red}; border-color: ${C.red}; color: ${C.onColor}; animation: blink .9s steps(2) infinite; }
@keyframes blink { 50% { opacity: .45; } }
.grid2 { display: grid; grid-template-columns: auto auto; gap: 3px 14px; align-items: baseline; }
.grid2 .fig { font-size: 16px; line-height: 1.15; text-align: right; }
.grid2 .fig small { font-size: 12px; font-weight: 400; letter-spacing: 0; color: ${C.ink2}; margin-left: 3px; }
.grid2 .wep { color: ${C.yellow}; }
.grid2 .neg { color: #ff8080; }
.lineup .hd { display: flex; justify-content: space-between; gap: 16px; margin-bottom: 4px; }
.lineup .r { display: grid; grid-template-columns: 8px 32px auto; gap: 7px; align-items: center; padding: 1px 0; font-size: 13px; }
.lineup .r i { width: 8px; height: 8px; border-radius: 50%; background: ${C.red}; }
.lineup .r .fig { font-size: 14px; text-align: right; }
.lineup .r.below { color: ${C.ink2}; }
.lineup .r.below i { background: none; box-shadow: inset 0 0 0 1.5px ${C.red}; }
.w.chat { max-width: 460px; white-space: normal; display: grid; gap: 3px; }
.spots .r { display: flex; gap: 14px; margin-top: 4px; align-items: baseline; }
.spots .fig { font-size: 19px; line-height: 1.1; margin-right: 4px; }
.spots .fig.sub { font-size: 15px; }
.spots .r .lab { min-width: 44px; }
.spots .you { color: ${C.yellow}; }
.spots .foe { color: #ff8080; }
.chat .l { font-size: 13px; }
.chat .s { color: ${C.blue}; font-weight: 600; }
@media (prefers-reduced-motion: reduce) { .alert.critical { animation: none; } }
`;
const style = document.createElement("style");
style.textContent = css;
document.head.append(style);

const root = document.getElementById("root")!;
const col = document.createElement("div");
col.className = "col";
root.append(col);

// Alerts first: a new engine or fuel warning outranks a verdict you have already read.
const ORDER = ["alerts", "tier", "spots", "flight", "fuel", "lineup", "chat"] as const;
/** Below this the plates let bright sky through the labels. */
const MIN_OPACITY = 0.6;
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
  } else if (el.parentElement !== col) {
    el.classList.remove("free");
    el.style.left = el.style.top = "";
    // Keep the column in ORDER without moving widgets that are already in place
    // (moving a node restarts its animations).
    const after = ORDER.slice(ORDER.indexOf(id as typeof ORDER[number]) + 1);
    const next = [...col.children].find((c) => after.includes((c as HTMLElement).dataset.id as typeof ORDER[number]));
    col.insertBefore(el, next ?? null);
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
  document.body.style.zoom = String(o.scale || 1);
  document.body.style.setProperty("--bg", String(Math.min(1, Math.max(MIN_OPACITY, o.opacity ?? 0.8))));
  const right = o.anchor === "right";
  col.classList.toggle("right", right);
  col.style.left = right ? "" : "20px";
  col.style.right = right ? "20px" : "";
  // The flight instruments and the chat share this edge, so each HUD has its own height.
  const topPct = s.flying ? o.top_pct_air ?? 60 : o.top_pct ?? 50;
  col.style.top = `${Math.min(85, Math.max(0, topPct))}vh`;
  const show = s.in_battle || edit;
  if (!show) { clearWidgets(); tierKey = ""; return; }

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
    const sub = t.status === "too_early" ? `You ${br(t.my_br)} · top ${top} · ${t.seen} counted` : `You ${br(t.my_br)} · top ${t.status === "uptier" ? `≥ ${br(t.top_min)}` : top} · ${t.seen} counted`;
    tierHtml = `<div class="v">${esc(head)}</div><div class="sub">${esc(sub)}</div>`;
    const key = `${s.match_id}|${state}|${head}`;
    if (key !== tierKey) { tierKey = key; tierSince = Date.now(); }
    mini = !edit && Date.now() - tierSince > SHRINK_AFTER_MS;
  }

  const alerts = o.show_alerts ? s.alerts.map((a) => `<div class="alert ${a.level}">${esc(a.text)}</div>`).join("") : "";
  const crit = s.alerts.filter((a) => a.level === "critical").map((a) => a.code).join(",");
  if (crit && crit !== lastCritical && soundOn) beep();
  lastCritical = crit;

  const f = s.flight;
  const v = (x: string, unit = "", cls = "") => `<span class="fig ${cls}">${x}${unit ? `<small>${unit}</small>` : ""}</span>`;
  const flight = o.show_flight && f
    ? `<div class="grid2">
        <span class="lab">Energy</span>${v(num(f.energy_height_m), "m")}
        <span class="lab">Energy rate</span>${v(num(f.energy_rate_ms, 1), "m/s", f.energy_rate_ms != null && f.energy_rate_ms < 0 ? "neg" : "")}
        ${f.climb ? ((c) => `<span class="lab">${c.label}</span>${v(num(f.climb!.ias_kmh), c.unit, c.off ? "wep" : "")}`)(climbText(f.climb)) : ""}
        <span class="lab">Turn</span>${v(num(f.turn_rate_dps, 1), "°/s")}${f.turn_time_s ? `<span class="lab">Full turn</span>${v(num(f.turn_time_s, 0), "s")}` : ""}
        ${f.wep_active ? `<span class="lab">WEP</span>${v(mmss(f.wep_elapsed_s) + (f.wep_limit_s ? ` / ${mmss(f.wep_limit_s)}` : ""), "", "wep")}` : ""}
      </div>`
    : "";
  const fuel = o.show_fuel && f && (f.fuel_minutes != null || f.time_to_base_min != null)
    ? `<div class="grid2"><span class="lab">Fuel</span>${v(num(f.fuel_minutes, 1), "min")}<span class="lab">Base · ${num(f.base_distance_km, 1)} km</span>${v(num(f.time_to_base_min, 1), "min")}</div>`
    : "";
  const mine = t.my_br;
  const enemies = s.lineup.enemy.slice().sort((a, b) => (b.br ?? -1) - (a.br ?? -1)).slice(0, 8);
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

  widget("alerts", alerts, edit && o.show_alerts);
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
