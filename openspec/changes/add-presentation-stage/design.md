## Decisions

- **Slides are derived, not stored.** They follow every change of the map, and the file format stays as it is.
- **A slide is a small sheet** with the same topic ids, so the existing layout and scene draw it. Structures, images, formulas and markers work without code of their own.
- **A scene says which items belong to which topic.** The stage uses this to fade, grow and highlight single topics. Exports ignore it.
- **Zooming into a topic** needs no extra picture: both slides contain the topic, so the cameras are chosen such that it covers the same place on the screen while one slide fades into the other. Slides without a common topic push each other aside.
- **By default the arrangement is the one with the largest text** for the shape of the window.

## Risks

- Notes are shown on the same screen as the slides. They are off at the start, and a presenter window stays a non-goal for now.
- Sequence diagrams are one slide, because their parts do not belong to single topics.
