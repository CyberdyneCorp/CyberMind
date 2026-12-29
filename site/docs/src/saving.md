# Saving and undo

## Autosave

CyberMind stores the open map 0.8 seconds after your last change and shows it again at the next start. This protects you
from a closed window or a crash. It is one place for one map: when you open another map, that one takes its place.
[Web and desktop](web-and-desktop.md#where-maps-are-kept) says where it is kept.

A dot beside the name at the top left means that there are changes which are not in a file yet.

## Files

| | Shortcut |
|---|---|
| Save | <kbd>Cmd/Ctrl</kbd>+<kbd>S</kbd> |
| Save under another name | <kbd>Cmd/Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd> |
| Open | <kbd>Cmd/Ctrl</kbd>+<kbd>O</kbd> |

CyberMind saves `.cybermind` files, which keep everything. If you opened another format, such as Markdown, saving makes a new
`.cybermind` file and leaves the original alone. To write the other format again, [export](formats.md) it.

On the desktop, a file is first written completely under a temporary name and then put in place of the old one, so a crash
cannot leave half a file. In a browser every save is a download.

## Undo

<kbd>Cmd/Ctrl</kbd>+<kbd>Z</kbd> takes back the last 500 steps, and <kbd>Cmd/Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd> brings
them back. Typing in one field counts as one step.

- If you open or start another map while the old one has unsaved changes, undo brings the old one back.
- Everything the [assistant](assistant.md) did for one question is one step.
- The steps are forgotten when you close the window or tab.
