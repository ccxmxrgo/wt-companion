// Your past on the map you are on: earlier battles there, the squares where you
// score and die most, your own note, and the old kills and deaths on the live map.

import { api, C, esc, plural, type Heat, type Snapshot } from "./common";
import { drawDeath, drawKill } from "./tacmap";

const KEY = "pastMarks";

export class Past {
  private match: number | null = null;
  /** The maps of this battle, by key: their width, and your past there once it is known. */
  private maps = new Map<string, { width: number; heat: Heat | null }>();
  /** The map you are looking at. */
  private at: string | null = null;
  /** Draw the old kills and deaths on the live map. */
  marks = (() => { try { return localStorage.getItem(KEY) !== "0"; } catch { return true; } })();

  constructor(private changed: () => void) {}

  /** Look up each map once per battle; what this battle adds is left out. */
  update(s: Snapshot) {
    const m = s.map;
    if (!m?.key || !m.map_min || !m.map_max || !s.match_id) return;
    if (s.match_id !== this.match) { this.match = s.match_id; this.maps.clear(); }
    this.at = m.key;
    if (this.maps.has(m.key)) return;
    const seen = { width: m.map_max[0] - m.map_min[0], heat: null as Heat | null };
    this.maps.set(m.key, seen);
    api<Heat>(`/api/maps/${m.key}?before=${s.match_id}`)
      .then((h) => { seen.heat = h; this.changed(); })
      .catch(() => { /* never been here */ });
  }

  /** The map that counts is the smallest of the battle: flying over a ground battle
   *  swaps to a much wider one, and your past on the ground stays on the page. */
  private get main(): [string, Heat | null] | null {
    const [first] = [...this.maps].sort((a, b) => a[1].width - b[1].width);
    return first ? [first[0], first[1].heat] : null;
  }
  private get heat(): Heat | null { return this.main?.[1] ?? null; }

  /** The name the place goes by in your history. */
  get name(): string | null { return this.heat?.map.name ?? null; }

  toggle() {
    this.marks = !this.marks;
    try { localStorage.setItem(KEY, this.marks ? "1" : "0"); } catch { /* storage unavailable */ }
    this.changed();
  }

  html(): string {
    const h = this.heat;
    if (!h) return "";
    const m = h.map, known = m.won + m.lost;
    const squares = (word: string, list: Heat["best"], cls: string) => list.length
      ? `<li><span class="lab">${word}</span>${list.map((q) => `<span class="fig ${cls}">${esc(q.sq)}<small>×${q.count}</small></span>`).join("")}</li>` : "";
    const any = h.kills.length + h.deaths.length > 0;
    return `<div class="shead"><h3 class="h">Your past here</h3>${any ? `<button type="button" class="btn small" data-past aria-pressed="${this.marks}">${this.marks ? "Hide marks" : "Show marks"}</button>` : ""}</div>
      <p class="dim">${plural(m.battles, "earlier battle")}, ${plural(h.kills.length, "kill")} and ${plural(h.deaths.length, "death")} on this map${known ? `, won ${m.won} of ${known}` : ""}.</p>
      ${h.best.length || h.worst.length ? `<ul class="squares">${squares("You die in", h.worst, "bad")}${squares("You score in", h.best, "warn")}</ul>` : ""}
      ${any && this.marks ? `<p class="legend"><span class="li"><span class="k kill"></span>You scored</span><span class="li"><span class="k death"></span>You died</span></p>` : ""}
      ${m.note ? `<p class="ownnote">${esc(m.note)}</p>` : ""}`;
  }

  draw(ctx: CanvasRenderingContext2D, P: (x: number, y: number) => readonly [number, number]) {
    // On the map they belong to only: elsewhere the same spot is another place.
    if (!this.marks || !this.heat || this.main?.[0] !== this.at) return;
    ctx.save();
    // Quieter than what is on the map now.
    ctx.globalAlpha = 0.75;
    // Kills on top: the cross still shows around the smaller square.
    for (const [x, y] of this.heat.deaths) { const [X, Y] = P(x, y); drawDeath(ctx, X, Y, 4); }
    for (const [x, y] of this.heat.kills) { const [X, Y] = P(x, y); drawKill(ctx, X, Y, 3); }
    ctx.restore();
  }
}

/** Where you went on one map (brighter is longer), your kills and your deaths. */
export function drawHeat(h: Heat, ctx: CanvasRenderingContext2D, P: (x: number, y: number) => readonly [number, number], S: number) {
  const cell = S / h.n, max = Math.max(1, ...h.cells);
  ctx.save();
  ctx.filter = `blur(${Math.max(2, cell * 0.6)}px)`;
  h.cells.forEach((c, i) => {
    if (!c) return;
    const [X, Y] = P((i % h.n) / h.n, Math.floor(i / h.n) / h.n);
    ctx.globalAlpha = 0.18 + 0.6 * Math.sqrt(c / max);
    ctx.fillStyle = C.yellow;
    ctx.fillRect(X, Y, cell + 0.5, cell + 0.5);
  });
  ctx.restore();
  for (const [x, y] of h.deaths) { const [X, Y] = P(x, y); drawDeath(ctx, X, Y); }
  for (const [x, y] of h.kills) { const [X, Y] = P(x, y); drawKill(ctx, X, Y); }
}
