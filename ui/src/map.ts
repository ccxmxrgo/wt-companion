// Phone / tablet tactical map. Shows exactly what the in-game minimap shows,
// just bigger, plus grid labels, a tap-to-measure range tool and, on maps
// ThunderSpots covers, the best grid square for each spawn (community stats).

import "./style.css";
import { SIDE_COLORS, br, esc, live, mmss, num, sideOf, tierShort, tierState, type MapObj, type Snapshot } from "./common";

const css = `
body.mapbody { overflow: hidden; height: 100vh; display: flex; flex-direction: column; touch-action: none; }
#bar { display: flex; gap: 8px 18px; flex-wrap: wrap; align-items: center; padding: 10px 14px;
       background: var(--plate); border-bottom: 1px solid var(--rule); font: 600 17px/1 var(--fig);
       font-variant-numeric: tabular-nums; letter-spacing: .03em; color: var(--ink-2); }
#bar .v { font-size: 21px; font-weight: 700; color: var(--ink); }
#bar .chip { font-size: 15px; }
#bar .idle { text-transform: uppercase; letter-spacing: .06em; }
#map { flex: 1; width: 100%; display: block; background: var(--ground); }
#hint { position: fixed; bottom: 10px; left: 50%; transform: translateX(-50%); font: 500 13px/1 var(--ui); color: var(--ink-2);
        background: rgba(17,19,21,.85); padding: 7px 12px; border-radius: var(--r); pointer-events: none; white-space: nowrap; }
`;
const st = document.createElement("style");
st.textContent = css;
document.head.append(st);

const canvas = document.getElementById("map") as HTMLCanvasElement;
const bar = document.getElementById("bar")!;
const ctx = canvas.getContext("2d")!;
let snap: Snapshot | null = null;
const img = new Image();
let imgGen: number | null | undefined = undefined;
let measure: { x: number; y: number } | null = null; // normalised
let zoom = 1;
let pan = { x: 0, y: 0 }; // normalised offset of the view's top-left

img.onload = () => draw();

function ensureImage(gen: number | null) {
  if (gen === imgGen) return;
  imgGen = gen;
  img.src = `/map.img?gen=${gen ?? ""}&t=${Date.now()}`;
}

function view() {
  const W = canvas.clientWidth, H = canvas.clientHeight;
  const S = Math.min(W, H) * zoom;
  const ox = (W - Math.min(W, H)) / 2 - pan.x * S;
  const oy = (H - Math.min(W, H)) / 2 - pan.y * S;
  return { S, ox, oy, W, H };
}

function drawIcon(o: MapObj, X: number, Y: number) {
  const side = sideOf(o);
  const col = SIDE_COLORS[side];
  ctx.fillStyle = col;
  ctx.strokeStyle = "#111315";
  ctx.lineWidth = 1.5;
  const ang = o.dx != null && o.dy != null ? Math.atan2(o.dy, o.dx) : null;
  const r = o.icon === "Player" ? 9 : 6;
  ctx.save();
  ctx.translate(X, Y);
  if (o.type === "aircraft" || o.icon === "Player") {
    ctx.rotate((ang ?? -Math.PI / 2) + Math.PI / 2);
    ctx.beginPath();
    ctx.moveTo(0, -r * 1.4); ctx.lineTo(r, r); ctx.lineTo(0, r * 0.4); ctx.lineTo(-r, r); ctx.closePath();
    ctx.fill(); ctx.stroke();
  } else if (o.type === "capture_zone") {
    ctx.strokeStyle = col; ctx.lineWidth = 2.5;
    ctx.beginPath(); ctx.arc(0, 0, 14, 0, 7); ctx.stroke();
  } else if (o.type.startsWith("respawn")) {
    ctx.globalAlpha = 0.6;
    ctx.fillRect(-7, -7, 14, 14);
  } else {
    ctx.beginPath(); ctx.rect(-r, -r * 0.7, r * 2, r * 1.4); ctx.fill(); ctx.stroke();
    if (ang != null) {
      ctx.rotate(ang);
      ctx.strokeStyle = col; ctx.lineWidth = 2;
      ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(r * 2, 0); ctx.stroke();
    }
  }
  ctx.restore();
}

function draw() {
  const dpr = window.devicePixelRatio || 1;
  canvas.width = canvas.clientWidth * dpr;
  canvas.height = canvas.clientHeight * dpr;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  const { S, ox, oy, W, H } = view();
  ctx.fillStyle = "#111315";
  ctx.fillRect(0, 0, W, H);
  const m = snap?.map;
  if (!m) {
    ctx.fillStyle = "#b4b9b1";
    ctx.font = "500 16px Barlow, system-ui";
    ctx.fillText(snap?.connected ? "The map appears when a battle starts." : "Game not running. Start War Thunder on your PC.", 20, 40);
    return;
  }
  if (img.complete && img.naturalWidth) ctx.drawImage(img, ox, oy, S, S);
  const P = (x: number, y: number) => [ox + x * S, oy + y * S] as const;

  // Grid with letters (rows) and numbers (columns), like the in-game map.
  if (m.grid_steps && m.map_min && m.map_max) {
    const size = m.map_max[0] - m.map_min[0];
    const step = m.grid_steps[0] / size;
    const zeroX = m.grid_zero ? (m.grid_zero[0] - m.map_min[0]) / size : 0;
    const zeroY = m.grid_zero ? (m.map_max[1] - m.grid_zero[1]) / (m.map_max[1] - m.map_min[1]) : 0;
    ctx.strokeStyle = "rgba(228,230,223,.16)";
    ctx.fillStyle = "rgba(228,230,223,.8)";
    ctx.font = "600 13px \"Barlow Condensed\", system-ui";
    ctx.lineWidth = 1;
    let i = 0;
    for (let x = zeroX; x <= 1.0001; x += step, i++) {
      const [X] = P(x, 0);
      ctx.beginPath(); ctx.moveTo(X, oy); ctx.lineTo(X, oy + S); ctx.stroke();
      if (x + step <= 1.0001) ctx.fillText(String(i + 1), X + (step * S) / 2 - 3, oy + 12);
    }
    i = 0;
    for (let y = zeroY; y <= 1.0001; y += step, i++) {
      const [, Y] = P(0, y);
      ctx.beginPath(); ctx.moveTo(ox, Y); ctx.lineTo(ox + S, Y); ctx.stroke();
      if (y + step <= 1.0001) ctx.fillText(String.fromCharCode(65 + i), ox + 4, Y + (step * S) / 2 + 4);
    }

    // ThunderSpots: outline your side's best square (yellow) and the enemy side's (red).
    const sp = snap?.spots;
    const cellOf = (sq: string) => {
      const row = sq.charCodeAt(0) - 65, col = Number(sq.slice(1)) - 1;
      return row >= 0 && col >= 0 ? [zeroX + col * step, zeroY + row * step] as const : null;
    };
    const mark = (sq: string | undefined, color: string, label: string) => {
      const c = sq ? cellOf(sq) : null;
      if (!c) return;
      const [X, Y] = P(c[0], c[1]);
      const w = step * S;
      ctx.save();
      ctx.strokeStyle = color; ctx.lineWidth = 2.5; ctx.setLineDash([7, 5]);
      ctx.strokeRect(X + 2, Y + 2, w - 4, w - 4);
      ctx.setLineDash([]);
      ctx.font = "700 12px \"Barlow Condensed\", system-ui";
      const t = `${label} ${sq}`;
      ctx.fillStyle = color; ctx.fillRect(X + 2, Y + w - 18, ctx.measureText(t).width + 10, 16);
      ctx.fillStyle = color === "#f2c230" ? "#15130b" : "#160604";
      ctx.fillText(t, X + 7, Y + w - 6);
      ctx.restore();
    };
    if (sp) {
      mark(sp.enemy_best?.sq, "#e5533f", "ENEMY BEST");
      mark(sp.best?.sq, "#f2c230", "YOUR BEST");
      ctx.font = "500 12px Barlow, system-ui";
      ctx.fillStyle = "rgba(228,230,223,.7)";
      ctx.fillText(`Best spots: ThunderSpots (${sp.name})`, ox + 8, oy + S - 8);
    }
  }

  for (const o of m.objects) {
    if (o.type === "airfield" && o.sx != null && o.sy != null && o.ex != null && o.ey != null) {
      const [a, b] = P(o.sx, o.sy);
      const [c, d] = P(o.ex, o.ey);
      ctx.strokeStyle = SIDE_COLORS[sideOf(o)];
      ctx.lineWidth = 5;
      ctx.beginPath(); ctx.moveTo(a, b); ctx.lineTo(c, d); ctx.stroke();
    }
  }
  const me = m.objects.find((o) => o.icon === "Player");
  for (const o of m.objects) {
    if (o.x == null || o.y == null || o.icon === "Player") continue;
    const [X, Y] = P(o.x, o.y);
    drawIcon(o, X, Y);
  }
  if (me?.x != null && me.y != null) {
    const [X, Y] = P(me.x, me.y);
    drawIcon(me, X, Y);
  }

  // Range tool.
  if (measure && me?.x != null && me.y != null && m.map_min && m.map_max) {
    const [a, b] = P(me.x, me.y);
    const [c, d] = P(measure.x, measure.y);
    const dx = (measure.x - me.x) * (m.map_max[0] - m.map_min[0]);
    const dy = (measure.y - me.y) * (m.map_max[1] - m.map_min[1]);
    const dist = Math.hypot(dx, dy);
    ctx.strokeStyle = "#f2c230";
    ctx.setLineDash([6, 4]);
    ctx.lineWidth = 1.5;
    ctx.beginPath(); ctx.moveTo(a, b); ctx.lineTo(c, d); ctx.stroke();
    ctx.setLineDash([]);
    ctx.fillStyle = "#f2c230";
    ctx.beginPath(); ctx.arc(c, d, 4, 0, 7); ctx.fill();
    ctx.font = "700 16px \"Barlow Condensed\", system-ui";
    const label = dist >= 1000 ? `${(dist / 1000).toFixed(2)} km` : `${dist.toFixed(0)} m`;
    ctx.fillStyle = "#f2c230";
    ctx.fillRect(c + 8, d - 18, ctx.measureText(label).width + 12, 22);
    ctx.fillStyle = "#15130b";
    ctx.fillText(label, c + 13, d - 2);
  }
}

let barHtml = "";
function renderBar(s: Snapshot) {
  const f = s.flight;
  const parts = [
    s.vehicle && s.in_battle ? `<span class="v">${esc(s.vehicle.name)} ${br(s.vehicle.br)}</span>` : `<span class="idle">${s.connected ? "In hangar" : "Game not running"}</span>`,
    s.in_battle ? `<span class="chip" data-state="${tierState(s.tier)}">${tierShort(s.tier)}</span>` : "",
    s.in_battle ? mmss(s.battle_time_s) : "",
    f ? `${num(f.alt_m)} m · ${num(f.tas_kmh)} km/h` : "",
    f?.fuel_minutes != null ? `Fuel ${num(f.fuel_minutes, 1)} min` : "",
    s.tank ? `${num(s.tank.speed_kmh)} km/h` : "",
    s.in_battle ? `K ${s.my_kills} · D ${s.my_deaths}` : "",
  ].filter(Boolean);
  const h = parts.map((p) => `<span>${p}</span>`).join("");
  if (barHtml !== h) { barHtml = h; bar.innerHTML = h; }
}

// Tap to measure; pinch / wheel to zoom; drag to pan when zoomed.
const pointers = new Map<number, { x: number; y: number }>();
let pinch0: { d: number; zoom: number } | null = null;
let moved = false;
canvas.addEventListener("pointerdown", (e) => {
  canvas.setPointerCapture(e.pointerId);
  pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
  moved = false;
  if (pointers.size === 2) {
    const [a, b] = [...pointers.values()];
    pinch0 = { d: Math.hypot(a.x - b.x, a.y - b.y), zoom };
  }
});
canvas.addEventListener("pointermove", (e) => {
  const prev = pointers.get(e.pointerId);
  if (!prev) return;
  pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
  if (pointers.size === 2 && pinch0) {
    const [a, b] = [...pointers.values()];
    zoom = Math.min(6, Math.max(1, (pinch0.zoom * Math.hypot(a.x - b.x, a.y - b.y)) / pinch0.d));
    moved = true;
    draw();
  } else if (pointers.size === 1 && zoom > 1) {
    const { S } = view();
    const dx = e.clientX - prev.x, dy = e.clientY - prev.y;
    if (Math.abs(dx) + Math.abs(dy) > 2) moved = true;
    pan.x = Math.min(1 - 1 / zoom, Math.max(0, pan.x - dx / S));
    pan.y = Math.min(1 - 1 / zoom, Math.max(0, pan.y - dy / S));
    draw();
  }
});
canvas.addEventListener("pointerup", (e) => {
  pointers.delete(e.pointerId);
  if (pointers.size < 2) pinch0 = null;
  if (!moved && pointers.size === 0) {
    const { S, ox, oy } = view();
    const r = canvas.getBoundingClientRect();
    const x = (e.clientX - r.left - ox) / S, y = (e.clientY - r.top - oy) / S;
    measure = x >= 0 && x <= 1 && y >= 0 && y <= 1 && !measure ? { x, y } : null;
    draw();
  }
});
canvas.addEventListener("wheel", (e) => {
  e.preventDefault();
  zoom = Math.min(6, Math.max(1, zoom * (e.deltaY < 0 ? 1.15 : 1 / 1.15)));
  pan.x = Math.min(1 - 1 / zoom, pan.x);
  pan.y = Math.min(1 - 1 / zoom, pan.y);
  draw();
}, { passive: false });
window.addEventListener("resize", draw);

live((s) => {
  snap = s;
  if (s.map) ensureImage(s.map.generation);
  else { imgGen = undefined; measure = null; }
  renderBar(s);
  draw();
});
