---
name: WT Companion
description: A War Thunder telemetry companion in the look of cxmxrgo.com, black, square and monochrome, where the matchmaking verdict is the page's headline.
colors:
  bg: "#0a0a0a"
  fg: "#f5f5f5"
  muted: "#8c8c8c"
  hairline: "#222222"
  edge: "#3a3a3a"
  field: "#1a1a1a"
  ghost: "#131313"
  menu-text: "#b8b8b8"
  menu-line: "#262626"
  menu-twig: "#4a4a4a"
  yellow: "#f2c94c"
  red: "#ff5c5c"
  green: "#10b981"
  blue: "#4ea7fc"
typography:
  verdict:
    fontFamily: "Space Grotesk, system-ui, sans-serif"
    fontSize: "72px"
    fontWeight: 700
    lineHeight: 1
    letterSpacing: "-0.025em"
  headline:
    fontFamily: "Space Grotesk, system-ui, sans-serif"
    fontSize: "56px"
    fontWeight: 700
    lineHeight: 1
    letterSpacing: "-0.02em"
  figure:
    fontFamily: "Space Grotesk, system-ui, sans-serif"
    fontSize: "32px"
    fontWeight: 700
    lineHeight: "36px"
    letterSpacing: "-0.02em"
    fontFeature: "tnum"
  alert:
    fontFamily: "Space Grotesk, system-ui, sans-serif"
    fontSize: "20px"
    fontWeight: 700
    lineHeight: "24px"
  name:
    fontFamily: "Space Grotesk, system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 600
    lineHeight: "20px"
  menu:
    fontFamily: "Space Grotesk, system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: "20px"
  body:
    fontFamily: "Cascadia Mono, Consolas, monospace"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: "20px"
  label:
    fontFamily: "Cascadia Mono, Consolas, monospace"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: "18px"
    letterSpacing: "0.1em"
rounded:
  all: "0"
spacing:
  xs: "8px"
  sm: "12px"
  md: "16px"
  lg: "40px"
  section: "76px"
components:
  button:
    backgroundColor: "{colors.bg}"
    textColor: "{colors.fg}"
    typography: "{typography.label}"
    rounded: "{rounded.all}"
    height: "34px"
    padding: "0 12px"
  button-primary:
    backgroundColor: "{colors.fg}"
    textColor: "{colors.bg}"
    rounded: "{rounded.all}"
    height: "34px"
    padding: "0 12px"
  input:
    backgroundColor: "{colors.field}"
    textColor: "{colors.fg}"
    rounded: "{rounded.all}"
    height: "36px"
    padding: "0 12px"
  switch-on:
    backgroundColor: "{colors.fg}"
    textColor: "{colors.bg}"
    rounded: "{rounded.all}"
    width: "44px"
    height: "24px"
  alert-warn:
    backgroundColor: "{colors.yellow}"
    textColor: "{colors.bg}"
    typography: "{typography.alert}"
    padding: "12px 16px"
  alert-critical:
    backgroundColor: "{colors.red}"
    textColor: "{colors.bg}"
    typography: "{typography.alert}"
    padding: "12px 16px"
  own-row:
    backgroundColor: "{colors.fg}"
    textColor: "{colors.bg}"
    height: "40px"
  toast:
    backgroundColor: "{colors.fg}"
    textColor: "{colors.bg}"
    padding: "12px 16px"
---

# Design System: WT Companion

## Overview

**Creative North Star: "The Verdict Is the Headline"**

The app has the look of cxmxrgo.com: one flat black page, hairlines instead of panels, square corners, a big lowercase headline that ends in a square full stop, and everything else in mono. On Live the headline is what the matchmaker did, and its full stop carries the colour of the answer.

It is built for a second monitor read at arm's length and an overlay glanced at in the middle of a fight.

**Key Characteristics:**
- Pure black page. Nothing sits on a lighter panel; sections are divided by 1px hairlines and space.
- Everything is square: buttons, fields, switches, marks, the icon. No radius anywhere.
- Black and white first. The four colours only mark a state of the match.
- Where you are in the menu is lit by a dither, not by a colour.
- White fill means "yours" or "press this": your row, the main button, a switch that is on.

## Colors

- **Black** (`bg`): the page and every button. **White** (`fg`): headlines, names, figures, and inverted surfaces.
- **Muted** (`muted`): running text, labels, times, player names. It is the only grey for text on the page. The menu uses `menu-text`.
- **Hairline** (`hairline`): every divider. **Edge** (`edge`): the border of a thing you can press or type in. **Field** (`field`): the fill of an input. **Ghost** (`ghost`): the big number behind a section's caption and the selected row of a list.
- **Yellow**: an uptier, a warning, you on the map, unsaved changes.
- **Red**: a full uptier, the enemy, anything critical, your deaths, recording, destructive buttons.
- **Green**: a downtier or likely top tier, a battle that is running, squad markers.
- **Blue**: your team.

### Named Rules
**The Colour-Is-A-State Rule.** A colour says something about the match. Menus, buttons, focus, selection and the updater are black, white and grey.

**The Neutral-Until-Proven Rule.** While the verdict is waiting or unknown nothing is coloured. Colour arrives only with proof from the kill feed.

**The Graded-Alarm Rule.** The alarm is as big as what the matchmaker did. An uptier of +0.1 to +0.4 has a white headline with a hollow yellow full stop. From +0.5 the number and the full stop are yellow. A full uptier (+1.0) turns the whole headline red. A hedged verdict keeps its hedge everywhere ("Likely downtier" is never shortened to "Downtier").

## Typography

Both faces are self-hosted in `ui/public/fonts` (SIL OFL), so the app looks the same offline.

**Space Grotesk** is for what you read first: the verdict (72px, shrinking with its column), the page headline (56px), figures (32px for main ones, 22px beside the verdict, 18px for supporting ones), names of vehicles (600, 14px), alerts and the menu. Headlines are lowercase.

**Cascadia Mono** is for everything else, 13/20: running text, table cells, feeds, times. Labels, table heads and buttons are 12px capitals, tracked 0.1em.

**The Steady-Figures Rule.** Every number that ticks or sits in a column uses tabular figures.

**The 12px Floor.** No text goes below 12px, in the overlay and on canvases too.

## Layout

**Menu.** A framed column on the left, 10px from the edges, 266px with its margin. From top to bottom: the name; a box with what the game is doing (a 7px square, green only in a battle); "Battles" with Live, Matches, Stats, Progress and Test flights; "Windows" with the overlay, map and gauges that open on their own; the update card when there is one; Settings; the version and whether it is the latest. Thin lines run from a group's name to each of its parts. The arrows on top shrink it to its drawings (78px).

**Page.** Up to 1240px, 40px at the sides. A headline, a line of muted mono, then sections 76px apart. A section is a caption with its number ("01 — battles"), the same number as a 72px ghost behind it, and a hairline.

**Live.** The verdict, its proof, and three cells: your BR, top BR, seen. Under them one strip for right now: what is wrong with your tank, enemy aircraft that are up, who killed you last, or a muted line that says nothing is. When a battle ends the headline becomes its result ("5 kills, 2 deaths.") and the matchmaking verdict moves to the third cell. Then you on the left (this battle, map, flight or vehicle) and the match on the right (players, kill feed, chat). The width of the page, not of the window, decides (container queries): under 880px the match goes below and the map sits beside your figures; under 620px it is one column. On a monitor that stands upright (narrower than 4:5) every section has a row of its own at any width, so the map gets the full width.

**Under 900px** the menu is one sticky row: the game's state, then the pages, which scroll sideways. The update card moves to the top of the page.

**The One-Reading Rule.** Each page has one dominant reading. On Live it is the verdict, and nothing else comes near its size.

## Elevation & Depth

None. No shadow, no blur, no lighter surface. What floats (toast, tooltip) is inverted: white with black text. The save bar in Settings is black with a line on top.

## Shapes

Square, always. State marks are 7 or 8px squares, filled for a fact and hollow for unknown or partial. The only curves are in the line drawings, the dials and the map's own markers.

**Icons** are drawn on a 16 by 16 grid with a 1.2px line, no fill, in the colour of their text. The app's icon is a white "w" with flat ends and a square full stop on a black square tile.

**The dither** (`dither.png`, six greys, one dot is two pixels, never smoothed) lights the open item of the menu and the update card, from the bottom right. Text on it has a 1px black rim. It is used nowhere else.

## Components

- **Button:** 34px, black with an `edge` border, 12px mono capitals; white on hover, 0.97 when pressed. The main one is white. Danger is red text, a red fill on hover.
- **Switch:** 44 by 24, square, a 16px square knob; white when on.
- **Cells:** figures between two hairlines with a line between each: label on top, figure below, unit in small mono.
- **Players:** a table grouped the way the verdict reasons: above your BR, your BR, below your BR, not counted. Side mark (blue, red, hollow for unknown), vehicle, player, BR, gap, kills, deaths. Your row is inverted and stays in view at the top or bottom edge. A new row fades in over a white line that cools down to a hairline.
- **Counts per side** are labelled "seen": the API doesn't give team sizes, so the app never states one.
- **Alert:** under the verdict, solid yellow or red with black text, critical ones blinking in two steps. It has to be caught out of the corner of an eye. It ends with what to do when there is something to do.
- **Update card:** at the foot of the menu, only outside battles. It says which version, what happens next and whether you have to do anything ("It goes in by itself when you close the game"), with one button to do it now. Downloading and installing show a running light made of dots (`dots.png`), which is also the loading state of a page.
- **Notice:** a white 1px border.
- **Toast:** inverted, bottom right.
- **Empty state:** a short white sentence that names the state, then a muted one on what fills it.
- **Notes:** the debrief, one short sentence per line with a small square: green for better than usual, red for worse, hollow for neither. Five at most.
- **Battle page:** a page of its own with All battles, Older and Newer on top. Figures and notes, then the replay with the kill feed beside it, then the chart. The three share one clock: a line in the feed or a point in the chart moves the replay.
- **Replay:** the map with your track, play, a square knob on a hairline, the time, and lowercase words for the map and the speed. It opens at the end, with the whole battle on the map, whose name sits in the bottom left corner. A kill is drawn over a death.
- **Form:** one column per battle, kills up in yellow and deaths down in red, newest on the right. A click opens the battle.
- **Records:** a list in columns with a hairline under each: label, vehicle, day, and the figure on the right. Each one opens its battle.
- **Nations (Stats):** the first section. A row of ten square tiles in the game's order, each with the game's flag, name and battles; the open one is lit with the dither, like the open item of the menu, and a nation you haven't played is dimmed. The flags and the vehicles are the only pictures in colour. Under it K/D, battles and wins, then each lineup: the same figures with its BR over a bar of slots, framed with a hairline as in the game (name and BR on top, picture, K/D). A vehicle you never spawned is dimmed. Without pictures the words stay in the same places.
- **Your lineup:** one wrapping row under the verdict's figures, only in a battle, highest BR first. A filled square and white words count towards your BR; an empty square, muted and struck through, doesn't. A click changes it. Guided weapons are an item of their own.
- **Won / Lost:** two small framed buttons, in the list and in the battle, white when marked. A second click takes the mark off. When the game's replay said it, the battle page adds "From the game's replay" in muted text after them, or "From the game's server"; while the server is still to be asked, "Waiting for the game's server".
- **Filters in Matches:** two groups of words in the section head, by vehicle type and by result, then the search. The one that is on is white and underlined.
- **Progress** opens with its conclusion as a sentence, then the evidence.
- **Long tables** show the first rows and a Show all button with the count.
- **On a phone** the battle list keeps time, vehicles, kills and deaths, and the verdict as its square.
- **Settings:** rows with a hairline between: name and hint on the left, control on the right. Optional extras and troubleshooting fold away with a reason. Errors show in red under their field.

### Map and best squares
The picture is the game's own, fitted to the battle grid. Yours are the yellow squares, the enemy's the red ones, plain white until your side is known. The top three per side get a dashed outline and a small square tab. On Live the name of the map is above the picture and the list of squares below it, then WarDevOps' in-game pictures of positions, then your own past on the map: small yellow squares where you scored and red crosses where you died, dimmed under everything live, with a button to hide them; then a button to the map's guide on their site. The pictures are shown whole and in their own colours, two or more in a row, each captioned with its number (P1), square and tank type; the same number sits on the map as a small black tab with a light edge, inverted while you point at the picture. A click enlarges it.

The fastest route is a solid yellow line with a dark edge, from you to a yellow square on the place you picked; the dashed yellow line is the straight range, in a plane. Its label is yellow with dark text: how far and how long, and under it the straight range when the way is not straight. It goes beside, above or below the square, wherever it hides least of the line. Under the Live map one muted line says what a click does, or that the route is a suggestion, with a button to clear it.

### Overlay
A click-through window over the game with the same tokens: square black plates with a thin edge, stacked on the left (or right) from 6% of the screen height in tanks and ships and from 60% while flying. The first clears the active order and the chat, the second the flight instruments and the order. In an anti-air vehicle the column moves right, beside the game's radar. A dragged widget leaves the column.

- The verdict plate is solid black with its edge in the state colour. 40 seconds after its last change it shrinks to one line. The other plates are nearly so: the opacity the player sets (0.6 to 1) counts from halfway to solid.
- Order: alerts, tank, verdict, best squares, flight, fuel, chat. The enemy list, the only long one, stands beside the verdict and reaches at most 14% of the screen height down (a tenth while flying), with the strongest enemies that fit (3 to 8): under the column it ran into the game's own panels.
- A plate is only there while it says something: the tank's while something is wrong, the turn time while turning, the climb speed while climbing at full power.
- Labels are lighter than on the page, because `muted` is too faint over a game.

**The No-ESP Rule.** The overlay shows only what the game's own API says about you and the kill feed. Nothing is ever attached to a vehicle in the 3D view.

### Phone map and gauges
- **Map:** opens fitted to the battle grid, with a zoom button for every gesture. The hint at the foot says what a tap does right now. Grid labels carry a dark edge so they read over terrain.
- **Gauges:** cells with hairlines between them, one dial each, in the number of columns that makes the dials biggest on that screen. A scale that is too short for the aircraft grows once to the next size. Limits are thin yellow and red marks outside the track; the value takes the colour of the limit it passes, and the cell turns red only while it is still getting worse.

### Motion
Hover and press take 150ms. A page's headline rises 8px once, when you open it; the update card comes up from the foot of the menu; recording blinks in two steps. A verdict changes at once. Under `prefers-reduced-motion` everything collapses to 1ms.

## Do's and Don'ts

### Do:
- **Do** keep everything neutral until the kill feed proves it, and keep the hedge in hedged verdicts.
- **Do** pair every state colour with words or a different shape.
- **Do** divide with space and hairlines.
- **Do** say what the app will do by itself, before offering a button.
- **Do** write empty states that name the state and say what fills it.

### Don't:
- **Don't** round a corner, cast a shadow, or put content on a grey panel.
- **Don't** use a colour for a menu, a button or decoration, or white text on yellow or red.
- **Don't** put the dither behind anything but the open menu item and the update card.
- **Don't** state a team size, or any claim the feed doesn't prove.
- **Don't** set any text below 12px.
- **Don't** draw anything on enemies in the game view.
