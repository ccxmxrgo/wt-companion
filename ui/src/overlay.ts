// Transparent in-game overlay. Runs in the Tauri overlay window (click-through)
// or in any browser source (OBS, a second monitor). Widgets only use data the
// game's own API exposes about you or the kill feed — no ESP.

import "./fonts.css";
import { br, esc, gameText, live, mmss, num, tierShort, tierState, type Snapshot } from "./common";

const css = `
body.overlay { margin: 0; font: 500 14px/1.3 Barlow, "Segoe UI", system-ui, sans-serif; color: #e4e6df; -webkit-font-smoothing: antialiased; }
.w { position: absolute; padding: 9px 12px; border-radius: 2px; background: rgba(17,19,21,.82);
     white-space: nowrap; user-select: none; }
.edit .w { outline: 2px dashed #f2c230; outline-offset: 2px; cursor: move; }
.edit::before { content: "Overlay layout mode: drag the widgets, then choose Lock overlay in the tray menu";
  position: fixed; top: 10px; left: 50%; transform: translateX(-50%); background: #f2c230; color: #15130b;
  padding: 8px 14px; border-radius: 2px; font: 700 15px/1 "Barlow Condensed", sans-serif; letter-spacing: .06em; text-transform: uppercase; }
.fig { font-family: "Barlow Condensed", Barlow, sans-serif; font-weight: 600; font-variant-numeric: tabular-nums; }
.lab { font: 600 10.5px/1.2 Barlow, sans-serif; letter-spacing: .12em; text-transform: uppercase; color: #9aa099; }
.w.tier { padding: 10px 14px 11px; background: rgba(34,38,43,.9); transition: background-color 180ms steps(2); }
.w.tier[data-state="up"] { background: #f2c230; color: #15130b; }
.w.tier[data-state="full"] { background: #e5533f; color: #160604; }
.w.tier[data-state="down"] { background: #4cc77f; color: #06140c; }
.tier .v { font: 700 28px/1 "Barlow Condensed", sans-serif; letter-spacing: .02em; text-transform: uppercase; }
.tier .sub { margin-top: 5px; font: 600 13px/1 "Barlow Condensed", sans-serif; letter-spacing: .08em; text-transform: uppercase; opacity: .8; }
.w.alerts { padding: 0; background: none; display: grid; gap: 6px; }
.alert { padding: 8px 12px; border-radius: 2px; font: 700 17px/1.15 "Barlow Condensed", sans-serif; letter-spacing: .03em; text-transform: uppercase; background: rgba(34,38,43,.9); }
.alert.warn { background: #f2c230; color: #15130b; }
.alert.critical { background: #e5533f; color: #160604; animation: blink .9s steps(2) infinite; }
@keyframes blink { 50% { opacity: .45; } }
.grid2 { display: grid; grid-template-columns: auto auto; gap: 4px 14px; align-items: baseline; }
.grid2 .fig { font-size: 19px; line-height: 1; text-align: right; }
.grid2 .fig small { font-size: 12px; color: #9aa099; margin-left: 2px; }
.grid2 .wep { color: #f2c230; }
.grid2 .neg { color: #e5533f; }
.lineup .hd { display: flex; justify-content: space-between; gap: 16px; margin-bottom: 5px; }
.lineup .r { display: grid; grid-template-columns: 3px 34px auto; gap: 8px; align-items: center; padding: 2px 0; font-size: 13px; }
.lineup .r i { width: 3px; height: 15px; background: #e5533f; }
.lineup .r .fig { font-size: 16px; text-align: right; }
.lineup .r.below { color: #9aa099; }
.lineup .r.below i { background: #6d3a33; }
.chat { font-size: 13px; max-width: 520px; white-space: normal; padding: 2px 0; }
.chat .s { color: #f2c230; font-weight: 600; }
@media (prefers-reduced-motion: reduce) { .alert.critical { animation: none; } }
`;
const style = document.createElement("style");
style.textContent = css;
document.head.append(style);

const root = document.getElementById("root")!;

type Pos = { x: number; y: number };
const DEFAULTS: Record<string, Pos> = {
  tier: { x: 20, y: 110 },
  alerts: { x: 20, y: 180 },
  flight: { x: 20, y: 270 },
  fuel: { x: 20, y: 390 },
  lineup: { x: 20, y: 450 },
  chat: { x: 20, y: 720 },
};
function loadPos(): Record<string, Pos> {
  try { return { ...DEFAULTS, ...JSON.parse(localStorage.getItem("overlayPos") ?? "{}") }; }
  catch { return { ...DEFAULTS }; }
}
let pos = loadPos();
const savePos = () => { try { localStorage.setItem("overlayPos", JSON.stringify(pos)); } catch { /* storage unavailable */ } };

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
function widget(id: string, html: string, edit: boolean, state?: string) {
  let el = els.get(id);
  if (!html && !edit) { el?.remove(); els.delete(id); last.delete(id); return; }
  if (!el) {
    el = document.createElement("div");
    el.className = `w ${id}`;
    el.dataset.id = id;
    root.append(el);
    els.set(id, el);
  }
  const p = pos[id];
  el.style.left = `${p.x}px`;
  el.style.top = `${p.y}px`;
  if (state && el.dataset.state !== state) el.dataset.state = state;
  const h = html || `<span class="lab">${id}</span>`;
  if (last.get(id) !== h) { last.set(id, h); el.innerHTML = h; }
}

function render(s: Snapshot) {
  const o = s.overlay;
  const edit = s.overlay_edit;
  document.body.classList.toggle("edit", edit);
  document.body.style.zoom = String(o.scale || 1);
  const show = s.in_battle || edit;
  if (!show) { clearWidgets(); return; }

  const t = s.tier;
  const state = tierState(t);
  const tierHtml = o.show_tier
    ? `<div class="v">${tierShort(t)}</div><div class="sub">You ${br(t.my_br)} · top ${t.top_min == null ? "?" : br(t.top_min)} · ${t.seen} seen</div>`
    : "";

  const alerts = o.show_alerts ? s.alerts.map((a) => `<div class="alert ${a.level}">${esc(a.text)}</div>`).join("") : "";
  const crit = s.alerts.filter((a) => a.level === "critical").map((a) => a.code).join(",");
  if (crit && crit !== lastCritical && soundOn) beep();
  lastCritical = crit;

  const f = s.flight;
  const v = (x: string, unit = "", cls = "") => `<span class="fig ${cls}">${x}${unit ? `<small>${unit}</small>` : ""}</span>`;
  const flight = o.show_flight && f
    ? `<div class="grid2">
        <span class="lab">E-height</span>${v(num(f.energy_height_m), "m")}
        <span class="lab">E-rate</span>${v(num(f.energy_rate_ms, 1), "m/s", f.energy_rate_ms != null && f.energy_rate_ms < 0 ? "neg" : "")}
        <span class="lab">Climb</span>${v(num(f.vy_ms, 1), "m/s")}
        <span class="lab">Turn</span>${v(num(f.turn_rate_dps, 1) + (f.turn_time_s ? ` · ${num(f.turn_time_s, 0)}s` : ""), "°/s")}
        <span class="lab">WEP</span>${v(f.wep_active ? mmss(f.wep_elapsed_s) + (f.wep_limit_s ? ` / ${mmss(f.wep_limit_s)}` : "") : "Off", "", f.wep_active ? "wep" : "")}
      </div>`
    : "";
  const fuel = o.show_fuel && f && (f.fuel_minutes != null || f.time_to_base_min != null)
    ? `<div class="grid2"><span class="lab">Fuel</span>${v(num(f.fuel_minutes, 1), "min")}<span class="lab">Base · ${num(f.base_distance_km, 1)} km</span>${v(num(f.time_to_base_min, 1), "min")}</div>`
    : "";
  const mine = t.my_br;
  const enemies = s.lineup.enemy.slice().sort((a, b) => (b.br ?? -1) - (a.br ?? -1)).slice(0, 12);
  const lineup = o.show_lineup && enemies.length
    ? `<div class="hd"><span class="lab">Enemy</span><span class="lab">${s.lineup.enemy.length} seen</span></div>${enemies.map((e) => `<div class="r ${mine != null && e.br != null && e.br < mine - 0.05 ? "below" : ""}"><i></i><span class="fig">${br(e.br)}</span><span>${esc(e.vehicle)}</span></div>`).join("")}`
    : "";
  const chat = o.show_chat
    ? s.chat.filter((c) => c.translated).slice(-4).map((c) => `<div class="chat"><span class="s">${esc(c.sender)}</span> ${gameText(c.translated)}</div>`).join("")
    : "";

  widget("tier", tierHtml, edit && o.show_tier, state);
  widget("alerts", alerts, edit && o.show_alerts);
  widget("flight", flight, edit && o.show_flight);
  widget("fuel", fuel, edit && o.show_fuel);
  widget("lineup", lineup, edit && o.show_lineup);
  widget("chat", chat, edit && o.show_chat);
}

// Drag widgets in layout mode.
let drag: { id: string; dx: number; dy: number } | null = null;
root.addEventListener("pointerdown", (e) => {
  if (!document.body.classList.contains("edit")) return;
  const w = (e.target as HTMLElement).closest<HTMLElement>(".w");
  if (!w) return;
  const r = w.getBoundingClientRect();
  drag = { id: w.dataset.id!, dx: e.clientX - r.left, dy: e.clientY - r.top };
});
window.addEventListener("pointermove", (e) => {
  if (!drag) return;
  pos[drag.id] = { x: Math.max(0, e.clientX - drag.dx), y: Math.max(0, e.clientY - drag.dy) };
  const w = root.querySelector<HTMLElement>(`.w[data-id="${drag.id}"]`);
  if (w) { w.style.left = `${pos[drag.id].x}px`; w.style.top = `${pos[drag.id].y}px`; }
});
window.addEventListener("pointerup", () => { if (drag) { savePos(); drag = null; } });

live((s) => { if (!drag) render(s); });
