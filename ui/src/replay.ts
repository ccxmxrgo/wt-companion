// A finished battle on its map: your track, where you scored and died, and a clock
// that runs through it with the kill feed. Only your own recorded positions.

import { C, mapPicture, mmss, type MapFrame, type Snapshot } from "./common";
import { drawDeath, drawKill, TacMap } from "./tacmap";

export interface TrackPoint { t: number; x: number | null; y: number | null; map: string | null }
export interface Mark { t: number; kill: boolean }

type Placed = TrackPoint & { x: number; y: number };

/** Longer apart than this (seconds) is another life, not a drive. */
const GAP_S = 3;
/** So is a jump this far (part of the map's width) between two samples. */
const JUMP = 0.04;
const SPEEDS = [10, 30, 60];
/** Battles from before maps were saved: a plain square without a grid. */
const NO_MAP: MapFrame = { map_min: [0, 0], map_max: [1, 1], grid_zero: null, grid_steps: null, grid_size: null };

export class Replay {
  /** Battle second on the clock. */
  t: number;
  private readonly pts: Placed[];
  private readonly marks: { t: number; kill: boolean; at: Placed }[];
  private readonly t0: number;
  private readonly t1: number;
  private speed = SPEEDS[1];
  private frame = 0;
  private last = 0;
  private map: TacMap;
  private shown: string | null | undefined = undefined;
  /** What the maps are called, when there is more than one. */
  private names = new Map<string, string>();
  /** The map you chose for this moment, until you change maps in the battle. */
  private pick: { map: string; while: string | null } | null = null;

  constructor(
    private root: HTMLElement,
    samples: TrackPoint[],
    marks: Mark[],
    end: number,
    private maps: Record<string, MapFrame>,
    /** The map of the battle; a plane in a ground battle also flies over another. */
    private main: string | null,
    private onTime: (t: number, whole: boolean) => void,
  ) {
    // The same ground can be kept twice, when its zones changed in the battle: one map
    // here, the battle's own when it is one of them.
    const keys = [...new Set([main, ...samples.map((p) => p.map)])].filter((k): k is string => !!k && k in maps);
    const ground = (k: string) => JSON.stringify(maps[k]);
    const one = new Map(keys.map((k) => [k, keys.find((o) => ground(o) === ground(k))!]));
    this.pts = samples.filter((p): p is Placed => p.x != null && p.y != null).map((p) => ({ ...p, map: (p.map && one.get(p.map)) ?? p.map }));
    this.t0 = 0;
    this.t1 = Math.max(end, this.pts.at(-1)?.t ?? 0, 1);
    this.t = this.t1;
    this.marks = marks.flatMap((m) => {
      const at = this.nearest(m.t);
      return at ? [{ ...m, at }] : [];
    });
    root.innerHTML = `<div class="trackbox"><canvas class="track" role="img"></canvas><p class="mapcap" hidden></p></div>
      <div class="player">
        <button type="button" class="btn" data-play>Play</button>
        <input type="range" min="0" max="${Math.ceil(this.t1)}" step="1" value="${Math.ceil(this.t1)}" aria-label="Battle time">
        <span class="fig clock"></span>
        <div class="modes"><div class="seg" role="group" aria-label="Map" data-maps></div>
        <div class="seg" role="group" aria-label="Replay speed">${SPEEDS.map((s) => `<button type="button" data-speed="${s}">${s}×</button>`).join("")}</div></div>
      </div>`;
    const cv = root.querySelector("canvas")!;
    cv.setAttribute("aria-label", `Your track on the map, with ${this.marks.filter((m) => m.kill).length} kills and ${this.marks.filter((m) => !m.kill).length} deaths marked`);
    this.map = new TacMap(cv, {
      compact: true, lockFit: true, emptyText: () => "",
      imageUrl: () => (this.shown ? mapPicture(this.shown) : ""),
      overlay: (ctx, P) => this.draw(ctx, P),
    });
    root.addEventListener("click", (e) => {
      const b = (e.target as HTMLElement).closest<HTMLElement>("button");
      if (b?.dataset.play != null) this.toggle();
      // The clock keeps its time: only the map changes.
      if (b?.dataset.map) {
        this.main = b.dataset.map;
        this.pick = { map: b.dataset.map, while: this.at()?.map ?? null };
        this.show();
      }
      if (b?.dataset.speed) { this.speed = Number(b.dataset.speed); this.paint(); }
    });
    root.querySelector("input")!.addEventListener("input", (e) => {
      // Read it first: stopping puts the slider back on the clock.
      const to = Number((e.target as HTMLInputElement).value);
      this.stop();
      this.seek(to);
    });
    // More than one map: choose which one the whole battle is shown on.
    const used = [...new Set(this.pts.map((p) => p.map))].filter((k): k is string => !!k && k in maps);
    if (!this.main || !used.includes(this.main)) this.main = used[0] ?? this.pts[0]?.map ?? null;
    if (used.length > 1) {
      const wide = (k: string) => maps[k].map_max[0] - maps[k].map_min[0];
      const names = [...used].sort((a, b) => wide(a) - wide(b));
      const two = names.length === 2 && wide(names[1]) > 2 * wide(names[0]);
      names.forEach((k, i) => this.names.set(k, two ? ["Ground", "Air"][i] : `Map ${i + 1}`));
      root.querySelector("[data-maps]")!.innerHTML = names.map((k) => `<button type="button" data-map="${k}">${this.names.get(k)}</button>`).join("");
    }
    this.show();
  }

  get playing() { return this.frame !== 0; }
  /** The clock is at the end: the whole battle is on the map. */
  private get whole() { return this.t >= this.t1; }

  toggle() {
    if (this.playing) { this.stop(); return; }
    if (this.whole) this.t = Math.max(this.t0, (this.pts[0]?.t ?? 0) - 1);
    this.last = 0;
    this.frame = requestAnimationFrame(this.step);
    this.show();
  }
  stop() {
    cancelAnimationFrame(this.frame);
    this.frame = 0;
    this.paint();
  }
  seek(t: number) {
    this.t = Math.min(this.t1, Math.max(this.t0, t));
    this.show();
  }
  redraw() { this.map.draw(); }

  private step = (now: number) => {
    // The page moved on to something else.
    if (!this.root.isConnected) { this.frame = 0; return; }
    if (this.last) this.t = Math.min(this.t1, this.t + ((now - this.last) / 1000) * this.speed);
    this.last = now;
    this.frame = this.whole ? 0 : requestAnimationFrame(this.step);
    this.show();
  };

  private nearest(t: number): Placed | null {
    let best: Placed | null = null;
    for (const p of this.pts) if (Math.abs(p.t - t) < 4 && (!best || Math.abs(p.t - t) < Math.abs(best.t - t))) best = p;
    return best;
  }
  /** Last sample at or before the clock. */
  private at(): Placed | null {
    let lo = 0, hi = this.pts.length;
    while (lo < hi) { const m = (lo + hi) >> 1; if (this.pts[m].t <= this.t) lo = m + 1; else hi = m; }
    return this.pts[lo - 1] ?? this.pts[0] ?? null;
  }

  /** The map of the moment; the whole battle is shown on the one you chose. */
  private mapNow(): string | null {
    if (this.whole) return this.main;
    const now = this.at()?.map ?? null;
    if (this.pick && this.pick.while !== now) this.pick = null;
    return this.pick?.map ?? now;
  }

  private show() {
    const key = this.mapNow();
    if (key !== this.shown) {
      this.shown = key;
      // Only the frame and the picture of the map are asked of the snapshot.
      this.map.update({ connected: true, spots: null, map: { ...((key && this.maps[key]) || NO_MAP), key, generation: key ? parseInt(key.slice(-8), 16) : -1, objects: [] } } as unknown as Snapshot);
    } else this.map.draw();
    this.caption();
    this.paint();
    this.onTime(this.t, this.whole);
  }

  /** Which map this is, and whether you are on it: the picture swaps when you take off. */
  private caption() {
    const name = this.shown && this.names.get(this.shown);
    if (!name) return;
    const cap = this.root.querySelector<HTMLElement>(".mapcap")!;
    const here = this.at()?.map ?? null, there = here && this.names.get(here);
    const called = (n: string) => (n.startsWith("Map ") ? n.toLowerCase() : `the ${n.toLowerCase()} map`);
    const title = name.startsWith("Map ") ? name : `${name} map`;
    const text = this.whole || here === this.shown || !there ? title : `${title} · you are on ${called(there)} now`;
    if (cap.textContent === text) return;
    // A new element plays its entrance again, so the switch is noticed.
    const next = cap.cloneNode(false) as HTMLElement;
    next.hidden = false;
    next.textContent = text;
    cap.replaceWith(next);
  }

  private paint() {
    const play = this.root.querySelector<HTMLButtonElement>("[data-play]")!;
    const word = this.playing ? "Pause" : "Play";
    if (play.textContent !== word) play.textContent = word;
    const range = this.root.querySelector("input")!;
    range.value = String(this.t);
    range.style.setProperty("--p", `${(100 * this.t) / this.t1}%`);
    range.setAttribute("aria-valuetext", mmss(this.t));
    this.root.querySelector(".clock")!.textContent = `${mmss(this.t)} / ${mmss(this.t1)}`;
    this.root.querySelectorAll<HTMLElement>("[data-speed], [data-map]").forEach((b) => {
      const on = b.dataset.map ? b.dataset.map === this.shown : Number(b.dataset.speed) === this.speed;
      b.classList.toggle("on", on);
      b.setAttribute("aria-pressed", String(on));
    });
  }

  private draw(ctx: CanvasRenderingContext2D, P: (x: number, y: number) => readonly [number, number]) {
    const line = (upTo: number, color: string, width: number) => {
      ctx.strokeStyle = color; ctx.lineWidth = width; ctx.lineJoin = "round";
      ctx.beginPath();
      let prev: Placed | null = null;
      for (const p of this.pts) {
        if (p.t > upTo) break;
        if (p.map !== this.shown) { prev = null; continue; }
        const [X, Y] = P(p.x, p.y);
        if (prev && p.t - prev.t <= GAP_S && Math.hypot(p.x - prev.x, p.y - prev.y) < JUMP) ctx.lineTo(X, Y); else ctx.moveTo(X, Y);
        prev = p;
      }
      ctx.stroke();
    };
    ctx.save();
    line(this.t, "rgb(10 10 10 / .8)", 5);
    if (!this.whole) line(Infinity, "rgb(245 245 245 / .3)", 1);
    line(this.t, C.yellow, 2.5);
    // Kills last, so a death on the same spot doesn't hide one.
    for (const m of [...this.marks].sort((a, b) => Number(a.kill) - Number(b.kill))) {
      if (m.t > this.t || m.at.map !== this.shown) continue;
      const [X, Y] = P(m.at.x, m.at.y);
      if (m.kill) drawKill(ctx, X, Y); else drawDeath(ctx, X, Y);
    }
    const me = this.at();
    if (me && !this.whole && me.map === this.shown) {
      const [X, Y] = P(me.x, me.y);
      ctx.fillStyle = C.fg; ctx.strokeStyle = C.bg; ctx.lineWidth = 2;
      ctx.fillRect(X - 6, Y - 6, 12, 12); ctx.strokeRect(X - 6, Y - 6, 12, 12);
    }
    ctx.restore();
  }
}
