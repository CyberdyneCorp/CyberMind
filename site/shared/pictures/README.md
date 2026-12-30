# Pictures from the app

Every SVG here is an export of CyberMind, drawn by `make.py` with the programs in
`crates/cybermind-core/examples`. The maps they come from are in `sources/` and open in the app.
Do not edit the SVG files by hand: change a source or `make.py` and run it again.

- `maps/`: one sample map per structure, each with what it is good at.
- `diagrams/`: one of every kind of diagram sheet.
- `forms/`: the same map, "Restore the lighthouse", in all eleven structures and as a flowchart.
- `themes/`: the lighthouse map in the ten built-in themes. A theme has its own background, so there is one file each.
- `forms.json`: the lighthouse map as numbers, for scripts that move topics from one form to the next.
  - `topics`: outline in reading order: `title`, `parent` (index or null), `depth`, `branch` (index of the main branch or null).
  - `forms[name].view`: `[x, y, width, height]` of the picture.
  - `forms[name].boxes`: `[x, y, width, height]` of each topic, in the order of `topics`.
  - `forms[name].lines`: connectors in their own order (`d` as in SVG, `width`, `color`). In `mind-map`, `logic-right`,
    `logic-left`, `org-down`, `org-up`, `tree` and `timeline` line `i` leads to topic `i + 1`.
    Tables have no lines; `brace`, `fishbone` and `flowchart` have their own number or order.

`-light` and `-dark` are the same content in a light and a dark theme of the app. Each file has the glyphs it
needs inside (IBM Plex Sans, SIL Open Font License, see `../fonts/`), so it looks right in an `<img>`.

## Screenshots of the editor

`app/` shows the web app in a window of 1440 x 844, taken at twice that size. They are from a build made shortly
before database, state and class diagrams arrived, so none of those is here. Take them again with a current build
when the interface changes.

| Picture | Size | Bytes | What it shows |
|---|---|---|---|
| `app/structures-light.webp` | 2880 x 1688 | 112318 | Lighthouse map with the Map tab: the eleven structures and the ten themes |
| `app/structures-dark.webp` | 2880 x 1688 | 112180 | Lighthouse map with the Map tab: the eleven structures and the ten themes |
| `app/editor-light.webp` | 2880 x 1688 | 95854 | Coral reef map with the Style tab |
| `app/editor-dark.webp` | 2880 x 1688 | 96386 | Coral reef map with the Style tab |
| `app/flowchart-light.webp` | 2880 x 1688 | 65326 | Library flowchart in the editor |
| `app/flowchart-dark.webp` | 2880 x 1688 | 64236 | Library flowchart in the editor |
| `app/timeline-light.webp` | 2880 x 1688 | 74590 | Tasks of the community radio as a timeline (F10) |
| `app/timeline-dark.webp` | 2880 x 1688 | 76334 | Tasks of the community radio as a timeline (F10) |
| `app/commands-light.webp` | 2880 x 1688 | 96706 | Command palette over the lighthouse map |
| `app/commands-dark.webp` | 2880 x 1688 | 98668 | Command palette over the lighthouse map |

`app/co-editing.mp4` shows two people in one map: two browsers of 1020 x 640 at twice that size, each signed in as somebody else
at the development server of `cybermind-server`. A script clicks and types; the captions and the red dot for the pointer were added,
and waiting times are shortened. `app/co-editing.webp` is one picture of it, and `app/co-editing-moving.webp` the same film as a
moving picture for the README, because GitHub shows no videos from the repository.

`editor-*.webp` are from a newer build: one file, "Field notes", with three sheets, in a window of
1440 x 900, taken at twice that size (2880 x 1800). They show the sheet tabs and the Style tab.

| Picture | What it shows |
|---|---|
| `editor-mind-map-light.webp`, `editor-mind-map-dark.webp` | Coral reef map |
| `editor-flowchart-light.webp`, `editor-flowchart-dark.webp` | Flowchart of a returned library book |
| `editor-database-light.webp`, `editor-database-dark.webp` | Database diagram of a seed library with four entities |

## Exports

<!-- table -->
| Picture | Size | Bytes | What it shows |
|---|---|---|---|
| `maps/reef-light.svg` | 1569 x 367 | 47571 | Mind map of a coral reef survey with stickers, tasks, a frame, a summary, a formula and a relationship |
| `maps/reef-dark.svg` | 1569 x 367 | 47571 | Mind map of a coral reef survey with stickers, tasks, a frame, a summary, a formula and a relationship |
| `maps/sourdough-light.svg` | 798 x 467 | 17358 | Logic chart of a sourdough loaf, from starter to bake |
| `maps/sourdough-dark.svg` | 777 x 467 | 17247 | Logic chart of a sourdough loaf, from starter to bake |
| `maps/telescope-light.svg` | 732 x 464 | 13711 | Brace map of the parts of a Newtonian telescope |
| `maps/telescope-dark.svg` | 677 x 408 | 13259 | Brace map of the parts of a Newtonian telescope |
| `maps/station-light.svg` | 1080 x 318 | 13488 | Org chart of a polar research station |
| `maps/station-dark.svg` | 984 x 318 | 13436 | Org chart of a polar research station |
| `maps/garden-light.svg` | 1309 x 343 | 15311 | Timeline of a year in the vegetable garden |
| `maps/garden-dark.svg` | 1272 x 316 | 15603 | Timeline of a year in the vegetable garden |
| `maps/ferry-light.svg` | 1141 x 392 | 16690 | Fishbone diagram of why the 8:15 ferry leaves late |
| `maps/ferry-dark.svg` | 1154 x 392 | 17106 | Fishbone diagram of why the 8:15 ferry leaves late |
| `maps/radio-light.svg` | 402 x 876 | 22273 | Tree chart for starting a community radio, with tasks, dates, progress and labels |
| `maps/radio-dark.svg` | 402 x 876 | 22273 | Tree chart for starting a community radio, with tasks, dates, progress and labels |
| `maps/bridges-light.svg` | 862 x 487 | 21140 | Matrix that compares four kinds of bridge |
| `maps/bridges-dark.svg` | 814 x 487 | 21071 | Matrix that compares four kinds of bridge |
| `maps/waves-light.svg` | 554 x 304 | 49692 | Logic chart of wave formulas written in LaTeX |
| `maps/waves-dark.svg` | 554 x 304 | 49692 | Logic chart of wave formulas written in LaTeX |
| `diagrams/library-flowchart-light.svg` | 572 x 660 | 11733 | Flowchart of what happens to a returned library book |
| `diagrams/library-flowchart-dark.svg` | 572 x 660 | 11733 | Flowchart of what happens to a returned library book |
| `diagrams/repair-swimlanes-light.svg` | 689 x 871 | 16198 | Swimlanes of a radio repair between visitor, front desk and workshop |
| `diagrams/repair-swimlanes-dark.svg` | 689 x 871 | 16198 | Swimlanes of a radio repair between visitor, front desk and workshop |
| `diagrams/water-concept-light.svg` | 263 x 789 | 11230 | Concept map of the water cycle |
| `diagrams/water-concept-dark.svg` | 263 x 789 | 11230 | Concept map of the water cycle |
| `diagrams/kettle-state-light.svg` | 350 x 778 | 15163 | State diagram of an electric kettle |
| `diagrams/kettle-state-dark.svg` | 350 x 778 | 15163 | State diagram of an electric kettle |
| `diagrams/seeds-database-light.svg` | 470 x 628 | 15633 | Database diagram of a seed library with four entities |
| `diagrams/seeds-database-dark.svg` | 470 x 628 | 15633 | Database diagram of a seed library with four entities |
| `diagrams/weather-class-light.svg` | 513 x 370 | 12186 | Class diagram of a weather station and its sensors |
| `diagrams/weather-class-dark.svg` | 513 x 370 | 12186 | Class diagram of a weather station and its sensors |
| `forms/mind-map-light.svg` | 1028 x 420 | 17659 | The lighthouse map as a mind map |
| `forms/mind-map-dark.svg` | 1028 x 420 | 17659 | The lighthouse map as a mind map |
| `forms/logic-right-light.svg` | 714 x 644 | 17642 | The lighthouse map as a logic chart to the right |
| `forms/logic-right-dark.svg` | 714 x 644 | 17642 | The lighthouse map as a logic chart to the right |
| `forms/logic-left-light.svg` | 714 x 644 | 17750 | The lighthouse map as a logic chart to the left |
| `forms/logic-left-dark.svg` | 714 x 644 | 17750 | The lighthouse map as a logic chart to the left |
| `forms/brace-light.svg` | 714 x 648 | 16856 | The lighthouse map as a brace map |
| `forms/brace-dark.svg` | 714 x 648 | 16856 | The lighthouse map as a brace map |
| `forms/org-down-light.svg` | 1620 x 318 | 17656 | The lighthouse map as an org chart downwards |
| `forms/org-down-dark.svg` | 1620 x 318 | 17656 | The lighthouse map as an org chart downwards |
| `forms/org-up-light.svg` | 1620 x 318 | 17732 | The lighthouse map as an org chart upwards |
| `forms/org-up-dark.svg` | 1620 x 318 | 17732 | The lighthouse map as an org chart upwards |
| `forms/tree-light.svg` | 384 x 1011 | 18264 | The lighthouse map as a tree chart |
| `forms/tree-dark.svg` | 384 x 1011 | 18264 | The lighthouse map as a tree chart |
| `forms/timeline-light.svg` | 1293 x 341 | 17841 | The lighthouse map as a timeline |
| `forms/timeline-dark.svg` | 1293 x 341 | 17841 | The lighthouse map as a timeline |
| `forms/fishbone-light.svg` | 1258 x 433 | 17805 | The lighthouse map as a fishbone |
| `forms/fishbone-dark.svg` | 1258 x 433 | 17805 | The lighthouse map as a fishbone |
| `forms/table-light.svg` | 384 x 797 | 18052 | The lighthouse map as a table |
| `forms/table-dark.svg` | 384 x 797 | 18052 | The lighthouse map as a table |
| `forms/matrix-light.svg` | 384 x 701 | 16573 | The lighthouse map as a matrix |
| `forms/matrix-dark.svg` | 384 x 701 | 16573 | The lighthouse map as a matrix |
| `forms/flowchart-light.svg` | 610 x 1046 | 15700 | The lighthouse map as a flowchart |
| `forms/flowchart-dark.svg` | 610 x 1046 | 15700 | The lighthouse map as a flowchart |
| `themes/aurora.svg` | 1028 x 420 | 17659 | The lighthouse map in the theme aurora |
| `themes/midnight.svg` | 1028 x 420 | 17659 | The lighthouse map in the theme midnight |
| `themes/neon.svg` | 1040 x 420 | 19275 | The lighthouse map in the theme neon |
| `themes/paper.svg` | 969 x 383 | 18743 | The lighthouse map in the theme paper |
| `themes/mono.svg` | 1000 x 420 | 19167 | The lighthouse map in the theme mono |
| `themes/ocean.svg` | 1088 x 420 | 17737 | The lighthouse map in the theme ocean |
| `themes/sunset.svg` | 1066 x 384 | 18492 | The lighthouse map in the theme sunset |
| `themes/forest.svg` | 1010 x 383 | 18374 | The lighthouse map in the theme forest |
| `themes/blueprint.svg` | 990 x 365 | 16617 | The lighthouse map in the theme blueprint |
| `themes/candy.svg` | 1093 x 420 | 17684 | The lighthouse map in the theme candy |
