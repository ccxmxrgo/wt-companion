// Big-gauge dashboard for a second monitor or an old tablet.

import "./style.css";
import { esc, live, mmss, tierShort, tierState, type Snapshot } from "./common";

const css = `
#g { display: grid; gap: 16px; padding: 16px; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); }
.gauge { background: var(--plate); border-radius: var(--r); padding: 14px 12px 16px; text-align: center; }
.gauge canvas { width: 100%; aspect-ratio: 1.35; display: block; }
.gauge .t { margin-top: 4px; font: 600 12px/1.2 var(--ui); letter-spacing: .12em; text-transform: uppercase; color: var(--ink-3); }
.head { grid-column: 1 / -1; display: flex; gap: 24px; align-items: center; flex-wrap: wrap; padding: 14px 20px; background: var(--plate); }
.head .v { font: 700 30px/1 var(--fig); letter-spacing: .02em; }
.head .f2 { font: 600 24px/1 var(--fig); font-variant-numeric: tabular-nums; color: var(--ink-2); }
.head .chip { font-size: 18px; padding: 7px 12px; }
.head .idle { font: 600 22px/1 var(--fig); letter-spacing: .05em; text-transform: uppercase; color: var(--ink-2); }
`;
const st = document.createElement("style");
st.textContent = css;
document.head.append(st);

const root = document.getElementById("g")!;

interface G { key: string; title: string; min: number; max: number; unit: string; warn?: number; crit?: number; digits?: number }

const AIR: G[] = [
  { key: "tas", title: "True airspeed", min: 0, max: 900, unit: "km/h" },
  { key: "alt", title: "Altitude", min: 0, max: 10000, unit: "m" },
  { key: "vy", title: "Climb", min: -30, max: 30, unit: "m/s", digits: 1 },
  { key: "ny", title: "G load", min: -3, max: 10, unit: "G", warn: 6, crit: 8, digits: 1 },
  { key: "thr", title: "Throttle", min: 0, max: 110, unit: "%", warn: 100.5 },
  { key: "water", title: "Water temp", min: 40, max: 140, unit: "°C" },
  { key: "oil", title: "Oil temp", min: 30, max: 130, unit: "°C" },
  { key: "fuel", title: "Fuel time", min: 0, max: 30, unit: "min", digits: 1 },
  { key: "energy", title: "Energy height", min: 0, max: 12000, unit: "m" },
  { key: "turn", title: "Turn rate", min: 0, max: 30, unit: "°/s", digits: 1 },
];
const TANK: G[] = [
  { key: "speed", title: "Speed", min: -20, max: 80, unit: "km/h" },
  { key: "rpm", title: "Engine", min: 0, max: 4000, unit: "rpm" },
  { key: "crew", title: "Crew", min: 0, max: 6, unit: "" },
];

let layout = "";
function build(gs: G[], head: string) {
  const key = gs.map((g) => g.key).join(",");
  if (key === layout) { root.querySelector(".head")!.innerHTML = head; return; }
  layout = key;
  root.innerHTML = `<div class="head">${head}</div>` + gs.map((g) => `<div class="gauge"><canvas data-k="${g.key}"></canvas><div class="t">${g.title}</div></div>`).join("");
}

function dial(cv: HTMLCanvasElement, g: G, v: number | null, warnAt?: number, critAt?: number) {
  const dpr = window.devicePixelRatio || 1;
  const W = cv.clientWidth, H = cv.clientHeight;
  cv.width = W * dpr; cv.height = H * dpr;
  const c = cv.getContext("2d")!;
  c.scale(dpr, dpr);
  const cx = W / 2, cy = H * 0.62, r = Math.min(W / 2, H * 0.62) - 10;
  const a0 = Math.PI * 0.8, a1 = Math.PI * 2.2;
  const frac = (x: number) => Math.min(1, Math.max(0, (x - g.min) / (g.max - g.min)));
  c.lineCap = "butt";
  c.lineWidth = 14;
  c.strokeStyle = "#2b3036";
  c.beginPath(); c.arc(cx, cy, r, a0, a1); c.stroke();
  const warn = warnAt ?? g.warn, crit = critAt ?? g.crit;
  if (warn != null) {
    c.strokeStyle = "rgba(242,194,48,.38)";
    c.beginPath(); c.arc(cx, cy, r, a0 + (a1 - a0) * frac(warn), a1); c.stroke();
  }
  if (crit != null) {
    c.strokeStyle = "rgba(229,83,63,.5)";
    c.beginPath(); c.arc(cx, cy, r, a0 + (a1 - a0) * frac(crit), a1); c.stroke();
  }
  if (v != null && isFinite(v)) {
    const col = crit != null && v >= crit ? "#e5533f" : warn != null && v >= warn ? "#f2c230" : "#e4e6df";
    c.strokeStyle = col;
    c.beginPath(); c.arc(cx, cy, r, a0, a0 + (a1 - a0) * frac(v)); c.stroke();
  }
  c.fillStyle = "#e4e6df";
  c.textAlign = "center";
  c.font = `700 ${Math.round(r * 0.5)}px "Barlow Condensed", system-ui`;
  c.fillText(v == null || !isFinite(v) ? "—" : v.toFixed(g.digits ?? 0), cx, cy + r * 0.12);
  c.fillStyle = "#8b918a";
  c.font = `600 ${Math.round(r * 0.16)}px Barlow, system-ui`;
  c.fillText(g.unit, cx, cy + r * 0.38);
}

function render(s: Snapshot) {
  const head = s.in_battle
    ? `<span class="v">${esc(s.vehicle?.name ?? "—")}</span><span class="chip" data-state="${tierState(s.tier)}">${tierShort(s.tier)}</span><span class="f2">${mmss(s.battle_time_s)}</span><span class="f2">K ${s.my_kills} · D ${s.my_deaths}</span>`
    : `<span class="idle">${s.connected ? "In hangar · waiting for a battle" : "Game not running"}</span>`;
  if (s.tank) {
    build(TANK, head);
    const vals: Record<string, number | null> = { speed: s.tank.speed_kmh, rpm: s.tank.rpm, crew: s.tank.crew_current };
    root.querySelectorAll<HTMLCanvasElement>("canvas").forEach((cv) => {
      const g = TANK.find((x) => x.key === cv.dataset.k)!;
      const max = g.key === "crew" ? { ...g, max: s.tank?.crew_total ?? g.max } : g;
      dial(cv, max, vals[g.key]);
    });
    return;
  }
  build(AIR, head);
  const f = s.flight;
  const vals: Record<string, number | null> = f
    ? { tas: f.tas_kmh, alt: f.alt_m, vy: f.vy_ms, ny: f.ny, thr: f.throttle_pct, water: f.water_c, oil: f.oil_c, fuel: f.fuel_minutes, energy: f.energy_height_m, turn: f.turn_rate_dps }
    : {};
  root.querySelectorAll<HTMLCanvasElement>("canvas").forEach((cv) => {
    const g = AIR.find((x) => x.key === cv.dataset.k)!;
    const warn = f && g.key === "water" ? f.water_warn_c - 5 : f && g.key === "oil" ? f.oil_warn_c - 5 : undefined;
    const crit = f && g.key === "water" ? f.water_warn_c : f && g.key === "oil" ? f.oil_warn_c : undefined;
    dial(cv, g, vals[g.key] ?? null, warn, crit);
  });
}

live(render);
