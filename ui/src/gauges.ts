// Big-gauge dashboard for a second monitor or an old tablet.

import "./style.css";
import { live, mmss, tierShort, type Snapshot } from "./common";

const css = `
#g { display: grid; gap: 12px; padding: 12px; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); }
.gauge { background: var(--panel); border: 1px solid var(--line); border-radius: 14px; padding: 8px; text-align: center; }
.gauge canvas { width: 100%; aspect-ratio: 1.35; display: block; }
.gauge .t { font-size: 12px; color: var(--muted); text-transform: uppercase; letter-spacing: .08em; }
.head { grid-column: 1 / -1; display: flex; gap: 18px; align-items: baseline; flex-wrap: wrap; padding: 4px 6px; }
.head .v { font-size: 22px; font-weight: 800; }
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
  c.lineCap = "round";
  c.lineWidth = 12;
  c.strokeStyle = "#232b34";
  c.beginPath(); c.arc(cx, cy, r, a0, a1); c.stroke();
  const warn = warnAt ?? g.warn, crit = critAt ?? g.crit;
  if (warn != null) {
    c.strokeStyle = "rgba(242,177,52,.35)";
    c.beginPath(); c.arc(cx, cy, r, a0 + (a1 - a0) * frac(warn), a1); c.stroke();
  }
  if (crit != null) {
    c.strokeStyle = "rgba(255,90,79,.45)";
    c.beginPath(); c.arc(cx, cy, r, a0 + (a1 - a0) * frac(crit), a1); c.stroke();
  }
  if (v != null && isFinite(v)) {
    const col = crit != null && v >= crit ? "#ff5a4f" : warn != null && v >= warn ? "#f2b134" : "#4d8dff";
    c.strokeStyle = col;
    c.beginPath(); c.arc(cx, cy, r, a0, a0 + (a1 - a0) * frac(v)); c.stroke();
  }
  c.fillStyle = "#e6e9ec";
  c.textAlign = "center";
  c.font = `800 ${Math.round(r * 0.42)}px system-ui`;
  c.fillText(v == null || !isFinite(v) ? "—" : v.toFixed(g.digits ?? 0), cx, cy + r * 0.12);
  c.fillStyle = "#8a96a3";
  c.font = `600 ${Math.round(r * 0.16)}px system-ui`;
  c.fillText(g.unit, cx, cy + r * 0.38);
}

function render(s: Snapshot) {
  const head = s.in_battle
    ? `<span class="v">${s.vehicle?.name ?? "—"}</span><span>${mmss(s.battle_time_s)}</span><span>${tierShort(s.tier)}</span><span>K ${s.my_kills} / D ${s.my_deaths}</span>`
    : `<span class="v muted">${s.connected ? "In hangar" : "Game not running"}</span>`;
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
