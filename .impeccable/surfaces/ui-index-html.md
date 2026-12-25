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
THESIS: The app looks like cxmxrgo.com: one flat black page, square, monochrome, where the headline is what the matchmaker did. Refuses panels, rounded corners, colour used as decoration, and any claim the feed doesn't support.

OWN-WORLD: #0a0a0a page, #f5f5f5 and #8c8c8c text, #222 hairlines, #3a3a3a edges on controls. Space Grotesk for headlines, names and figures; Cascadia Mono for the rest, with tracked capitals on labels and buttons. Square marks, square switches, 16px line drawings, a dither behind the open menu item. Colours mark a state: yellow #f2c94c uptier, red #ff5c5c full uptier and enemy, green #10b981 downtier and live, blue #4ea7fc your team.

STORY: A player glances at the second monitor and reads "full uptier +1.0" in red, looks down to "above your BR" for the vehicle that proves it, and finds their own row in white. Between battles they go through matches by day and their stats in the same lists. When a new version is out, a card at the foot of the menu says so and that the app will take care of it.

FIRST VIEWPORT: Framed menu on the left: name, what the game is doing, Live, Matches, Stats and Test flights, then the overlay, map and gauges windows, the update card, Settings and the version. The page: the verdict with its square full stop, its proof, four cells (your vehicle, your BR, match top, counted), the alert strip in battle. Then this battle, the map and the flight on the left, players, kill feed and chat on the right.

FORM: Numbered sections ("01 — players") with the number again as a ghost behind the caption, divided by hairlines and space. Signature move: the verdict as the page's headline, graded by how big the uptier is (hollow yellow full stop below +0.5, yellow number from +0.5, all red at +1.0). Kept from before: counts of players seen instead of team sizes, your row always in view, alerts straight under the verdict. The overlay carries the same tokens on black plates in one side column, starting at 50% of the screen height in tanks and ships and 60% while flying.

FINISH: Not done until every state has been looked at on real or simulated data at desktop, half-screen and phone widths and with reduced motion, and DESIGN.md and `.impeccable/design.json` describe what ships.

## Unresolved
Team size per mode is not known from the API, so team counts show seen players only.
