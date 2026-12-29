## Context

The timeline already shows the dated topics of a sheet as a second view of the same data: `gantt.rs` in the core computes shapes, `editor/timeline.rs` draws them and turns drags into edits. The board follows the same pattern.

Topics have a to-do mark (none, open, ticked off), progress in eighths, a priority from 1 to 7, and labels, of which those that begin with `@` name people. Spaces around the sign and the name do not count.

## Goals / Non-Goals

**Goals:** see and change the state, people, priority and labels of tasks at a glance; nothing stored that the map does not have.

**Non-Goals:** boards without a map, own columns, limits per column, an order of cards that differs from the map, reading Mermaid `kanban` text.

## Decisions

### D1. What is a task, and in which state
A topic is on the board when it has a to-do mark or progress. Dates alone do not make a task, because milestones have them too. As in the timeline, closed branches are included and a focused branch limits the board.

| State | Topic |
|---|---|
| Done | ticked off, or progress is full |
| In progress | not done, and progress is above zero |
| To do | everything else |

### D2. What moving a card changes
One rule holds for all groupings: afterwards the card is in the column it was dropped on. Only what the columns stand for changes.

| Columns | Change |
|---|---|
| To do | the tick is taken off, and progress goes back to zero if there was any |
| In progress | the tick is taken off, and progress becomes one half unless it was between the ends already |
| Done | ticked off, progress full |
| Person, label | the name of the column the card came from is replaced where it stands; other names stay. Nothing is added twice |
| Priority | set to the number of the column |
| "Nobody", "No label", "No priority" | all people, all labels or the priority are removed |

The to-do mark is never added except by "Done", so a topic with progress only stays one. Dropping a card on its own column changes nothing.

### D3. Cards in several columns
With people and labels, a task has one card in each of its columns. All of them are framed when the topic is selected; the one that was clicked, or reached with the arrow keys, is the one that moves, and has the stronger frame. So does the last one of several selected topics. The number next to the name of a column counts its cards.

### D4. Order
- Progress: to do, in progress, done; always all three.
- Priority: 1 to 3, further ones up to the highest in use, then "No priority".
- People and labels: every name used anywhere on the sheet, by alphabet, then "Nobody" or "No label". Names without a task are there so that tasks can be given to them.
- A column that becomes empty by a move stays while the board is open, so the card can be moved back.
- Cards are in the reading order of the map. Dragging within a column therefore does nothing.

### D5. Diagram sheets
Shapes of a diagram can be to-dos and have progress, and the timeline shows them. The board does so too, instead of being the only view that treats sheets differently.

### D6. The editor
The board takes the place of the map like the timeline; opening one closes the other. Arrow keys choose cards, with <kbd>Alt</kbd> left and right move them. A double click, or editing the title, leads to the topic in the map and opens the branches it is in. A drag shows the title under the pointer and changes the topic once, when it ends.
*Rejected:* changing the topic during the drag, as the timeline does. Cards would jump between columns, and passing over a column would lose information such as the exact progress.

### D7. Exports
Three formats beside the timeline: board as PNG, board as PDF, and Mermaid `kanban`. They are grouped as on screen, and by progress when the board is not open or an assistant exports a file.

Tried with Mermaid 11:
- Columns and cards are `id["text"]`. Ids are joined from the column and the topic, because a card can be in several columns.
- Texts are Markdown there, so `*`, `_` and backslashes, which disappear before other signs, are written as codes. Quotes are codes, too.
- Formulas are written as LaTeX, as on the cards of the board itself. Mermaid could draw them, but text with a formula runs out of its card, and one that it cannot read breaks the whole board.
- `%%{` in any text begins a setting and disappears. This also happened in the exports that exist already and is corrected there, too.
- `@{ assigned: "Ana, Ben", priority: "High" }` holds people and priority. It is read as YAML, in which a backslash would begin an escape, but that is a code already.
- There are five priorities, `Very High` to `Very Low`; 5 to 7 all become `Very Low`.
- There is no due date. `ticket` is meant for issue numbers and turns into a link, so the date follows the title, as in Markdown exports.
- A task has a card for each of its names, and each card has all of them. Text over 16 MB is therefore refused; Mermaid itself takes 50,000 letters unless it is set up for more.

### D8. Large files
What a card shows is worked out once for each topic, not for each of its cards. The editor keeps the board until the sheet, the focused branch, the columns or the height of the window change.
*Rejected:* a highest number of columns. Tasks of the people beyond it would have to be hidden or shown under "Nobody", which would be wrong.

## Risks / Trade-offs

- Mermaid text loses exact progress, labels when grouped by something else, and priorities 6 and 7 → it is an export only.
- A sheet with very many labels has as many columns → cards and columns outside of the window are not drawn, and the size of pictures is limited already.
