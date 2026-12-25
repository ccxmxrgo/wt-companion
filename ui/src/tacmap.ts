// The tactical map drawing, shared by the phone map page and the Map plate on
// the dashboard's Live tab. It draws exactly what the in-game minimap shows
// (the game's own map image and markers from 8111), plus the grid labels and,
// on maps ThunderSpots covers, the best grid square for each spawn.

import { api, C, MONO, SIDE_COLORS, sideOf, type MapObj, type Snapshot } from "./common";

const YELLOW = C.yellow, RED = C.red, INK = C.fg, GROUND = C.bg;
/** C.bg and C.fg at an opacity: the dark edge under text, and grid lines. */
const shade = (a: number) => `rgb(10 10 10 / ${a})`;
const line = (a: number) => `rgb(245 245 245 / ${a})`;
const distance = (m: number) => m >= 1000 ? `${(m / 1000).toFixed(2)} km` : `${m.toFixed(0)} m`;
/** The time a way takes is a guess, so it is said in round numbers. */
const takes = (s: number) => s < 90 ? `${Math.max(5, Math.round(s / 5) * 5)} s` : `${Math.round(s / 60)} min`;
/** Bigger maps are the ones planes use, with no ground to find a way on. */
const GROUND_SPAN = 9000;
/** How close to a mark a tap means it, in pixels. */
const NEAR = 16;

/** Ask for the way to a place on the map, or stop showing one. Every open map shows it. */
export const setRoute = (to: { gen: number; x: number; y: number } | null) =>
  api("/api/route", { method: "POST", body: JSON.stringify(to) }).catch(() => {});

/** Height of a label tab. */
const TAB_H = 19;

export interface TacMapOptions {
  /** Smaller marks and no credit line, for the dashboard plate. */
  compact?: boolean;
  /** Keep the view fitted to the battle grid (the dashboard plate). */
  lockFit?: boolean;
  /** Text shown on an empty map. */
  emptyText?: (s: Snapshot | null) => string;
  /** Where the map picture comes from (default: the game's live map). */
  imageUrl?: (m: NonNullable<Snapshot["map"]>) => string;
  /** Drawn over the terrain and grid, under the labels (the heatmap).
   *  `P` turns a map position (0..1) into canvas pixels; `S` is the map's size in pixels. */
  overlay?: (ctx: CanvasRenderingContext2D, P: (x: number, y: number) => readonly [number, number], S: number) => void;
}

/** The battle grid in normalised map coordinates (0..1 over the map image):
 *  where it starts, one cell, and where it ends. The game's map image is often
 *  much bigger than the grid, so everything grid-related stops at x1/y1. */
export function gridOf(m: NonNullable<Snapshot["map"]>) {
  if (!m.grid_steps || !m.map_min || !m.map_max) return null;
  const w = m.map_max[0] - m.map_min[0], h = m.map_max[1] - m.map_min[1];
  if (w <= 0 || h <= 0) return null;
  const x0 = m.grid_zero ? (m.grid_zero[0] - m.map_min[0]) / w : 0;
  const y0 = m.grid_zero ? (m.map_max[1] - m.grid_zero[1]) / h : 0;
  const step = m.grid_steps[0] / w;
  const x1 = Math.min(1, m.grid_size ? x0 + m.grid_size[0] / w : 1);
  const y1 = Math.min(1, m.grid_size ? y0 + m.grid_size[1] / h : 1);
  return { x0: Math.max(0, x0), y0: Math.max(0, y0), zx: x0, zy: y0, step, x1, y1 };
}

/** A yellow square: you scored here. */
export function drawKill(ctx: CanvasRenderingContext2D, X: number, Y: number, r = 4) {
  ctx.lineWidth = 2; ctx.fillStyle = YELLOW; ctx.strokeStyle = GROUND;
  ctx.fillRect(X - r, Y - r, r * 2, r * 2); ctx.strokeRect(X - r, Y - r, r * 2, r * 2);
}
/** A red cross: you died here. */
export function drawDeath(ctx: CanvasRenderingContext2D, X: number, Y: number, r = 5) {
  ctx.lineCap = "butt";
  ctx.beginPath(); ctx.moveTo(X - r, Y - r); ctx.lineTo(X + r, Y + r); ctx.moveTo(X + r, Y - r); ctx.lineTo(X - r, Y + r);
  ctx.strokeStyle = GROUND; ctx.lineWidth = 5; ctx.stroke();
  ctx.strokeStyle = RED; ctx.lineWidth = 2.5; ctx.stroke();
}

export class TacMap {
  readonly canvas: HTMLCanvasElement;
  private ctx: CanvasRenderingContext2D;
  private img = new Image();
  private imgGen: number | null | undefined = undefined;
  private shownGen: number | null | undefined = undefined;
  private snap: Snapshot | null = null;
  private opts: TacMapOptions;
  zoom = 1;
  /** Normalised offset of the view's top-left. */
  pan = { x: 0, y: 0 };
  /** Normalised point the range tool measures to, in a plane. */
  measure: { x: number; y: number } | null = null;

  constructor(canvas: HTMLCanvasElement, opts: TacMapOptions = {}) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d")!;
    this.opts = opts;
    this.img.onload = () => { this.shownGen = this.imgGen; this.draw(); };
  }

  /** The game's map picture, once the current battle's one has loaded. */
  get picture(): HTMLImageElement | null {
    return this.imgGen !== undefined && this.shownGen === this.imgGen ? this.img : null;
  }

  /** Feed a new snapshot; loads the map image when the battle's map changes. */
  update(s: Snapshot) {
    this.snap = s;
    if (s.map) {
      if (s.map.generation !== this.imgGen) {
        this.measure = null;
        // A new map: start fitted to its battle area.
        if (this.imgGen === undefined || this.opts.lockFit) this.fitGrid();
        this.imgGen = s.map.generation;
        this.shownGen = undefined;
        this.img.src = this.opts.imageUrl?.(s.map) ?? `/map.img?gen=${s.map.generation ?? ""}&t=${Date.now()}`;
      }
    } else {
      this.imgGen = this.shownGen = undefined;
      this.measure = null;
    }
    if (this.opts.lockFit) this.fitGrid();
    this.draw();
  }

  /** Zoom to the battle area: the game's map image often has a wide margin
   *  around the grid (Cargo Port's grid covers under half of it). A small
   *  border is kept so the grid labels sit outside the grid. */
  fitGrid() {
    const g = this.snap?.map ? gridOf(this.snap.map) : null;
    if (!g) { this.zoom = 1; this.pan = { x: 0, y: 0 }; return; }
    const side = Math.max(g.x1 - g.x0, g.y1 - g.y0);
    const pad = side * 0.06;
    this.zoom = Math.min(6, Math.max(1, 1 / (side + 2 * pad)));
    // Centre the grid in the view, with room for the labels on its top and left edges.
    const view = 1 / this.zoom;
    this.pan = { x: (g.x0 + g.x1) / 2 - view / 2, y: (g.y0 + g.y1) / 2 - view / 2 };
    this.clampPan();
  }

  view() {
    const c = this.canvas;
    const W = c.clientWidth, H = c.clientHeight;
    const S = Math.min(W, H) * this.zoom;
    const ox = (W - Math.min(W, H)) / 2 - this.pan.x * S;
    // Portrait (a phone): the map sits at the top, where thumbs reach it.
    const top = H > W ? 8 : (H - Math.min(W, H)) / 2;
    const oy = top - this.pan.y * S;
    return { S, ox, oy, W, H };
  }

  /** A tank's map: a tap asks for the way there. On a plane's it measures. */
  get onGround(): boolean {
    const m = this.snap?.map;
    return !!m?.map_min && !!m.map_max && !this.snap!.flying && m.map_max[0] - m.map_min[0] <= GROUND_SPAN;
  }

  /** A tap or click on the map. */
  tap(clientX: number, clientY: number) {
    const p = this.pointAt(clientX, clientY), m = this.snap?.map;
    if (!this.onGround || !m) {
      this.measure = p && !this.measure ? p : null;
      this.draw();
      return;
    }
    if (!p || m.generation == null) return;
    const { S } = this.view();
    const near = (x: number, y: number) => Math.hypot(x - p.x, y - p.y) * S <= NEAR;
    const to = this.snap?.route?.to;
    if (to && near(...to)) { void setRoute(null); return; }
    // On a capture zone: its middle.
    const zone = m.objects.find((o) => o.type === "capture_zone" && o.x != null && o.y != null && near(o.x, o.y));
    void setRoute({ gen: m.generation, x: zone?.x ?? p.x, y: zone?.y ?? p.y });
  }

  setZoom(z: number) {
    this.zoom = Math.min(6, Math.max(1, z));
    this.clampPan();
    this.draw();
  }

  panBy(dx: number, dy: number) {
    this.pan.x += dx; this.pan.y += dy;
    this.clampPan();
    this.draw();
  }

  private clampPan() {
    const lim = 1 - 1 / this.zoom;
    this.pan.x = Math.min(lim, Math.max(0, this.pan.x));
    this.pan.y = Math.min(lim, Math.max(0, this.pan.y));
  }

  private icon(o: MapObj, X: number, Y: number) {
    const ctx = this.ctx;
    const k = this.opts.compact ? 0.75 : 1;
    const col = SIDE_COLORS[sideOf(o)];
    ctx.fillStyle = col;
    ctx.strokeStyle = GROUND;
    ctx.lineWidth = 1.5;
    const ang = o.dx != null && o.dy != null ? Math.atan2(o.dy, o.dx) : null;
    const r = (o.icon === "Player" ? 9 : 6) * k;
    ctx.save();
    ctx.translate(X, Y);
    if (o.type === "aircraft" || o.icon === "Player") {
      ctx.rotate((ang ?? -Math.PI / 2) + Math.PI / 2);
      ctx.beginPath();
      ctx.moveTo(0, -r * 1.4); ctx.lineTo(r, r); ctx.lineTo(0, r * 0.4); ctx.lineTo(-r, r); ctx.closePath();
      ctx.fill(); ctx.stroke();
    } else if (o.type === "capture_zone") {
      ctx.strokeStyle = col; ctx.lineWidth = 2.5;
      ctx.beginPath(); ctx.arc(0, 0, 14 * k, 0, 7); ctx.stroke();
    } else if (o.type.startsWith("respawn")) {
      ctx.globalAlpha = 0.6;
      ctx.beginPath(); ctx.rect(-7 * k, -7 * k, 14 * k, 14 * k); ctx.fill();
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

  draw() {
    const ctx = this.ctx, c = this.canvas, snap = this.snap;
    const compact = !!this.opts.compact;
    const dpr = window.devicePixelRatio || 1;
    if (!c.clientWidth || !c.clientHeight) return; // hidden
    c.width = c.clientWidth * dpr;
    c.height = c.clientHeight * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const { S, ox, oy, W, H } = this.view();
    ctx.fillStyle = GROUND;
    ctx.fillRect(0, 0, W, H);
    const m = snap?.map;
    if (!m) {
      ctx.fillStyle = C.mu;
      ctx.font = `400 13px ${MONO}`;
      const t = this.opts.emptyText?.(snap) ?? (snap?.connected ? "The map appears when a battle starts." : "Game not running. Start War Thunder on your PC.");
      ctx.fillText(t, 20, 40);
      return;
    }
    // Everything stays inside the map image; nothing is drawn across the
    // empty canvas around it.
    ctx.save();
    ctx.beginPath(); ctx.rect(ox, oy, S, S); ctx.clip();
    if (this.img.complete && this.img.naturalWidth) ctx.drawImage(this.img, ox, oy, S, S);
    const P = (x: number, y: number) => [ox + x * S, oy + y * S] as const;
    const labels: [string, number, number][] = [];
    type Box = { x: number; y: number; w: number; t: string; color: string };
    const tabs: Box[] = [];
    const labelPx = compact ? 13 : 14;

    // Grid with letters (rows) and numbers (columns), like the in-game map.
    const g = gridOf(m);
    if (g) {
      const { zx: zeroX, zy: zeroY, step } = g;
      const [gx, gy] = P(g.x0, g.y0);
      const [gx1, gy1] = P(g.x1, g.y1);
      // The grid's own frame, then its inner lines, only inside the battle area.
      ctx.strokeStyle = line(0.26);
      ctx.lineWidth = 1;
      ctx.strokeRect(gx + 0.5, gy + 0.5, gx1 - gx - 1, gy1 - gy - 1);
      ctx.strokeStyle = line(0.14);
      // Numbers above the grid and letters left of it when there is room, else
      // just inside it, clear of the A1 corner.
      const numY = gy - oy >= labelPx + 4 ? gy - 5 : gy + labelPx;
      const letX = gx - Math.max(ox, 0) >= 18 ? gx - 9 : gx + 10;
      // A cell is labelled when at least half of it is inside the grid, as in game.
      for (let i = 0, x = zeroX; x < g.x1 - step * 0.5; x += step, i++) {
        if (x > g.x0 + 1e-6) { const [X] = P(x, 0); ctx.beginPath(); ctx.moveTo(X, gy); ctx.lineTo(X, gy1); ctx.stroke(); }
        if (x >= g.x0 - step * 0.5) labels.push([String(i + 1), P(x + step / 2, 0)[0], numY]);
      }
      for (let i = 0, y = zeroY; y < g.y1 - step * 0.5; y += step, i++) {
        if (y > g.y0 + 1e-6) { const [, Y] = P(0, y); ctx.beginPath(); ctx.moveTo(gx, Y); ctx.lineTo(gx1, Y); ctx.stroke(); }
        if (y >= g.y0 - step * 0.5) labels.push([String.fromCharCode(65 + i), letX, P(0, y + step / 2)[1] + 5]);
      }
      // The last partial cell's inner line.
      { const n = Math.floor((g.x1 - zeroX) / step + 1e-6); const x = zeroX + n * step;
        if (x > g.x0 && x < g.x1 - 1e-6) { const [X] = P(x, 0); ctx.beginPath(); ctx.moveTo(X, gy); ctx.lineTo(X, gy1); ctx.stroke(); } }
      { const n = Math.floor((g.y1 - zeroY) / step + 1e-6); const y = zeroY + n * step;
        if (y > g.y0 && y < g.y1 - 1e-6) { const [, Y] = P(0, y); ctx.beginPath(); ctx.moveTo(gx, Y); ctx.lineTo(gx1, Y); ctx.stroke(); } }

      // ThunderSpots: outline each side's top 3 squares, yours in yellow and the enemy's in red
      // (both in ink while your spawn isn't known), the best one of each side thicker.
      // Only on the map whose grid ThunderSpots matched: in a plane the game
      // swaps to the air map, where the same square names are other places.
      const sameGrid = (s: NonNullable<Snapshot["spots"]>) => !!m.grid_zero && !!m.grid_steps
        && Math.abs(m.grid_zero[0] - s.grid_zero[0]) < 1 && Math.abs(m.grid_zero[1] - s.grid_zero[1]) < 1
        && Math.abs(m.grid_steps[0] - s.grid_step) < 0.5;
      const sp = snap?.spots && sameGrid(snap.spots) ? snap.spots : null;
      const cellOf = (sq: string) => {
        const row = sq.charCodeAt(0) - 65, col = Number(sq.slice(1)) - 1;
        return row >= 0 && col >= 0 ? [zeroX + col * step, zeroY + row * step] as const : null;
      };
      // Each square gets a dashed outline and a label tab with its rank ("1 E4").
      // The tab goes above the square, else below it, else just inside its top,
      // whichever doesn't land on a tab already placed; the best squares are
      // placed first, so they get the clear spots. An enemy square that is also
      // one of yours is outlined a little further in, so both outlines show.
      ctx.save();
      ctx.font = `600 12px ${MONO}`;
      if (sp) {
        const hit = (q: Box) => tabs.some((o) => q.x < o.x + o.w && o.x < q.x + q.w && q.y < o.y + TAB_H && o.y < q.y + TAB_H);
        const known = sp.teams.some((t) => t.yours != null);
        const colorOf = (yours: boolean | null) => yours == null ? INK : yours ? YELLOW : RED;
        const tag = (side: string) => known ? "" : side === "north" ? "N" : "S";
        const outlined = new Set<string>();
        for (let rank = 1; rank <= 3; rank++) {
          for (const t of sp.teams) {
            const r = t.spots.find((x) => x.rank === rank);
            const cell = r ? cellOf(r.sq) : null;
            if (!r || !cell) continue;
            const [X, Y] = P(cell[0], cell[1]);
            const size = step * S, color = colorOf(t.yours);
            const inset = outlined.has(r.sq) ? 6 : 2;
            outlined.add(r.sq);
            ctx.strokeStyle = color; ctx.lineWidth = rank === 1 ? 2.5 : 1.5; ctx.setLineDash(rank === 1 ? [7, 5] : [4, 4]);
            ctx.beginPath(); ctx.rect(X + inset, Y + inset, size - inset * 2, size - inset * 2); ctx.stroke();
            ctx.setLineDash([]);
            const text = `${tag(t.side)}${rank} ${r.sq}`;
            const w = ctx.measureText(text).width + 12;
            const spots = [Y + 2 - TAB_H, Y + size - 2, Y + inset + 1].map((y) => ({ x: X + inset, y, w, t: text, color }));
            // Above row A there may be no map left to draw on.
            const fits = spots.filter((q) => q.y >= oy);
            tabs.push(fits.find((q) => !hit(q)) ?? fits[0]);
          }
        }
      }
      ctx.restore();
      // The game draws the zones without their letters; ThunderSpots knows them.
      for (const [name, [x, y]] of sp?.zones ?? []) { const [X, Y] = P(x, y); labels.push([name, X, Y + 4]); }
      if (snap?.spots && !sp) {
        // Say why the squares are gone instead of silently dropping them.
        ctx.font = `400 12px ${MONO}`;
        ctx.lineWidth = 3;
        ctx.strokeStyle = shade(0.85);
        ctx.fillStyle = INK;
        const note = "Air map: the best squares are on the ground map";
        const nx = Math.max(gx, 8) + 4, ny = Math.min(gy1, H) - 12;
        ctx.strokeText(note, nx, ny);
        ctx.fillText(note, nx, ny);
      }
      if (sp && !compact) {
        // Credit pinned to the visible bottom-left, wherever the map is panned.
        ctx.font = `400 12px ${MONO}`;
        ctx.lineWidth = 3;
        ctx.strokeStyle = shade(0.85);
        ctx.fillStyle = INK;
        const legend = sp.teams.some((t) => t.yours != null) ? "ThunderSpots top 3: yellow yours, red enemy" : "ThunderSpots top 3 per side";
        // Credit under the grid's bottom-left corner, kept on screen when panned
        // and clear of the phone map's hint along the bottom edge. A narrow
        // screen drops the map name, then the legend.
        const cx = Math.max(gx, 8), cy = Math.min(gy1 + 20, H - 48);
        const credit = [`${sp.name} · ${legend}`, legend, "ThunderSpots top 3"]
          .find((t) => cx + ctx.measureText(t).width <= W - 8) ?? "ThunderSpots top 3";
        ctx.strokeText(credit, cx, cy);
        ctx.fillText(credit, cx, cy);
      }
    }

    for (const o of m.objects) {
      if (o.type === "airfield" && o.sx != null && o.sy != null && o.ex != null && o.ey != null) {
        const [a, b] = P(o.sx, o.sy);
        const [cc, d] = P(o.ex, o.ey);
        ctx.strokeStyle = SIDE_COLORS[sideOf(o)];
        ctx.lineWidth = 5;
        ctx.lineCap = "butt";
        ctx.beginPath(); ctx.moveTo(a, b); ctx.lineTo(cc, d); ctx.stroke();
        ctx.lineCap = "butt";
      }
    }
    this.opts.overlay?.(ctx, P, S);
    // The way to the place you picked.
    const way = snap?.route?.points ?? [];
    if (way.length > 1) {
      ctx.lineJoin = "round";
      ctx.beginPath();
      way.forEach(([x, y], i) => { const [X, Y] = P(x, y); if (i) ctx.lineTo(X, Y); else ctx.moveTo(X, Y); });
      ctx.strokeStyle = shade(0.85); ctx.lineWidth = compact ? 6 : 7; ctx.stroke();
      ctx.strokeStyle = YELLOW; ctx.lineWidth = compact ? 3 : 4; ctx.stroke();
      ctx.lineJoin = "miter";
    }
    const me = m.objects.find((o) => o.icon === "Player");
    for (const o of m.objects) {
      if (o.x == null || o.y == null || o.icon === "Player") continue;
      const [X, Y] = P(o.x, o.y);
      this.icon(o, X, Y);
    }
    // Grid labels go on top of the markers, on the grid's own edge, with a dark
    // edge so they read over terrain.
    ctx.font = `600 ${labelPx - 1}px ${MONO}`;
    ctx.lineWidth = 3;
    ctx.strokeStyle = shade(0.85);
    ctx.fillStyle = INK;
    ctx.lineJoin = "round"; // the dark edge under the letters
    ctx.textAlign = "center";
    for (const [t, x, y] of labels) { ctx.strokeText(t, x, y); ctx.fillText(t, x, y); }
    ctx.textAlign = "start";
    // Best-spot tabs over the markers, so a tank or a zone never hides them.
    ctx.font = `600 12px ${MONO}`;
    for (const tb of tabs) {
      ctx.fillStyle = tb.color;
      ctx.beginPath(); ctx.rect(tb.x, tb.y, tb.w, TAB_H); ctx.fill();
      ctx.fillStyle = C.bg;
      ctx.fillText(tb.t, tb.x + 6, tb.y + 14);
    }
    ctx.lineWidth = 1;
    if (me?.x != null && me.y != null) {
      const [X, Y] = P(me.x, me.y);
      this.icon(me, X, Y);
    }

    ctx.restore(); // end of the map clip

    // Where the way leads, with how far and how long, and the range for your gun.
    const r = snap?.route;
    if (r) {
      const [X, Y] = P(...r.to);
      const text = r.metres != null && r.seconds != null ? [`${distance(r.metres)} · ${takes(r.seconds)}`] : [];
      // Said once when the way is all but straight.
      if (r.straight_m != null && !(r.metres != null && r.metres < r.straight_m * 1.02)) text.push(`${distance(r.straight_m)} straight`);
      this.flag(X, Y, text, way.map((q) => P(...q)), W, H);
    }

    // Range tool.
    const ms = this.measure;
    if (ms && me?.x != null && me.y != null && m.map_min && m.map_max) {
      const [a, b] = P(me.x, me.y);
      const [cc, d] = P(ms.x, ms.y);
      const dx = (ms.x - me.x) * (m.map_max[0] - m.map_min[0]);
      const dy = (ms.y - me.y) * (m.map_max[1] - m.map_min[1]);
      ctx.strokeStyle = YELLOW;
      ctx.setLineDash([6, 4]);
      ctx.lineWidth = 1.5;
      ctx.beginPath(); ctx.moveTo(a, b); ctx.lineTo(cc, d); ctx.stroke();
      ctx.setLineDash([]);
      this.flag(cc, d, [distance(Math.hypot(dx, dy))], [[a, b], [cc, d]], W, H);
    }
  }

  /** A square on a place you picked and its label: beside, above or below it, wherever
   *  it stays on the canvas and hides least of the line. */
  private flag(X: number, Y: number, text: string[], line: (readonly [number, number])[], W: number, H: number) {
    const ctx = this.ctx;
    ctx.fillStyle = YELLOW; ctx.strokeStyle = GROUND; ctx.lineWidth = 2;
    ctx.strokeRect(X - 6, Y - 6, 12, 12);
    ctx.fillRect(X - 5, Y - 5, 10, 10);
    if (!text.length) return;
    ctx.font = `600 13px ${MONO}`;
    const w = Math.max(...text.map((t) => ctx.measureText(t).width)) + 16, h = text.length * 18 + 6;
    // The line in steps of a few pixels, to count what a label would hide.
    const dots = line.slice(1).flatMap(([x1, y1], i) => {
      const [x0, y0] = line[i], n = Math.ceil(Math.hypot(x1 - x0, y1 - y0) / 4);
      return Array.from({ length: n }, (_, k) => [x0 + (x1 - x0) * k / n, y0 + (y1 - y0) * k / n] as const);
    });
    const hides = ([x, y]: readonly [number, number]) =>
      dots.filter(([a, b]) => a > x - 4 && a < x + w + 4 && b > y - 4 && b < y + h + 4).length
      + (X + 6 > x && X - 6 < x + w && Y + 6 > y && Y - 6 < y + h ? 100 : 0);
    const inside = (v: number, size: number, end: number) => Math.min(end - size - 4, Math.max(4, v));
    const spots = [[X + 12, Y - h / 2], [X - 12 - w, Y - h / 2], [X - w / 2, Y - 12 - h], [X - w / 2, Y + 12]]
      .map(([x, y]) => [inside(x, w, W), inside(y, h, H)] as const);
    const [x, y] = spots.reduce((best, q) => hides(q) < hides(best) ? q : best);
    ctx.fillStyle = YELLOW;
    ctx.fillRect(x, y, w, h);
    ctx.fillStyle = C.bg;
    text.forEach((t, i) => {
      if (i) ctx.font = `400 12px ${MONO}`;
      ctx.fillText(t, x + 8, y + 17 + i * 18);
    });
  }

  /** Map a pointer event to a normalised map point, or null outside the map. */
  pointAt(clientX: number, clientY: number) {
    const { S, ox, oy } = this.view();
    const r = this.canvas.getBoundingClientRect();
    const x = (clientX - r.left - ox) / S, y = (clientY - r.top - oy) / S;
    return x >= 0 && x <= 1 && y >= 0 && y <= 1 ? { x, y } : null;
  }

  /** One line for screen readers: where you are and the best squares. */
  describe(): string {
    const s = this.snap, m = s?.map;
    if (!m) return "Map: no battle running.";
    const sp = s?.spots;
    const tops = (sp?.teams ?? []).map((t) => ` ${t.yours == null ? t.label : t.yours ? "Your side's" : "Enemy side's"} best squares: ${t.spots.map((x) => x.sq).join(", ")}.`).join("");
    const r = s.route;
    const way = r?.metres != null && r.seconds != null ? ` Your route: ${takes(r.seconds)}.` : "";
    return `Map${sp ? ` of ${sp.name}` : ""} with your position and the capture zones.${tops}${way}`;
  }
}
