# WT Companion

A War Thunder companion app that reads the telemetry the game serves on
`http://127.0.0.1:8111` while it's running and, once a battle is over, who won it and with
which lineups from the replay the game saved (or, if you left early, from the game's own server). **Nothing else**: it never injects code, reads game memory or modifies
game files.

Built with Rust (engine and server) + TypeScript (UI) + Tauri (Windows desktop app).

## Features

| | Feature | Where |
|---|---|---|
| 🎯 | **Up/downtier detector**: works out the match's BR range from the kill feed | overlay · dashboard · Discord |
| 🧮 | **Your real BR**: your lineup's highest BR from your last real lineup, with the BR aircraft have in ground battles and guided weapons. One click corrects it in a battle | Live tab |
| 👥 | **Lineup tracker**: every player and vehicle seen, with BR, split into your team and the enemy team | dashboard · overlay |
| ✈️ | **Enemy air and anti-air**: planes, helicopters and anti-air the kill feed has named, with BR and kills, and an alert when a new plane or helicopter shows up while you're in a tank | overlay · Live tab |
| 🤝 | **Met before**: players from your earlier battles are marked in the list, with who killed whom | Live tab |
| 🛠️ | **Tank condition**: fire, crew, broken parts, repair time and ready ammo, on the overlay only while something is wrong, with alerts for a fire and ready ammo running low | overlay · Live tab · gauges |
| 🔊 | **Voice callouts**: a Windows voice says the verdict and the alerts, so your eyes stay on the sight (off until you turn it on) | overlay |
| 🌡️ | **Engine alerts**: water and oil overheating in piston engines, WEP past its limit (with beep); none for jets and helicopters, where the same numbers mean nothing | overlay · dashboard |
| ⚡ | **Energy and turn helper**: energy height, energy gain/loss rate, climb, turn rate and turn time, G | overlay · gauges |
| ⛽ | **Fuel vs. time-to-base**: minutes of fuel left against the time to the nearest friendly airfield, with an RTB warning | overlay |
| 🗺️ | **Phone/tablet tactical map**: the minimap, full screen, with grid and zoom | `/map` |
| 🛣️ | **Fastest route**: click a place on the map in a tank and a line shows the quickest way there, round buildings, rocks and water, with how far, how long and the straight range. In a plane a click measures the range | Live tab · `/map` |
| 🎛️ | **Second-screen gauges**: big dials for speed, altitude, climb, G, throttle, temps, fuel and energy (tanks: speed, rpm, crew) | `/gauges` |
| 📼 | **Battle replay**: every battle is saved with its kill feed and played back on the map, at 10 to 60 times the speed, next to altitude/speed/energy charts | Matches tab |
| 📝 | **Debrief**: when a battle ends, what went better or worse than usual, who killed you twice, the square that keeps costing you | Live tab · Matches tab |
| 🧭 | **Your past on this map**: where you scored and died here before, your best and worst squares, and your own note | Live tab · Matches tab |
| 🏅 | **Medals, records and form**: every medal you earned, your best battles, and kills and deaths of your last 50 battles | Progress tab |
| 🏁 | **Won or lost**: read from the replay the game saves of each battle, and from the game's own server when you left before the end, or marked with one click. Filter your battles by it, and get your win rate per nation, lineup and BR | Live tab · Matches tab |
| 🏳️ | **Nations**: a menu of flags like the game's. Pick a nation for your lineups, each with its K/D, battles and wins, and the K/D and picture of every vehicle in it | Stats tab |
| 📊 | **Personal stats**: for each BR you play, your K/D and wins there and how often it gets uptiered | Stats tab |
| 🧪 | **Test-flight analyzer**: top speed and sustained climb per 500 m band, best turn, time to altitude, longest WEP | Test flights tab |
| 💬 | **Discord match summaries**: vehicles, K/D, matchmaking result, who you killed and who killed you | Discord webhook |
| 💡 | **RGB and smart lights**: flashes red when you're hit, orange when overheating, amber on low fuel, blue on WEP | Wooting SDK · any webhook (Home Assistant) |
| 🌐 | **Chat translator**: translates foreign team/all chat on the fly | overlay · dashboard |
| 📍 | **ThunderSpots sync**: recognises the Ground RB map and your spawn, names the capture zones (A, B, C) and shows the best spots for your side and the enemy's from [ThunderSpots](https://thunderspots.com) | dashboard · map · overlay |
| 📷 | **In-game pictures of good positions**: on 18 maps, what each position looks like, numbered on the map, loaded from [WarDevOps](https://wardevops.github.io) | Live tab |

## Is this allowed?

War Thunder deliberately serves this data on `localhost:8111` (it powers the game's own
browser map). Tools like WTRTI have used it for years. Gaijin's forum moderators have said that
using these endpoints is generally fine as long as the tool isn't an **ESP-like overlay**.
WT Companion is designed to stay on the right side of that line:

- It only shows data about **your own vehicle**, the **kill feed** and the **minimap**, all
  of which you can already see in-game.
- It never attaches anything to enemies in the 3D view (no name tags, no boxes).
- From the game's replay files it takes when the battle began, who won, **your** lineup with
  its BR, and the highest BR in the battle (a number, not whose), and only after the battle.
  It never changes them, and **Settings → App** turns it off.
- When you leave a battle early, that file doesn't say who won. Once the battle is over the
  companion reads it from the replay the game's own server publishes for everyone. It keeps
  who won and nothing else, and never asks while you are in a battle.
- The tactical map is on a second screen, and it shows exactly what the minimap shows.
  The only things added are ThunderSpots' community statistics and the numbers of
  WarDevOps' positions: fixed places per spawn, the same for everyone, never anything
  about where players are.

Gaijin can change the rules or the API at any time, so use it at your own risk (see
LICENSE).

## Install (Windows)

1. Download the installer (`WT Companion_x.y.z_x64-setup.exe`) from the
   [Releases](../../releases) page, or from the latest
   [build artifacts](../../actions). The installer isn't code-signed yet (see [Code signing](#code-signing)), so Windows
   SmartScreen may say "Windows protected your PC": click **More info**, then
   **Run anyway**.
2. In War Thunder, set **Graphics → Mode** to **Borderless** (or Windowed). A
   fullscreen game draws over any overlay.
3. Start WT Companion. The dashboard opens: go to **Settings** and enter your in-game
   nickname (without your squadron tag), plus any friends you usually squad with.
4. Play. The overlay is click-through and only shows during battles. Its widgets stack in
   one column on the left edge, away from the game's own HUD: near the top in tanks and
   ships (above the active order and the chat), beside the radar in anti-air vehicles, and
   at 60% of the screen height while you fly (below the flight instruments and the active
   order). The enemy lineup stands beside the column. **Settings → Overlay** moves the column to the right edge, changes where it starts
   and how see-through it is. The matchmaking verdict shrinks to a small chip 40 seconds
   after it last changed.

The app lives in the system tray. Click it to open the dashboard; right-click for:

- **Open dashboard**, **Open gauges window**, **Open map window**
- **Hide/Show overlay**, also from anywhere with **Ctrl+Shift+O** (even mid-battle)
- **Move overlay widgets…**: drag a widget to give it its own place (double-click puts it
  back in the column), then choose **Lock overlay**
- **Check for updates** / **Install update x.y.z**
- **Quit WT Companion**

Updates: the app looks for a new version when you start or open it and every half hour, and
installs it by itself: right after you open the app, or once the game has been closed for a
minute. It closes and opens again on its own. Never during a battle or while you are using
the dashboard. A card at the foot of the dashboard's menu says what it is doing and has a
button to install right away (so does the tray item), and the version under the menu says
whether you have the latest. **Settings → App → Update by itself** turns the automatic part
off. Updates are signed, and the app refuses one whose signature doesn't match.

Maps: every battle you play is placed on its map, so the Live tab can show where you scored
and died there before. The game never says a map's name, so the app takes it from
ThunderSpots or recognises the map by its picture; the others are numbered until you name
them on the page of a battle there (Matches tab). You can leave yourself a note there too,
and it shows up in your next battle on that map. The map picture is saved in your first
battle on each map, so the replays work with the game closed.

Closing the dashboard only hides it; the app keeps running in the tray. Windows reopen
where you left them, also on a second monitor. Starting the app again while it runs just
brings the dashboard back.

Between battles the Live tab keeps showing the battle that just ended: verdict, your kills
and deaths, who killed you, and the full lineup, plus this session's totals (battles, K/D,
how many uptiers). Test drives are recognised (no spawn points on the map) and are never
recorded in your stats.

**Settings → App** has **Start with Windows** (starts quietly in the tray) and whether the
dashboard opens when the app starts.

If something goes wrong, the log is at `%APPDATA%\wt-companion\logs\wt-companion.log`.

### On your phone or tablet

With **Allow phone / tablet on Wi-Fi** on (the default), open the address shown on the
dashboard's Live tab, e.g. `http://192.168.1.20:8112/map` or `/gauges`. Windows may ask
you to allow the app through the firewall; allow it on **Private** networks. Phones can
only *view* and pick a route on the map: settings can only be changed on the PC.

### The fastest route

The game doesn't say what the ground is like, so the route comes from the map's picture:
buildings and rocks are dark on it, water is blue, bridges cross it. It is a good suggestion,
not a promise: **hills aren't in the picture**, and neither are fences or wrecks. The time
starts from an average tank and follows your own speed as you drive. The line stays when you
die or take a plane, and goes away when you get there.

## Code signing

Windows builds are made only by GitHub Actions from this repository. Free code signing
provided by [SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org) (applied for; until it is issued the installer
is unsigned). See the [code signing policy](CODE_SIGNING_POLICY.md), which also says what
data the app sends (nothing, unless you turn on an integration).

## How the tier detector works

The matchmaker puts every lineup into a window `[top − 1.0, top]`, where *top* is the
highest BR in the match. Two things are certain:

- `top ≥` the highest BR seen in the kill feed (nobody can field a vehicle above the top).
- `top ≤` your lineup BR + 1.0.

So **every vehicle seen above you proves an uptier**, and once something a full 1.0 above
you appears, it's a confirmed full uptier. Proving you're **top tier** is never 100% certain
(people can bring lower vehicles), so after 6+ vehicles with nothing above you it says
*Likely top tier*, or *Likely downtier* when vehicles ~0.7+ below you also show up.

Limits worth knowing:

- The API has no scoreboard, so the detector **needs a few kills** before it knows anything.
- The matchmaker uses your **lineup's highest BR**, but the API only sees the vehicle
  you're in. The companion starts from your last real lineup with that vehicle, which the
  game's replay tells once a battle is over. Straight after a battle all of it counts. After
  five minutes in the hangar, something higher that you haven't spawned yet doesn't, and an
  uptier that hangs on it says so. The list stands under the verdict in a battle: **click a
  vehicle** to put it in or take it out. (If the kill feed shows something more than 1.0 above you, it
  adjusts automatically and says so.)
- The API has no list of your teammates or their vehicles: the only places other players'
  vehicles appear are the kill feed and chat. Until the first kills, the verdict shows the
  possible range of the match's top BR (your BR to your BR + 1.0).
- In ground battles, other players' aircraft and helicopters are ignored for tier purposes.
  Yours count, with the BR they have in ground battles, which is often another one: the
  A-10A Early is 9.0 against aircraft and 9.7 over tanks. Guided weapons raise it further
  (to 11.0), and they are on the list as an item of their own.
- Once the battle is over the replay settles it: your lineup's BR and the highest BR in the
  battle replace the estimate, in Matches and in the uptier rates by BR.
- Vehicle names that the game shares between several vehicles resolve to the **lowest**
  matching BR (marked `*`), so it never over-claims an uptier.

Team sides are worked out the same way: every kill links two players on opposite teams,
and you and your friends anchor your side. Players who aren't connected to you through a
chain of kills yet are listed under *Team not known yet*.

## ThunderSpots

[ThunderSpots](https://thunderspots.com) is a free fan project by Narzgel WT. It analyses
thousands of Ground RB Domination replays to find where first lives score the most points
on each map. WT Companion syncs with it:

- When a ground battle starts, it **recognises the map** from the game's own map data: the
  capture zones are matched against the site's, together with the map's grid size, so a
  map the site doesn't cover is simply left alone. It also works out **which spawn is
  yours** from your team's spawn points.
- The **Map** panel on the Live tab names the map, your spawn, **your side's best spot** and
  **the enemy side's best spot** (where they score most, so where to expect them), with a
  link that opens the map on ThunderSpots for spawn routes, kill heatmaps, first blood and
  sniping spots by BR.
- The phone/second-screen **map** outlines both squares on the grid (yellow yours, red
  theirs), and the **overlay** shows them for the first 90 seconds of the battle.

It downloads the site's small map list once a day and a few numbers per map (cached in
`%APPDATA%\wt-companion\thunderspots\`); nothing about you is sent. Turn it off in
**Settings → App → Map tips from ThunderSpots**. Only Ground RB Domination maps are
covered, because that's what the site analyses.

## In-game pictures from WarDevOps

[WarDevOps](https://wardevops.github.io) is a fan project by WarDevOps and 부릉부릉 with
routes and positions for every ground map, and in-game pictures of the positions on 18 of
them. When you play one of those, the pictures for your side show under the map on the
Live tab, each with its number on the map; click one to enlarge it.

The pictures belong to their authors (all rights reserved). None come with WT Companion:
the page loads them from their site as they are, with credit, and **Map guide** opens
their page. Nothing about you is sent. Turn them off in **Settings → App → In-game
pictures from WarDevOps**.

## Setting up the integrations

**Discord**: in your Discord server, go to *Server Settings → Integrations → Webhooks → New
Webhook → Copy Webhook URL*. Paste it into Settings → Discord, tick *Post match
summaries*, and press *Send Discord test*.

**Wooting keyboard**: download the 64-bit SDK DLL (`wooting-rgb-sdk.dll` or
`wooting-rgb-sdk64.dll`) from
[WootingKb/wooting-rgb-sdk releases](https://github.com/WootingKb/wooting-rgb-sdk/releases),
put it in the app's install folder (or enter its full path in Settings), then tick
*Wooting keyboard RGB*. When a battle event ends, your Wootility profile lighting comes back.

**Smart lights / Home Assistant**: create an automation with a *Webhook* trigger and paste
its URL. WT Companion POSTs `{"state": "hit" | "overheat" | "low_fuel" | "wep" | "idle"}`
whenever the state changes.

**Chat translator**: choose **LibreTranslate** (public `https://libretranslate.com` needs
an API key; you can also self-host it with Docker) or **DeepL** (free API key, ending in
`:fx`). Set *Translate into* to `en`, `pt` or another language code. When it can't translate, the
chat on the Live tab says why.

**Test flights**: open the **Test flights** tab, press **Start test mode**, then fly a test
flight: climb out on WEP, run level at a few altitudes, and do a full sustained turn.
Results are merged per aircraft, and the measured WEP duration then drives the WEP
warning in real battles.

## BR data

Battle ratings and vehicle names come from the community datamine
([gszabi99/War-Thunder-Datamine](https://github.com/gszabi99/War-Thunder-Datamine)): BR
is `economicRank / 3 + 1.0`. A snapshot ships inside the app. After a big patch with BR
changes, press **Settings → Update BR data**.

## Development

Requirements: Rust (stable), Node 20+, and on Windows the WebView2 runtime (already
present on Windows 10/11).

```bash
npm ci && npm ci --prefix ui
npm run build --prefix ui            # the server embeds ui/dist, so build it first

cargo run -p wt-mock -- --speed 3    # fake game: air battle, then ground battle, looping
cargo run -p wt-server --bin wt-companion-server   # headless: open http://127.0.0.1:8112
npx tauri dev                        # or the desktop app with overlay + tray

cargo test --workspace
npx tauri build                      # Windows installer → target/release/bundle/
```

`wt-mock` replays a scripted P-51D-5 air battle (partial uptier, overheating, WEP,
low fuel, foreign chat) and a Pz.IV H ground battle (full uptier), so every feature can
be developed without the game. Set your nickname to `Carlos` to match the script.

To debug against real data, turn on **Settings → Raw capture (debug)** and play a battle.
Each battle is saved under `%APPDATA%wt-companionptures`. Replay one through the
app with `cargo run -p wt-mock -- --replay <that folder>` (close the game first: both use
port 8111).

For UI work, run `npm run dev --prefix ui` next to the headless server. Vite proxies
`/api` to it.

### Layout

```
crates/
  wt-api/     typed client for localhost:8111 (state, indicators, map, hudmsg, chat)
  wt-core/    engine + features: kill-feed parser, team inference, tier detector,
              flight maths, recorder (SQLite), stats, test flights, Discord,
              lights, translator, BR database (+ wt-brgen generator)
  wt-server/  axum server: JSON API, SSE live stream, embedded UI
  wt-mock/    fake game server with scripted battles
ui/           TypeScript pages: dashboard, overlay, map, gauges (Vite, no framework)
src-tauri/    desktop shell: transparent click-through overlay + tray
```

API, for building your own tools: `GET /api/snapshot`, `GET /api/stream` (SSE),
`GET /api/stats`, `GET /api/matches`, `GET /api/matches/{id}`, `GET /api/perf`,
`GET /map.img`, `POST /api/route` (`{"gen": <map.generation>, "x": 0..1, "y": 0..1}`, or `null` to clear).

Data lives in `%APPDATA%\wt-companion\` (`config.json`, `recorder.sqlite`).
