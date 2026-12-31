# Sheets and presenting

## Sheets

One file can hold several sheets, each with a map or a diagram. Their tabs are at the bottom left.

| To | Do this |
|---|---|
| Add a sheet | Click **+** and choose a kind |
| Switch | Click a tab, or press <kbd>Cmd/Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Left</kbd> or <kbd>Right</kbd> |
| Rename | Double-click the tab of the open sheet |
| Duplicate or delete | Choose it in the command palette (<kbd>Cmd/Ctrl</kbd>+<kbd>K</kbd>) |

A file has at least one sheet. Undo also brings back a deleted sheet.

Each sheet has its own theme. Topics and shapes can [link to other sheets](notes.md#links), so a small map can be the
table of contents for the rest.

Only CyberMind and XMind files contain all sheets. Every other export writes the open one.

## Presenting

Press <kbd>F5</kbd>. CyberMind fills the screen and makes the slides from your map: one for every topic that has
subtopics, also in closed branches, and the whole map at the end. There is nothing to prepare, and the map does not
change. To begin in the middle, select a topic and press <kbd>Shift</kbd>+<kbd>F5</kbd>.

Each step lights up the next subtopic. After the last one, the view zooms into the next topic. Click a topic that has
subtopics of its own to go straight to its slide.

| To | Press |
|---|---|
| Go on | <kbd>Right</kbd>, <kbd>Down</kbd>, <kbd>Space</kbd>, <kbd>Enter</kbd> or <kbd>Page Down</kbd>, or click |
| Go back | <kbd>Left</kbd>, <kbd>Up</kbd>, <kbd>Backspace</kbd> or <kbd>Page Up</kbd>, or right-click |
| Go to the next or previous slide | <kbd>Alt</kbd>+<kbd>Right</kbd>, <kbd>Alt</kbd>+<kbd>Left</kbd> |
| Go to the first or last slide | <kbd>Home</kbd>, <kbd>End</kbd> |
| See all slides and pick one | <kbd>O</kbd> |
| Play by itself, or pause | <kbd>P</kbd> |
| Use the laser pointer | <kbd>L</kbd> |
| Show the notes of the topic | <kbd>N</kbd> |
| Draw on the slide | <kbd>D</kbd>, then drag |
| Take back the last line, or erase all lines | <kbd>Ctrl</kbd>+<kbd>Z</kbd> or <kbd>Cmd</kbd>+<kbd>Z</kbd>, <kbd>E</kbd> |
| Open or close the presenter view | <kbd>V</kbd> |
| Turn the screen black | <kbd>B</kbd> or <kbd>.</kbd> |
| Change the settings | <kbd>,</kbd> |
| Leave or enter full screen | <kbd>F</kbd> |
| Look closer | Pinch, or scroll with <kbd>Ctrl</kbd> or <kbd>Cmd</kbd>; the next step returns to the slide |
| End | <kbd>Esc</kbd> or <kbd>F5</kbd> |

On a Mac, <kbd>Alt</kbd> is <kbd>Option</kbd>. In a browser, the first <kbd>Esc</kbd> only leaves full screen. Remote
controls that send these keys work too. Move the pointer to see the same controls, the number of the slide and the time
since the start; they disappear after three seconds.

What you draw stays on its slide until you end the presentation. It does not become part of the map.

### The presenter view

Notes that you open with <kbd>N</kbd> are on the slide, so your audience sees them as well. In the desktop app, press
<kbd>V</kbd> to keep them to yourself. The slides move to a window of their own, and CyberMind shows you the slide, what
comes next, your notes and the time. Draw, point and click on your picture of the slide, and the audience sees it on
theirs. CyberMind remembers the choice for the next time.

- **With a second screen**, such as a projector, the slides fill that screen.
- **With one screen**, the slides open in an ordinary window, which you can share in a video call. Do not cover it
  completely: macOS stops drawing windows that nobody can see.

Closing the window with the slides ends the presentation. In the browser there is no presenter view, because the app has
only one window there.

### Settings

The settings are kept for the next time:

- **Movement**: slides, or a flight over the map as it is.
- **Look**: black, midnight, light, or the theme of the map.
- **What comes later**: dimmed, hidden, or everything at once.
- **Arrangement**: the one with the largest text, the one of the map, or always the same.
- The time between steps when it plays by itself, and whether it starts in full screen.

A diagram is shown as a whole, and each step moves to the next shape. A sequence diagram has no steps. For slides that
you can edit, [export PowerPoint](formats.md#powerpoint).
