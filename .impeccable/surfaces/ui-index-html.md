---
version: 1
slug: "ui-index-html"
primary_target: "ui/index.html"
related_targets: ["ui/overlay.html","ui/map.html","ui/gauges.html"]
---

## Scope
WT Companion UI, all four pages: dashboard (`ui/index.html`: Live, Stats, Matches, Test flights, Settings), in-game overlay (`ui/overlay.html`), phone map (`ui/map.html`), second-screen gauges (`ui/gauges.html`). Mode: Operate. Overlay is glanceable mid-fight; dashboard is read at arm's length on a second monitor; stats and settings between battles.

## Audience, job, constraints
Public release, English UI, War Thunder players. Job: know the matchmaking verdict and who is in the match at a glance, then review battles. Data comes only from the game's local 8111 API; no ESP. Plain TypeScript + Vite, no framework; Snapshot types in `ui/src/common.ts`.

## Direction contract
THESIS: The match is a live timing tower stamped on the vehicle's data plate: every vehicle the kill feed proves is a row ranked by BR with its interval to yours, and the matchmaking verdict is the plate's stencilled headline. Refuses the dark card-grid companion dashboard with a sidebar and one blue accent.

OWN-WORLD: Gunmetal ground #111315, flat plates #1a1d21 / #23272c, bone ink #e4e6df. Rescue yellow #f2c230 means you and attention (your row, the primary action, uptier); friendly blue #4a95e6, enemy red #e5533f, downtier green #4cc77f, unknown grey. Barlow for UI, Barlow Condensed with tabular figures for every number and heading, small tracked caps only for data labels. Square 2px corners, no nested boxes, no shadows; plates are flat fields separated by space and 1px rules.

STORY: A player glances at the second monitor and reads UPTIER +1.0 from across the desk, sees the T-72AV (TURMS-T) at 10.3 that proves it sitting above his yellow row in the tower, and between battles scans his matches and stats in the same rows.

FIRST VIEWPORT: Top bar: wordmark, tabs (active tab a solid yellow block), battle status with REC, pop-out links. Left two thirds: the verdict plate drenched in the tier state colour (yellow uptier, red full uptier, green downtier, neutral while waiting) with the verdict at 96px and the proof line under it, then the data block (your vehicle, your BR, match top, seen). Directly below it the timing tower, full height, dense rows, your yellow row pinned to the viewport edge when it scrolls out, team counts as two halves above it: position, side tick, vehicle, player, BR, interval to your BR, K, D, with an All / Your team / Enemy filter. Right third: this battle (K, D, time, alerts), flight or vehicle figures, kill feed, chat.

FORM: seed:4096f530d13bc664. Fusion of the rolled hand: the assigned Data Plate & Stencil (world: palette, type, plates) with the Timing Tower pick (structure: the ranked tower), chosen by the user on the decision page with the steer "build data plate and timing tower" (bolder register). Signature move: the timing tower; rows that newly appear slide in with a two-step 90 ms yellow flash; your row stays pinned in view; the verdict plate snaps to its new state colour in two steps. Raises kept: the two team counts as hard halves (counts only, no invented team size), chrome deleted so type carries hierarchy, one reading dominates each view, two-frame 90 ms state steps.

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance

## Unresolved
Team size per mode is not known from the API, so team counts show seen players only.
