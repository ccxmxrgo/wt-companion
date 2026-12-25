// Phone / tablet tactical map. Shows exactly what the in-game minimap shows,
// just bigger, plus grid labels, the fastest route to the place you tap (in a
// plane, how far it is) and, on maps ThunderSpots covers, the best grid square for each spawn (community stats).

import "./style.css";
import { br, live, mmss, num, tierShort, tierState, vname, type Snapshot } from "./common";
import { setRoute, TacMap } from "./tacmap";

const css = `
/* dvh and the safe-area insets: as a home-screen app the page runs full-bleed,
   under the notch and the home indicator. */
body.mapbody { overflow: hidden; height: 100vh; height: 100dvh; display: flex; flex-direction: column; }
#bar { display: flex; gap: 6px 24px; flex-wrap: wrap; align-items: center;
       padding: calc(10px + env(safe-area-inset-top)) calc(16px + env(safe-area-inset-right)) 10px calc(16px + env(safe-area-inset-left));
       min-height: 53px; border-bottom: 1px solid var(--ln); font-variant-numeric: tabular-nums; color: var(--mu); }
#bar .v, #bar .idle { font: 700 18px/24px var(--sans); letter-spacing: -.01em; color: var(--fg); }
#bar .idle { text-transform: lowercase; }
/* min-height 0: without it the canvas's own pixel height becomes the flex
   minimum and the map never shrinks after a resize or a phone rotation. */
#map { flex: 1; min-height: 0; width: 100%; display: block; background: var(--bg); touch-action: none; }
.zoomer { position: fixed; right: calc(12px + env(safe-area-inset-right)); bottom: calc(52px + env(safe-area-inset-bottom)); display: grid; border: 1px solid var(--ln2); background: var(--bg); }
.zoomer[hidden] { display: none; }
.zoomer button { width: 48px; height: 48px; display: grid; place-items: center; padding: 0; border: 0; background: none;
                 font-size: 20px; line-height: 1; cursor: pointer; transition: background-color .15s ease, color .15s ease; }
.zoomer button + button { border-top: 1px solid var(--ln2); }
.zoomer button[data-z="fit"] { font-size: 13px; }
.zoomer button:hover { background: var(--fg); color: var(--bg); }
.zoomer button:focus-visible { outline-offset: -4px; }
#hint[hidden] { display: none; }
#hint { position: fixed; bottom: calc(10px + env(safe-area-inset-bottom)); left: 50%; transform: translateX(-50%); font-size: 12px; line-height: 18px; color: var(--fg);
        background: var(--bg); border: 1px solid var(--ln2); padding: 6px 12px; pointer-events: none; white-space: nowrap; }
`;
const st = document.createElement("style");
st.textContent = css;
document.head.append(st);

const canvas = document.getElementById("map") as HTMLCanvasElement;
const bar = document.getElementById("bar")!;
const tm = new TacMap(canvas);
const draw = () => tm.draw();

let barHtml = "";
function renderBar(s: Snapshot) {
  const f = s.in_battle ? s.flight : null;
  const lb = !s.in_battle ? s.last_battle : null;
  // The BR shown is the one the verdict is measured from (your lineup's), not
  // necessarily the vehicle you are in.
  const parts = [
    s.vehicle && s.in_battle ? `<span class="v">${vname(s.vehicle.name)} ${br(s.tier.my_br ?? s.vehicle.br)}</span>` : `<span class="idle">${s.in_battle ? "In battle" : s.connected ? "In hangar" : "Game not running"}</span>`,
    s.in_battle ? `<span class="chip" data-state="${tierState(s.tier)}">${tierShort(s.tier)}</span>` : "",
    lb ? `Last battle <span class="chip" data-state="${tierState(lb.tier)}">${lb.tier.status === "too_early" ? "No verdict" : tierShort(lb.tier)}</span> K ${lb.my_kills} · D ${lb.my_deaths}` : "",
    s.in_battle ? mmss(s.battle_time_s) : "",
    f ? `${num(f.alt_m)} m · ${num(f.tas_kmh)} km/h` : "",
    f?.fuel_minutes != null ? `Fuel ${num(f.fuel_minutes, 1)} min` : "",
    s.in_battle && s.tank?.speed_kmh != null ? `${num(s.tank.speed_kmh)} km/h` : "",
    s.in_battle ? `K ${s.my_kills} · D ${s.my_deaths}` : "",
  ].filter(Boolean);
  const h = parts.map((p) => `<span>${p}</span>`).join("");
  if (barHtml !== h) { barHtml = h; bar.innerHTML = h; }
}

// Tap for the route or the range; pinch / wheel to zoom; drag to pan when zoomed. The zoom
// buttons and the keyboard (+ - 0 and arrows) do the same without gestures.
const pointers = new Map<number, { x: number; y: number }>();
let pinch0: { d: number; zoom: number } | null = null;
let moved = false;
canvas.addEventListener("pointerdown", (e) => {
  canvas.setPointerCapture(e.pointerId);
  pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
  moved = false;
  if (pointers.size === 2) {
    const [a, b] = [...pointers.values()];
    pinch0 = { d: Math.hypot(a.x - b.x, a.y - b.y), zoom: tm.zoom };
  }
});
canvas.addEventListener("pointermove", (e) => {
  const prev = pointers.get(e.pointerId);
  if (!prev) return;
  pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
  if (pointers.size === 2 && pinch0) {
    const [a, b] = [...pointers.values()];
    moved = true;
    tm.setZoom((pinch0.zoom * Math.hypot(a.x - b.x, a.y - b.y)) / pinch0.d);
  } else if (pointers.size === 1 && tm.zoom > 1) {
    const { S } = tm.view();
    const dx = e.clientX - prev.x, dy = e.clientY - prev.y;
    if (Math.abs(dx) + Math.abs(dy) > 2) moved = true;
    tm.panBy(-dx / S, -dy / S);
  }
});
canvas.addEventListener("pointerup", (e) => {
  pointers.delete(e.pointerId);
  if (pointers.size < 2) pinch0 = null;
  if (!moved && pointers.size === 0) {
    tm.tap(e.clientX, e.clientY);
  }
});
canvas.addEventListener("wheel", (e) => {
  e.preventDefault();
  tm.setZoom(tm.zoom * (e.deltaY < 0 ? 1.15 : 1 / 1.15));
}, { passive: false });
window.addEventListener("resize", draw);

const zoomer = document.createElement("div");
zoomer.className = "zoomer";
zoomer.innerHTML = `<button type="button" data-z="in" aria-label="Zoom in">+</button><button type="button" data-z="out" aria-label="Zoom out">−</button><button type="button" data-z="fit" aria-label="Fit the battle area">fit</button>`;
document.body.append(zoomer);
const zoomBy = (k: "in" | "out" | "fit") => {
  if (k === "fit") { tm.fitGrid(); draw(); return; }
  // Zoom about the centre of what you are looking at.
  const z0 = tm.zoom, z1 = Math.min(6, Math.max(1, z0 * (k === "in" ? 1.5 : 1 / 1.5)));
  const cx = tm.pan.x + 0.5 / z0, cy = tm.pan.y + 0.5 / z0;
  tm.pan = { x: cx - 0.5 / z1, y: cy - 0.5 / z1 };
  tm.setZoom(z1);
};
zoomer.addEventListener("click", (e) => {
  const b = (e.target as HTMLElement).closest<HTMLButtonElement>("button");
  if (b) zoomBy(b.dataset.z as "in" | "out" | "fit");
});
window.addEventListener("keydown", (e) => {
  const step = 0.1 / tm.zoom;
  const act: Record<string, () => void> = {
    "+": () => zoomBy("in"), "=": () => zoomBy("in"), "-": () => zoomBy("out"), "0": () => zoomBy("fit"),
    ArrowLeft: () => tm.panBy(-step, 0), ArrowRight: () => tm.panBy(step, 0),
    ArrowUp: () => tm.panBy(0, -step), ArrowDown: () => tm.panBy(0, step),
    Escape: () => { tm.measure = null; if (route) void setRoute(null); draw(); },
  };
  if (act[e.key]) { e.preventDefault(); act[e.key](); }
});

const hint = document.getElementById("hint")!;
let said = "", route = false;
live((s) => {
  hint.hidden = !s.map;
  zoomer.hidden = !s.map;
  renderBar(s);
  tm.update(s);
  route = !!s.route;
  const tip = s.route ? s.route.note ?? (s.route.crosses ? "This route crosses water or a building" : "Tap the yellow square to clear the route")
    : `${tm.onGround ? "Tap a place for the fastest route" : "Tap to measure distance from you"} · pinch or +/− to zoom`;
  if (hint.textContent !== tip) hint.textContent = tip;
  const d = tm.describe();
  if (d !== said) { said = d; canvas.setAttribute("aria-label", d); }
});
