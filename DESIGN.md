---
name: WT Companion
description: A War Thunder telemetry companion in the visual system of cxmxrgo.com, where the matchmaking verdict is the one lit panel.
colors:
  canvas: "#010102"
  surface-1: "#0f1011"
  surface-2: "#141516"
  surface-3: "#191a1b"
  surface-4: "#1f2022"
  hairline: "#23252a"
  hairline-strong: "#34343a"
  ink: "#f7f8f8"
  ink-2: "#d0d6e0"
  ink-3: "#8a8f98"
  dim: "#62666d"
  lavender: "#5e6ad2"
  lavender-hover: "#6b77de"
  lavender-press: "#525dc2"
  lavender-ink: "#a4adff"
  on-lavender: "#ffffff"
  yellow: "#f2c94c"
  blue: "#4ea7fc"
  red: "#eb5757"
  red-ink: "#ff8080"
  green: "#27a644"
  green-ink: "#4cc26a"
  green-headline: "#6bdc88"
  on-color: "#0b0b0c"
  overlay-panel: "rgba(15, 16, 17, 0.8)"
  overlay-edge: "rgba(255, 255, 255, 0.14)"
typography:
  display:
    fontFamily: "SF Pro Display, -apple-system, Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "48px"
    fontWeight: 600
    lineHeight: 1.05
    letterSpacing: "-0.035em"
  figure-large:
    fontFamily: "SF Pro Display, -apple-system, Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "36px"
    fontWeight: 600
    lineHeight: 1.1
    letterSpacing: "-0.025em"
    fontFeature: "tnum"
  figure:
    fontFamily: "SF Pro Display, -apple-system, Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "26px"
    fontWeight: 600
    lineHeight: 1.1
    letterSpacing: "-0.025em"
    fontFeature: "tnum"
  alert:
    fontFamily: "SF Pro Display, -apple-system, Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "19px"
    fontWeight: 600
    lineHeight: 1.25
    letterSpacing: "-0.015em"
  view-title:
    fontFamily: "SF Pro Display, -apple-system, Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "17px"
    fontWeight: 600
    lineHeight: 1
    letterSpacing: "-0.015em"
  title:
    fontFamily: "SF Pro Display, -apple-system, Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "15px"
    fontWeight: 500
    lineHeight: 1.3
  body:
    fontFamily: "SF Pro Display, -apple-system, Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.5
  control:
    fontFamily: "SF Pro Display, -apple-system, Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 500
    lineHeight: 1
  label:
    fontFamily: "SF Pro Display, -apple-system, Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.3
  mono:
    fontFamily: "Cascadia Mono, ui-monospace, Menlo, monospace"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: 1
rounded:
  item: "6px"
  control: "8px"
  overlay: "10px"
  panel: "12px"
  verdict: "16px"
  pill: "999px"
spacing:
  xs: "8px"
  sm: "12px"
  md: "16px"
  lg: "24px"
  xl: "48px"
components:
  button-primary:
    backgroundColor: "{colors.lavender}"
    textColor: "{colors.on-lavender}"
    typography: "{typography.control}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0 14px"
  button-primary-hover:
    backgroundColor: "{colors.lavender-hover}"
    textColor: "{colors.on-lavender}"
  button-secondary:
    backgroundColor: "{colors.surface-2}"
    textColor: "{colors.ink}"
    typography: "{typography.control}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0 14px"
  button-secondary-hover:
    backgroundColor: "{colors.surface-4}"
    textColor: "{colors.ink}"
  button-danger:
    backgroundColor: "transparent"
    textColor: "{colors.red}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0 14px"
  nav-item:
    backgroundColor: "transparent"
    textColor: "{colors.ink-3}"
    typography: "{typography.control}"
    rounded: "{rounded.item}"
    height: "34px"
    padding: "0 8px"
  nav-item-active:
    backgroundColor: "{colors.surface-4}"
    textColor: "{colors.ink}"
  segmented-option-on:
    backgroundColor: "{colors.surface-4}"
    textColor: "{colors.ink}"
    rounded: "{rounded.item}"
    height: "28px"
    padding: "0 12px"
  panel:
    backgroundColor: "{colors.surface-1}"
    textColor: "{colors.ink}"
    rounded: "{rounded.panel}"
    padding: "16px"
  verdict:
    backgroundColor: "{colors.surface-1}"
    textColor: "{colors.ink}"
    typography: "{typography.display}"
    rounded: "{rounded.verdict}"
    padding: "20px 20px 18px"
  group-row:
    backgroundColor: "{colors.surface-2}"
    textColor: "{colors.ink-2}"
    typography: "{typography.label}"
    height: "34px"
    padding: "0 16px"
  chip:
    backgroundColor: "transparent"
    textColor: "{colors.ink-2}"
    rounded: "{rounded.pill}"
    padding: "3px 10px 3px 8px"
  alert:
    backgroundColor: "{colors.surface-3}"
    textColor: "{colors.ink}"
    typography: "{typography.alert}"
    rounded: "{rounded.panel}"
    padding: "12px 16px"
  alert-warn:
    backgroundColor: "{colors.yellow}"
    textColor: "{colors.on-color}"
  alert-critical:
    backgroundColor: "{colors.red}"
    textColor: "{colors.on-color}"
  input:
    backgroundColor: "{colors.canvas}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0 12px"
  switch-on:
    backgroundColor: "{colors.lavender}"
    textColor: "{colors.on-lavender}"
    rounded: "{rounded.pill}"
    height: "20px"
    width: "36px"
  toast:
    backgroundColor: "{colors.surface-4}"
    textColor: "{colors.ink}"
    rounded: "{rounded.panel}"
    padding: "12px 16px"
  overlay-widget:
    backgroundColor: "{colors.overlay-panel}"
    textColor: "{colors.ink}"
    rounded: "{rounded.overlay}"
    padding: "8px 11px"
---

# Design System: WT Companion

## Overview

**Creative North Star: "The Lit Verdict"**

The app shares the visual system of cxmxrgo.com's home page: a near-black canvas, charcoal panels with hairline borders, quiet system type and one lavender accent. On that calm ground exactly one thing lights up. When the kill feed proves what the matchmaker did, the verdict panel takes the colour of the answer, in its fill, its border and a soft light underneath it.

It is built for a second monitor read at arm's length and an overlay glanced at in the middle of a fight. The shell stays out of the way: a side bar for the views, a slim header for the connection, lists in groups with a status ring on each group.

**Key Characteristics:**
- Near-black canvas, four charcoal steps, 1px hairlines, 12px panels.
- Lavender means the interface: what you can press, what is switched on, where focus is. It never carries match data.
- Data colours have one job each: yellow you and uptier, blue friendly, red enemy and critical, green downtier.
- Sentence case everywhere, in the system sans; Cascadia Mono for times and positions.
- One lit panel per view at most: the verdict.

## Colors

### Surfaces and ink
- **Canvas** (`canvas`): the page, and anything sunk into a panel: inputs, charts, map pictures, the filter track.
- **Surface 1 to 4**: `surface-1` panels and the side bar; `surface-2` group rows, secondary buttons, hover; `surface-3` neutral alerts, pressed buttons; `surface-4` the selected item, toasts, map buttons.
- **Hairline** (`hairline`): panel borders and every divider inside a panel. **Strong hairline** (`hairline-strong`): the border of anything you can operate, pills and dial tracks.
- **Ink** (`ink`) for headings, figures and vehicles; **Ink 2** for running text and player names; **Ink 3** for labels, units, hints and times. **Dim** is for rings and icons only: at 3.3:1 it is too faint for text.

### Accent
- **Lavender** (`lavender`): primary buttons, switches that are on, the connected ring, input focus, text selection, notice borders, the flash on a new row. White text on it.
- **Lavender ink** (`lavender-ink`): lavender as a line or icon on a panel: the focus ring, the active view's icon, widget outlines in overlay layout mode.

### Data
- **Yellow**: you (your row, your kills, your arrow, your side's best squares), an uptier, warnings, WEP while it runs, unsaved changes.
- **Blue**: your team; the altitude line in charts.
- **Red**: the enemy, a full uptier, anything critical, deaths, a lost connection, the recording dot, destructive buttons.
- **Green**: a downtier or likely top tier, the battle-running ring, squad markers, and (as `green-ink`) the energy line in charts.
- On a tinted or translucent panel, red and green text lighten to `red-ink` and `green-headline` so they stay readable (the overlay's headline goes one step lighter still). Text on a solid yellow or red is `on-color`, never white.

### Named Rules
**The Colour-Is-A-Job Rule.** Lavender is for the interface, the four data colours are for the match, and neither does the other's work. None of them decorates.

**The Neutral-Until-Proven Rule.** While the verdict is waiting or unknown, the panel, the pills and the overlay widget stay neutral. Colour arrives only with proof from the kill feed.

**The Graded-Alarm Rule.** The alarm is as big as what the matchmaker did. An uptier of +0.1 to +0.4 is framed: a yellow border and headline, no fill, a hollow dot. From +0.5 the panel is tinted and lit yellow. A full uptier (+1.0) is tinted and lit red. A hedged verdict keeps its hedge everywhere ("Likely downtier" is never shortened to "Downtier").

## Typography

**UI:** the system sans (SF Pro Display, Segoe UI Variable, Segoe UI). **Times and positions:** Cascadia Mono, self-hosted (SIL OFL), so it looks the same offline.

- **Display** (600, 48px, −0.035em; 38px at 900px and below): the verdict headline only.
- **Figure** (600, 26px, tabular): live numbers. 36px for the battle's three main ones, 22px in the verdict block, 19px for supporting ones, 16px in table cells. Units follow at 13px in Ink 3.
- **Alert** (600, 19px): the strip under the verdict.
- **View title** (600, 17px): the header. **Title** (500, 15px): panel headings, with the count beside them in Ink 3.
- **Body** (400, 15px/1.5): running text; 14px in feeds and proof lines, up to 68 characters a line.
- **Label** (400, 13px, Ink 3): what a figure is, table heads, hints.
- **Mono** (400, 12–13px, Ink 3): row positions, spot ranks, feed and match times, chart axes.

### Named Rules
**The Sentence-Case Rule.** Nothing is set in capitals or tracked out. Size, weight and ink level carry the hierarchy.

**The Steady-Figures Rule.** Every number that ticks or sits in a column uses tabular figures.

**The 12px Floor.** No text goes below 12px, in the overlay and on canvases too.

## Layout

**Shell.** A 208px side bar and the page. The side bar holds the mark and name, the five views with 16px line icons (Live, Stats, Matches, Test flights, Settings) and, under "Windows", the overlay, map and gauges that open on their own. The 56px header is sticky: view title on the left; update button, recording pill, status text and status ring on the right.

**Page.** 24px padding, 1680px at most, 16px between panels. Panel heads are 48px high over a hairline; panel content is padded 16px.

**Live.** Two columns: the left (`2fr`) has the verdict, the alerts and the players; the right (`minmax(340px, 1fr)`) has this battle, the map, the kill feed, flight or vehicle, and chat. Devices show only in the hangar. Every region has an order class (`o1` to `o10`), so in one column it reads by priority: verdict, alerts, this battle, map, players, kill feed, flight or vehicle, chat, devices.

**Breakpoints.**
- **1240px:** Live, Stats and Test flights become one column.
- **900px:** the side bar becomes a strip on top (mark and views, no window links), the header is 52px, padding 16px, the verdict 38px with its vehicle on a row of its own, match detail stacks.
- **760px:** two-column panels stack.
- **700px:** view icons, the Player column and K/D go; settings labels sit above their fields.
- **520px:** the date column of Your maps goes.

**The One-Reading Rule.** Each view has one dominant reading. On Live it is the verdict, and nothing else comes near its size.

## Elevation & Depth

Depth is the surface ladder plus hairlines. Three things may cast light or shadow: the verdict panel, in its state colour (`0 32px 90px -34px`); and the toast and the settings save bar, which float over content and take a black shadow. Blur is only for bars that content passes under: the sticky header, the save bar and the phone map's bar.

**The One-Light Rule.** Only a live, proven verdict glows. A finished battle doesn't, and a partial uptier doesn't.

## Shapes

Radii grow with the object: 6px for items inside a control or list, 8px for controls and pictures, 10px for overlay widgets, 12px for panels, 16px for the verdict, full for pills, switches, dots and rings. Icons are 16px, 1.5px stroke, round caps. The mark is a light rounded tile with three bars of decreasing length: a ranked list.

## Components

### Buttons
One pair plus a danger variant, 36px high (30px small). Primary is lavender with white text, one per view. Secondary is Surface 2 with a strong hairline. Danger is red text in a faint red border, tinted on hover. Hover and press change the fill only; nothing moves. Focus is a 2px lavender-ink outline, 2px out. Disabled is 50%.

### Status rings
A 14px ring says what state something is in, and its shape differs as well as its colour.
- **Connection:** hollow red when the game is not running, lavender with a check when connected, green with a halo in battle. The words are always beside it.
- **Groups:** three-quarter yellow above your BR, lavender with a check at your BR, quarter green below it, empty for not counted.

### Pills
A verdict in a list is a pill: strong hairline, 13px, an 8px dot in the state colour, hollow for a partial uptier. The text stays Ink 2. The words are the same everywhere: "No proof yet" while waiting in battle, "No verdict" for a battle that never got proof, "In progress" for the one being recorded.

### The Verdict (signature)
Headline and proof sentence on the left, four figures on the right behind a hairline (under them when the panel is narrower than 760px): your vehicle, your BR with the mode, match top, counted. The BR says where it comes from when you didn't spawn it (", from lineup" or ", set by you").

| State | Panel | Headline |
|---|---|---|
| Waiting, hangar, test drive | neutral | white to grey |
| Uptier +0.1 to +0.4 | yellow border, no fill | yellow |
| Uptier +0.5 and up | yellow tint (24% fading to 7%), border and light | yellow |
| Full uptier | red tint (24% fading to 7%), border and light | light red |
| Downtier, likely top tier | green tint (24% fading to 7%), border and light | light green |

After a battle it keeps the result until the next one starts, as a plain panel with the colour only in the headline, and says how long ago the battle ended.

### Alerts
A strip under the verdict, hidden when empty. Neutral on Surface 3, warnings solid yellow, critical solid red, blinking in two steps every 0.9 s. They stay solid because they have to be caught out of the corner of an eye. A temperature alert ends with what to do when there is something to do.

### Players (signature)
Every player the kill feed has shown, in a table grouped the way the verdict reasons: **Above your BR**, **Your BR**, **Below your BR**, **Not counted**. Each group row has its ring, name and count on Surface 2. Rows are 40px: position, side dot (blue, red, grey for unknown), vehicle, player, BR, gap to yours, K, D. Rows below you and rows that don't count step down in ink. Your row is tinted yellow and stays in view at the top or bottom edge as the list scrolls. A new row flashes lavender once.

Above the table, two halves count the players seen on each side, labelled "seen": the API doesn't give team sizes, so the app never states one.

### Other lists
Matches are grouped by day with the same group rows. Clickable rows go to Surface 2 on hover; the selected row is Surface 4. Feeds are 14px lines with a mono time: your kills in yellow, kills on you in red, other names in their side's colour, AI kills and disconnects smaller in Ink 3. A translation sits under its original, marked "Translated".

### Map and best squares
The map picture is the game's own, fitted to the battle grid. Yours are the yellow squares, the enemy's the red ones, and both are plain ink until your side is known. On every map the top three squares per side get a dashed outline (heavier for the first) and a small rounded tab with rank and square, placed clear of the others and drawn over the markers. The panel credits ThunderSpots, and says why when there is nothing to show. Your maps in Stats lays a yellow haze where you went, yellow squares for kills and red crosses for deaths on the same picture.

### Settings
Panels of rows: label and hint on the left, control on the right. On and off is a 36 by 20px switch, lavender when on. What people need first stays open; optional extras and troubleshooting fold away with a one-line reason. Errors show in red under their field, not only in a toast. The save bar floats at the bottom and says "Unsaved changes" in yellow.

### Messages
- **Notice:** a panel with a lavender border, above the view.
- **Toast:** Surface 4, bottom right, rising 8px in 220 ms.
- **Update:** a small primary button in the header when a new version is ready. It never takes a data colour.
- **Empty state:** a short sentence in ink that names the state, then one in Ink 3 on what fills it.

### Overlay Variant
A click-through window over the game, with its own styles and the same tokens. Widgets stack in one column on the left edge (or the right), starting at 50% of the screen height in tanks and ships and at 60% while flying. Each height is a setting of its own: the first clears the chat, the second the flight instruments. A dragged widget leaves the column and keeps its place.

Widgets are near-black at an opacity the player sets (0.6 to 1), with a faint light edge, 10px corners and a text shadow so they read over bright sky. Labels use Ink 2 here, because Ink 3 is too faint over a game.

- **Order:** alerts first, since a new warning outranks a verdict already read; then verdict, best squares, flight, fuel, enemies, chat.
- **Verdict:** a dot and a 22px headline in the state colour over "You · top · counted", tinted and framed by the same grades as the panel. 40 seconds after it last changed it shrinks to a pill. Hidden in test drives and while your BR is unknown.
- **Alerts:** solid yellow or red as in the dashboard, with a short beep on a new critical one.
- **Best squares:** the first 90 seconds of a recognised map.
- **Enemies (off by default):** the top eight seen, by BR.
- **Layout mode:** a dashed lavender outline on every widget and a lavender instruction bar.

**The No-ESP Rule.** The overlay shows only what the game's own API says about you and the kill feed. Nothing is ever attached to a vehicle in the 3D view.

### Phone Map and Gauges
- **Map:** opens fitted to the battle grid, with zoom buttons for every gesture. The bar on top has the BR, the verdict pill and the time. Grid labels and tabs carry a dark edge so they read over terrain.
- **Gauges:** panels with 10px round-capped dials that fill the screen. Limits are thin yellow and red marks outside the track; the value and its arc take the colour of the limit they pass, and a critical gauge tints red.

### Motion
Hover and selection ease in 150 ms. A new row flashes for 0.9 s, a toast rises in 220 ms, the recording dot breathes, critical alerts blink. A verdict changes at once, with no crossfade. Under `prefers-reduced-motion` everything collapses to 1 ms and the overlay alert stops blinking.

## Do's and Don'ts

### Do:
- **Do** keep lavender for the interface and the four data colours for the match.
- **Do** keep everything neutral until the kill feed proves it, and keep the hedge in hedged verdicts.
- **Do** size the alarm to the uptier: framed below +0.5, tinted from +0.5, red at +1.0.
- **Do** pair every state colour with words or a different shape.
- **Do** group long lists with a group row, its ring and its count.
- **Do** use tabular figures for numbers, and mono only for times, positions and axes.
- **Do** write empty states that name the state and say what fills it.

### Don't:
- **Don't** light a second panel, or let a finished battle glow.
- **Don't** put white text on yellow or red, or use Dim for text.
- **Don't** set capitals, tracked labels or kickers above headings.
- **Don't** state a team size, or any claim the feed doesn't prove.
- **Don't** set any text below 12px.
- **Don't** put panels inside panels, or add a radius or surface outside the scale.
- **Don't** draw anything on enemies in the game view.
