# Tasks, dates and markers

Any topic can be a task. Everything on this page is in the **Markers** tab on the right, except labels and people, which
are in the **Notes** tab.

{{#include generated/figure-markers.md}}

## To-dos

<kbd>Alt</kbd>+<kbd>T</kbd> gives the selected topics a box to tick, then ticks it, then removes it. A
click on the box ticks it or clears it. The bottom of the window shows how many to-dos of the sheet are done.

## Dates

Write the start and the due date as `2027-05-31`, or use the buttons to move by a day. On an empty field, the plus button
sets today. One of the two dates is enough. The topic shows them in short form.

## Labels and people

In the **Notes** tab, write labels separated by commas. A label that begins with `@`, such as `@Ana`, is a person. There
are no accounts behind these names; they are text.

## Priority, progress, flags and stickers

- **Priority** from 1 to 7, where 1 is the most important
- **Progress** in steps of a quarter
- five **flags**, and a **star**
- 24 emoji **stickers**. A topic can have several.

Click a marker again to remove it.

## The timeline

<kbd>F10</kbd> shows all topics with dates as bars. If a branch has the [focus](window.md#large-maps), only its topics
appear.

{{#include generated/figure-timeline.md}}

| To | Do this |
|---|---|
| Move a task | Drag its bar |
| Change the start or end | Drag an end of the bar |
| Select another task | <kbd>Up</kbd> or <kbd>Down</kbd> |
| Move the view by a week | <kbd>Left</kbd> or <kbd>Right</kbd> |
| Zoom | <kbd>Cmd/Ctrl</kbd>+<kbd>=</kbd> or <kbd>-</kbd> |
| Go to today | <kbd>Home</kbd> |
| Go to the topic | Double-click the bar |
| Leave | <kbd>Esc</kbd> or <kbd>F10</kbd> |

To give the timeline to others, export the map as **Task timeline (PDF)**.

## The task board

<kbd>F3</kbd> shows every topic of the sheet that is a to-do or has progress as a card. The cards are the topics: what you
change here is changed in the map.

{{#include generated/figure-board.md}}

| To | Do this |
|---|---|
| Choose what the columns stand for | **Progress**, **Person**, **Priority** or **Label** above the board |
| Move a card | Drag it, or press <kbd>Alt</kbd>+<kbd>Left</kbd> or <kbd>Alt</kbd>+<kbd>Right</kbd> |
| Choose another card | Arrow keys |
| Go to the topic | Double-click the card |
| Leave | <kbd>Esc</kbd> or <kbd>F3</kbd> |

A card in **Done** is ticked off. A task with several people or labels is in the column of each. If a branch has the
[focus](window.md#large-maps), only its tasks appear.

To give the board to others, export it as a picture, as PDF or as Mermaid text.

CyberMind does not send reminders, and tasks do not depend on each other.
