## Decisions

- **The main window becomes the presenter view, and the audience gets the new window.** GPUI cannot move a window to another screen, but it can open one there. With one screen the new window is an ordinary one, which can be shared in a video call.
- **The window of the audience decides about the size of a slide.** The presenter sees the same camera at a smaller scale, so both show the same, and a point on one can be found on the other.
- **Both windows draw the same state.** The audience window has none of its own. It passes keys and clicks to the main window.
- **Drawings are stored in map coordinates of a slide**, with the area that the slide had. They follow zooming, and are not shown if the slide has been arranged anew, because they would mark the wrong place.

## Risks

- macOS does not draw covered windows. With one screen the window of the audience therefore opens in front and to the side, and the guide says to keep a part of it visible.
