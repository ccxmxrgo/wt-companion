// The flags of the ten nations. The page loads the game's own from its wiki; these
// plain ones, drawn here (30 by 20), stand in without internet or with pictures off.

const rect = (x: number, y: number, w: number, h: number, c: string) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${c}"/>`;
const n = (v: number) => +v.toFixed(2);

/** A five-pointed star; `turn` in degrees. */
function star(cx: number, cy: number, r: number, c: string, turn = 0): string {
  const p = Array.from({ length: 10 }, (_, i) => {
    const a = ((i * 36 + turn - 90) * Math.PI) / 180, k = i % 2 ? r * 0.382 : r;
    return `${n(cx + k * Math.cos(a))},${n(cy + k * Math.sin(a))}`;
  });
  return `<polygon points="${p.join(" ")}" fill="${c}"/>`;
}
const upright = (a: string, b: string, c: string) => rect(0, 0, 10, 20, a) + rect(10, 0, 10, 20, b) + rect(20, 0, 10, 20, c);

function usa(): string {
  const h = 20 / 13;
  let s = rect(0, 0, 30, 20, "#fff");
  for (let i = 0; i < 13; i += 2) s += rect(0, n(i * h), 30, n(h), "#b8233a");
  s += rect(0, 0, 13, n(7 * h), "#26366b");
  for (let y = 0; y < 5; y++) for (let x = 0; x < (y % 2 ? 4 : 5); x++) s += star(n(1.7 + x * 2.4 + (y % 2 ? 1.2 : 0)), n(1.6 + y * 1.9), 0.85, "#fff");
  return s;
}

const FLAGS: Record<string, string> = {
  usa: usa(),
  germany: rect(0, 0, 30, 6.67, "#111") + rect(0, 6.67, 30, 6.67, "#d3202a") + rect(0, 13.33, 30, 6.67, "#f7c600"),
  ussr: rect(0, 0, 30, 20, "#c5161d") + star(6.6, 3.4, 1.5, "#ffd23c")
    + `<g fill="none" stroke="#ffd23c" stroke-width="1"><path d="M6.9 5.9a3.1 3.1 0 1 1-3.4 4.5"/><path d="M3.9 10.1l-1.2 1.4M4.6 7.4l4.4 4.4"/></g><path d="M3.7 7.7l1.9-1.9 1.1 1.1-1.9 1.9z" fill="#ffd23c"/>`,
  britain: rect(0, 0, 30, 20, "#1f2f6b")
    + `<path d="M0 0l30 20M30 0L0 20" stroke="#fff" stroke-width="4"/><path d="M0 0l30 20M30 0L0 20" stroke="#c8202f" stroke-width="1.5"/><path d="M15 0v20M0 10h30" stroke="#fff" stroke-width="6.6"/><path d="M15 0v20M0 10h30" stroke="#c8202f" stroke-width="4"/>`,
  japan: rect(0, 0, 30, 20, "#f5f5f5") + `<circle cx="15" cy="10" r="6" fill="#bd0f2f"/>`,
  china: rect(0, 0, 30, 20, "#d8261c") + star(5.4, 5.6, 3.2, "#ffd91a") + star(10.6, 2.3, 1.15, "#ffd91a", 23) + star(12.7, 4.5, 1.15, "#ffd91a", 46) + star(12.7, 7.5, 1.15, "#ffd91a") + star(10.6, 9.7, 1.15, "#ffd91a", 23),
  italy: upright("#1c8a43", "#f5f5f5", "#cc2b37"),
  france: upright("#22409a", "#f5f5f5", "#e23340"),
  sweden: rect(0, 0, 30, 20, "#1766a8") + rect(9, 0, 4, 20, "#fcca00") + rect(0, 8, 30, 4, "#fcca00"),
  israel: rect(0, 0, 30, 20, "#f5f5f5") + rect(0, 2, 30, 3, "#1f4fb0") + rect(0, 15, 30, 3, "#1f4fb0")
    + `<path d="M15 6.4l3.1 5.4h-6.2zM15 13.6l-3.1-5.4h6.2z" fill="none" stroke="#1f4fb0" stroke-width=".8"/>`,
};

/** The game's flag. When it doesn't load, the page puts `flag` in its place. */
export const gameFlag = (country: string): string =>
  `<img class="flag" data-flag="${country}" src="https://static.encyclopedia.warthunder.com/gui_skin/country_${country}.svg" alt="" width="48" height="32" decoding="async" referrerpolicy="no-referrer">`;

export const flag = (country: string): string =>
  `<svg class="flag" viewBox="0 0 30 20" aria-hidden="true" focusable="false">${FLAGS[country] ?? rect(0, 0, 30, 20, "#3a3a3a")}</svg>`;
