// Stats: your battles by nation. The lineups you took, each vehicle in them, and
// every vehicle you drove, with a picture and what you did in it.
import { br, esc, kd, plural, vname } from "./common";
import { flag, gameFlag } from "./flags";

interface Score { battles: number; kills: number; deaths: number; won: number; lost: number }
interface Driven extends Score { id: string; name: string; br: number | null }
interface Lineup extends Score { army: string; br: number | null; known: boolean; vehicles: Driven[]; others: Driven[] }
interface Nation extends Score { country: string; lineups: Lineup[]; vehicles: Driven[] }
export interface Nations { pictures: boolean; nations: Nation[] }

/** In the game's own order. */
const NAMES: Record<string, string> = {
  usa: "USA", germany: "Germany", ussr: "USSR", britain: "Britain", japan: "Japan",
  china: "China", italy: "Italy", france: "France", sweden: "Sweden", israel: "Israel",
};
const nameOf = (c: string) => esc(NAMES[c] ?? c);
const ARMY: Record<string, string> = { tank: "tanks", air: "planes", ship: "ships" };

/** The official wiki names its pictures after the vehicle's id. */
const picture = (id: string) => `https://static.encyclopedia.warthunder.com/images/${encodeURIComponent(id)}.png`;

const did = (s: Score) => `${plural(s.kills, "kill")}, ${plural(s.deaths, "death")}`;
const fig = (label: string, v: string, small = "") => `<div><span class="lab">${label}</span><span class="fig">${v}${small ? `<small>${small}</small>` : ""}</span></div>`;
/** What you come here for: K/D, battles, wins. */
const figures = (s: Score) => {
  const ended = s.won + s.lost;
  return fig("K/D", kd(s.kills, s.deaths), did(s)) + fig("Battles", String(s.battles)) + fig("Won", ended ? String(s.won) : "—", ended ? `of ${ended}` : "");
};

/** One vehicle, like a slot of the game's crew bar. */
function slot(v: Driven, pictures: boolean, inLineup: boolean, hidden = false): string {
  const unused = inLineup && !v.battles;
  return `<li class="slot${unused ? " unused" : ""}"${hidden ? " hidden" : ""}>
    <p class="who"><span title="${vname(v.name)}">${vname(v.name)}</span><b>${br(v.br)}</b></p>
    ${pictures ? `<img src="${picture(v.id)}" alt="" width="512" height="256" loading="lazy" decoding="async" referrerpolicy="no-referrer">` : ""}
    ${unused ? `<p class="did">Not used</p>` : `<p class="fig">${kd(v.kills, v.deaths)}<small>K/D</small></p>
    <p class="did">${did(v)}</p>${inLineup ? "" : `<p class="did">${plural(v.battles, "battle")}</p>`}`}
  </li>`;
}

function lineup(l: Lineup, pictures: boolean, hidden: boolean): string {
  return `<li${hidden ? " hidden" : ""}>
    <div class="sum">${fig("BR", br(l.br), ARMY[l.army] ?? "")}${figures(l)}</div>
    <ul class="slots">${l.vehicles.map((v) => slot(v, pictures, true)).join("")}</ul>
    ${l.others.length ? `<p class="did also">Also drove ${l.others.map((v) => `${vname(v.name)} (${did(v)})`).join(", ")}.</p>` : ""}
    ${l.known ? "" : `<p class="did also">No replay of ${l.battles === 1 ? "this battle" : "these battles"}, so this is only what you spawned.</p>`}
  </li>`;
}

/** `more` is the button that shows the hidden ones. */
export function nationsHtml(d: Nations, chosen: string, more: (shown: number, all: number) => string): string {
  const open = chosen || d.nations[0]?.country || "usa";
  const played = new Map(d.nations.map((n) => [n.country, n]));
  const all = [...Object.keys(NAMES), ...[...played.keys()].filter((c) => !NAMES[c])];
  const menu = `<div class="nations" role="group" aria-label="Nation">${all.map((c) => {
    const b = played.get(c)?.battles ?? 0;
    return `<button type="button" data-nation="${esc(c)}" aria-pressed="${c === open}"${b ? "" : ` class="none"`}>${NAMES[c] && d.pictures ? gameFlag(c) : flag(c)}<span>${nameOf(c)}</span><small>${b}<span> battle${b === 1 ? "" : "s"}</span></small></button>`;
  }).join("")}</div>`;
  const head = `<div class="head"><h2 class="h">Nations</h2></div>${menu}`;
  const n = played.get(open);
  if (!n) return `${head}<p class="empty"><b>No battles with ${nameOf(open)} yet.</b> Play one with the companion running and your lineups show here.</p>`;
  const LINEUPS = 5, CARS = 15;
  return `${head}
    <div class="figs big three">${figures(n)}</div>
    <div class="part"><h3>Lineups <span>${n.lineups.length}</span></h3>
      <ul class="lineups">${n.lineups.map((l, i) => lineup(l, d.pictures, i >= LINEUPS)).join("")}</ul>${more(LINEUPS, n.lineups.length)}</div>
    <div class="part"><h3>Vehicles <span>${n.vehicles.length}</span></h3>
      <ul class="slots all">${n.vehicles.map((v, i) => slot(v, d.pictures, false, i >= CARS)).join("")}</ul>${more(CARS, n.vehicles.length)}</div>
    <p class="session">Won only counts battles with a result.${d.pictures ? " Pictures from the War Thunder Wiki, wiki.warthunder.com." : ""}</p>`;
}
