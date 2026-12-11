// Big-gauge dashboard for a second monitor or an old tablet.

import "./style.css";
import { live, mmss, tierShort, tierState, vname, type Snapshot } from "./common";

const css = `
/* auto-fit: three tank dials spread across the screen, ten aircraft dials wrap. */
#g { display: grid; gap: 16px; padding: 16px; }
.dials { display: grid; gap: 16px; grid-template-columns: repeat(auto-fit, minmax(min(100%, 260px), 1fr)); }
.gauge { background: var(--plate); border-radius: var(--r); padding: 14px 12px 16px; text-align: center; }
.gauge canvas { width: 100%; aspect-ratio: 1.35; display: block; max-height: 62vh; }
.gauge .t { margin-top: 4px; font: 600 13px/1.2 var(--ui); letter-spacing: .12em; text-transform: uppercase; color: var(--ink-2); }
.gauge.hot { outline: 2px solid var(--red); outline-offset: -2px; }
.gauge.hot .t { color: var(--red); }
.head { display: flex; gap: 24px; align-items: center; flex-wrap: wrap; padding: 14px 20px; background: var(--plate); }
.head .v { font: 700 30px/1 var(--fig); letter-spacing: .02em; }
.head .f2 { font: 600 24px/1 var(--fig); font-variant-numeric: tabular-nums; color: var(--ink-2); }
.head .chip { font-size: 18px; padding: 7px 12px; }
.head .idle { font: 600 22px/1 var(--fig); letter-spacing: .05em; text-transform: uppercase; color: var(--ink-2); }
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
  const cx = W / 2, cy = H * 0.62, r = Math.min(W / 2, H * 0.62) - 10;
  const warn = warnAt ?? g.warn, crit = critAt ?? g.crit;
  const lv = level(g, v, warn, crit);
  const col = lv === "crit" ? "#e5533f" : lv === "warn" ? "#f2c230" : "#e4e6df";
  const text = v == null || !isFinite(v) ? "—" : g.count ? `${v} / ${g.max}` : v.toFixed(g.digits ?? 0);
  // The value as text too, for screen readers.
  const said = `${g.title}: ${text} ${g.unit}${lv === "crit" ? ", critical" : lv === "warn" ? ", warning" : ""}`;
  if (cv.getAttribute("aria-label") !== said) cv.setAttribute("aria-label", said);
  c.textAlign = "center";
  if (g.count) {
    c.fillStyle = col;
    c.font = `700 ${Math.round(r * 0.62)}px "Barlow Condensed", system-ui`;
    c.fillText(text, cx, cy);
    c.fillStyle = "#b4b9b1";
    c.font = `600 ${Math.round(r * 0.16)}px Barlow, system-ui`;
    c.fillText(g.unit, cx, cy + r * 0.3);
    return lv;
  }
  const a0 = Math.PI * 0.8, a1 = Math.PI * 2.2;
  const at = (x: number) => a0 + (a1 - a0) * Math.min(1, Math.max(0, (x - g.min) / (g.max - g.min)));
  c.lineCap = "butt";
  c.lineWidth = 14;
  c.strokeStyle = "#2b3036";
  c.beginPath(); c.arc(cx, cy, r, a0, a1); c.stroke();
  // Limits as thin solid marks just outside the track, in the job colours.
  const band = (from: number, to: number, colour: string) => {
    c.lineWidth = 4; c.strokeStyle = colour;
    c.beginPath(); c.arc(cx, cy, r + 11, from, to); c.stroke();
  };
  if (warn != null) band(at(warn), crit != null ? at(crit) : a1, "#f2c230");
  if (crit != null) band(at(crit), a1, "#e5533f");
  if (g.low) { band(a0, at(g.low.crit), "#e5533f"); band(at(g.low.crit), at(g.low.warn), "#f2c230"); }
  if (v != null && isFinite(v)) {
    c.lineWidth = 14;
    c.strokeStyle = col;
    c.beginPath(); c.arc(cx, cy, r, a0, at(v)); c.stroke();
  }
  c.fillStyle = col;
  c.font = `700 ${Math.round(r * 0.5)}px "Barlow Condensed", system-ui`;
  c.fillText(text, cx, cy + r * 0.12);
  c.fillStyle = "#b4b9b1";
  c.font = `600 ${Math.round(r * 0.16)}px Barlow, system-ui`;
  c.fillText(g.unit, cx, cy + r * 0.38);
  return lv;
}

const mark = (cv: HTMLCanvasElement, lv: string) => cv.parentElement!.classList.toggle("hot", lv === "crit");

function render(s: Snapshot) {
  const lb = s.last_battle;
  const head = s.in_battle
    ? `<span class="v">${s.vehicle ? vname(s.vehicle.name) : "—"}</span><span class="chip" data-state="${tierState(s.tier)}">${tierShort(s.tier)}</span><span class="f2">${mmss(s.battle_time_s)}</span><span class="f2">K ${s.my_kills} · D ${s.my_deaths}</span>`
    : lb && s.connected
      ? `<span class="idle">In hangar · last battle</span><span class="chip" data-state="${tierState(lb.tier)}">${lb.tier.status === "too_early" ? "NO VERDICT" : tierShort(lb.tier)}</span><span class="f2">K ${lb.my_kills} · D ${lb.my_deaths}</span><span class="f2">${mmss(lb.duration_s)}</span>`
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
