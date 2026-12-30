# CyberMind

CyberMind is an editor for mind maps and diagrams. It runs in the browser and as a program on Mac, Windows and
Linux, from the same source code. It is free and open source under the MIT License.

{{#include generated/figure-window.md}}

It works without an account and without a server. Maps stay on your computer: in the browser's own storage, and in
the files you save. Only two parts send anything: the [assistant](assistant.md), after you give it your own key and
ask it something, and [sharing](sharing.md), for the maps you share.

## Try it

[Open the app](../app/) in a browser. There is nothing to install. Then follow [Your first map](first-map.md),
which takes about five minutes.

There are no ready-made installers yet. To use CyberMind as a desktop program,
[build it from the source code](building.md). [Installing](install.md) says what the installers will be like.

## What it does

- **Maps** in [eleven structures](structures.md), from mind map to fishbone and matrix, with notes, images,
  [equations](images.md#equations), [to-dos, dates and a task board](tasks.md).
- **[Diagrams](diagrams.md)** beside the maps: flowcharts, swimlanes, concept maps, state, database, class and
  sequence diagrams. They read and write [Mermaid](mermaid.md) text.
- **[Files](formats.md)**: opens XMind, Markdown, Mermaid, OPML, FreeMind and plain text, and exports 21 formats.
- **[Working together](sharing.md)**: several people edit one map at the same time, also with a connection that comes and goes. For
  now this needs a server of your own.
- **[Assistants](assistant.md)**: one inside the app, and an [MCP server](mcp.md) for others.

## What it does not do

- There is no public server for [working together](sharing.md), and no commenting. The [roadmap](roadmap.md) says what is
  planned.
- There is no cloud storage. Put your files in any synchronised folder if you want them on several computers.
- There is no app for phones. The web app is made for a keyboard and a mouse or trackpad.

## How to read this book

The first parts are for people who draw maps. The [last part](building.md) is for people who build or change
CyberMind. Press <kbd>S</kbd> to search, and use the printer button at the top for everything on one page.

Shortcuts are written as <kbd>Cmd/Ctrl</kbd>+<kbd>S</kbd>: <kbd>Cmd</kbd> on a Mac, <kbd>Ctrl</kbd> on Windows and
Linux. This is also so in the browser. <kbd>Alt</kbd> is the <kbd>Option</kbd> key on a Mac.
