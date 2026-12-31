## Why

Notes appear on the slide itself, so the audience reads them too, and there is no way to mark something on a slide.

## What Changes

- A presenter view in the desktop app: the audience gets a window with only the slide, on a second screen if there is one, and the window of the presenter shows the slide, what comes next, the notes and the time.
- A pen for drawing on slides while presenting. The drawings are not part of the map.
- The controls stay while the pointer is on them.

## Impact

- Spec `presenting`
- `editor/stage*.rs`, and `main.rs`, where the program now ends with its main window instead of its last one

## Non-goals

- A second window in the browser: GPUI can open only one there.
- Keeping drawings after the presentation.
