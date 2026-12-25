// Your past on the map you are on: earlier battles there, the squares where you
// score and die most, your own note, and the old kills and deaths on the live map.

import { api, C, esc, plural, type Heat, type Snapshot } from "./common";
import { drawDeath, drawKill } from "./tacmap";

const KEY = "pastMarks";

export class Past {
  private asked = "";
  private heat: Heat | null = null;
  /** Draw the old kills and deaths on the live map. */
  marks = (() => { try { return localStorage.getItem(KEY) !== "0"; } catch { return true; } })();

  constructor(private changed: () => void) {}

  /** Look up the map once per battle; what this battle adds is left out. */
  update(s: Snapshot) {
    const key = s.map?.key;
    if (!key || !s.match_id) return;
    const ask = `${s.match_id}/${key}`;
    if (ask === this.asked) return;
    this.asked = ask;
    this.heat = null;
    api<Heat>(`/api/maps/${key}?before=${s.match_id}`)
      .then((h) => { if (this.asked === ask) { this.heat = h; this.changed(); } })
      .catch(() => { /* never been here */ });
  }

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
    if (!this.marks || !this.heat) return;
    ctx.save();
    // Quieter than what is on the map now.
    ctx.globalAlpha = 0.75;
    for (const [x, y] of this.heat.kills) { const [X, Y] = P(x, y); drawKill(ctx, X, Y, 3); }
    for (const [x, y] of this.heat.deaths) { const [X, Y] = P(x, y); drawDeath(ctx, X, Y, 4); }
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
  for (const [x, y] of h.kills) { const [X, Y] = P(x, y); drawKill(ctx, X, Y); }
  for (const [x, y] of h.deaths) { const [X, Y] = P(x, y); drawDeath(ctx, X, Y); }
}
