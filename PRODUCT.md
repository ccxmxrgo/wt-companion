# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

(Desktop app in a Tauri v2 shell on Windows: every window loads a local web page served by the app on port 8112, rendered by WebView2. The phone map and gauges are the same pages opened in a mobile browser on the LAN.)

## Users

War Thunder players on Windows, released publicly on GitHub for the community. They install it, set their in-game nickname, and play. Many will meet the app for the first time with no one to explain it, so the first run and every label must stand on their own. The interface is in English, using the game's own terms (BR, uptier, WEP, lineup).

They look at it in two places while playing:
- the **overlay**, a transparent click-through layer over the game (borderless/windowed mode), glanced at mid-fight;
- the **dashboard on a second monitor**, read at a glance from arm's length while the game runs on the main screen.
Between battles they use the dashboard for stats, match history, test flights and settings.

## Product Purpose

Turn the game's own local telemetry (the same JSON the in-game browser map uses, on `127.0.0.1:8111`) into the answers a player wants during and after a battle: am I uptiered, who is on which team and in what, is my engine about to cook, how much energy and fuel do I have, how did my matches go. Success: a player trusts what it says without second-guessing, and never has to alt-tab to understand it.

## Positioning

Everything comes from the game's public 8111 telemetry, read-only, except who won, your lineup and the battle's highest BR: those are read from the replay file the game saves, after the battle, or from the replay the game's own server publishes when you left before the end (only who won). No memory reading, no injection, nothing attached to enemies in the 3D view (no ESP). Matchmaking and team claims are proven from the kill feed and never guessed: an uptier is claimed only when a higher-BR vehicle has actually appeared in the feed.

## Operating Context

- Game: War Thunder (air, ground; realistic/arcade/simulator BR columns). Telemetry endpoints: `/state`, `/indicators`, `/map_info.json`, `/map_obj.json`, `/map.img`, `/hudmsg`, `/gamechat`, `/mission.json`.
- Surfaces: dashboard (Live, Matches, Stats, Progress, Test flights, Settings), overlay, phone tactical map, second-screen gauges, system tray menu.
- Integrations: Discord webhook match summaries, Wooting RGB keyboard, smart-light webhook, chat translation (LibreTranslate/DeepL).
- Data stays local: `%APPDATA%\wt-companion\` (config, SQLite recorder, raw captures).

## Capabilities and Constraints

- Up/downtier detector from the kill feed; lineup tracker with team inference (parity union-find over kills); engine temperature, WEP and fuel alerts; energy height and turn rate; SQLite flight recorder with stats; test-flight performance analyzer; raw capture and replay.
- Around the battle: tank condition, enemy air and anti-air from the kill feed, players met before, your past on the map, voice callouts. After it: debrief, battle replay, medals, records, form, and a won/lost mark.
- Your totals count what you did to other players: no AI targets or drones, crashes are deaths, test flights are not battles.
- The API never says who won, so that is always the player's own click.
- Your own BR comes from the vehicles you spawn in and your last real lineup, aircraft included (Ground RB matches by the highest BR in the lineup, whatever it is, and aircraft have their own BR there). The game says what you took only after the battle, so during it the list under the verdict can be corrected with a click; a manual lineup BR override exists too.
- Players and vehicles are only known once they appear in the kill feed; many will stay "team not known yet".
- Hard rule: no feature may behave like ESP (no enemy markers in the 3D view).
- Stack: Vite + plain TypeScript, no framework, embedded into the Rust server.

## Brand Commitments

- Name: WT Companion.
- Must not imitate Gaijin's or War Thunder's own branding, logos or UI as if official.

## Evidence on Hand

- Real raw captures of three battles (2026-12-10/11) under `%APPDATA%\wt-companion\captures\` (not in the repo).
- Real match history in the local recorder. No testimonials, user counts or press exist; do not invent any.

## Product Principles

1. Glanceable first: the answer reads in under a second from arm's length or mid-fight.
2. Prove, don't guess: show only what the telemetry proves, and say plainly when it is too early to know.
3. Stay out of the way: the overlay never blocks the game and never draws on enemies.
4. Self-explaining for strangers: a public release with no one to ask.
