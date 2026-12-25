// The Progress tab: how your last battles went, your records, your medals and the
// time of day you play best. Everything comes from your own recorded battles.

import { esc, kd, mmss, plural, vname, type MedalStat } from "./common";

interface Record { name: string; value: number; unit: "kills" | "medals" | "s"; match_id: number; at: string; vehicle: string }
interface DayPart { name: string; hours: string; battles: number; kills: number; deaths: number; won: number; lost: number }
export interface Progress { medals: MedalStat[]; records: Record[]; day: DayPart[] }
/** The part of a battle row the form chart needs. */
export interface FormRow { id: number; started_at: string; vehicles: string; kills: number; deaths: number; result: "won" | "lost" | null }

/** Battles in the form chart. */
const LAST = 50;

const day = (iso: string) => new Date(iso).toLocaleDateString(undefined, { dateStyle: "medium" });

/** Kills up, deaths down, one column per battle, the newest on the right. */
function form(rows: FormRow[]): string {
  const last = rows.slice(0, LAST);
  if (last.length < 5) return `<p class="empty"><b>Not enough battles yet.</b> After five, your kills and deaths show here battle by battle.</p>`;
  const top = Math.max(1, ...last.map((r) => r.kills)), low = Math.max(1, ...last.map((r) => r.deaths));
  const mean = (list: FormRow[], f: (r: FormRow) => number) => (list.reduce((n, r) => n + f(r), 0) / list.length).toFixed(1);
  const before = rows.slice(LAST, 2 * LAST);
  const per = (list: FormRow[]) => `${mean(list, (r) => r.kills)} kills and ${mean(list, (r) => r.deaths)} deaths a battle`;
  const ratio = (list: FormRow[]) => list.reduce((n, r) => n + r.kills, 0) / Math.max(1, list.reduce((n, r) => n + r.deaths, 0));
  const now = ratio(last), was = before.length >= 20 ? ratio(before) : 0;
  const change = was ? now / was : 0;
  const lead = !was ? `K/D ${now.toFixed(2)} over your last ${last.length} battles`
    : `${change >= 1.25 ? "Better lately" : change >= 1.08 ? "A bit better lately" : change > 0.92 ? "About the same as before" : change > 0.8 ? "A bit worse lately" : "Worse lately"}: K/D ${now.toFixed(2)}, was ${was.toFixed(2)}`;
  const cols = [...last].reverse().map((r) => {
    const what = `${day(r.started_at)}: ${plural(r.kills, "kill")}, ${plural(r.deaths, "death")}${r.vehicles ? `, ${r.vehicles}` : ""}`;
    return `<a href="#matches/${r.id}" title="${esc(what)}" aria-label="${esc(what)}"><i class="k" style="height:${r.kills * 100 / top}%"></i><i class="d" style="height:${r.deaths * 100 / low}%"></i></a>`;
  }).join("");
  return `<p class="lead">${lead}</p>
    <div class="form" style="--top:${top}fr;--low:${low}fr;--at:${(top / (top + low)).toFixed(4)}">${cols}</div>
    <p class="legend"><span class="li"><span class="k kill"></span>Kills, most ${top}</span><span class="li"><span class="k lost"></span>Deaths, most ${low}</span><span class="li">Oldest left, newest right. Click a column to open the battle.</span></p>
    <p class="session">Your last ${last.length}: ${per(last)}.${before.length >= 20 ? ` The ${before.length} before: ${per(before)}.` : ""}</p>`;
}

function records(list: Record[]): string {
  if (!list.length) return `<p class="empty"><b>No records yet.</b> Your best battles are kept here.</p>`;
  const figure = (r: Record) => (r.unit === "s" ? (r.value < 60 ? `${r.value.toFixed(0)}<small>s</small>` : mmss(r.value)) : `${r.value}<small>${r.value === 1 ? r.unit.slice(0, -1) : r.unit}</small>`);
  return `<ul class="records">${list.map((r) => `<li><a href="#matches/${r.match_id}">
      <span class="lab">${esc(r.name)}</span><span class="fig">${figure(r)}</span>
      <span class="who">${r.vehicle ? vname(r.vehicle) : "—"}</span><span class="dim">${day(r.at)}</span></a></li>`).join("")}</ul>`;
}

function medals(list: MedalStat[]): string {
  if (!list.length) return `<p class="empty"><b>No medals yet.</b> The ones the kill feed announces for you are counted here.</p>`;
  return `<table class="medals"><thead><tr><th>Medal</th><th class="num">Times</th><th class="num best">Most in one battle</th><th class="num">Last</th></tr></thead>
    <tbody>${list.map((m) => `<tr><td class="veh">${vname(m.name)}</td><td class="fig num">${m.count}</td><td class="fig num best">${m.best}</td><td class="num"><a href="#matches/${m.match_id}">${day(m.at)}</a></td></tr>`).join("")}</tbody></table>`;
}

function dayParts(list: DayPart[]): string {
  const total = list.reduce((n, p) => n + p.battles, 0);
  if (!total) return `<p class="empty"><b>No battles yet.</b></p>`;
  const marked = list.some((p) => p.won + p.lost);
  // Under 20 battles luck decides more than the hour does.
  const quiet = (p: DayPart) => (p.battles < 20 ? " muted" : "");
  return `<table><thead><tr><th>Part of the day</th><th class="num">Battles</th><th class="num more">Kills</th><th class="num more">Deaths</th><th class="num">K/D</th>${marked ? `<th class="num">Won</th>` : ""}</tr></thead>
    <tbody>${list.map((p) => `<tr><td class="veh">${p.name} <span class="muted">${p.hours}</span></td><td class="fig num">${p.battles}</td><td class="fig num more">${p.kills}</td><td class="fig num more">${p.deaths}</td><td class="fig num${quiet(p)}">${kd(p.kills, p.deaths)}</td>${marked ? `<td class="fig num">${p.won + p.lost ? `${p.won} of ${p.won + p.lost}` : "—"}</td>` : ""}</tr>`).join("")}</tbody></table>
    <p class="session">By this PC's clock. K/D is grey under 20 battles: too few to compare.</p>`;
}

export function progressHtml(p: Progress, rows: FormRow[]): string {
  const plate = (title: string, count: number | string, body: string, cls = "") =>
    `<section class="plate ${cls}"><div class="head"><h2 class="h">${title}</h2>${count ? `<span class="count">${count}</span>` : ""}</div>${body}</section>`;
  return `<div class="stack">
    ${plate("Your form", "", form(rows))}
    ${plate("Records", "", records(p.records))}
    <div class="cols two tables">
      ${plate("Medals", p.medals.reduce((n, m) => n + m.count, 0), medals(p.medals), "scrollx")}
      ${plate("Time of day", "", dayParts(p.day), "scrollx")}
    </div>
  </div>`;
}
