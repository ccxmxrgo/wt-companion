# Code signing policy

WT Companion's Windows installers are built from this repository by GitHub Actions
(`.github/workflows/build.yml`) on every `v*` tag; nothing is built or signed on a
personal machine.

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org). *(Applied for; until the certificate is
issued, installers are unsigned and Windows SmartScreen may warn on first run.)*

## Team roles

- Committers and reviewers: [ccxmxrgo](https://github.com/ccxmxrgo)
- Approvers (release signing): [ccxmxrgo](https://github.com/ccxmxrgo)

Every account with these roles uses multi-factor authentication on GitHub and SignPath.

## What gets signed

Only the artefacts of this project: the NSIS installer, the MSI and the
`wt-companion-server.exe` headless build, each produced by the release workflow from the
tagged commit. Third-party libraries are not re-signed.

## Privacy

WT Companion reads War Thunder's local telemetry API (`127.0.0.1:8111`) on your own PC.
It sends nothing anywhere unless you turn on an integration in Settings: a Discord
webhook, a smart-light webhook, a chat translator, or ThunderSpots map statistics
(which downloads public map data from thunderspots.com and sends nothing about you).
The updater downloads release files from GitHub, and "Refresh BR data" downloads public
vehicle data from the War Thunder datamine on GitHub. The dashboard loads pictures from
wardevops.github.io (positions on a map) and from the War Thunder Wiki (vehicles you
drove). For a battle you left before its end, the app asks the game's own replay server
(wt-game-replays.warthunder.com) who won, sending only the battle's number. Each of these
has a switch in Settings. No other data leaves your computer.
