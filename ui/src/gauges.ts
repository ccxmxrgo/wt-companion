// Big-gauge dashboard for a second monitor or an old tablet.

import "./style.css";
import { C, FONT, MONO, live, mmss, tierShort, tierState, vname, type Snapshot } from "./common";

const css = `
/* auto-fit: three tank dials spread across the screen, ten aircraft dials wrap.
   The hairlines between dials are the gaps of the grid. */
#g { min-height: 100vh; }
.dials { display: grid; gap: 1px; overflow: hidden; grid-template-columns: repeat(auto-fit, minmax(min(100%, 260px), 1fr)); }
.gauge { padding: 20px 16px 16px; text-align: center; outline: 1px solid var(--ln); }
.gauge canvas { width: 100%; aspect-ratio: 1.35; display: block; max-height: 62vh; }
.gauge .t { margin-top: 4px; font-size: 12px; line-height: 18px; letter-spacing: .1em; text-transform: uppercase; color: var(--mu); }
.gauge.hot { background: var(--red); }
.gauge.hot .t { color: var(--bg); }
#g .head { gap: 8px 28px; min-height: 72px; padding: 14px 20px; }
#g .head::before { content: none; }
.head .v { font: 700 28px/32px var(--sans); letter-spacing: -.02em; }
.head .f2 { font-size: 16px; font-variant-numeric: tabular-nums; color: var(--mu); }
.head .chip { font-size: 16px; line-height: 24px; }
.head .chip::before { width: 12px; height: 12px; }
.head .idle { font: 700 28px/32px var(--sans); letter-spacing: -.02em; text-transform: lowercase; }
`;
const st = document.createElement("style");
st.textContent = css;
document.head.append(st);

const root = document.getElementById("g")!;

/** warn/crit: limits on the high side. low: limits on the low side (fuel).
 *  count: shown as "4 / 4" instead of a dial. */
interface G {
  key: string; title: string; min: number; max: number; unit: string;
  /** Longer scales for faster aircraft: the first one that fits the most seen. */
  steps?: number[];
  warn?: number; crit?: number; digits?: number; low?: { warn: number; crit: number }; count?: boolean;
}

const AIR: G[] = [
  { key: "tas", title: "True airspeed", min: 0, max: 900, steps: [900, 1600, 2600], unit: "km/h" },
  { key: "alt", title: "Altitude", min: 0, max: 10000, steps: [10000, 20000], unit: "m" },
  { key: "vy", title: "Climb", min: -30, max: 30, steps: [30, 100, 300], unit: "m/s", digits: 1 },
  { key: "ny", title: "G load", min: -3, max: 10, unit: "G", warn: 6, crit: 8, digits: 1 },
  { key: "thr", title: "Throttle", min: 0, max: 110, unit: "%", warn: 100.5 },
  { key: "water", title: "Water temp", min: 40, max: 140, unit: "°C" },
  { key: "oil", title: "Oil temp", min: 30, max: 130, unit: "°C" },
  { key: "fuel", title: "Fuel time", min: 0, max: 30, unit: "min", digits: 1, low: { warn: 5, crit: 2 } },
  { key: "energy", title: "Energy height", min: 0, max: 12000, steps: [12000, 40000], unit: "m" },
  { key: "turn", title: "Turn rate", min: 0, max: 30, unit: "°/s", digits: 1 },
];
const TANK: G[] = [
  { key: "speed", title: "Speed", min: -20, max: 80, unit: "km/h" },
  { key: "rpm", title: "Engine", min: 0, max: 4000, unit: "rpm" },
  { key: "crew", title: "Crew", min: 0, max: 6, unit: "alive", count: true },
  { key: "ready", title: "First stage", min: 0, max: 0, unit: "rounds", count: true },
];

let layout = "";
function build(gs: G[], head: string) {
  const key = gs.map((g) => g.key).join(",");
  if (key === layout) { root.querySelector(".head")!.innerHTML = head; return; }
  layout = key;
  root.innerHTML = `<div class="head">${head}</div><div class="dials">${gs.map((g) => `<div class="gauge"><canvas data-k="${g.key}" role="img" aria-label="${g.title}"></canvas><div class="t">${g.title}</div></div>`).join("")}</div>`;
}

/** Thickness of a dial's track. */
const TRACK = 8;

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
  // A critical dial sits on a red ground (.hot), so it is drawn in black.
  const hot = lv === "crit";
  const col = hot ? C.bg : lv === "warn" ? C.yellow : v == null ? C.mu : C.fg;
  const text = v == null || !isFinite(v) ? "—" : g.count ? `${v} / ${g.max}` : v.toFixed(g.digits ?? 0);
  // The value as text too, for screen readers.
  const said = `${g.title}: ${text} ${g.unit}${lv === "crit" ? ", critical" : lv === "warn" ? ", warning" : ""}`;
  if (cv.getAttribute("aria-label") !== said) cv.setAttribute("aria-label", said);
  c.textAlign = "center";
  if (g.count) {
    c.fillStyle = col;
    c.font = `700 ${Math.round(r * 0.5)}px ${FONT}`;
    c.fillText(text, cx, cy);
    c.fillStyle = hot ? C.bg : C.mu;
    c.font = `400 ${Math.max(12, Math.round(r * 0.13))}px ${MONO}`;
    c.fillText(g.unit, cx, cy + r * 0.3);
    return lv;
  }
  const a0 = Math.PI * 0.8, a1 = Math.PI * 2.2;
  const at = (x: number) => a0 + (a1 - a0) * Math.min(1, Math.max(0, (x - g.min) / (g.max - g.min)));
  c.lineCap = "butt";
  c.lineWidth = TRACK;
  c.strokeStyle = hot ? "rgb(10 10 10 / .25)" : C.ln;
  c.beginPath(); c.arc(cx, cy, r, a0, a1); c.stroke();
  // Limits as thin solid marks just outside the track, in the job colours.
  const band = (from: number, to: number, colour: string) => {
    c.lineWidth = 3; c.strokeStyle = hot ? C.bg : colour;
    c.beginPath(); c.arc(cx, cy, r + 11, from, to); c.stroke();
  };
  if (warn != null) band(at(warn), crit != null ? at(crit) : a1, C.yellow);
  if (crit != null) band(at(crit), a1, C.red);
  if (g.low) { band(a0, at(g.low.crit), C.red); band(at(g.low.crit), at(g.low.warn), C.yellow); }
  if (v != null && isFinite(v)) {
    c.lineCap = "butt";
    c.lineWidth = TRACK;
    c.strokeStyle = col;
    c.beginPath(); c.arc(cx, cy, r, a0, at(v)); c.stroke();
  }
  c.fillStyle = col;
  // The longest figures (-12.5, 11873) are kept clear of the track.
  let px = Math.round(r * 0.46);
  c.font = `700 ${px}px ${FONT}`;
  const room = (r - TRACK) * 1.62, w = c.measureText(text).width;
  if (w > room) { px = Math.floor((px * room) / w); c.font = `700 ${px}px ${FONT}`; }
  c.fillText(text, cx, cy + r * 0.12);
  c.fillStyle = hot ? C.bg : C.mu;
  c.font = `400 ${Math.max(12, Math.round(r * 0.13))}px ${MONO}`;
  c.fillText(g.unit, cx, cy + r * 0.38);
  return lv;
}

const mark = (cv: HTMLCanvasElement, lv: string) => cv.parentElement!.classList.toggle("hot", lv === "crit");

/** The most each growing dial has shown in the aircraft you're in. */
let flown: string | undefined;
let most: Record<string, number> = {};

function render(s: Snapshot) {
  const lb = s.last_battle;
  const head = s.in_battle
    ? `<span class="v">${s.vehicle ? vname(s.vehicle.name) : "—"}</span><span class="chip" data-state="${tierState(s.tier)}">${tierShort(s.tier)}</span><span class="f2">${mmss(s.battle_time_s)}</span><span class="f2">K ${s.my_kills} · D ${s.my_deaths}</span>`
    : lb && s.connected
      ? `<span class="idle">In hangar · last battle</span><span class="chip" data-state="${tierState(lb.tier)}">${lb.tier.status === "too_early" ? "No verdict" : tierShort(lb.tier)}</span><span class="f2">K ${lb.my_kills} · D ${lb.my_deaths}</span><span class="f2">${mmss(lb.duration_s)}</span>`
      : `<span class="idle">${s.connected ? "In hangar · waiting for a battle" : "Game not running"}</span>`;
  if (s.tank) {
    build(TANK, head);
    const vals: Record<string, number | null> = { speed: s.tank.speed_kmh, rpm: s.tank.rpm, crew: s.tank.crew_current, ready: s.tank.ready };
    root.querySelectorAll<HTMLCanvasElement>("canvas").forEach((cv) => {
      const g = TANK.find((x) => x.key === cv.dataset.k)!;
      const total = s.tank?.ready_max;
      const max = g.key === "ready" && total ? { ...g, max: total, low: total >= 5 ? { warn: Math.max(1, Math.floor(total / 5)), crit: -1 } : undefined } : g.key === "crew" ? { ...g, max: s.tank?.crew_total ?? g.max, low: s.tank?.crew_total ? { warn: s.tank.crew_total - 1, crit: 1 } : undefined } : g;
      mark(cv, dial(cv, max, vals[g.key]));
    });
    return;
  }
  const f = s.flight;
  // Jets, helicopters and air-cooled engines have no water.
  build(f && f.water_c == null ? AIR.filter((g) => g.key !== "water") : AIR, head);
  if (s.vehicle?.id !== flown) { flown = s.vehicle?.id; most = {}; }
  const vals: Record<string, number | null> = f
    ? { tas: f.tas_kmh, alt: f.alt_m, vy: f.vy_ms, ny: f.ny, thr: f.throttle_pct, water: f.water_c, oil: f.oil_c, fuel: f.fuel_minutes, energy: f.energy_height_m, turn: f.turn_rate_dps }
    : {};
  root.querySelectorAll<HTMLCanvasElement>("canvas").forEach((cv) => {
    const g = AIR.find((x) => x.key === cv.dataset.k)!;
    if (g.steps) {
      const v = most[g.key] = Math.max(most[g.key] ?? 0, Math.abs(vals[g.key] ?? 0));
      const max = g.steps.find((x) => x >= v) ?? g.steps[g.steps.length - 1];
      mark(cv, dial(cv, { ...g, max, min: g.min < 0 ? -max : g.min }, vals[g.key] ?? null));
      return;
    }
    const crit = (g.key === "water" ? f?.water_warn_c : g.key === "oil" ? f?.oil_warn_c : null) ?? undefined;
    const warn = crit && crit - 5;
    mark(cv, dial(cv, g, vals[g.key] ?? null, warn, crit));
  });
}

live(render);
