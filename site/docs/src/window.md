# Finding your way

{{#include generated/figure-window.md}}

- **Top left**: name of the map, new, open, save, undo and redo.
- **Top middle**: what you can add to the selected topic, such as a subtopic, a relationship or an image.
- **Top right**: timeline, assistant, search, command palette, presenting, the panels, and Export.
- **Right**: the format panel with the tabs **Style**, **Markers**, **Notes** and **Map**. For a diagram the last one
  is called **Diagram**. <kbd>F8</kbd> hides and shows the panel.
- **Bottom**: the [sheets](sheets.md) of the file, how many to-dos are done, the number of topics, and the zoom.

Right-click a topic for a menu of what can be done with it.

## Move and zoom

| To | Do this |
|---|---|
| Pan | Scroll, or drag on empty space |
| Zoom | Pinch, or hold <kbd>Cmd/Ctrl</kbd> and scroll |
| See everything | <kbd>Cmd/Ctrl</kbd>+<kbd>9</kbd> |
| Go to actual size | <kbd>Cmd/Ctrl</kbd>+<kbd>0</kbd> |
| Return to the central topic | <kbd>Home</kbd> |

The zoom goes from 5% to 600%. The small overview map (<kbd>F9</kbd>) shows which part of the map you see.

## Search

<kbd>Cmd/Ctrl</kbd>+<kbd>F</kbd> finds topics on the open sheet. It looks in titles first, then in labels, then in
notes. Every word you type has to be there, in any order. The list shows at most twelve results, so type more
if yours is missing. <kbd>Enter</kbd> goes to the topic, and opens collapsed branches on the way.

## Command palette

<kbd>Cmd/Ctrl</kbd>+<kbd>K</kbd> finds every command that is possible now and shows its shortcut. Type a part of the
name and press <kbd>Enter</kbd>. The list has the twelve best matches.

{{#include generated/figure-commands.md}}

## Large maps

- **Collapse** a branch with <kbd>/</kbd>, or click the small circle where its subtopics begin. **Collapse All** and
  **Expand All** are in the command palette.
- **Focus on Branch** (<kbd>F6</kbd>) shows only the selected topic and what is below it. Press it again on the
  same topic to see the whole map. While a branch has the focus, exports contain only this branch.
- The **outline** (<kbd>F7</kbd>) shows the sheet as an indented list on the left.
- **Zen mode** (<kbd>Cmd/Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd>) hides everything except the map.
