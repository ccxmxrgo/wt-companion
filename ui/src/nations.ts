// Stats: your battles by nation. The lineups you took, each vehicle in them, and
// every vehicle you drove, with a picture and what you did in it.
import { br, esc, kd, plural, vname } from "./common";

interface Score { battles: number; kills: number; deaths: number; won: number; lost: number }
interface Driven extends Score { id: string; name: string; br: number | null }
interface Lineup extends Score { army: string; br: number | null; known: boolean; vehicles: Driven[]; others: Driven[] }
interface Nation extends Score { country: string; lineups: Lineup[]; vehicles: Driven[] }
export interface Nations { pictures: boolean; nations: Nation[] }

const NAMES: Record<string, string> = {
  usa: "USA", germany: "Germany", ussr: "USSR", britain: "Great Britain", japan: "Japan",
  china: "China", italy: "Italy", france: "France", sweden: "Sweden", israel: "Israel",
};
const nameOf = (c: string) => esc(NAMES[c] ?? c);
const ARMY: Record<string, string> = { tank: "Tanks", air: "Planes", ship: "Ships" };

/** The official wiki names its pictures after the vehicle's id. */
const picture = (id: string) => `https://static.encyclopedia.warthunder.com/images/${encodeURIComponent(id)}.png`;

const won = (s: Score) => (s.won + s.lost ? `won ${s.won} of ${s.won + s.lost}` : "");
const did = (s: Score) => `${plural(s.kills, "kill")}, ${plural(s.deaths, "death")}`;

function car(v: Driven, pictures: boolean, inLineup: boolean, hidden = false): string {
  const unused = inLineup && !v.battles;
  return `<li class="car${unused ? " unused" : ""}"${hidden ? " hidden" : ""}>
    ${pictures ? `<img src="${picture(v.id)}" alt="" width="512" height="256" loading="lazy" decoding="async" referrerpolicy="no-referrer">` : ""}
    <p class="who" title="${vname(v.name)}">${vname(v.name)}</p>
    ${unused ? "" : `<p class="fig">${kd(v.kills, v.deaths)}<small>K/D</small></p>
    <p class="did">${did(v)}</p>`}
    <p class="did">BR ${br(v.br)}${unused ? ", not used" : inLineup ? "" : `, ${plural(v.battles, "battle")}`}</p>
  </li>`;
}

function lineup(l: Lineup, pictures: boolean, hidden: boolean): string {
  return `<li${hidden ? " hidden" : ""}>
    <div class="sum">
      <p class="fig">${br(l.br)}<small>${ARMY[l.army] ?? ""}</small></p>
      <p class="fig">${kd(l.kills, l.deaths)}<small>K/D</small></p>
      <p class="did">${did(l)}</p>
      <p class="did">${[plural(l.battles, "battle"), won(l)].filter(Boolean).join(", ")}</p>
    </div>
    <div>
      <ul class="cars">${l.vehicles.map((v) => car(v, pictures, true)).join("")}</ul>
      ${l.others.length ? `<p class="did also">Also drove ${l.others.map((v) => `${vname(v.name)} (${did(v)})`).join(", ")}.</p>` : ""}
      ${l.known ? "" : `<p class="did also">No replay of ${l.battles === 1 ? "this battle" : "these battles"}, so this is only what you spawned.</p>`}
    </div>
  </li>`;
}

/** `more` is the button that shows the hidden ones. */
export function nationsHtml(d: Nations, chosen: string, more: (shown: number, all: number) => string): string {
  const n = d.nations.find((x) => x.country === chosen) ?? d.nations[0];
  if (!n) return `<div class="head"><h2 class="h">Nations</h2></div><p class="empty"><b>No battles yet.</b> Play with the companion running and your lineups and vehicles show here, by nation.</p>`;
  const LINEUPS = 5, CARS = 15;
  const ended = n.won + n.lost;
  return `<div class="head"><h2 class="h">Nations</h2>
      <div class="seg" role="group" aria-label="Nation">${d.nations.map((x) => `<button type="button" data-nation="${esc(x.country)}" class="${x === n ? "on" : ""}" aria-pressed="${x === n}">${nameOf(x.country)}</button>`).join("")}</div></div>
    <div class="in"><div class="figs big three">
      <div><span class="lab">Battles</span><span class="fig">${n.battles}</span></div>
      <div><span class="lab">K/D</span><span class="fig">${kd(n.kills, n.deaths)}</span></div>
      <div><span class="lab">Won</span><span class="fig">${ended ? `${n.won}<small>of ${ended}</small>` : "—"}</span></div>
    </div></div>
    <div class="part"><h3>Lineups <span>${n.lineups.length}</span></h3>
      <ul class="lineups">${n.lineups.map((l, i) => lineup(l, d.pictures, i >= LINEUPS)).join("")}</ul>${more(LINEUPS, n.lineups.length)}</div>
    <div class="part"><h3>Vehicles <span>${n.vehicles.length}</span></h3>
      <ul class="cars all">${n.vehicles.map((v, i) => car(v, d.pictures, false, i >= CARS)).join("")}</ul>${more(CARS, n.vehicles.length)}</div>
    ${d.pictures ? `<p class="session">Pictures from the War Thunder Wiki, wiki.warthunder.com.</p>` : ""}`;
}
