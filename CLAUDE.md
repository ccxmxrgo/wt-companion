# WT Companion — context for Claude Code

War Thunder companion app built in a Claude chat session and handed over here.
Read README.md for the user-facing description. This file is what you need to keep
working on it.

## What it is

A Windows app that reads ONLY War Thunder's local telemetry API
(`http://127.0.0.1:8111`, the same JSON the game's browser map uses) and turns it into:
up/downtier detector, lineup tracker (team inference from the kill feed), engine/WEP/fuel
alerts, energy + turn helper, transparent click-through overlay, phone tactical map,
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
    (rusqlite), `testflight`, `integrations` (Discord, lights, translator), `brdb`
    (vehicle → BR), `config`. `src/bin/wt-brgen.rs` regenerates `data/vehicles.json`.
  - `crates/wt-server` — axum: JSON API + SSE `/api/stream` + embedded UI (rust-embed of
    `ui/dist`). Settings endpoints are loopback-only; read-only endpoints are LAN-open.
    Bin `wt-companion-server` = headless mode.
  - `crates/wt-mock` — fake 8111 server looping a scripted air battle (P-51D-5, partial
    uptier, overheat, WEP, chat in RU/PT/ZH) and ground battle (Pz.IV H, full uptier).
    Player name in the script is `Carlos`.
  - `src-tauri` — Tauri v2 shell: tray menu, dashboard window, transparent
    always-on-top click-through overlay window (`/overlay`). Windows load the local
    server's URLs (`WebviewUrl::External`), no Tauri IPC is used.
- `ui/` — Vite + plain TypeScript, no framework. Pages: `index.html` (dashboard:
  Live / Stats / Matches / Test flights / Settings), `overlay.html`, `map.html`,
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

NOT yet done:
2. **Desktop app never launched on Windows.** First `npx tauri dev` on this PC is the real test of the
   transparent overlay on WebView2, click-through, tray and first-run flow.
3. **Never tested against the real game.** Assumptions to check in the first real battle,
   in rough order of risk:
   - Kill-feed vehicle names: we index units.csv `_shop`/`_0` names first, then `_1`
     short names, then `_2` family names (generic ones dropped). Check which form
     `/hudmsg` actually uses and whether names carry odd glyphs or NBSPs
     (`brdb::normalize_name` strips/unifies them).
   - `/hudmsg` id behaviour across battles (engine resets if ids go backwards) and
     whether all kill lines arrive in `damage` (not `events`).
   - `/indicators` `army` values (`air`/`tank`/`ship`) and `type` format
     (`tankModels/...` prefix) used to look up your own BR.
   - `/state` key names (`"throttle 1, %"`, `"water temp 1, C"`, `"Mfuel, kg"`, ...);
     multi-engine and jet aircraft may differ.
   - Map marker colours used for side classification (`MapObj::side` in wt-api and
     `sideOf` in ui/src/common.ts), and `map_info` grid fields for the map's grid labels.
   - Battle start/end detection: `map_info.valid || indicators.valid` with a 4 s grace.
   - Wooting SDK function names/DLL name (`integrations.rs`), loaded at runtime with
     libloading; falls back from `wooting-rgb-sdk.dll` to `wooting-rgb-sdk64.dll`.
   Tool for this: Settings → "Raw capture (debug)" saves every raw 8111 response per
   battle to `%APPDATA%wt-companionptures<time>aw.jsonl` (format and reader in
   `wt_api::capture`, writer in `wt-core/src/capture.rs`). Play one back through the
   whole app with `cargo run -p wt-mock -- --replay <folder>`. Next: capture a real air
   and ground battle, check the list above against it, and copy trimmed captures into
   test fixtures.

## Conventions

- Keep feature logic in `wt-core`; server and Tauri stay thin.
- When adding a `Snapshot` field, update `ui/src/common.ts` to match.
- UI look is a documented system: `DESIGN.md` (tokens, components, rules) and `PRODUCT.md`
  (audience, principles). Gunmetal plates, Barlow / Barlow Condensed (self-hosted in
  `ui/public/fonts`), colour = job (yellow you/uptier, blue friendly, red enemy/critical,
  green downtier). Extend it, don't invent new colours, shadows or radii. The Live tab
  patches regions (`patch()` in dashboard.ts) instead of re-rendering every 200 ms tick.
- Tier logic must stay conservative: never claim an uptier that the kill feed doesn't prove.
- The user (Carlos, GitHub `ccxmxrgo`) writes in Portuguese or English. Reply in the
  language he uses.
