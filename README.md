# CyberMind

A mind map and diagram editor written in Rust with [GPUI](https://github.com/zed-industries/gpui).
The same code runs as a native desktop app and in the browser through WebAssembly.

## Features

- **Eleven structures**: mind map, logic chart (right and left), brace map, org chart (down and up),
  tree chart, timeline, fishbone, table and matrix. Any branch can have its own structure.
- **Topics**: images, LaTeX equations, notes, links, labels, to-dos, priority, progress, flags, star and emoji stickers;
  shape, colours and text style per topic; callouts; attached files; links to other topics.
- **Notes** with headings, lists, bold, code, links and equations, written as Markdown.
- **Tasks**: start and due dates, people (labels that begin with `@`), and a timeline
  (<kbd>F10</kbd>) where you drag bars to plan.
- **Task board** (<kbd>F3</kbd>): to-dos as cards in columns by progress, person, priority or label.
  Moving a card changes the topic; see below.
- **Themes**: ten built in, and your own for all maps.
- **Assistant**: Claude expands, summarises and reorganises maps, or makes one from a PDF or web
  page; see below.
- **Connections**: relationships, boundaries, summaries and floating topics.
- **Editing**: keyboard-first outlining, drag and drop with drop markers, rubber-band selection,
  copy and paste of topics and styles, unlimited undo.
- **Finding your way**: search, command palette, outline, overview map, branch focus, zen mode.
- **Presenting**: steps through the map branch by branch.
- **Flowcharts, swimlanes, concept maps, state, database and class diagrams** as sheets beside the maps;
  see below.
- **Sheets**: several maps and diagrams in one file, links between them, and fourteen templates.
- **XMind files**: whatever CyberMind cannot show (audio notes, numbering, colours in notes…) is
  listed when a file opens, kept in the map, and written back when it is exported to XMind.
- **Autosave**: the open map is restored after closing the window or tab.

| | Formats |
|---|---|
| Open | CyberMind, XMind (current and legacy), Markdown, Mermaid (mindmap, flowchart, state, ER, class), OPML, FreeMind/Freeplane, plain text |
| Export | CyberMind, XMind, Markdown, Mermaid (mindmap, flowchart, state, ER, class), PlantUML, Graphviz, SVG, PNG, PDF, Word, PowerPoint, timeline (PDF), task board (PNG, PDF, Mermaid kanban), HTML, OPML, FreeMind, CSV, plain text |

Indented text and Markdown lists can also be pasted straight into a map.

Add images with the toolbar, by pasting, or by dropping files on the desktop app (PNG, JPEG, GIF,
WebP, SVG, BMP, TIFF). Large ones are scaled down to 2048 pixels. CyberMind, XMind, SVG, PNG, PDF and
HTML exports contain them.

Write LaTeX in any topic title: `$E=mc^2$` within text, `$$\frac{a}{b}$$` for a large formula.
<kbd>Cmd/Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>E</kbd> starts one. Chemistry works too (`$\ce{2H2 + O2 -> 2H2O}$`).
Write `\$` where a dollar sign must stay one. SVG, PNG, PDF and HTML exports draw formulas; Markdown and
Mermaid flowcharts contain the LaTeX; the other text formats show it as typed.

Press <kbd>F1</kbd> in the app for all shortcuts, <kbd>Cmd/Ctrl</kbd>+<kbd>K</kbd> for the command palette.

## Diagrams

The + next to the sheet tabs adds a mind map or a diagram: flowchart, concept map, state, database or
class diagram. "Turn Into Flowchart" makes a flowchart from a branch, and "Turn Map Into Concept Map"
uses the whole map.

- <kbd>Tab</kbd> adds the next shape with its connector, <kbd>Enter</kbd> another one after the same
  shape. Double-click empty space for a separate shape, or a connector to label it.
- Drag from a dot around a shape to connect it. Dropping on empty space adds a shape there.
- Shapes arrange themselves until you drag them. "Tidy Up" (<kbd>Alt</kbd>+<kbd>U</kbd>) arranges all
  of them again.
- Drag shapes into groups and lanes to move them there. The Style tab has the shapes, and the lines and
  ends of connectors.
- State diagrams: drop a state on another to put it inside. Start and end points, choices, forks and
  notes are in the Style tab.
- Database and class diagrams: <kbd>Alt</kbd>+<kbd>R</kbd> adds an attribute or member. Rows are typed as
  in Mermaid, such as `int id PK "comment"` or `+pay(amount) bool`; <kbd>Enter</kbd> ends a row, and once
  more begins the next. Click a selected shape to select one of its rows. The inspector has keys,
  access, cardinalities, kinds of relations and the numbers at their ends.
- Paste or open Mermaid text (`flowchart`, `stateDiagram-v2`, `erDiagram`, `classDiagram`), and copy a
  diagram or a selection as Mermaid. Lines that are not supported, such as `click`, are listed.
- Mermaid text has no notes from the Notes tab, pictures or places set by hand. Several start points at
  the same level become one there, a note in a diagram belongs to at most one state or class, and
  concurrent regions of a state are not supported.
- Diagrams export as pictures, PDF, web page, Word, PowerPoint, Mermaid and Markdown. In XMind files
  they are pictures, because XMind has no such diagrams.

## Task board

<kbd>F3</kbd> or <kbd>Cmd/Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>K</kbd> shows every topic of the sheet that is a to-do
or has progress as a card. Nothing is stored twice: the cards are the topics.

- Choose above the board what the columns stand for. With people and labels, a task is in the column of each.
- Drag a card to another column, or choose one with the arrow keys and move it with <kbd>Alt</kbd>+<kbd>←</kbd>
  and <kbd>→</kbd>. "Done" ticks the topic off; under a person's name, that person takes the place of the one
  whose column the card came from; "Nobody" removes all people. Each move is one undo step.
- Double-click a card to see the topic in the map.
- Cards are in the order of the map. A focused branch shows only its own tasks.
- Exports are grouped like the board on screen, and by progress if it is closed. Mermaid text has titles, due
  dates, people and priority; it is not read back.

## Assistant

<kbd>Cmd/Ctrl</kbd>+<kbd>J</kbd> opens the assistant. It needs your own
[Claude API key](https://platform.claude.com/settings/keys), and Anthropic bills your account.

- Everything it changes is marked on the map until you choose Keep or Discard. Undo takes back all of
  it in one step. Going on editing, or saving, keeps the changes.
- Your questions, the PDFs you add and the parts of the map it reads are sent to Anthropic, which
  keeps them for 30 days. Nothing is sent before you ask something.
- It reads only web pages whose address you write yourself.
- On the desktop the key is kept in the system's keychain. In a browser it is forgotten when the tab
  closes. It is never part of a map or of the stored session.
- If a model declines a request, another Claude model may answer instead.

## Other AI assistants (MCP)

`cybermind-mcp` is a [Model Context Protocol](https://modelcontextprotocol.io) server. Assistants that
support MCP can read, create, edit and export maps with it. On a Mac it is inside the app, at
`/Applications/CyberMind.app/Contents/MacOS/cybermind-mcp`. Most assistants take this configuration:

```json
{
  "mcpServers": {
    "cybermind": {
      "command": "/Applications/CyberMind.app/Contents/MacOS/cybermind-mcp",
      "args": ["--open", "/Users/me/Maps"]
    }
  }
}
```

- The folders limit which files can be used. Exports never replace existing files.
- `--open` adds the map that is open in the app. It works after you turn on "Let other assistants use
  the open map" in the Assistant panel. Changes appear at once, with Keep and Discard.
- The app then listens on this computer only, and accepts only programs that can read a secret in your
  user folder.

## Desktop

`rust-toolchain.toml` selects the right compiler (Rust 1.100, which GPUI 0.3 needs).

```sh
cargo run --release -p cybermind-app
cargo run --release -p cybermind-app -- map.xmind   # open a file
```

### Installers

```sh
python3 packaging/package.py build    # into dist/, for the system it runs on
```

| System | Result |
|---|---|
| macOS | `.dmg` |
| Linux | `.tar.gz` with `install.sh` for the current user, and `.deb` where `dpkg-deb` exists |
| Windows | installer if [Inno Setup](https://jrsoftware.org/isinfo.php) (`iscc`) exists |

`.github/workflows/packages.yml` builds all three and publishes nothing. Without
`CYBERMIND_SIGN_IDENTITY` the Mac app is signed ad hoc, and macOS warns people who download it.
Notarising is a separate step.

### Updates

An app built with an update address looks for new versions at every start (this can be turned off) and
installs one when the user agrees. It accepts only versions newer than itself, signed with your key.

```sh
cargo run -p cybermind-update --example sign -- new-key secret.key     # once; prints the public key
export CYBERMIND_UPDATE_URL=https://example.org/latest.json CYBERMIND_UPDATE_KEY=<public key>
python3 packaging/package.py build                                     # on every system
python3 packaging/package.py manifest https://example.org --notes "What is new"
cargo run -p cybermind-update --example sign -- secret.key dist/latest.json
```

Then upload the `.zip` files, `latest.json` and `latest.json.sig`. Keep `secret.key` safe and out of
the repository: whoever has it can install programs on the computers of all users. An app installed
from the `.deb` is updated with a newer `.deb`.

## Web

Needs [Trunk](https://trunkrs.dev).

```sh
cd crates/cybermind-app
trunk serve             # http://127.0.0.1:8080
trunk build --release   # static files in dist/
```

`dist/` can be hosted by any static web server, in any folder. The build is single-threaded, so no
special `Cross-Origin-*` headers are needed. Serve `.wasm` as `application/wasm`, compressed, over
HTTPS: browsers allow WebGPU and the clipboard only on secure origins. Without WebGPU the app uses
WebGL2. Maps stay in the browser; only the assistant sends anything, as described above. The assistant
needs `https://api.anthropic.com` in the `connect-src` of a `Content-Security-Policy`.

## Command line conversion

```sh
cargo run -p cybermind-core --example convert -- map.xmind map.md
```

## Code

- `crates/cybermind-core`: document model, undo, layout, import and export. Knows nothing of the UI.
  Layout produces a `Scene`, one list of shapes that the canvas, SVG, PNG and PDF all draw, so
  exports look like the screen.
  Topics from XMind carry the JSON and files they came from (`Original`), and `xmind/write.rs`
  changes only the fields that differ from it.
- `crates/cybermind-core/src/tools.rs`: what AI assistants can do with a map. The assistant in the app
  and the MCP server both use it.
- `crates/cybermind-agent`: the conversation with Claude. It hands every tool call to the editor.
- `crates/cybermind-mcp`: the MCP server, and the connection to the open map (`live.rs`).
- `crates/cybermind-update`: finds, checks and installs new versions.
- `crates/cybermind-app`: the GPUI interface. `editor/` holds the state and panels, `platform/` the
  only code that differs between desktop and web, `commands.rs` the table behind shortcuts, menus
  and palette.

To add an export format, extend `export::Format`. To add a command, extend `Command` and `COMMANDS`.

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
```

## Limits

- There is no real-time collaboration.
- In XMind files, people are written as labels, and only colours, shapes, sizes and lines of a theme
  are used; the rest of the theme is kept.
- A web page that needs a login or JavaScript cannot be read by the assistant.
- XMind has no equivalent for emoji stickers, so those are lost in `.xmind` files.
- From XMind 8 files, audio notes and task details are lost; the app says so when it opens one.
- XMind has equations above titles only, so formulas within text appear there as LaTeX source.
- Formulas work in titles and notes of topics, not in labels or the titles of lines and frames. They cannot
  contain emoji or scripts such as Chinese.
- Images are always above the title, and animated ones stand still.
- In the browser, PNG and PDF exports lack emoji and scripts outside the bundled font (such as
  Chinese); SVG and HTML exports have them. The screen shows them everywhere.
- Browsers do not allow dropping files onto the map (use Open), and keep some shortcuts, such as
  Cmd/Ctrl+N, for themselves. F1 lists the ones that work.

## License

CyberMind is free to use, change and share under the [MIT License](LICENSE).

## Bundled assets

Fonts: IBM Plex Sans (OFL), and the KaTeX fonts (OFL) through the RaTeX crates (MIT). Icons: Lucide (ISC). Their licences are next to the files.

## Plans

Specifications live in `openspec/`: what holds today in `specs/`, what is planned in `changes/`. The
planned order is:

1. `add-flowchart-sheets`: flowcharts, swimlanes and concept maps, with Mermaid in both directions (done)
2. `add-structured-diagrams`: state, database and class diagrams (done)
3. `add-sequence-diagrams`
4. `add-kanban-view`: the tasks of a sheet as a board (done)
5. `add-cloud-storage`: "Connect to Cyberdyne", an optional sign-in to keep files in the cloud
6. `add-collaboration-server`: sharing, comments and co-editing for connected users
7. `add-embeds`: maps inside CyberArche and other sites

CyberMind stays usable in full without an account or a server (`specs/local-first`).
