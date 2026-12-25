# WT Companion — context for Claude Code

War Thunder companion app built in a Claude chat session and handed over here.
Read README.md for the user-facing description. This file is what you need to keep
working on it.

## What it is

A Windows app that reads War Thunder's local telemetry API
(`http://127.0.0.1:8111`, the same JSON the game's browser map uses) and, only for who won and only
after a battle, the replay the game saved (`replays.rs`; the user decided this on 2026-12-25). It turns them into:
up/downtier detector, lineup tracker (team inference from the kill feed), engine/WEP/fuel
alerts, energy + turn helper, tank condition, enemy air list, players met before, voice callouts,
debrief, medals, records, battle replay, transparent click-through overlay, phone tactical map, fastest route on it,
second-screen gauges, SQLite flight recorder + stats, test-flight analyzer, Discord
match summaries (webhook), Wooting RGB + smart-light webhook, chat translator
(LibreTranslate/DeepL).

Hard rule: no memory reading, no injection, nothing attached to enemies in the 3D view
(no ESP). Gaijin moderators accept 8111 tools as long as they aren't ESP-like overlays.
Don't add features that cross that line.

## Stack / layout

- Rust workspace (`Cargo.toml` at root):
  - `crates/wt-api` — typed 8111 client (`/state`, `/indicators`, `/map_info.json`,
    `/map_obj.json`, `/map.img`, `/hudmsg`, `/gamechat`, `/mission.json`).
  - `crates/wt-core` — all feature logic. `engine.rs` is the 200 ms poll loop that builds
    one JSON `Snapshot` per tick and broadcasts it. Other modules: `killfeed` (parser,
    handles nested parens), `teams` (parity union-find), `tier`, `flight`, `recorder`
    (rusqlite), `history` (debrief, medals, records), `met` (players met before),
    `threats` (enemy air and anti-air), `tank` (condition), `repair` (puts right what older versions recorded wrongly), `testflight`, `integrations` (Discord, lights, translator), `brdb`
    (vehicle → BR), `config`. `src/bin/wt-brgen.rs` regenerates `data/vehicles.json`.
  - `crates/wt-server` — axum: JSON API + SSE `/api/stream` + embedded UI (rust-embed of
    `ui/dist`). Settings endpoints are loopback-only; read-only endpoints are LAN-open,
    and so is `POST /api/route`: a phone's map is where you tap.
    Bin `wt-companion-server` = headless mode.
  - `crates/wt-mock` — fake 8111 server looping a scripted air battle (P-51D-5, partial
    uptier, overheat, WEP, chat in RU/PT/ZH) and ground battle (Pz.IV H, full uptier).
    Player name in the script is `Carlos`.
  - `src-tauri` — Tauri v2 shell: tray menu, dashboard window, transparent
    always-on-top click-through overlay window (`/overlay`). Windows load the local
    server's URLs (`WebviewUrl::External`), no Tauri IPC is used.
- `ui/` — Vite + plain TypeScript, no framework. Pages: `index.html` (dashboard:
  Live / Matches / Stats / Progress / Test flights / Settings), `overlay.html`, `map.html`,
  `gauges.html`. Shared types in `ui/src/common.ts` mirror the Rust `Snapshot`.
- `.github/workflows/build.yml` — tests on Ubuntu, then builds the NSIS/MSI installer
  and headless exe on windows-latest; attaches them to releases on `v*` tags.

Data dir at runtime: `%APPDATA%\wt-companion\` (`config.json`, `recorder.sqlite`,
optional refreshed `vehicles.json`). Dashboard port 8112.

## Commands (PowerShell, from the repo root)

```powershell
npm ci; npm ci --prefix ui
npm run build --prefix ui              # REQUIRED before any cargo build: rust-embed needs ui/dist
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p wt-mock -- --speed 3      # fake game on :8111
cargo run -p wt-mock -- --replay <capture folder>   # replay a raw capture on :8111
cargo run -p wt-server --bin wt-companion-server   # headless, http://127.0.0.1:8112
npx tauri dev                          # desktop app (overlay + tray)
npx tauri build                        # installer -> target\release\bundle\
```

Don't run the mock while the real game is open: both want port 8111.

## Status

Done and verified in a Linux sandbox: everything compiles (including the Tauri app),
clippy is clean, 22 unit tests pass, and the full app ran end-to-end against `wt-mock`
(tier labels, team split, recorder, stats, test-flight perf, all four pages screenshotted).

Also done on the Windows PC (2026-12-10): `cargo test --workspace` (22 pass) and clippy
are clean on Windows; repo pushed to private `ccxmxrgo/wt-companion` (branch `main`), CI
workflow at `.github/workflows/build.yml`, `.gitattributes` forces LF.

Done on Windows since then (2026-12-11):
- Desktop app built, installed (`%LOCALAPPDATA%\WT Companion\`) and played with
  in real battles. Raw captures of real ground battles live in
  `%APPDATA%\wt-companion\captures\<time>\raw.jsonl` (writer `wt-core/src/capture.rs`,
  reader `wt_api::capture`); replay them with `wt-mock --replay`. `--speed N` also
  divides `/hudmsg` `time` by N, so the companion sees the same clock offsets as live.
- Verified facts about the real game (keep them in mind when touching `engine.rs`):
  - `/hudmsg?lastDmg=N` returns ids strictly greater than N. The buffer survives across
    battles (~130–150 lines), so a first read returns the previous battle's lines; a
    message's `time` is mission seconds, ~5–8 s ahead of our battle-start detection.
    The engine keeps its cursor across loading screens and detects a game restart by
    re-reading the last seen id and comparing its text (`read_damage`).
  - Loading screens make the API stop answering for a few seconds (`connected` blips).
  - Test drive: map 4096×4096, `map_obj` holds only enemy-coloured AI units plus the
    Player marker, no `respawn_base_*`, airfields, capture zones or friendly units. Real
    battles always have `respawn_base_*`. `classify_session` uses this; test drives are
    deleted instead of recorded. AI kill lines (`[ai] ...` or a bare vehicle name) never
    reach the lineup or the tier.
- App lifecycle: single instance (a second launch POSTs `/api/app/show` to the running
  one and exits), closing the dashboard hides it, window placement saved per window in
  the data dir (`window-<label>.json`), the overlay window is recreated if it dies, the
  engine loop is restarted if it panics, all locks are poison-tolerant.
- Log file with panic hook: `%APPDATA%\wt-companion\logs\wt-companion.log` (rotates at
  4 MB). `WTC_DATA_DIR` overrides the data dir (use it for replays and tests so the
  user's stats are never touched).
- ThunderSpots sync (`wt-core/src/thunderspots.rs`): the site's frame is the game's grid
  frame, `(world − grid_zero) / metres`, y down. `identify` solves `metres` from the
  capture zones and needs every zone within 0.01; `lookup` then checks size and grid
  step against the map's own file. Verified exact on real Flanders, Sinai and Cargo Port
  battles; uncovered maps and one-zone modes stay unmatched (tests cover all 14 maps). The site only has three-zone Domination (16 maps on 2026-12-11), so a Conquest battle (one zone, judged after 20 s) never matches; `lookup` returns a `Miss` and the Map panel shows `Snapshot.spots_note` instead of staying silent. Spawn points blink out for a moment when the real map loads (6–8 s in), so the lookup waits for a friendly spawn or your marker (up to 30 s) and re-asks every 10 s for two minutes while the side is unknown.
  Top 3 per side (`SpotsView.teams`): ranked the site's own way (its `spots()` in app.js): confirmed
  non-AA first lives with a position, grouped by their square (`lives.dq`), at least `rules.min_players`
  lives and `rules.min_scored` known scores, ordered by mean points rounded half-to-even. Only 10 of the
  16 map files publish that ranking (`check`), so it's computed from `lives` for all; it equals the
  site's best spot on all 16 and its whole ranking on the 10 (checked 2026-12-12). The "where" text is
  the site's own when published, else its `describe()` ported.
  Side = vote of friendly `respawn_base_tank` points. Only `data/maps.json` (daily) and a
  slim copy of `data/<map>.json` per site version are fetched/cached. Links open through
  loopback-only `POST /api/open-url`, which only allows ThunderSpots and WarDevOps.
- WarDevOps (`ui/src/prints.ts`, `renderPrints` in `dashboard.ts`, setting `prints`): in-game pictures of
  positions under the map, on the 18 maps that have them (2026-12-25). Everything there is all rights
  reserved: the page loads the pictures and the positions (`assets/data/maptactic.json`) from their site at
  run time, unchanged and credited. Never put any of it in the repo or a release; if the owners object, take
  the feature out (`prints.ts`, `prints-data.ts`, `scripts/prints-data.py`).
  The map is recognised by its picture: the battle grid cut from `/map.img` has the same framing as their
  drawing, so positions are % of the grid. `prints-data.ts` holds a fingerprint per drawing, the tank spawns
  and, where layouts share a drawing, the capture points; `scripts/prints-data.py` rebuilds it. On the maps of
  71 real battles the right one scored 0.50 or more and a wrong one 0.33 at most (limit 0.42). Your side = the
  colour whose spawns are within 15% of your team's (real battles: under 4, or over 40 when the mode has other
  spawns, and then the sides are named by where they start).
- WarDevOps' own pages (`wt-core/src/guide.rs`, the Map guide button): `maps/<name>/`, or the front page when the
  map isn't known. In the desktop app `/api/open-url` hands those links to the `guide` window (`open_guide`), which
  shows the site's own page untouched and sends every other address to the browser; headless and phones use the
  browser.
- Stats only shows what makes sense for someone who plays several BRs (the user's call, 0.3.9): totals and tables per nation, lineup and BR.
  What adds up all BRs (career, matchmaking, per vehicle, your maps, who and what kills you most, time of day) went; `/api/stats` still has part of it.
  Say a thing once: before adding a figure or a section, check that no other place on the page or in the menu already has it.
- Uptiers by BR (`Recorder::by_br`, Stats tab): by the replay's BRs (`real_br`, `real_top`), else grouped by the highest BR
  you spawned, or the lineup BR set in Settings, never by the guessed lineup (a guess that is too high hides uptiers). `matches.top_seen` and
  `lineup_br` are kept from 0.2.9 on; older battles are read back from `tier_label`, and left out when it can't tell.
- Desktop: Ctrl+Shift+O toggles the overlay (global-shortcut plugin); Start with Windows
  writes HKCU `Run` (never touched when `WTC_DATA_DIR` is set).
- Own BR (0.3.5): `engine::my_lineup` starts from what you spawned and the last lineup with one of those vehicles
  (`Recorder::past_lineup`: the replay's, or what you spawned then when there is no replay). Something higher you haven't
  spawned counts straight after that battle; after `BREAK_S` in the hangar it is a doubt, added to an uptier's label.
  Over 61 real battles: right in 54 at the first spawn and 58 at the end, against 48 and 51 before, and too high in 1 and 2
  instead of 6 and 10. Nothing live says what the lineup is. The game's own save lists slot presets, but it still
  had vehicles the player had taken out (seen twice), so it isn't used. `Snapshot.my_lineup` shows the list and
  `POST /api/lineup` corrects it (`Shared::say_lineup`, forgotten with the battle).
  - Aircraft have another BR in ground battles: `Vehicle.tank_br` (`economicRankTank*` in wpcost), and guided weapons add
    `Vehicle.guided` steps (`addMrank` of the modifications). With it 2573 of 2675 lineups in 100 replays come out exactly
    and none too high; without it 274 were too high. Use `br_in(mode, domain)`, not `br(mode)`, in anything about a battle.
  - In 19 of 61 battles the player drove something the replay doesn't list in the lineup, mostly anti-air (why isn't known).
    It counts until you click it away, which was wrong once; the replay puts it right afterwards.
  - After the battle `tier::known` replaces the estimate (`take_in_replays`, `match_rows`). `tier_label` keeps what was said live.

- Vehicle domains come from the class, not `unitMoveType` (`brdb::Domain::from_class`):
  the old generator fell back to Air when the move type was missing and matched
  "destroyer" as a ship, so 307 heavy tanks, SPAA, light tanks and tank destroyers
  never counted toward the ground verdict. `from_file` re-derives the domain on load, so
  an older downloaded `vehicles.json` is corrected too. `LineupEntry.counted` tells the
  UI which rows the verdict used (other domain or unknown BR = "not counted").
- UI pass (2026-12-11): graded uptier (+0.1..+0.4 framed, +0.5 tinted yellow, full tinted red),
  alert strip under the verdict, battle-mode order classes, 12px text floor, overlay
  opacity ≥ 0.6, settings folds. The look itself changed since; DESIGN.md has the current one.

- Map grid: `/map_info.json` `grid_size` (metres from `grid_zero`) is the battle grid; the
  map image (`map_min..map_max`) is usually much bigger (Cargo Port: 4096 m image, 1800 m
  grid = A–G, 1–7). Everything grid-related stops there (`gridOf` in `ui/src/tacmap.ts`).
  A plane in a ground battle switches the game to the air map with another grid, so
  ThunderSpots squares carry their grid (`SpotsView.grid_zero/grid_step`) and are only
  drawn on a map with that grid. Raw captures now fetch `/map.img` themselves, so
  replays show the terrain (older captures have none).

- Your past on a map (`wt-core/src/maps.rs`, shown on Live; its name and your note are edited on a battle's page): the game never names a map, so a map's key
  is a hash of its frame and grid (`/map_info.json`) plus the rounded positions of its capture
  zones and airfields. Each recorder sample carries the key of the map it was taken on
  (`samples.map`, added by migration), so a plane's air-map positions never mix into the
  ground map. Kills and deaths are placed at your nearest sample within 4 s. The map picture
  is saved once per key to `<data dir>/maps/<key>.img`; ThunderSpots' name is stored when its
  grid matches. Endpoints: `/api/maps`, `/api/maps/:key`, `/api/maps/:key/img`.
- Kill feed: an AI vehicle with a year in its name (`destroyed T-64A (1971)`) used to parse as
  a player "T-64A" in vehicle "1971"; `parse_actor` now needs a letter in the vehicle. All 186
  vehicle names in the real captures resolve in the BR database.
- Auto-update: `tauri-plugin-updater`, manifest at the latest GitHub release's
  `latest.json` (written by `scripts/updater-manifest.mjs`, which also fails the build if the
  tag doesn't match the app version). Update signing key (Tauri's own, not Windows code
  signing): `%USERPROFILE%\.tauri\wt-companion.key`, no password; the public key is in
  tauri.conf.json; CI reads the private key from the `TAURI_SIGNING_PRIVATE_KEY` secret.
  Losing the key means installed copies can never update again. A local `npx tauri build`
  needs it in the environment:
  `$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content -Raw "$env:USERPROFILE\.tauri\wt-companion.key"; $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""`.
  Release = bump the version in Cargo.toml, package.json, ui/package.json and
  tauri.conf.json, push main, wait for its test job (GitHub's clippy is newer than the PC's), then
  push a `vX.Y.Z` tag. The v0.3.0 tag has no release for that reason: 0.3.1 is the same thing.
- Automatic install (`wt-core/src/update.rs` decides, `src-tauri` installs): on by default
  (`auto_update`), within 2 min of opening the app (start, shortcut or tray) or once the game's API
  has been silent for 60 s, never in a battle or while you use the dashboard (focused, and a key or the mouse touched in the last
  minute: left in front with nobody there, it once kept an update waiting for good). It checks 3 s after
  start, every 30 min, whenever the app is opened and on `POST /api/app/check-update`.
  `set_update()` in `src-tauri/src/main.rs` is the one place that reports the step, to the tray and
  to `Snapshot.update`, which the dashboard shows on the update card and under the menu. `update-tried.json` in the data dir stops a failed install
  from repeating on every start, and keeps the dashboard closed if it was closed before.
- Engine temperatures and throttle read the highest of every engine (`per_engine_max`), so a
  twin's overheating engine 2 alerts; jets report no coolant.

- First real air battle captured (2026-12-11, Bf 109 F-4, 7 min): `/state` keys match the
  parser (`throttle 1, %`, `water temp 1, C`, `Mfuel, kg`…), friendly/enemy `airfield` markers
  and `respawn_base_fighter/bomber` exist, time-to-base works. Found and fixed: the cockpit
  heading is `compass1` (turn time was always empty); a shot-down plane dumps ~10 kg fuel per
  0.2 s and respawns full (burn rate now capped at one tank a minute and reset on a refill);
  `/indicators` `type` is `bf-109f-4_usa` and names carry icon glyphs (`▃Bf 109 F-4`,
  stripped by `Vehicle::display_name`). The game's own "Water overheated" / "Oil overheated"
  lines (98 °C / 88 °C in the 109, far below our 110 / 95 defaults) are taken out of the kill
  feed and stored per aircraft as `Perf.water_overheat_c` / `oil_overheat_c` (lowest seen),
  which then set that aircraft's alert limits. With automatic engine control the game shuts the
  radiator on WEP (`radiator 1, %` 96 → 28 in a second, `/indicators` `radiator_lever` follows)
  and reopens it off WEP, so the overheat alert says "ease off WEP" first and "open radiator"
  only off WEP with a radiator under 50 % that isn't opening.

- Best climb speed (`wt-core/src/climb.rs`): in every air flight, a steady full-power climb
  (throttle ≥ 95 %, IAS within 15 km/h, < 4 °/s turn, 8 s) is timed by energy-height rate and kept
  per aircraft in `Perf.climb` (1000 m band → 10 km/h IAS bucket → best m/s, saved every 5 s).
  `FlightInfo.climb` advises the peak bucket for the current band (± one band), `sure` once
  slower and faster speeds were both flown, and a faster/slower/hold hint while climbing.
  No datamine: it only knows speeds you have flown.

- The ten functions of 0.3.0 (2026-12-25), all from what the API already gave:
  - Your kills and deaths are counted in one way everywhere: `recorder::MY_KILL` leaves out AI targets,
    `MY_DEATH` includes crashes. Before that, Stats and Matches counted AI kills and missed crashes.
  - `tank.rs`: `/indicators` of a tank has crew, `first_stage_ammo`, fire, repair and broken parts. Alerts `fire` and
    `rounds`.
  - `threats.rs`: classes come from the BR database. Alerts `enemy_plane` / `enemy_heli` only while you're in a tank, once per
    sortie. Nothing about where they are.
  - `met.rs`: two recordings that share 8 or more players are the same battle (the app was restarted in it).
  - `history.rs`: `debrief` says at most 5 things, each against your own earlier battles and only with enough of them.
    Kills are credited to the vehicle that made them; the feed may shorten its name (`killfeed::short_for`).
  - Won or lost (`matches.result`) comes from the game's replay, its server or a click, see 0.3.4 below. `/mission.json` is undocumented
    and says "fail" in the hangar, so it's only stored (`matches.game_status`) to look at later, never shown.
  - `matches.map` is the map you drove on, not the air map a plane switches to. Places are keys grouped by picture
    (`maps.picture`, a hash) or by name.
  - Map names: ThunderSpots, then `recognise` in `ui/src/prints.ts` on the saved picture (`nameMaps` in the dashboard, once per
    map, never in a battle), then what the user types. 11 of 76 maps got a name this way, none of them wrong against the
    names ThunderSpots gives.
  - `ui/src/voice.ts` speaks in the overlay window with the voices Windows has.
- Temperature and WEP limits are for piston engines only (`State::piston`, "magneto 1" in `/state`). In real battles jets and
  helicopters cruise with oil at 90–128 °C, and "Oil overheated" came at anything from 65 to 109 °C, always together with
  "Engine overheated": it means the engine was hit. Learned limits more than 15 °C under the default are ignored for the same reason.

- What three kinds of players found wrong before 0.3.0 (2026-12-25), and the rules that came out of it:
  - `repair.rs` runs when the database opens. The first time it copies the whole file to `recorder-before-repair.sqlite`. Test flights
    that passed for battles, and kill-feed lines of the battle before, go to `aside_*` tables: set aside, never deleted.
    Positions kept under the wrong map are found by the speed they would mean (`check_maps`, once, `PRAGMA user_version`).
  - The game changes its map without a new `map_generation`, so the map on screen is known by `maps::screen_id`, not by that number.
  - Drones (`DRONES` and the SQL in `recorder.rs`) and `dummy_*` vehicles are neither kills, deaths nor vehicles of yours. The battle that
    is still on is in no total (`recorder::DONE`).
  - Lineup BR counts aircraft too: Ground RB matches by the highest BR in the lineup, whatever it is.
  - `OverlayConfig.show_tank`: the tank plate is only there while something is wrong (`wrongWith` in `common.ts`, shared with Live).
  - `flight.rs`: fuel time comes from the burn over the last minutes (`Burn`); the heat alarm is critical only while the temperature is over the limit
    and still rising; helicopters (`FlightInfo.heli`) get no climb advice and teach none.
  - `SpotsView.zones` are the capture zones with their letters. `local_only` in `wt-server` also checks who is asking, so that no
    website can reach the endpoints that change things.
  - `voice.ts` speaks an alert again when it gets worse, not when it calms down.
- Map pictures (0.3.3): `/map.img` is the picture of whatever is on screen right now, so one saved while you change to a
  plane is the air map's under the ground map's key. `keep_picture` asks for `/map_info.json` before and after; `check_pictures` in
  `repair.rs` (user_version 2) replaced the old ones, told by a file saved over a minute into a battle, and kept them as `<key>.img.aside`.
  Pages use `mapPicture()` from `common.ts`, whose number gets past pictures the web view has cached.
- Who won (0.3.4, `replays.rs`): `Replays/*.wrpl` has the battle's start at 0x38c of the header and, at the position kept at 0x2ac,
  a binary BLK block with `status` ("success" / "fail"). Leave before the end and there is no `status`: 75 of 100 real replays, and the
  same battles are the ones without the medals the game gives at the end (70 of 70 checked). The game keeps the last 100 or so.
  - A replay is matched to the battle it shares over half its time with. Read at start, 1 and 31 s after a battle, and when settings are saved.
  - `matches.result_from`: "you", "replay" or "server". What the user marked, or unmarked, is never replaced.
  - `Snapshot.replay_results` goes up when battles were marked, and the pages ask again.
  - The block also has every player's entry (`uiScriptsData/playersInfo`: `rank`, `mrank`, `crafts`). Yours is found by
    `authorUserId`; of the others only the highest `mrank` is taken. Never read a replay during a battle.
  - Battles left early (0.3.7, `server_replays.rs`, `ask_server` in `engine.rs`): the header has the battle's number at 0x2dc (u64), and
    `https://wt-game-replays.warthunder.com/<16 hex digits>/<4 digits>.wrpl` serves the whole battle in parts of some 45 s, without a login
    (it redirects to a CDN; use GET with `Range`, HEAD fails). Part 0 appears ten minutes after the start, the rest seconds after the end.
    The last part's block lists players and teams, and its `status` is always "success": it says nothing. The winners are the players with
    the hidden award `hidden_win_streak` (place in the results as u32, then the name's length, then the name) in the Zstandard recording of
    the last part, or of the odd one before it. Checked on 25 battles with a known result: 25 right.
    Marks for both teams, or none (a draw): no result, and `matches.silent` so it isn't asked again.
    1.5 s between requests (faster gives 429), never during a battle, and given up after 3 days. Tests use their own server on a free port:
    don't point them at the real one.
  - Never put a real replay in the repo: it holds players' names and ids. The tests build their own.
- Nations (`nations.rs`, `GET /api/nations`, `ui/src/nations.ts`): a battle belongs to the nation of its lineup (the replay's, or what you
  spawned when there is none). Lineups are the same with the same vehicles at the same BR, so guided weapons make another one. A kill goes
  to the vehicle of that battle the feed's name fits best; what you drove outside the lineup is only listed if you did something in it.
  Pictures: `static.encyclopedia.warthunder.com/images/<id in lower case>.png`, loaded by the page itself (`vehicle_pictures` in Settings), never kept.
  Flags: the game's, from `gui_skin/country_<nation>.svg` on the same host (the user wants these, the old German one included), never
  put in the repo; `ui/src/flags.ts` has plain drawings of our own for when they don't load.
- Overlay heights, from the game's interface files (`reactivegui/tankhud.nut`, `airhudleftpanel.nut`, `activeorder.nut`, `hudlogs.nut`,
  `hud/dmgindicatorstate.nut`) and what the user reported at 2560×1440. The left edge is one stack from the bottom: damage panel, chat,
  active order (40 % of the height wide, about 17 % high, up to 22 %). In a tank the order moves with the chat: about 28 to 45 % with it,
  46 to 63 % without, a little higher with a bigger damage panel. In a plane room is kept for the chat, so the order ends near 53 % and
  the flight instruments are above it. Free: a tank's top left corner, but for the radar of anti-air vehicles (up to 40 % of the height
  square). Until 0.3.7 the column started at 50 % in tanks, on the order; `Config::from_json` moves that saved default.

- Fastest route (`wt-core/src/route.rs`, 2026-12-25): the ground is read from the map's picture on a grid of 4 m, once per
  map (about 0.2 s of one core), then one search outward from the place gives the way from everywhere (0.1 s), so each tick only
  follows it. Closed: darker than half of the ground round it, blue, or with a dark line all round it (pale factory roofs).
  One snow map draws its roads as dark as others draw buildings; `dark_roads` tells it by a thin dark line of 800 m, and there
  buildings are the brown places. Checked on 55 ground maps with recorded drives and team-mates' marks from raw captures: 0.13 % of
  the places driven on are called closed, against 7 % of the ground. Roads gave no speed (34 km/h on and off them), so they only break ties. Known gaps:
  slopes, fences, dark shade on steep ground (it goes round), rivers drawn grey, amphibious vehicles.
  The place is kept by the map's frame, not `screen_id`: back from a plane the game gives the same map another generation number.
  `Snapshot.route`; the pages only draw it (`tacmap.ts`), and a click on the Live map asks for it instead of opening `/map`.

Still unverified against the real game:
- The route in a live battle (it was tried on raw captures played back).
- The fuel RTB alert firing for real; voice callouts heard in a battle.
- Kill-feed vehicle names with odd glyphs (`brdb::normalize_name`) in more battles.
- Wooting SDK on a real keyboard (names and signatures match the SDK header).

## Conventions

- Keep feature logic in `wt-core`; server and Tauri stay thin.
- When adding a `Snapshot` field, update `ui/src/common.ts` to match.
- UI look is a documented system: `DESIGN.md` (tokens, components, rules) and `PRODUCT.md`
  (audience, principles). It is the look of cxmxrgo.com: a flat #0a0a0a page, hairlines instead
  of panels, no radius anywhere, Space Grotesk for headlines, names and figures, Cascadia Mono
  for the rest (both self-hosted in `ui/public/fonts`), a framed menu with 16px line icons whose
  open item is lit by a dither. Colour only marks a state of the match (yellow uptier, red full
  uptier and enemy, green downtier and live, blue your team). Extend it, don't add colours,
  panels, shadows or rounded corners. The Live tab
  patches regions (`patch()` in dashboard.ts) instead of re-rendering every 200 ms tick.
- Tier logic must stay conservative: never claim an uptier that the kill feed doesn't prove.
- The user (Carlos, GitHub `ccxmxrgo`) writes in Portuguese or English. Reply in the
  language he uses.
