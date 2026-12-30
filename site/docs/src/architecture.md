# Architecture

The workspace has eight crates. Arrows show what uses what. `cybermind-server` is not in the picture,
because the app only talks to it over the network:

{{#include generated/figure-crates.md}}

| Crate | Job |
|---|---|
| `cybermind-core` | Document, undo, layout, import, export and the tools for assistants. No window, no network, no files |
| `cybermind-agent` | The conversation with Claude. Hands every tool call to the editor |
| `cybermind-mcp` | The [MCP server](mcp.md), and the connection to the open map |
| `cybermind-sync` | Merges the changes of several people to one document |
| `cybermind-live` | A [shared map](sharing.md) as the app has it open, and its connection to the server |
| `cybermind-server` | The [server](https://github.com/CyberdyneCorp/CyberMind/tree/main/crates/cybermind-server) for sharing, comments and co-editing. Nobody needs it to build or use the app |
| `cybermind-update` | Finds, checks and installs new versions, desktop only |
| `cybermind-app` | The interface, built with [GPUI](https://github.com/zed-industries/gpui) |

## From document to screen

1. A `Document` has sheets, and a `Sheet` has topics. [File format](file-format.md) describes them.
2. `Layout` gives every topic a place. It is computed again from the sheet and the theme.
3. `Scene` turns sheet and layout into one list of rectangles, paths, texts and images.
4. The canvas draws this list, and so do the SVG, PNG and PDF exports.

This is why exports look like the screen. Text is measured with the font inside the program, so the layout is the same on every
system.

A diagram uses the same model as a map: shapes are topics below a hidden root, groups are topics with children, and
connectors are relationships with a style. What is special about each kind is in `diagram/kind.rs`.

## Undo

`History` keeps snapshots of the sheets. Topics are shared between snapshots, so one step costs little more than what changed.
Every edit goes through it, also those of assistants. In a shared map, `Live` of `cybermind-live` takes its place, and undo takes back
only one's own changes. `editor/book.rs` hides the difference from the rest of the editor.

## Where to find things in `cybermind-core`

| Path in `src/` | What |
|---|---|
| `model.rs` | Documents, sheets, topics and the operations on them |
| `history.rs` | Undo and redo |
| `layout.rs`, `layout/` | Structures of maps |
| `diagram/` | Kinds of diagrams, their layout, routes and rows |
| `scene.rs` | The list of shapes to draw |
| `import/`, `export/` | File formats |
| `mermaid/` | Reading and writing Mermaid diagrams |
| `xmind/` | XMind files. Fields that CyberMind does not know are carried along as `Original` |
| `note/`, `math.rs` | Markdown notes and LaTeX formulas |
| `tools.rs` | What assistants can do, for the built-in one and for MCP |

## Where to find things in `cybermind-app`

| Path in `src/` | What |
|---|---|
| `commands.rs` | One table of commands. Shortcuts, menus, the palette and the shortcut list come from it |
| `editor/` | State, canvas and panels |
| `platform/` | The only code that differs between desktop and web |
| `text_input.rs` | The text field |

## Common changes

- **A command**: add it to `Command` and `COMMANDS` in `commands.rs`, then handle it in the editor.
- **An export format**: extend `export::Format`. The compiler then shows every place that needs a decision.
- **A theme or template**: add it to the table in `theme.rs` or `templates.rs`.
- **A tool for assistants**: add it in `tools.rs`. The app and the MCP server both offer it.

After any of these, [update the lists in this book](contributing.md#documentation).
