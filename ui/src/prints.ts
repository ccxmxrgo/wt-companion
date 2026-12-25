// In-game pictures of good positions, under the map on the Live tab. They are
// WarDevOps' (MapTactic, wardevops.github.io, all rights reserved): the page
// loads them from their site, unchanged and credited; the app ships none.
//
// The game never names the map, so it is recognised by its picture: the battle
// grid cut out of the game's own map image has to look like the drawing
// WarDevOps placed its positions on (fingerprints in prints-data.ts).

import { esc, MONO, C, sideOf, type MapView, type Snapshot } from "./common";
import { LAYOUTS } from "./prints-data";

const SITE = "https://wardevops.github.io/";
type XY = [number, number];

/** One WarDevOps layout with pictures. Places are % of the battle grid. */
export interface Layout {
  name: string; slug: string; mode: string;
  /** What the drawing looks like, see `look`. */
  sig: string;
  /** Tank spawns of their red and blue side. */
  red: XY[]; blue: XY[];
  /** Capture points, only where several layouts share one drawing. */
  caps?: XY[];
}
/** A position as their site stores it. */
interface Marker { type: string; x: number; y: number; comment?: string; commentEn?: string; commentImages?: string[] }
interface Print { x: number; y: number; square: string; kind: string; note: string; images: string[] }

const KINDS: Record<string, string> = { mainBattleTank: "Main battle tank", lightTank: "Light tank", tankDestroyer: "Tank destroyer" };
/** Fingerprint size and blur, as in scripts/prints-data.py. */
const N = 24, SIGMA = 3;
/** Real battles score 0.50 to 0.95 on their own map and at most 0.33 on another. */
const ALIKE = 0.42;
/** Pictures shown before "Show all": they are about 1.5 MB each. */
const FIRST = 6;

/** The battle grid in map coordinates (0..1), also where it runs past the image. */
function area(m: MapView) {
  if (!m.grid_zero || !m.grid_size || !m.map_min || !m.map_max) return null;
  const w = m.map_max[0] - m.map_min[0], h = m.map_max[1] - m.map_min[1];
  const a = { x: (m.grid_zero[0] - m.map_min[0]) / w, y: (m.map_max[1] - m.grid_zero[1]) / h, w: m.grid_size[0] / w, h: m.grid_size[1] / h };
  return a.w > 0 && a.h > 0 ? a : null;
}
type Area = NonNullable<ReturnType<typeof area>>;

/** Brightness of a picture on a small grid, without its slow changes and its rim. */
function look(img: HTMLImageElement, a: Area): number[] {
  const k = 8, cv = document.createElement("canvas");
  cv.width = cv.height = N * k;
  const ctx = cv.getContext("2d", { willReadFrequently: true })!;
  ctx.imageSmoothingQuality = "high";
  ctx.fillRect(0, 0, N * k, N * k);
  // Placing the whole image (instead of cutting it) also works when the grid runs past it.
  ctx.drawImage(img, (-a.x / a.w) * N * k, (-a.y / a.h) * N * k, (N * k) / a.w, (N * k) / a.h);
  const px = ctx.getImageData(0, 0, N * k, N * k).data;
  const v = new Array<number>(N * N).fill(0);
  for (let i = 0; i < px.length; i += 4) {
    const p = i / 4, x = p % (N * k), y = (p - x) / (N * k);
    v[Math.floor(y / k) * N + Math.floor(x / k)] += (0.299 * px[i] + 0.587 * px[i + 1] + 0.114 * px[i + 2]) / (k * k);
  }
  const R = 4 * SIGMA, g = Array.from({ length: 2 * R + 1 }, (_, i) => Math.exp(-((i - R) ** 2) / (2 * SIGMA * SIGMA)));
  const sum = g.reduce((p, c) => p + c, 0);
  const mirror = (i: number) => (i < 0 ? -1 - i : i >= N ? 2 * N - 1 - i : i);
  const blur = (src: number[], at: (line: number, i: number) => number) => {
    const out = new Array<number>(N * N);
    for (let l = 0; l < N; l++) for (let i = 0; i < N; i++) {
      let s = 0;
      for (let j = -R; j <= R; j++) s += g[j + R] * src[at(l, mirror(i + j))];
      out[at(l, i)] = s / sum;
    }
    return out;
  };
  const soft = blur(blur(v, (l, i) => l * N + i), (l, i) => i * N + l);
  const out: number[] = [];
  for (let y = 1; y < N - 1; y++) for (let x = 1; x < N - 1; x++) out.push(v[y * N + x] - soft[y * N + x]);
  return out;
}

/** How alike two fingerprints are: 1 the same, 0 unrelated. */
function alike(a: ArrayLike<number>, b: ArrayLike<number>) {
  const n = a.length;
  let ma = 0, mb = 0;
  for (let i = 0; i < n; i++) { ma += a[i] / n; mb += b[i] / n; }
  let ab = 0, aa = 0, bb = 0;
  for (let i = 0; i < n; i++) { const p = a[i] - ma, q = b[i] - mb; ab += p * q; aa += p * p; bb += q * q; }
  return aa && bb ? ab / Math.sqrt(aa * bb) : 0;
}
const unpack = (s: string) => Int8Array.from(atob(s), (c) => c.charCodeAt(0));

const near = (p: XY, list: XY[]) => Math.min(...list.map((q) => Math.hypot(p[0] - q[0], p[1] - q[1])));
const mean = (l: number[]) => l.reduce((a, b) => a + b, 0) / l.length;

/** The layout this map picture and these capture points belong to, or null. */
export function recognise(img: HTMLImageElement, m: MapView): Layout | null {
  const a = area(m);
  if (!a) return null;
  const mine = look(img, a);
  const scores = new Map<string, number>();
  for (const l of LAYOUTS) if (!scores.has(l.sig)) scores.set(l.sig, alike(mine, unpack(l.sig)));
  const [sig, best] = [...scores].reduce((p, c) => (c[1] > p[1] ? c : p));
  if (best < ALIKE) return null;
  const tied = LAYOUTS.filter((l) => l.sig === sig);
  const zones = places(m, a, (o) => o.type === "capture_zone");
  // Same number of points first, then the closest ones.
  const off = (l: Layout) => !l.caps || !zones.length ? 0 : Math.abs(l.caps.length - zones.length) * 1000 + mean(zones.map((z) => near(z, l.caps!)));
  return tied.reduce((p, c) => (off(c) < off(p) ? c : p));
}

/** Where some of the game's markers are, as % of the battle grid. */
function places(m: MapView, a: Area, want: (o: MapView["objects"][number]) => boolean): XY[] {
  return m.objects.filter((o) => o.x != null && o.y != null && want(o)).map((o) => [((o.x! - a.x) / a.w) * 100, ((o.y! - a.y) / a.h) * 100]);
}

/** Which of their sides you start on, from your team's tank spawns: null until
 *  the game shows them, "other" when this battle's spawns aren't the ones the
 *  positions were picked for (another mode of the same map). */
export function yourColour(m: MapView, l: Layout): "Red" | "Blue" | "other" | null {
  const a = area(m);
  const spawns = a ? places(m, a, (o) => o.type.startsWith("respawn_base_tank") && ["friendly", "squad"].includes(sideOf(o))) : [];
  if (!spawns.length) return null;
  const [red, blue] = [l.red, l.blue].map((s) => mean(spawns.map((p) => near(p, s))));
  // A spawn is a block of points, so allow about one grid square.
  return Math.min(red, blue) > 15 ? "other" : red < blue ? "Red" : "Blue";
}

// Their positions, one file for all maps: read once, the first time a map has pictures.
let layouts: Promise<Record<string, Marker[]>> | null = null;
const positions = () => (layouts ??= fetch(`${SITE}assets/data/maptactic.json`)
  .then((r) => { if (!r.ok) throw new Error(String(r.status)); return r.json(); })
  .then((j) => j.markers as Record<string, Marker[]>));

function printsOf(list: Marker[], start: XY[], m: MapView): Print[] {
  const [sx, sy] = m.grid_steps && m.grid_size ? [(m.grid_steps[0] / m.grid_size[0]) * 100, (m.grid_steps[1] / m.grid_size[1]) * 100] : [0, 0];
  return list.flatMap((k): Print[] => {
    const kind = KINDS[k.type.replace(/Red$/, "")];
    // Only pictures: a few positions have a video instead.
    const images = (k.commentImages ?? []).filter((i) => /^[^/\\]+\/scr_[^/\\]+\.webp$/.test(i));
    if (!kind || !images.length || !Number.isFinite(k.x) || !Number.isFinite(k.y)) return [];
    return [{
      x: k.x, y: k.y, kind, note: k.commentEn || k.comment || "",
      square: sx && sy ? `${String.fromCharCode(65 + Math.floor(k.y / sy))}${Math.floor(k.x / sx) + 1}` : "",
      images: images.map((i) => `${SITE}img/${i.split("/").map(encodeURIComponent).join("/")}`),
    }];
  }).sort((p, q) => near([p.x, p.y], start) - near([q.x, q.y], start)); // the ones you reach first
}

/** The pictures of the battle on screen. The dashboard feeds it snapshots and
 *  puts `html()` under the map; `draw` marks the numbered places on the map. */
export class Prints {
  private match: number | null = null;
  private gen: number | null | undefined = undefined;
  private map: MapView | null = null;
  private layout: Layout | null = null;
  private mine: "Red" | "Blue" | "other" | null = null;
  private all: Record<"Red" | "Blue", Print[]> | null = null;
  private failed = false;
  private enemy = false;
  private open = false;
  private hot = -1;
  /** The map on screen is the one the places are on (in a plane the game swaps to the air map). */
  private onMap = false;

  constructor(private changed: () => void) {}

  /** The map's name, when it is one with pictures. */
  get name() { return this.layout?.name ?? null; }
  get slug() { return this.layout?.slug ?? null; }
  /** True once this map was looked at and has no pictures. */
  get none() { return this.gen !== undefined && !this.layout; }
  has(match: number | null) { return !!this.layout && this.match === match; }

  update(s: Snapshot, picture: HTMLImageElement | null) {
    if (s.match_id !== this.match) {
      this.match = s.match_id;
      this.gen = undefined; this.map = this.layout = this.mine = this.all = null;
      this.failed = this.enemy = this.open = false; this.hot = -1;
    }
    const m = s.map;
    if (!m || !picture) return;
    if (m.generation !== this.gen) {
      this.gen = m.generation;
      const l = recognise(picture, m);
      this.onMap = !!l;
      if (l && l !== this.layout) { this.layout = l; this.map = m; this.mine = null; this.all = null; this.load(l, m); }
    }
    if (this.onMap && this.layout) this.mine ??= yourColour(m, this.layout);
  }

  private load(l: Layout, m: MapView) {
    positions().then((k) => {
      if (this.layout !== l) return;
      const side = (c: "Red" | "Blue") => printsOf(k[`${l.name}::${l.mode}|${c}`] ?? [], c === "Red" ? l.red : l.blue, m);
      this.all = { Red: side("Red"), Blue: side("Blue") };
      this.changed();
    }).catch(() => { layouts = null; if (this.layout === l) { this.failed = true; this.changed(); } });
  }

  private get side() { return this.enemy !== (this.mine === "Blue") ? "Blue" as const : "Red" as const; }
  private get list() { return this.all?.[this.side] ?? []; }
  private get shown() { return this.open ? this.list : this.list.slice(0, FIRST); }

  html(): string {
    const l = this.layout;
    if (!l) return "";
    const n = this.list.length;
    // Without your spawn, name each side by where it starts.
    const where = (p: XY[]) => { const [x, y] = [mean(p.map((q) => q[0])) - 50, mean(p.map((q) => q[1])) - 50]; return Math.abs(y) >= Math.abs(x) ? (y < 0 ? "North" : "South") : x < 0 ? "West" : "East"; };
    const known = this.mine === "Red" || this.mine === "Blue";
    const names = known ? ["Your side", "Enemy side"] : [`${where(l.red)} start`, `${where(l.blue)} start`];
    const seg = `<div class="seg" role="group" aria-label="Whose positions">${names.map((t, i) =>
      `<button data-side="${i}" class="${this.enemy === !!i ? "on" : ""}" aria-pressed="${this.enemy === !!i}">${t}</button>`).join("")}</div>`;
    const body = this.failed ? `<p class="dim">WarDevOps couldn't be reached, so there are no pictures this time.</p>`
      : !this.all ? `<p class="dim">Loading the positions…</p>`
      : !n ? `<p class="dim">No pictures for this side of the map.</p>`
      : `<div class="shots">${this.shown.map((p, i) => `<button class="shot" data-shot="${i}">
          <img src="${esc(p.images[0])}" alt="In-game view of position ${i + 1}${p.square ? ` in ${p.square}` : ""}" loading="lazy" decoding="async" width="2560" height="1440">
          <span class="cap"><b>P${i + 1}</b> ${esc(p.square)} <span>${p.kind}${p.images.length > 1 ? ` · ${p.images.length} views` : ""}</span></span>
          ${p.note ? `<span class="cap note">${esc(p.note)}</span>` : ""}</button>`).join("")}</div>
        ${n > FIRST ? `<button class="btn small" data-more>${this.open ? "Show fewer" : `Show all ${n}`}</button>` : ""}`;
    const moved = this.mine === "other" ? `<p class="dim moved">The teams start elsewhere in this battle, so these are sorted by the usual starts.</p>` : "";
    return `<div class="shead"><h3 class="lab">In-game pictures</h3>${seg}</div>${moved}${body}
      <p class="credit">Positions and pictures: WarDevOps &amp; 부릉부릉, loaded from their site.</p>`;
  }

  /** Clicks inside the pictures: side, show all, enlarge. */
  click(t: HTMLElement) {
    const side = t.closest<HTMLElement>("[data-side]"), shot = t.closest<HTMLElement>("[data-shot]");
    if (side) { this.enemy = side.dataset.side === "1"; this.hot = -1; this.changed(); }
    else if (t.closest("[data-more]")) { this.open = !this.open; this.changed(); }
    else if (shot) this.enlarge(this.shown[Number(shot.dataset.shot)], Number(shot.dataset.shot));
  }

  /** Point at a picture: its place lights up on the map. Says whether that changed. */
  point(t: HTMLElement | null): boolean {
    const i = Number(t?.closest<HTMLElement>("[data-shot]")?.dataset.shot ?? -1);
    if (i === this.hot) return false;
    this.hot = i;
    return true;
  }

  private enlarge(p: Print | undefined, i: number) {
    if (!p) return;
    const d = document.createElement("dialog");
    d.className = "bigshot";
    d.innerHTML = `<div class="bar"><b>P${i + 1}</b> ${esc(p.square)} <span>${p.kind}</span><button class="btn small" autofocus>Close</button></div>
      ${p.images.map((u) => `<img src="${esc(u)}" alt="In-game view of position ${i + 1}" width="2560" height="1440">`).join("")}
      <p class="credit">WarDevOps &amp; 부릉부릉</p>`;
    d.addEventListener("click", () => d.close());
    d.addEventListener("close", () => d.remove());
    document.body.append(d);
    d.showModal();
  }

  /** Number the places on the map (TacMap's overlay). */
  draw(ctx: CanvasRenderingContext2D, P: (x: number, y: number) => readonly [number, number]) {
    const a = this.map && this.onMap ? area(this.map) : null;
    if (!a) return;
    ctx.save();
    ctx.font = `600 11px ${MONO}`;
    ctx.textAlign = "center";
    // The one pointed at last, so nothing covers it.
    const order = this.shown.map((p, i) => ({ p, i })).sort((q, r) => Number(q.i === this.hot) - Number(r.i === this.hot));
    for (const { p, i } of order) {
      const [X, Y] = P(a.x + (p.x / 100) * a.w, a.y + (p.y / 100) * a.h);
      const t = `P${i + 1}`, w = ctx.measureText(t).width + 8, hot = i === this.hot;
      ctx.fillStyle = hot ? C.fg : C.bg;
      ctx.strokeStyle = C.fg;
      ctx.lineWidth = 1;
      ctx.beginPath(); ctx.rect(Math.round(X - w / 2) + 0.5, Math.round(Y - 8) + 0.5, Math.round(w), 16); ctx.fill(); ctx.stroke();
      ctx.fillStyle = hot ? C.bg : C.fg;
      ctx.fillText(t, X, Y + 4.5);
    }
    ctx.restore();
  }
}
