// Shared types and helpers for every page.

export type Level = "info" | "warn" | "critical";
export type Side = "player" | "friendly" | "squad" | "enemy" | "neutral";
export type TierStatus = "unknown" | "too_early" | "uptier" | "full_uptier" | "likely_top_tier";

export interface Alert { level: Level; code: string; text: string }

export interface FlightInfo {
  tas_kmh: number | null; ias_kmh: number | null; alt_m: number | null;
  vy_ms: number | null; ny: number | null; mach: number | null; aoa_deg: number | null;
  energy_height_m: number | null; energy_rate_ms: number | null;
  turn_rate_dps: number | null; turn_time_s: number | null;
  throttle_pct: number | null; wep_active: boolean; wep_elapsed_s: number; wep_total_s: number;
  wep_limit_s: number | null;
  water_c: number | null; oil_c: number | null; water_warn_c: number | null; oil_warn_c: number | null;
  /** The most closed radiator, in percent (one per engine). */
  radiator_pct: number | null;
  fuel_kg: number | null; fuel_max_kg: number | null; fuel_burn_kg_min: number | null;
  fuel_minutes: number | null; base_distance_km: number | null; time_to_base_min: number | null;
  /** Best climb speed here, learned from your own flights in this aircraft. */
  climb: ClimbAdvice | null;
  heli: boolean;
}

/** `sure`: slower and faster speeds were tried too and climbed worse.
 *  `hint` only while climbing at full power. */
export interface ClimbAdvice { ias_kmh: number; climb_ms: number; sure: boolean; hint: "faster" | "slower" | "hold" | null }

/** "Climb at" figure parts shared by the dashboard and overlay. */
export function climbText(c: ClimbAdvice): { label: string; unit: string; off: boolean } {
  const hint = c.hint === "faster" ? " · speed up" : c.hint === "slower" ? " · slow down" : "";
  return { label: c.sure ? "Climb at" : "Climb at (learning)", unit: `km/h IAS${hint}`, off: c.hint === "faster" || c.hint === "slower" };
}

export interface TankInfo {
  speed_kmh: number | null; rpm: number | null; crew_total: number | null; crew_current: number | null;
  /** Rounds ready to load (the first stage), and the most this vehicle has shown. */
  ready: number | null; ready_max: number | null;
  burning: boolean;
  /** Seconds until the running repair is done. */
  repair_s: number | null;
  /** `dead`: out of action, not just damaged. */
  broken: { name: string; dead: boolean }[];
  /** Someone else is taking over this position. */
  crew_swap: { role: string; seconds: number } | null;
  /** Knocked out. */
  out: boolean;
}

/** An enemy aircraft or anti-air vehicle, as the kill feed shows it in a ground battle. */
export interface Threat {
  kind: "plane" | "heli" | "drone" | "anti_air"; player: string; vehicle: string; br: number | null; kills: number;
  /** Battle second of its last line in the feed. */
  t: number;
  down: boolean;
}

/** What got you last. `before`: how often that vehicle had got you in all your battles until then. */
export interface LastDeath { t: number; player: string; vehicle: string; before: number }

/** What you and another player did to each other in earlier battles. */
export interface Met { battles: number; killed_you: number; you_killed: number; last: string; vehicle: string }
export interface Medal { name: string; times: number }
/** One line about a finished battle. */
export interface Note { tone: "good" | "bad" | "plain"; text: string }
export interface MedalStat { name: string; count: number; best: number; match_id: number; at: string }
export type Result = "won" | "lost" | null;
/** Who said so: you, the replay the game saved, or the game's server. */
export type ResultFrom = "you" | "replay" | "server" | null;

export interface Tier {
  status: TierStatus; my_br: number | null; top_min: number | null; top_max: number | null;
  uptier: number; seen: number; seen_far_below: number;
  highest_seen: { vehicle: string; br: number } | null; label: string; confidence: number;
  /** Where my_br comes from when it isn't your highest spawned vehicle, e.g. "your lineup (TAM 2IP)". */
  my_br_note: string | null;
}

/** A vehicle of your lineup in this battle, as far as the app knows. */
export interface Taken { key: string; name: string; br: number; guided: boolean; counts: boolean; spawned: boolean }

export type FeedLine = { t: number; text: string; action: string | null; by_me: boolean; on_me: boolean };
export type Lineup = { friendly: LineupEntry[]; enemy: LineupEntry[]; unknown: LineupEntry[] };
export type VehicleView = { id: string; name: string; br: number | null };

/** A ThunderSpots spot (thunderspots.com): a grid square and how well first lives through it score. */
export interface SpotView { sq: string; points: number; gain_pct: number; uv: [number, number] }
/** The map frame saved with a map in your history (same fields as MapView). */
export interface MapFrame {
  map_min: [number, number]; map_max: [number, number];
  grid_zero: [number, number] | null; grid_steps: [number, number] | null; grid_size: [number, number] | null;
}
/** One place: the same map in every mode you played it in. */
export interface MapSummary {
  key: string; name: string | null; number: number; frame: MapFrame; battles: number; minutes: number; last_seen: string; has_image: boolean;
  /** The name is one you gave it. */
  named_by_you: boolean; note: string; won: number; lost: number;
}
export interface SquareCount { sq: string; count: number }
/** Your positions on one map (row-major counts, n per row), and where your kills and deaths were. */
export interface Heat {
  map: MapSummary; cells: number[]; n: number; kills: [number, number][]; deaths: [number, number][];
  /** Squares with two or more of your kills / deaths, most first. */
  best: SquareCount[]; worst: SquareCount[];
}

/** ThunderSpots view of the battle's map. side is "north"/"south" in the site's terms. */
export interface SpotsView {
  /** The game grid the squares are named in (world metres). */
  grid_zero: [number, number];
  grid_step: number;
  /** The capture zones' letters, on the map image (0 to 1). */
  zones: [string, [number, number]][];
  key: string; name: string; mode: string; url: string;
  side: string | null; side_label: string | null; enemy_label: string | null;
  best: SpotView | null; enemy_best: SpotView | null; replays: number | null;
  /** Each side's top 3 squares: yours first, then the enemy's; North then South while your side is unknown. */
  teams: TeamTop[];
}
export interface TeamTop {
  side: string; label: string;
  /** true = your side, false = the enemy's, null = your spawn not recognised yet. */
  yours: boolean | null;
  spots: RankedSpot[];
}
export interface RankedSpot { rank: number; sq: string; points: number; gain_pct: number; near: string | null }
export interface SessionTotals {
  battles: number; kills: number; deaths: number; uptiers: number; full_uptiers: number; top_or_down: number;
  since: number | null;
}

/** The battle that just ended, kept on screen in the hangar until the next one. */
export interface LastBattle {
  match_id: number | null; army: string | null; vehicles: VehicleView[]; duration_s: number;
  /** Unix seconds. */
  ended_at: number;
  tier: Tier; lineup: Lineup; killfeed: FeedLine[]; my_kills: number; my_deaths: number; killed_by: string[];
  spots: SpotsView | null; medals: Medal[];
}

export interface LineupEntry {
  player: string; vehicle: string; br: number | null; br_ambiguous: boolean;
  vehicles_used: string[]; kills: number; deaths: number; is_me: boolean;
  /** False for a vehicle of another type (an aircraft in a ground battle): it doesn't count towards the verdict. */
  counted: boolean;
  /** You were in earlier battles together. */
  met: Met | null;
}

export interface MapObj {
  type: string; icon: string; color: string; "color[]"?: [number, number, number];
  blink?: number; x?: number; y?: number; dx?: number; dy?: number;
  sx?: number; sy?: number; ex?: number; ey?: number;
}

export interface MapView {
  generation: number | null; map_min: [number, number] | null; map_max: [number, number] | null;
  grid_steps: [number, number] | null; grid_zero: [number, number] | null;
  /** Battle grid size in metres from grid_zero; the map image is often bigger. */
  grid_size: [number, number] | null; objects: MapObj[];
  /** Which map it is, for /api/maps/<key>. */
  key: string | null;
}

export interface OverlayCfg {
  show_tier: boolean; show_alerts: boolean; show_flight: boolean; show_fuel: boolean;
  show_lineup: boolean; show_chat: boolean; scale: number;
  /** Widget background opacity, 0.3 to 1. */
  opacity: number;
  anchor: "left" | "right";
  /** Where the widget column starts, % of screen height: in a tank or ship, and while flying. */
  top_pct_ground: number; top_pct_air: number;
  show_spots: boolean; show_tank: boolean;
}

/** The overlay reads the verdict and the alerts out loud. */
export interface VoiceCfg { enabled: boolean; volume: number; verdict: boolean; alerts: boolean }

export interface Band { alt_m: number; max_tas_kmh: number | null; best_climb_ms: number | null }
export interface Perf {
  bands: Record<string, Band>; top_speed_kmh: number | null; top_speed_alt_m: number | null;
  best_turn_time_s: number | null; wep_longest_s: number | null; time_to_alt_s: Record<string, number>;
  /** Where the game itself said "Water/Oil overheated" in this aircraft (lowest seen). */
  water_overheat_c?: number | null; oil_overheat_c?: number | null;
  /** Altitude band (km) → IAS bucket (km/h) → best steady climb (m/s). */
  climb?: Record<string, Record<string, number>>;
}

/** The desktop app's updater. A `version` means a newer one was found. */
export interface UpdateInfo {
  step: "off" | "checking" | "current" | "available" | "downloading" | "ready" | "installing" | "failed";
  version: string | null;
  /** It goes in without a click. */
  by_itself: boolean;
}

/** The way to the place you picked on the ground map. */
export interface RouteView {
  /** The place, and the line from you to it, on the map image (0..1). */
  to: [number, number]; points: [number, number][];
  metres: number | null; seconds: number | null;
  /** As the crow flies, for the range. */
  straight_m: number | null;
  /** The only way goes over something that looks closed. */
  crosses: boolean;
  /** Why there is no line. */
  note: string | null;
}

export interface Snapshot {
  update: UpdateInfo;
  connected: boolean; in_battle: boolean; battle_time_s: number; army: string | null;
  mode: "arcade" | "realistic" | "simulator"; player_name_set: boolean;
  vehicle: VehicleView | null;
  flight: FlightInfo | null; tank: TankInfo | null; alerts: Alert[]; tier: Tier;
  /** Your lineup in this battle, highest BR first. Empty when you set the BR yourself. */
  my_lineup: Taken[];
  lineup: Lineup;
  threats: Threat[];
  medals: Medal[];
  killfeed: FeedLine[];
  chat: { id: number; sender: string; text: string; translated: string | null; enemy: boolean; mode: string }[];
  my_kills: number; my_deaths: number; match_id: number | null;
  test_mode: boolean; test_perf: Perf | null; overlay_edit: boolean; overlay: OverlayCfg; voice: VoiceCfg;
  /** Your current vehicle is an aircraft, also in a ground battle. */
  flying: boolean; anti_air: boolean;
  last_death: LastDeath | null;
  map: MapView | null; route: RouteView | null; lights: { wooting_connected: boolean; wooting_error: string | null; state: string | null };
  db_generated: string; db_vehicles: number;
  /** Folder of the raw 8111 capture being written, or null. */
  capture_dir: string | null;
  /** Battle or test drive (meaningful while in_battle). */
  session: "unknown" | "battle" | "test_drive";
  /** The last finished battle, while in the hangar. */
  last_battle: LastBattle | null;
  /** ThunderSpots view of this battle's map, when recognised. */
  spots: SpotsView | null;
  /** Why this battle has no ThunderSpots view (Conquest, uncovered map…). */
  spots_note: string | null;
  /** Why the chat isn't translated, when it should be. */
  chat_note: string | null;
  /** Show WarDevOps' in-game pictures under the map. */
  prints: boolean;
  /** What the game's replays told (results, lineups) since the app started: when it goes up,
   *  ask for the results again. */
  replay_results: number;
  /** Totals since the app started. */
  session_totals: SessionTotals;
}

/** Subscribe to live snapshots (Server-Sent Events, auto-reconnects). */
export function live(onSnap: (s: Snapshot) => void, onState?: (up: boolean) => void): () => void {
  let es: EventSource | null = null;
  let closed = false;
  const open = () => {
    es = new EventSource("/api/stream");
    es.onopen = () => onState?.(true);
    es.onmessage = (ev) => {
      try { onSnap(JSON.parse(ev.data)); } catch { /* ignore partial */ }
    };
    es.onerror = () => {
      onState?.(false);
      es?.close();
      if (!closed) setTimeout(open, 1500);
    };
  };
  open();
  return () => { closed = true; es?.close(); };
}

export async function api<T = unknown>(path: string, init?: RequestInit): Promise<T> {
  const r = await fetch(path, {
    ...init,
    headers: { "content-type": "application/json", ...(init?.headers ?? {}) },
  });
  if (!r.ok) throw new Error(`${r.status} ${await r.text()}`);
  return r.json() as Promise<T>;
}

export const esc = (s: unknown): string =>
  String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));

/** The game prefixes some vehicle names with icon glyphs from its own font
 *  (◊ ▄ ◌ ␗ ⋇ and private-use characters). Elsewhere they render as stray boxes. */
const GLYPHS = /[←-⯿-]|[\u{1f000}-\u{1faff}]/gu;
export const clean = (s: unknown): string => String(s ?? "").replace(GLYPHS, "").replace(/\u00a0|\s{2,}/g, " ").trim();

/** A vehicle or player name, cleaned and escaped. */
export const vname = (s: unknown): string => esc(clean(s));

/** Game text with its inline markup (<color=#...>, </color>) and icon glyphs removed, then escaped. */
export const gameText = (s: unknown): string => esc(clean(String(s ?? "").replace(/<\/?[a-z]+(=[^>]*)?>/gi, "")));

export const num = (v: number | null | undefined, d = 0, unit = ""): string =>
  v == null || !isFinite(v) ? "—" : `${v.toFixed(d)}${unit}`;

export const br = (v: number | null | undefined): string => (v == null ? "?" : v.toFixed(1));

/** The saved picture of a map. The number changes when old copies in the browser's
 *  cache may be of the wrong map. */
export const mapPicture = (key: string): string => `/api/maps/${key}/img?v=2`;

export const mmss = (s: number): string => {
  const m = Math.floor(s / 60);
  const r = Math.floor(s % 60);
  return `${m}:${r.toString().padStart(2, "0")}`;
};

export const plural = (n: number, one: string, many = `${one}s`): string => `${n} ${n === 1 ? one : many}`;
export const kd = (k: number, d: number): string => (d ? (k / d).toFixed(2) : k ? String(k) : "—");

/** Colour state of a verdict. The alarm is graded: a partial uptier up to +0.4
 *  ("part") is outlined in yellow, +0.5 and more fills with yellow, a full uptier
 *  is red, a likely downtier or top tier green, anything unproven neutral. */
export type TierState = "part" | "up" | "full" | "down" | "wait";

/** Partial uptiers at or below this are outlined rather than filled. */
const PART_MAX = 0.45;

export const tierState = (t: Tier): TierState => {
  switch (t.status) {
    case "full_uptier": return "full";
    case "uptier": return t.uptier < PART_MAX ? "part" : "up";
    case "likely_top_tier": return "down";
    default: return "wait";
  }
};

/** Same colour state, read back from a stored tier label (match history). */
export const tierStateOfLabel = (label: string | null | undefined): TierState => {
  const l = (label ?? "").toUpperCase();
  if (l.includes("FULL")) return "full";
  if (l.includes("UPTIER")) {
    const by = Number(l.match(/\+(\d+(\.\d+)?)/)?.[1] ?? 1);
    return by < PART_MAX ? "part" : "up";
  }
  if (l.includes("DOWN") || l.includes("TOP TIER")) return "down";
  return "wait";
};

/** The one wording of each verdict, used by every page (dashboard, overlay, map, gauges). */
export const tierShort = (t: Tier): string => {
  switch (t.status) {
    case "full_uptier": return "Full uptier +1.0";
    case "uptier": return `Uptier +${t.uptier.toFixed(1)}`;
    case "likely_top_tier": return t.confidence >= 1 ? "Top tier" : t.seen_far_below > 0 ? "Likely downtier" : "Likely top tier";
    case "too_early": return "Too early to tell";
    default: return "BR unknown";
  }
};

/** The same wording read back from a stored label (match history), hedges kept. */
export const tierChip = (label: string | null | undefined): string => {
  const l = label ?? "";
  const st = tierStateOfLabel(l);
  if (st === "full") return "Full uptier +1.0";
  if (st === "up" || st === "part") return `Uptier ${l.match(/\+\d+(\.\d+)?/)?.[0] ?? ""}`.trim();
  if (st === "down") return /^top tier/i.test(l) ? "Top tier" : /downtier/i.test(l) ? "Likely downtier" : "Likely top tier";
  return "No verdict";
};

/** The verdict in a word, for a narrow column: "+0.7", "top", "down". */
export const tierWord = (label: string | null | undefined): string => {
  const chip = tierChip(label);
  return chip === "No verdict" ? "–" : chip.match(/\+[\d.]+/)?.[0] ?? (/down/.test(chip) ? "down" : "top");
};

/** "4th" of 4. */
export const nth = (n: number): string => {
  const teen = n % 100 > 10 && n % 100 < 14;
  return `${n}${teen ? "th" : ["th", "st", "nd", "rd"][n % 10] ?? "th"}`;
};

/** What is wrong with your tank, worst first: [text, tone]. Empty while all is well. */
export function wrongWith(k: TankInfo): [string, "bad" | "warn" | ""][] {
  if (k.out) return [["Knocked out", "bad"]];
  const list: [string, "bad" | "warn" | ""][] = [];
  if (k.burning) list.push(["On fire", "bad"]);
  if (k.repair_s != null) list.push([`Repairing: ${Math.ceil(k.repair_s)} s`, ""]);
  if (k.crew_swap) list.push([`New ${k.crew_swap.role}: ${Math.ceil(k.crew_swap.seconds)} s`, "warn"]);
  if (k.crew_total && k.crew_current != null && k.crew_current < k.crew_total) list.push([`Crew ${k.crew_current} of ${k.crew_total}`, "warn"]);
  for (const p of k.broken) list.push([`${p.name} ${p.dead ? "out" : "damaged"}`, p.dead ? "bad" : "warn"]);
  return list;
}
/** The ready ammo is down to its last fifth. */
export const readyLow = (k: TankInfo): boolean =>
  k.ready != null && k.ready_max != null && k.ready_max >= 5 && k.ready <= Math.max(1, Math.floor(k.ready_max / 5));

/** "Su-25K, Mi-24V +2": the enemy's aircraft, or anti-air, still up. */
export function stillUp(list: Threat[], antiAir: boolean): string {
  const up = [...new Set(list.filter((t) => !t.down && (t.kind === "anti_air") === antiAir).map((t) => clean(t.vehicle)))];
  return up.slice(0, 3).join(", ") + (up.length > 3 ? ` +${up.length - 3}` : "");
}

/** Convert a map marker colour to a side. Mirrors the Rust logic. */
export function sideOf(o: MapObj): Side {
  if (o.icon === "Player") return "player";
  let rgb = o["color[]"];
  if (!rgb && /^#?[0-9a-f]{6}$/i.test(o.color)) {
    const h = o.color.replace("#", "");
    rgb = [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)) as [number, number, number];
  }
  if (!rgb) return "neutral";
  const [r, g, b] = rgb;
  if (b > r + 40 && b > g) return "friendly";
  if (g > r + 40 && g > b + 40) return "squad";
  if (r > g + 80 && r > b + 80) return "enemy";
  return "neutral";
}

/** The palette of style.css, for canvases and the overlay (no stylesheet there). */
export const C = {
  bg: "#0a0a0a", ln: "#222222", ln2: "#444444", fg: "#f5f5f5", mu: "#8c8c8c",
  yellow: "#f2c94c", blue: "#4ea7fc", red: "#ff5c5c", green: "#10b981",
} as const;
export const FONT = '"Space Grotesk", system-ui, sans-serif';
export const MONO = '"Cascadia Mono", Consolas, ui-monospace, Menlo, monospace';

export const SIDE_COLORS: Record<Side, string> = {
  player: C.yellow,
  friendly: C.blue,
  squad: C.green,
  enemy: C.red,
  neutral: C.fg,
};
