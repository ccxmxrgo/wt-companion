// Transparent in-game overlay. Runs in the Tauri overlay window (click-through)
// or in any browser source (OBS, a second monitor). Widgets only use data the
// game's own API exposes about you or the kill feed — no ESP.

import { br, esc, live, mmss, num, tierShort, type Snapshot } from "./common";

const css = `
body.overlay { margin: 0; font: 600 14px/1.3 system-ui, "Segoe UI", sans-serif; color: #fff; }
.w { position: absolute; padding: 6px 10px; border-radius: 8px; background: rgba(10,12,16,.55);
     text-shadow: 0 1px 2px #000; white-space: nowrap; user-select: none; }
.edit .w { outline: 2px dashed #f2b134; cursor: move; background: rgba(40,30,0,.6); }
.edit::before { content: "Overlay layout mode — drag widgets, then choose 'Lock overlay' in the tray menu";
  position: fixed; top: 8px; left: 50%; transform: translateX(-50%); background: #f2b134; color: #1a1300;
  padding: 6px 12px; border-radius: 8px; font-weight: 700; }
.tier { font-size: 18px; letter-spacing: .04em; }
.tier.bad { color: #ff6b61; } .tier.warn { color: #ffcc4d; } .tier.good { color: #5fe08f; } .tier.muted { color: #c9d1d9; }
.sub { font-size: 11px; font-weight: 500; opacity: .8; }
.alert { padding: 2px 0; }
.alert.critical { color: #ff6b61; animation: blink 0.8s steps(2) infinite; }
.alert.warn { color: #ffcc4d; }
@keyframes blink { 50% { opacity: .35; } }
.grid2 { display: grid; grid-template-columns: auto auto; gap: 0 10px; }
.grid2 span:nth-child(odd) { opacity: .7; font-weight: 500; }
.mono { font-family: ui-monospace, Consolas, monospace; }
.wep { color: #66b3ff; }
.lineup { font-size: 12px; font-weight: 500; }
.lineup b { color: #ff8a80; }
.chat { font-size: 12px; font-weight: 500; max-width: 520px; white-space: normal; }
.chat .s { color: #f2b134; }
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

function widget(id: string, html: string, edit: boolean) {
  if (!html && !edit) return "";
  const p = pos[id];
  return `<div class="w" data-id="${id}" style="left:${p.x}px;top:${p.y}px">${html || `<span class="sub">${id}</span>`}</div>`;
}

function render(s: Snapshot) {
  const o = s.overlay;
  const edit = s.overlay_edit;
  document.body.classList.toggle("edit", edit);
  document.body.style.zoom = String(o.scale || 1);
  const show = s.in_battle || edit;
  if (!show) { root.innerHTML = ""; return; }

  const t = s.tier;
  const tierCls = { full_uptier: "bad", uptier: "warn", likely_top_tier: "good", too_early: "muted", unknown: "muted" }[t.status];
  const tierHtml = o.show_tier
    ? `<div class="tier ${tierCls}">${tierShort(t)}</div><div class="sub">You ${br(t.my_br)} · top ${t.top_min == null ? "?" : br(t.top_min)} · ${t.seen} seen</div>`
    : "";

  const alerts = o.show_alerts ? s.alerts.map((a) => `<div class="alert ${a.level}">${esc(a.text)}</div>`).join("") : "";
  const crit = s.alerts.filter((a) => a.level === "critical").map((a) => a.code).join(",");
  if (crit && crit !== lastCritical && soundOn) beep();
  lastCritical = crit;

  const f = s.flight;
  const flight = o.show_flight && f
    ? `<div class="grid2 mono">
        <span>E-height</span><span>${num(f.energy_height_m)} m</span>
        <span>E-rate</span><span>${num(f.energy_rate_ms, 1)} m/s</span>
        <span>Climb</span><span>${num(f.vy_ms, 1)} m/s</span>
        <span>Turn</span><span>${num(f.turn_rate_dps, 1)} °/s${f.turn_time_s ? ` (${num(f.turn_time_s, 0)}s)` : ""}</span>
        <span>WEP</span><span class="${f.wep_active ? "wep" : ""}">${f.wep_active ? mmss(f.wep_elapsed_s) + (f.wep_limit_s ? ` / ${mmss(f.wep_limit_s)}` : "") : "off"}</span>
      </div>`
    : "";
  const fuel = o.show_fuel && f && (f.fuel_minutes != null || f.time_to_base_min != null)
    ? `<div class="grid2 mono"><span>Fuel</span><span>${num(f.fuel_minutes, 1)} min</span><span>Base</span><span>${num(f.time_to_base_min, 1)} min · ${num(f.base_distance_km, 1)} km</span></div>`
    : "";
  const lineup = o.show_lineup && s.lineup.enemy.length
    ? `<div class="lineup">${s.lineup.enemy.slice(0, 12).map((e) => `<div><b>${br(e.br)}</b> ${esc(e.vehicle)} <span class="sub">${esc(e.player)}</span></div>`).join("")}</div>`
    : "";
  const chat = o.show_chat
    ? s.chat.filter((c) => c.translated).slice(-4).map((c) => `<div class="chat"><span class="s">${esc(c.sender)}:</span> ${esc(c.translated)}</div>`).join("")
    : "";

  root.innerHTML =
    widget("tier", tierHtml, edit && o.show_tier) +
    widget("alerts", alerts, edit && o.show_alerts) +
    widget("flight", flight, edit && o.show_flight) +
    widget("fuel", fuel, edit && o.show_fuel) +
    widget("lineup", lineup, edit && o.show_lineup) +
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
