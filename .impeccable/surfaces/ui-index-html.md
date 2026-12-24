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
THESIS: The app belongs to the same family as cxmxrgo.com's home page: a near-black, quiet tool window in which one panel lights up. That panel is the matchmaking verdict, and it takes colour only when the kill feed proves it. Refuses a wall of equal cards, colour used as decoration, and any claim the feed doesn't support.

OWN-WORLD: Canvas #010102 under four charcoal surfaces (#0f1011 to #1f2022) with 1px hairlines (#23252a, #34343a). Lavender #5e6ad2 belongs to the interface: pressing, selection, focus. Data colours keep one job each: yellow #f2c94c you and uptier, blue #4ea7fc friendly, red #eb5757 enemy and critical, green #27a644 downtier. System sans in sentence case with tabular figures, Cascadia Mono for times and positions. Status rings, group rows, pills with a dot. Radii from 6px (items) to 16px (the verdict).

STORY: A player glances at the second monitor and reads "Full uptier +1.0" in a red-lit panel, looks down to the "Above your BR" group for the vehicle that proves it, and finds their own row in yellow below. Between battles they go through matches by day and their stats in the same lists.

FIRST VIEWPORT: Side bar on the left: mark and name, five views with line icons, then the overlay, map and gauges windows. Slim sticky header: view title, then update button, recording pill, connection text and ring. Left two thirds: the verdict (48px headline and proof on the left; your vehicle, your BR, match top and counted on the right), the alert strip in battle, then players: seen counts per side, an All / Your team / Enemy filter, and groups above, at and below your BR, and not counted. Right third: this battle, map with best squares, kill feed, flight or vehicle, chat.

FORM: The structure comes from the site: app window with a side bar, lists in groups with a ring and a count, one lit panel, pills. Signature move: the verdict panel tinted, bordered and lit in its state colour, graded by how big the uptier is (framed below +0.5, yellow from +0.5, red at +1.0). Kept from the first version: counts of players seen instead of team sizes, your row always in view, one dominant reading per view, alerts straight under the verdict. The overlay carries the same tokens on translucent panels in one side column, starting at 50% of the screen height in tanks and ships and 60% while flying.

FINISH: Not done until every state has been looked at on real or simulated data at desktop, half-screen and phone widths and with reduced motion, and DESIGN.md and `.impeccable/design.json` describe what ships.

## Unresolved
Team size per mode is not known from the API, so team counts show seen players only.
