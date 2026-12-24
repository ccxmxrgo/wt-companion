// Big-gauge dashboard for a second monitor or an old tablet.

import "./style.css";
import { C, FONT, live, mmss, tierShort, tierState, vname, type Snapshot } from "./common";

const css = `
/* auto-fit: three tank dials spread across the screen, ten aircraft dials wrap. */
#g { display: grid; gap: 16px; padding: 16px; min-height: 100vh; align-content: start; }
.dials { display: grid; gap: 16px; grid-template-columns: repeat(auto-fit, minmax(min(100%, 260px), 1fr)); }
.gauge { background: var(--s1); border: 1px solid var(--hair); border-radius: var(--r-lg); padding: 16px 12px; text-align: center; }
.gauge canvas { width: 100%; aspect-ratio: 1.35; display: block; max-height: 62vh; }
.gauge .t { margin-top: 2px; font: 500 15px/1.3 var(--ui); color: var(--ink-2); }
.gauge.hot { border-color: var(--red); background: color-mix(in srgb, var(--red) 18%, var(--s1)); }
.gauge.hot .t { color: var(--ink); }
/* #g: this bar is a panel of its own, not the header row of one (.head in style.css). */
#g .head { gap: 10px 22px; min-height: 60px; padding: 12px 18px; background: var(--s1); border: 1px solid var(--hair); border-radius: var(--r-lg); }
.head .v { font: 600 24px/1.2 var(--ui); letter-spacing: -.025em; }
.head .f2 { font: 500 20px/1.2 var(--ui); letter-spacing: -.015em; font-variant-numeric: tabular-nums; color: var(--ink-2); }
.head .chip { font-size: 16px; padding: 5px 13px 5px 11px; }
.head .idle { font: 500 18px/1.3 var(--ui); letter-spacing: -.015em; color: var(--ink-2); }
`;
const st = document.createElement("style");
st.textContent = css;
document.head.append(st);

const root = document.getElementById("g")!;

/** warn/crit: limits on the high side. low: limits on the low side (fuel).
 *  count: shown as "4 / 4" instead of a dial. */
interface G {
  key: string; title: string; min: number; max: number; unit: string;
  warn?: number; crit?: number; digits?: number; low?: { warn: number; crit: number }; count?: boolean;
}

const AIR: G[] = [
  { key: "tas", title: "True airspeed", min: 0, max: 900, unit: "km/h" },
  { key: "alt", title: "Altitude", min: 0, max: 10000, unit: "m" },
  { key: "vy", title: "Climb", min: -30, max: 30, unit: "m/s", digits: 1 },
  { key: "ny", title: "G load", min: -3, max: 10, unit: "G", warn: 6, crit: 8, digits: 1 },
  { key: "thr", title: "Throttle", min: 0, max: 110, unit: "%", warn: 100.5 },
  { key: "water", title: "Water temp", min: 40, max: 140, unit: "°C" },
  { key: "oil", title: "Oil temp", min: 30, max: 130, unit: "°C" },
  { key: "fuel", title: "Fuel time", min: 0, max: 30, unit: "min", digits: 1, low: { warn: 5, crit: 2 } },
  { key: "energy", title: "Energy height", min: 0, max: 12000, unit: "m" },
  { key: "turn", title: "Turn rate", min: 0, max: 30, unit: "°/s", digits: 1 },
];
const TANK: G[] = [
  { key: "speed", title: "Speed", min: -20, max: 80, unit: "km/h" },
  { key: "rpm", title: "Engine", min: 0, max: 4000, unit: "rpm" },
  { key: "crew", title: "Crew", min: 0, max: 6, unit: "alive", count: true },
];

let layout = "";
function build(gs: G[], head: string) {
  const key = gs.map((g) => g.key).join(",");
  if (key === layout) { root.querySelector(".head")!.innerHTML = head; return; }
  layout = key;
  root.innerHTML = `<div class="head">${head}</div><div class="dials">${gs.map((g) => `<div class="gauge"><canvas data-k="${g.key}" role="img" aria-label="${g.title}"></canvas><div class="t">${g.title}</div></div>`).join("")}</div>`;
}

/** Thickness of a dial's track. */
const TRACK = 10;

/** Returns "crit" | "warn" | "" for the value against the gauge's limits. */
function level(g: G, v: number | null, warn?: number, crit?: number): string {
  if (v == null || !isFinite(v)) return "";
  if ((crit != null && v >= crit) || (g.low && v <= g.low.crit)) return "crit";
  if ((warn != null && v >= warn) || (g.low && v <= g.low.warn)) return "warn";
  return "";
}

function dial(cv: HTMLCanvasElement, g: G, v: number | null, warnAt?: number, critAt?: number): string {
  const dpr = window.devicePixelRatio || 1;
  const W = cv.clientWidth, H = cv.clientHeight;
  cv.width = W * dpr; cv.height = H * dpr;
  const c = cv.getContext("2d")!;
  c.scale(dpr, dpr);
  const cx = W / 2, cy = H * 0.62, r = Math.min(W / 2, H * 0.62) - 12;
  const warn = warnAt ?? g.warn, crit = critAt ?? g.crit;
  const lv = level(g, v, warn, crit);
  const col = lv === "crit" ? C.red : lv === "warn" ? C.yellow : v == null ? C.ink3 : C.ink;
  const text = v == null || !isFinite(v) ? "—" : g.count ? `${v} / ${g.max}` : v.toFixed(g.digits ?? 0);
  // The value as text too, for screen readers.
  const said = `${g.title}: ${text} ${g.unit}${lv === "crit" ? ", critical" : lv === "warn" ? ", warning" : ""}`;
  if (cv.getAttribute("aria-label") !== said) cv.setAttribute("aria-label", said);
  c.textAlign = "center";
  if (g.count) {
    c.fillStyle = col;
    c.font = `600 ${Math.round(r * 0.5)}px ${FONT}`;
    c.fillText(text, cx, cy);
    c.fillStyle = C.ink3;
    c.font = `400 ${Math.max(13, Math.round(r * 0.14))}px ${FONT}`;
    c.fillText(g.unit, cx, cy + r * 0.3);
    return lv;
  }
  const a0 = Math.PI * 0.8, a1 = Math.PI * 2.2;
  const at = (x: number) => a0 + (a1 - a0) * Math.min(1, Math.max(0, (x - g.min) / (g.max - g.min)));
  c.lineCap = "round";
  c.lineWidth = TRACK;
  c.strokeStyle = C.hair2;
  c.beginPath(); c.arc(cx, cy, r, a0, a1); c.stroke();
  // Limits as thin solid marks just outside the track, in the job colours.
  const band = (from: number, to: number, colour: string) => {
    c.lineCap = "butt"; c.lineWidth = 3; c.strokeStyle = colour;
    c.beginPath(); c.arc(cx, cy, r + 11, from, to); c.stroke();
  };
  if (warn != null) band(at(warn), crit != null ? at(crit) : a1, C.yellow);
  if (crit != null) band(at(crit), a1, C.red);
  if (g.low) { band(a0, at(g.low.crit), C.red); band(at(g.low.crit), at(g.low.warn), C.yellow); }
  if (v != null && isFinite(v)) {
    c.lineCap = "round";
    c.lineWidth = TRACK;
    c.strokeStyle = col;
    c.beginPath(); c.arc(cx, cy, r, a0, at(v)); c.stroke();
  }
  c.fillStyle = col;
  // The longest figures (-12.5, 11873) are kept clear of the track.
  let px = Math.round(r * 0.46);
  c.font = `600 ${px}px ${FONT}`;
  const room = (r - TRACK) * 1.62, w = c.measureText(text).width;
  if (w > room) { px = Math.floor((px * room) / w); c.font = `600 ${px}px ${FONT}`; }
  c.fillText(text, cx, cy + r * 0.12);
  c.fillStyle = C.ink3;
  c.font = `400 ${Math.max(13, Math.round(r * 0.14))}px ${FONT}`;
  c.fillText(g.unit, cx, cy + r * 0.38);
  return lv;
}

const mark = (cv: HTMLCanvasElement, lv: string) => cv.parentElement!.classList.toggle("hot", lv === "crit");

function render(s: Snapshot) {
  const lb = s.last_battle;
  const head = s.in_battle
    ? `<span class="v">${s.vehicle ? vname(s.vehicle.name) : "—"}</span><span class="chip" data-state="${tierState(s.tier)}">${tierShort(s.tier)}</span><span class="f2">${mmss(s.battle_time_s)}</span><span class="f2">K ${s.my_kills} · D ${s.my_deaths}</span>`
    : lb && s.connected
      ? `<span class="idle">In hangar · last battle</span><span class="chip" data-state="${tierState(lb.tier)}">${lb.tier.status === "too_early" ? "No verdict" : tierShort(lb.tier)}</span><span class="f2">K ${lb.my_kills} · D ${lb.my_deaths}</span><span class="f2">${mmss(lb.duration_s)}</span>`
      : `<span class="idle">${s.connected ? "In hangar · waiting for a battle" : "Game not running"}</span>`;
  if (s.tank) {
    build(TANK, head);
    const vals: Record<string, number | null> = { speed: s.tank.speed_kmh, rpm: s.tank.rpm, crew: s.tank.crew_current };
    root.querySelectorAll<HTMLCanvasElement>("canvas").forEach((cv) => {
      const g = TANK.find((x) => x.key === cv.dataset.k)!;
      const max = g.key === "crew" ? { ...g, max: s.tank?.crew_total ?? g.max, low: s.tank?.crew_total ? { warn: s.tank.crew_total - 1, crit: 1 } : undefined } : g;
      mark(cv, dial(cv, max, vals[g.key]));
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
    mark(cv, dial(cv, g, vals[g.key] ?? null, warn, crit));
  });
}

live(render);
