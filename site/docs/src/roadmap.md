# Roadmap

This is the planned order. There are no dates, and plans can change.

| | Change | State |
|---|---|---|
| 1 | Flowcharts, swimlanes and concept maps, with Mermaid in both directions | Done |
| 2 | State, database and class diagrams | Done |
| 3 | Sequence diagrams | Done |
| 4 | The tasks of a map as a board | Done |
| 5 | A first version with packages for Mac, Windows and Linux | [Test version](install.md) published |
| 6 | An optional sign-in to keep files in the cloud | Planned |
| 7 | Sharing, comments and co-editing for connected users | Sharing and co-editing work with [a server of your own](sharing.md); comments, sign-in and a public server planned |
| 8 | Maps inside other sites | Planned |

Nothing marked as planned is in the app today.

## What is missing

| | What | State |
|---|---|---|
| Release | Version 0.1.0: signed [installers](install.md) that update themselves | A test version can be downloaded. The installer still needs a try on a real Windows computer, and signing a decision |
| Working together | Comments: marks on the map, threads, and what is new since the last visit | The server has them, the app does not show them yet |
| | Sign-in inside the app, and a public server | Planned after the sign-in for the cloud. Until then, [a token comes from elsewhere](sharing.md#connect-the-app-to-a-server) |
| Cloud | Open and save files there, with versions, also after changes without a connection | Planned |
| Other sites | Links that show a live map, and a block for CyberArche | Planned |
| Computers | Packages for Macs with Intel processors and for ARM on Windows and Linux | Not planned yet. [Building](building.md) from source may work |

CyberMind stays usable in full without an account or a server. That is a [requirement](https://github.com/CyberdyneCorp/CyberMind/blob/main/openspec/specs/local-first/spec.md),
not only an intention.

The proposals are in [`openspec/changes`](https://github.com/CyberdyneCorp/CyberMind/tree/main/openspec/changes).
[Contributing](contributing.md) says how to take part.

## Known limits

- Working on a map together needs [a server of your own](sharing.md), and comments are not in the app yet.
- In a shared map, people who can only view cannot collapse branches for themselves.
- In a narrow window, the panel at the side covers the map.
- On Linux, the app needs a graphics driver. [Troubleshooting](troubleshooting.md#the-desktop-app) has the details.
- A web page that needs a login or JavaScript cannot be read by the assistant.
- Emoji stickers are lost in `.xmind` files, and audio notes and task details of XMind 8 when opening one.
- Formulas do not work in labels or in the titles of lines and frames.
- Images are always above the title, and animated ones stand still.
- In the browser, PNG and PDF exports lack emoji and scripts outside the built-in font.
- Browsers do not allow dropping files on the map, and keep some shortcuts for themselves.
- Concurrent regions in state diagrams are not supported.
