---
name: WT Companion
description: A War Thunder telemetry companion read as a vehicle data plate with a live timing tower.
colors:
  ground: "#111315"
  plate: "#1a1d21"
  plate-2: "#22262b"
  plate-3: "#2b3036"
  rule: "#2c3137"
  ink: "#e4e6df"
  ink-2: "#b4b9b1"
  ink-3: "#8b918a"
  unknown-grey: "#8b918a"
  rescue-yellow: "#f2c230"
  on-yellow: "#15130b"
  friendly-blue: "#4a95e6"
  enemy-red: "#e5533f"
  on-red: "#160604"
  downtier-green: "#4cc77f"
  on-green: "#06140c"
  half-friendly: "#1c2e44"
  half-friendly-ink: "#8bbcf2"
  half-enemy: "#3e201b"
  half-enemy-ink: "#f3947f"
  map-neutral: "#d4d6cf"
  overlay-ground: "rgba(17, 19, 21, 0.82)"
  overlay-plate: "rgba(34, 38, 43, 0.9)"
  overlay-ink-3: "#9aa099"
typography:
  display:
    fontFamily: "Barlow Condensed, Barlow, Segoe UI, sans-serif"
    fontSize: "60px"
    fontWeight: 700
    lineHeight: 0.92
    letterSpacing: "0em"
  headline:
    fontFamily: "Barlow Condensed, Barlow, Segoe UI, sans-serif"
    fontSize: "30px"
    fontWeight: 700
    lineHeight: 1
    fontFeature: "tnum"
  figure:
    fontFamily: "Barlow Condensed, Barlow, Segoe UI, sans-serif"
    fontSize: "30px"
    fontWeight: 600
    lineHeight: 1
    letterSpacing: "0.01em"
    fontFeature: "tnum"
  title:
    fontFamily: "Barlow Condensed, Barlow, Segoe UI, sans-serif"
    fontSize: "19px"
    fontWeight: 600
    lineHeight: 1.1
    letterSpacing: "0.05em"
  tab:
    fontFamily: "Barlow Condensed, Barlow, Segoe UI, sans-serif"
    fontSize: "17px"
    fontWeight: 600
    lineHeight: 1
    letterSpacing: "0.06em"
  proof:
    fontFamily: "Barlow, Segoe UI, system-ui, sans-serif"
    fontSize: "18px"
    fontWeight: 500
    lineHeight: 1.4
  body:
    fontFamily: "Barlow, Segoe UI, system-ui, sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.45
  label:
    fontFamily: "Barlow, Segoe UI, system-ui, sans-serif"
    fontSize: "11.5px"
    fontWeight: 600
    lineHeight: 1.2
    letterSpacing: "0.12em"
rounded:
  none: "0px"
  control: "2px"
spacing:
  xs: "8px"
  sm: "12px"
  md: "16px"
  lg: "24px"
  xl: "32px"
components:
  button-primary:
    backgroundColor: "{colors.rescue-yellow}"
    textColor: "{colors.on-yellow}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0 16px"
  button-primary-hover:
    backgroundColor: "#f7cf4f"
    textColor: "{colors.on-yellow}"
  button-secondary:
    backgroundColor: "{colors.plate-3}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0 16px"
  button-secondary-hover:
    backgroundColor: "#353b42"
    textColor: "{colors.ink}"
  button-danger:
    backgroundColor: "transparent"
    textColor: "{colors.enemy-red}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0 16px"
  tab:
    backgroundColor: "transparent"
    textColor: "{colors.ink-3}"
    typography: "{typography.tab}"
    rounded: "{rounded.none}"
    padding: "0 18px"
  tab-active:
    backgroundColor: "{colors.rescue-yellow}"
    textColor: "{colors.on-yellow}"
    typography: "{typography.tab}"
  segmented-option-on:
    backgroundColor: "{colors.plate-3}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    height: "30px"
    padding: "0 12px"
  plate:
    backgroundColor: "{colors.plate}"
    textColor: "{colors.ink}"
    rounded: "{rounded.none}"
    padding: "22px 24px"
  verdict-wait:
    backgroundColor: "{colors.plate-2}"
    textColor: "{colors.ink}"
    typography: "{typography.display}"
    padding: "28px 32px 30px"
  verdict-up:
    backgroundColor: "{colors.rescue-yellow}"
    textColor: "{colors.on-yellow}"
  verdict-full:
    backgroundColor: "{colors.enemy-red}"
    textColor: "{colors.on-red}"
  verdict-down:
    backgroundColor: "{colors.downtier-green}"
    textColor: "{colors.on-green}"
  chip:
    backgroundColor: "{colors.plate-3}"
    textColor: "{colors.ink-2}"
    rounded: "{rounded.none}"
    padding: "4px 8px"
  tower-row-you:
    backgroundColor: "{colors.rescue-yellow}"
    textColor: "{colors.on-yellow}"
    padding: "7px 12px"
  half-friendly:
    backgroundColor: "{colors.half-friendly}"
    textColor: "{colors.half-friendly-ink}"
    padding: "10px 16px"
  half-enemy:
    backgroundColor: "{colors.half-enemy}"
    textColor: "{colors.half-enemy-ink}"
    padding: "10px 16px"
  alert:
    backgroundColor: "{colors.plate-3}"
    textColor: "{colors.ink}"
    padding: "11px 14px"
  alert-warn:
    backgroundColor: "{colors.rescue-yellow}"
    textColor: "{colors.on-yellow}"
  alert-critical:
    backgroundColor: "{colors.enemy-red}"
    textColor: "{colors.on-red}"
  input:
    backgroundColor: "{colors.ground}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    height: "38px"
    padding: "0 12px"
  notice:
    backgroundColor: "{colors.plate}"
    textColor: "{colors.ink}"
    padding: "16px 20px"
  overlay-widget:
    backgroundColor: "{colors.overlay-ground}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "8px 11px"
---

# Design System: WT Companion

## Overview

**Creative North Star: "The Data Plate and the Timing Tower"**

The match is a live timing tower stamped on the vehicle's data plate. Every vehicle the kill feed proves is a row ranked by BR with its gap to yours, and the matchmaking verdict is the plate's stencilled headline, drenched in its state colour and readable from across the desk. The system is built for a second monitor at arm's length and an overlay glanced at mid-fight: one reading dominates each view, and type, not chrome, carries the hierarchy.

The material is gunmetal and bone: a near-black ground, flat plates one step lighter, warm off-white ink. Colour is never decoration; each hue is a job. Rescue yellow is you and attention, blue is your team, red is the enemy and anything critical, green is a downtier. Everything else stays neutral until the telemetry proves otherwise. Depth comes from tone and space, never from shadow. Motion is mechanical: states snap in two hard frames like a split-flap board, not a fade.

It deliberately refuses the dark card-grid companion dashboard with a sidebar and a single blue accent.

**Key Characteristics:**
- Gunmetal ground, flat square plates, 1px rules; no shadows, no nested boxes.
- Every number and heading in Barlow Condensed with tabular figures; Barlow for running text.
- Colour by job: yellow you/attention/uptier, blue friendly, red enemy/critical/full uptier, green downtier, neutral waiting.
- The verdict plate takes the whole tier state colour; your tower row is a solid yellow bar that stays pinned in view.
- State changes step in two 90 ms frames; hovers are 120 ms on one ease.

## Colors

A neutral gunmetal scale carrying four job colours, each used at full saturation only where it means something.

### Primary
- **Rescue Yellow** (`rescue-yellow`): You and attention. Your row in the timing tower, the active tab block, the primary button, the uptier verdict and chip, warning alerts, WEP active figures, the focus outline, text selection, the caret, notice and toast borders, the player arrow on the map, the "Translated" marker on chat. Text on it is always **Yellow-Plate Ink** (`on-yellow`), never white.

### Secondary
- **Friendly Blue** (`friendly-blue`): Your team. Side ticks in the tower, friendly names in the kill feed, friendly map markers, the altitude series in charts. On the team half it drops to a deep **Friendly Field** (`half-friendly`) with a light **Friendly Count** numeral (`half-friendly-ink`).
- **Enemy Red** (`enemy-red`): Enemy and critical. Enemy ticks and names, kills on you in the feed, critical alerts, the full-uptier verdict and chip, the danger button outline, negative energy rate, the REC marker, a disconnected status square, gauge needles past their critical limit. On the team half it drops to **Enemy Field** (`half-enemy`) with **Enemy Count** (`half-enemy-ink`). Text on solid red is **Red-Plate Ink** (`on-red`).

### Tertiary
- **Downtier Green** (`downtier-green`): Good news from the matchmaker. The downtier/likely-top-tier verdict and chip, the connected status square, energy series in charts, and the squad marker on the phone map. Text on solid green is **Green-Plate Ink** (`on-green`).

### Neutral
- **Gunmetal Ground** (`ground`): The page, chart canvases, inputs, the segmented filter's track.
- **Plate** (`plate`): Every section field, the sticky header, settings fieldsets, notices.
- **Raised Plate** (`plate-2`): The verdict plate while waiting, row hover, the save bar.
- **Control Plate** (`plate-3`): Secondary buttons, the selected segment, neutral chips and alerts, the selected table row, the toast.
- **Rule** (`rule`): 1px dividers under headers, table rows, feed items and settings fields; input borders.
- **Bone Ink** (`ink`): Primary text and figures.
- **Worn Ink** (`ink-2`): Player names, rows below your BR, intro and empty-state text.
- **Stencil Grey** (`ink-3`): Data labels, units, positions, timestamps, inactive tabs. The **Unknown** side tick (`unknown-grey`) uses the same value for players not yet placed on a side.
- **Map Neutral** (`map-neutral`): Neutral objects on the phone map.

### Named Rules
**The Colour-Is-A-Job Rule.** Yellow, blue, red and green each mean exactly one family of things (above). A new surface may not use any of them for decoration, branding or emphasis that does not carry that meaning.

**The Ink-On-Colour Rule.** Solid state colours never carry white text. Each has its own near-black ink tinted to its hue (`on-yellow`, `on-red`, `on-green`).

**The Neutral-Until-Proven Rule.** A verdict, chip or overlay tier widget stays on the neutral plate while the state is waiting or unknown. Colour arrives only with proof.

## Typography

**Display Font:** Barlow Condensed (with Barlow, Segoe UI, sans-serif), self-hosted at 500/600/700.
**Body Font:** Barlow (with Segoe UI, system-ui, sans-serif), self-hosted at 400/500/600.

**Character:** A narrow, industrial grotesque for every figure and heading, like stencilled plate lettering, paired with its wider sibling for readable running text. Both are SIL OFL and served from the app, so they render the same offline.

### Hierarchy
- **Display** (700, 60px, 0.92, uppercase; 44px at 900px and below): The verdict headline only ("UPTIER +1.0", "IN HANGAR"). Sized for a 1080p second monitor beside the game: one glance, not a billboard.
- **Headline** (700, 30px, 1, tabular): Figures in the verdict's data block (your BR, match top, vehicles seen); the vehicle-name cell drops to 24px/1.05 and wraps.
- **Figure** (600, 30px, 1, tabular; 44px in the large variant; 18px in table cells): Every live number. Units sit after it in a 14px small set in Stencil Grey.
- **Title** (600, 19px, 1.1, 0.05em, uppercase, Barlow Condensed): Plate headings ("Players", "Kill feed"), with an optional count beside it in Stencil Grey.
- **Tab** (600, 17px, 1, 0.06em, uppercase, Barlow Condensed): Header tabs; 14px in the segmented filter; 15px for the header status text.
- **Proof** (500, 16px, 1.4, max 70ch): The one sentence under the verdict that says what proved it.
- **Body** (400, 15px, 1.45): Running text, notices, feed items (14px), hints (13px).
- **Label** (600, 11.5px, 0.12em, uppercase, Barlow): Data labels and table column heads only, in Stencil Grey.

### Named Rules
**The Every-Number-Is-Condensed Rule.** Any figure, BR, gap, count, time or K/D is set in Barlow Condensed with tabular numerals, so columns align and values do not jitter as they tick.

**The Caps-Are-For-Data Rule.** Small tracked capitals label a datum or a column. They are never used as decorative kickers above headings or sections.

## Layout

A single centred field (max 1680px; padding 24px 32px 48px) under a sticky 60px header. Plates are separated by 24px of ground and nothing else. Spacing runs on 8 / 12 / 16 / 24 / 32px; plate padding is 22px 24px, plate heads sit 16px above their content.

The Live view is a two-column grid: the left two thirds (`2fr`) stacks the verdict plate over the timing tower; the right third (`minmax(340px, 1fr)`) stacks This battle, Flight or Vehicle figures, Kill feed, Chat and devices. Figures sit in an auto-fill grid of 118px minimum cells. Stats use three equal columns (or two), match detail a 1:2 split, settings a 260px label column beside its field, capped at 980px.

Responsive rules, from the shipped breakpoints:
- **1100px and below:** Live and stats columns collapse to one.
- **900px and below:** the header wraps into a 48px brand + status row with the tabs on their own scrollable 48px row below a rule; pop-out links hide; the verdict drops to 44px and its data block becomes two columns with the vehicle cell spanning both; main padding becomes 16px; match detail stacks; the pinned-row offset grows to 97px.
- **760px and below:** settings labels stack above their fields.
- **700px and below:** the tower drops the Player and K/D columns, the wordmark hides (mark only), plates pad 18px 16px and table cells 10px 8px.

**The One-Reading Rule.** Each view has one dominant reading (on Live, the verdict) and everything else is subordinate in size; no second element competes with it at display size.

## Elevation & Depth

The system is flat. There is no `box-shadow` anywhere in the shipped UI. Depth is tonal: ground, plate, raised plate and control plate step lighter in that order, and 1px rules divide content inside a plate. The only "lift" is a 1px translate on button hover. The overlay floats over the game with translucent gunmetal (82–90% opaque) rather than shadow.

**The Flat-Plate Rule.** Plates are flat fields separated by space and 1px rules. No shadows, no nested boxes, no plate inside a plate.

## Shapes

Square by default. Plates, the verdict, chips, tower rows, alerts, team halves and notices have no radius at all. A barely-softened 2px corner (`control`) is reserved for interactive controls (buttons, segmented options, inputs) and for floating overlay and map widgets and gauge tiles. Status lights and feed markers are hard squares (9px and 7px), side ticks are 4px-wide bars. The verdict data block opens with a 2px rule in the current ink colour. Icons are 16px inline stroked SVG with square caps.

## Components

### Buttons
Tactile and few: one pair plus a danger variant.
- **Shape:** 2px corners, 36px tall, 0 16px padding (small: 30px, 0 12px, 13px text); 600 14px Barlow, 0.02em.
- **Primary:** Rescue Yellow with Yellow-Plate Ink; one per view.
- **Secondary:** Control Plate with Bone Ink.
- **Danger:** transparent with an Enemy Red label and a 55% red border; hover fills with 12% red.
- **Hover / Focus / Active:** hover lightens the fill and lifts 1px; active presses 1px down; all 120 ms on the system ease. Focus is a 2px yellow outline offset 2px. Disabled is 45% opacity with no lift.

### Chips
- **Style:** square, 4px 8px, 700 13px Barlow Condensed uppercase; neutral on Control Plate with Worn Ink.
- **State:** take the tier state colour exactly as the verdict does (yellow up, red full, green down, neutral waiting). Used in match history, gauges and the phone map.

### Cards / Containers
- **Corner Style:** square.
- **Background:** Plate; the verdict uses its state colour or Raised Plate while waiting.
- **Shadow Strategy:** none (see Elevation & Depth).
- **Border:** none; inner content divided by 1px rules.
- **Internal Padding:** 22px 24px (verdict 20px 26px 22px).

### Inputs / Fields
- **Style:** Gunmetal Ground fill, 1px Rule border, 2px corners, 38px tall, max 520px. Checkboxes are 20px with a yellow accent.
- **Focus:** the border turns Rescue Yellow; hover steps the border to Control Plate.

### Navigation
- **Tabs:** uppercase Barlow Condensed in Stencil Grey on the header plate. Hover turns the text Bone Ink and draws a 2px ink underline from the left (200 ms). The active tab is a solid yellow block, full header height, with Yellow-Plate Ink and no underline.
- **Status:** a 9px square (red disconnected, green connected, yellow pulsing in battle) beside uppercase status text, plus a red REC marker when recording.
- **Pop-out links:** Worn Ink with an external-link icon; a 1px yellow underline wipes in on hover.
- **Segmented filter (All / Your team / Enemy):** 30px options on a Ground track with 3px inset; the selected option is Control Plate with Bone Ink.

### The Verdict Plate (signature)
The plate's stencilled headline. Display verdict, then the proof sentence, then a 2px rule in the current ink and a four-cell data block (your vehicle, your BR with mode, match top, vehicles seen; "LINEUP" after the mode when your BR comes from your remembered lineup rather than what you spawned). The entire plate takes the tier state: neutral Raised Plate while waiting, in a test drive or with nothing to show, Rescue Yellow for an uptier, Enemy Red for a full uptier, Downtier Green for a downtier or likely top tier. In the hangar it keeps showing the battle that just ended (with "Last battle, ended N minutes ago") until the next one starts. It changes state in two hard 90 ms frames.

### The Timing Tower (signature)
Every vehicle the kill feed proves, ranked by BR, as a dense table: position, side tick, vehicle, player, BR, gap to your BR (+0.3, =, −0.7), K, D. Column heads are Labels over a 1px rule; cells are 7px 12px with 1px rules; figures are 18px.
- **Side ticks:** a 4px by 20px bar per row, blue friendly, red enemy, grey unknown.
- **Below you:** rows under your BR fade to Worn Ink.
- **Your row:** a solid Rescue Yellow bar with Yellow-Plate Ink, sticky to the viewport edge under the header (and to the bottom) so it never scrolls out of view. Anything above it proves an uptier.
- **New rows:** slide in 10px from the left over 360 ms, and their vehicle and figure cells flash yellow in two 90 ms frames.
- **Clickable rows** (match lists) take Raised Plate on hover in 120 ms; the selected row is Control Plate.

### Team Halves
Two hard halves above the tower, one per side, showing only the seen count (never an invented team size): "Your team" on Friendly Field with a 32px light-blue count, the count on the inside edge, and "Enemy" mirrored on Enemy Field. Players not yet placed get a quiet 13px line below.

### Map Panel (ThunderSpots)
A plate in the Live tab's right column, shown only when the map is recognised: the map name as a 24px Condensed uppercase headline with mode and your spawn beside it, then two figure cells (your best spot in Rescue Yellow, the enemy side's in Enemy Red, each with its "+N%" gain as the small unit), then a 12.5px `ink-3` credit line. The header link "ThunderSpots ↗" opens the site in the user's browser. On the tactical map the same two squares get a 2.5px dashed outline in the same colours with a solid label tab in the cell's bottom-left corner.

### Alerts
Full-width bars, 11px 14px, 600 15px Barlow. Neutral on Control Plate; warn on Rescue Yellow; critical on Enemy Red, blinking in two steps every 0.9 s.

### Feed
Kill feed and chat as a list of 14px rows divided by 1px rules, max 360px tall with its own scroll. Timestamps in tabular Condensed Stencil Grey; actor names blue or red by side. Your kills read in Bone Ink behind a 7px yellow square; kills on you read red behind a red square. Translated chat sits under the original in Bone Ink, marked by a small yellow "Translated" label.

### Notices, Toasts and Empty States
- **Notice:** a Plate bar with a 1px yellow border, text plus an action, above the view.
- **Toast:** bottom-right, Control Plate with a 1px yellow border, rising 8px in 220 ms.
- **Empty state:** plain Worn Ink text, max 60ch, leading with a short bold sentence in Bone Ink that names the state, then one sentence on what will fill it and how.
- **Loading:** a 120px skeleton sweeping Plate to Raised Plate.

### Overlay Variant
The transparent click-through overlay runs as its own window with its own inline styles; it reuses the palette and the type pair but not the dashboard stylesheet. Widgets stack in one column on the left or right edge, starting at 38% of the screen height by default: clear of the game's corners (minimap, chat, kill log, crew and damage panels), the top-centre score and the bottom-centre weapons. They are 2px-cornered on translucent gunmetal (`overlay-ground`; the tier widget and neutral alerts on `overlay-plate`) whose opacity the player sets (0.3–1), with labels lightened to `overlay-ink-3` and a 1px text shadow for legibility over the game. Nothing ever attaches to a vehicle in the 3D view.
- **Tier widget:** 24px Condensed verdict with a 12.5px "You · top · seen" line, taking the same state colours as the verdict plate in the same two-step change. While waiting for proof it reads "Top 9.3–10.3". 40 s after it last changed it shrinks to a 16px chip with no sub-line. Hidden in test drives and when your BR is unknown.
- **Alerts:** 700 16px uppercase Condensed bars, warn yellow, critical red with a two-step blink (disabled under reduced motion), plus a short beep on a new critical.
- **Flight and fuel:** a two-column label/figure grid at 18px (energy height, energy rate, turn; WEP only while it runs); WEP active in yellow, negative energy rate in red.
- **Enemy list (off by default):** the top 8 enemies by BR with a 3px red tick; those below your BR dim and their tick darkens.
- **Best spots:** under the tier widget for the first 90 s of a recognised ThunderSpots map: a label line ("FLANDERS · YOU: SOUTH") over two 20px Condensed squares, yours in Rescue Yellow, the enemy side's in Enemy Red.
- **Layout mode:** every widget gets a 2px dashed yellow outline and the screen a yellow instruction bar. A dragged widget leaves the column and keeps its own place; double-clicking puts it back.

### Motion
One ease for everything continuous (`cubic-bezier(0.16, 1, 0.3, 1)`): 120 ms for hover colour and lift, 200 ms for underline wipes, 220 ms for the toast, 360 ms for a row sliding in. Every change of state is stepped, never faded: the verdict, chips and the overlay tier widget change colour over 180 ms in `steps(2)` (two 90 ms frames); the new-row flash is the same two frames; the battle light pulses in two steps every 1.6 s, REC every 1.2 s, critical alerts every 0.9 s. Under `prefers-reduced-motion` all animations and transitions collapse to 1 ms and run once.

**The Two-Frame Rule.** A change of meaning (state, new evidence, alarm) snaps in two hard steps; only physical feedback (hover, press, reveal) eases.

## Do's and Don'ts

### Do:
- **Do** give each job colour only its job: yellow for you and attention, blue friendly, red enemy and critical, green downtier.
- **Do** set every number in Barlow Condensed with tabular numerals.
- **Do** keep plates square and flat, separated by 24px of ground and divided inside by 1px rules.
- **Do** reserve the 2px corner for controls and floating widgets.
- **Do** paint the verdict plate, chips and the overlay tier widget with the same tier state colours, and keep them neutral while waiting.
- **Do** keep your own row solid yellow and pinned in view.
- **Do** step state changes in two 90 ms frames (`180ms steps(2)`) and keep hovers at 120 ms on the system ease.
- **Do** write empty states as a bold sentence naming the state plus one sentence on what fills it.

### Don't:
- **Don't** use shadows, glows or nested boxes for depth.
- **Don't** put white text on a solid state colour; use its matching ink.
- **Don't** use tracked small caps as kickers or eyebrows above headings; they label data only.
- **Don't** fade a state change or crossfade a verdict.
- **Don't** invent a team size or colour a tier before the kill feed proves it.
- **Don't** use the job colours as decoration or as a brand accent.
