## Why

Presenting only steps through the branches of the map in the editor, with a page counter. People want to show a map in a meeting: large, on a dark stage, one point after the other, and without preparing slides.

## What Changes

- A **stage** in full screen instead of the editor view. Slides come from the map: one for every topic with subtopics, and the whole map at the end.
- Two ways to move: **slides** that zoom into a topic, and a **flight** over the map as it is drawn.
- Points come one by one, dimmed or hidden before their turn. The current one stands out.
- Looks: black, midnight, light, or the theme of the map. Arrangements of the topics, chosen to fit by default.
- Controls: overview of all slides, playing by itself, laser pointer, notes, black screen, clock, starting from the selected topic, clicking a topic to go to its slide. Remote controls for presentations work.

## Non-goals

- A second window for the presenter, drawing on slides, recording, own order of slides, following a presentation from another computer.

## Capabilities

### New Capabilities
- `presenting`: showing a sheet to an audience

### Modified Capabilities

None.

## Impact

- `cybermind-core`: slides and their arrangement, and which part of a scene belongs to which topic. `cybermind-app`: the stage
- Settings are stored with the session. No change to the file format. Works without an account or a server
