// Spoken callouts: the overlay says the verdict and the alerts, so you don't have
// to look away from the sight. Uses the voices Windows already has, nothing is sent
// anywhere. Off until you turn it on in Settings.

import { clean, type Snapshot, type Tier, type VoiceCfg } from "./common";

/** The same warning is not repeated before this long. */
const AGAIN_MS = 25_000;

/** The best installed voice for English text. Portuguese or German Windows may
 *  have none; then the default voice reads it. */
export function pickVoice(): SpeechSynthesisVoice | null {
  const all = speechSynthesis.getVoices();
  const en = all.filter((v) => /^en[-_]/i.test(v.lang));
  return en.find((v) => v.localService && /natural/i.test(v.name)) ?? en.find((v) => v.localService) ?? en[0] ?? all.find((v) => v.default) ?? null;
}

/** Say it. `urgent` cuts off what is being said. */
export function say(text: string, volume: number, urgent = false) {
  if (!("speechSynthesis" in window)) return;
  if (urgent) speechSynthesis.cancel();
  // Old news is worse than none: never let more than one line wait.
  else if (speechSynthesis.pending) return;
  const u = new SpeechSynthesisUtterance(text);
  const v = pickVoice();
  if (v) u.voice = v;
  u.lang = v?.lang ?? "en-US";
  u.volume = Math.min(1, Math.max(0, volume));
  u.rate = 1.1;
  speechSynthesis.speak(u);
}

/** The verdict as you would say it: "Uptier, plus 0.7". Nothing while unproven. */
export function verdictWords(t: Tier): string {
  switch (t.status) {
    case "full_uptier": return "Full uptier";
    case "uptier": return `Uptier, plus ${t.uptier.toFixed(1)}`;
    case "likely_top_tier": return t.seen_far_below > 0 ? "Likely downtier" : "Likely top tier";
    default: return "";
  }
}

/** Follows the snapshots and speaks when something is new. */
export class Callouts {
  private match: number | null = null;
  private verdict = "";
  private on = new Set<string>();
  private said = new Map<string, number>();

  /** Gives back true when it says the critical alert, so the beep can stay quiet. */
  update(s: Snapshot, cfg: VoiceCfg | undefined, now = Date.now()): boolean {
    if (!cfg?.enabled || !s.in_battle || s.session === "test_drive") {
      this.on.clear();
      if (!s.in_battle) this.verdict = "";
      return false;
    }
    if (s.match_id !== this.match) {
      this.match = s.match_id;
      this.verdict = "";
      this.said.clear();
      this.on.clear();
    }
    let critical = false;
    if (cfg.alerts) {
      const current = new Set<string>();
      for (const a of s.alerts) {
        // A second enemy plane is news, the same one is not. A warning that turns
        // critical is said again; one that calms down is not.
        const key = a.code.startsWith("enemy_") ? a.text : `${a.code}/${a.level}`;
        current.add(key);
        const recent = (k: string) => this.on.has(k) || now - (this.said.get(k) ?? -Infinity) < AGAIN_MS;
        if (recent(key) || recent(`${a.code}/critical`)) continue;
        this.said.set(key, now);
        say(clean(a.text), cfg.volume, a.level === "critical");
        critical ||= a.level === "critical";
      }
      this.on = current;
    }
    if (cfg.verdict) {
      const words = verdictWords(s.tier);
      if (words && words !== this.verdict) {
        this.verdict = words;
        say(words, cfg.volume);
      }
    }
    return critical;
  }
}
