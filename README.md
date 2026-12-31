# CyberMind

**Mind maps and diagrams in one file, on your own computer.** CyberMind is written in Rust with
[GPUI](https://github.com/zed-industries/gpui). The same code runs as a native app on Mac, Windows and
Linux, and in the browser through WebAssembly.

Free, open source ([MIT](LICENSE)), and complete without an account or a server.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/shared/pictures/app/structures-dark.webp">
  <img src="site/shared/pictures/app/structures-light.webp" alt="The CyberMind editor with a mind map, and the panel to choose its structure and theme" width="100%">
</picture>

[Try it](#try-it) · [Features](#features) · [Diagrams](#diagrams) · [Assistant](#assistant) ·
[MCP server](#other-ai-assistants-mcp) · [Working together](#working-together) · [Roadmap](#roadmap) · [Code](#code)

## Try it

**[Open the app in your browser](https://cyberdynecorp.github.io/CyberMind/app/)**, with nothing to install.

**[Download the test version 0.1.0-beta.1](https://github.com/CyberdyneCorp/CyberMind/releases/tag/v0.1.0-beta.1)** for Mac (Apple silicon), Windows or Linux. It is not
signed yet, so macOS and Windows warn before they open it: [Installing](https://cyberdynecorp.github.io/CyberMind/docs/install.html) says what to do.

With [Rust](https://rustup.rs) you can run it from the source:

```sh
git clone https://github.com/CyberdyneCorp/CyberMind.git
cd CyberMind
cargo run --release -p cybermind-app
```

It is developed and tested on a Mac and in Chrome. The Linux packages were tried on Ubuntu 22.04 and Debian 13 in containers; on Windows
only the automatic tests run. [CHANGELOG.md](CHANGELOG.md) says what is in version 0.1.0-beta.1.
See [Desktop](#desktop) for building installers, and [Web](#web) for the version that runs in a browser.

## Features

<table>
<tr>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/shared/pictures/editor-mind-map-dark.webp">
  <img src="site/shared/pictures/editor-mind-map-light.webp" alt="A mind map with stickers, tasks, a formula, a summary and a relationship" width="100%">
</picture>

**Mind maps** with tasks, stickers, formulas, callouts, summaries and relationships

</td>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/shared/pictures/editor-flowchart-dark.webp">
  <img src="site/shared/pictures/editor-flowchart-light.webp" alt="A flowchart in the editor" width="100%">
</picture>

**Flowcharts** and swimlanes that arrange themselves

</td>
</tr>
<tr>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/shared/pictures/editor-database-dark.webp">
  <img src="site/shared/pictures/editor-database-light.webp" alt="A database diagram with four entities" width="100%">
</picture>

**Database diagrams** with keys and crow's foot marks

</td>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/shared/pictures/app/timeline-dark.webp">
  <img src="site/shared/pictures/app/timeline-light.webp" alt="Tasks of a map as bars on a timeline" width="100%">
</picture>

**Timeline** of the tasks in a map

</td>
</tr>
<tr>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/shared/pictures/maps/ferry-dark.svg">
  <img src="site/shared/pictures/maps/ferry-light.svg" alt="A fishbone diagram" width="100%">
</picture>

**Eleven structures** for the same topics, such as this fishbone

</td>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/docs/src/pictures/board-dark.webp">
  <img src="site/docs/src/pictures/board-light.webp" alt="Tasks of a map as cards in the columns To do, In progress and Done" width="100%">
</picture>

**Task board**: the to-dos of a map as cards that you drag

</td>
</tr>
<tr>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/docs/src/pictures/checkout-dark.svg">
  <img src="site/docs/src/pictures/checkout-light.svg" alt="A sequence diagram of a visitor who buys tickets" width="100%">
</picture>

**Sequence diagrams** with activations, notes and fragments

</td>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/shared/pictures/diagrams/weather-class-dark.svg">
  <img src="site/shared/pictures/diagrams/weather-class-light.svg" alt="A class diagram" width="100%">
</picture>

**Class diagrams** with members, relations and multiplicities

</td>
</tr>
</table>

**Several people can edit one map at the same time**, also when the connection drops. For now this needs a server of your
own; see [Working together](#working-together).

<a href="https://cyberdynecorp.github.io/CyberMind/#together"><img src="site/shared/pictures/app/co-editing-moving.webp" alt="Two windows side by side. Ann shares a map with Ben, both add topics, Ben goes on without a connection, and Ann's undo takes back only Ann's own topic" width="100%"></a>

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
- **Working together**: several people edit one map, with a server of your own; see below.
- **Connections**: relationships, boundaries, summaries and floating topics.
- **Editing**: keyboard-first outlining, drag and drop that shows the new map when you rest on a place,
  rubber-band selection, copy and paste of topics and styles, undo of up to 500 steps.
- **Finding your way**: search, command palette, outline, overview map, branch focus, zen mode.
- **Presenting**: slides made from the map, which zoom from topic to topic, or a flight over the map itself.
  With a presenter view on a second screen, a pen and a laser pointer, an overview of all slides, and four looks.
- **Flowcharts, swimlanes, concept maps, state, database, class and sequence diagrams** as sheets beside
  the maps; see below.
- **Sheets**: several maps and diagrams in one file, links between them, and fifteen templates.
- **XMind files**: whatever CyberMind cannot show (audio notes, numbering, colours in notes…) is
  listed when a file opens, kept in the map, and written back when it is exported to XMind.
- **Autosave**: the open map is restored after closing the window or tab.

| | Formats |
|---|---|
| Open | CyberMind, XMind (current and legacy), Markdown, Mermaid (mindmap, flowchart, state, ER, class, sequence), OPML, FreeMind/Freeplane, plain text |
| Export | CyberMind, XMind, Markdown, Mermaid (mindmap, flowchart, state, ER, class, sequence), PlantUML, Graphviz, SVG, PNG, PDF, Word, PowerPoint, timeline (PDF), task board (PNG, PDF, Mermaid kanban), HTML, OPML, FreeMind, CSV, plain text |

Indented text and Markdown lists can also be pasted straight into a map.

Add images with the toolbar, by pasting, or by dropping files on the desktop app (PNG, JPEG, GIF,
WebP, SVG, BMP, TIFF). Drag the corner of the image in a selected topic to resize it. Large ones are scaled down to 2048 pixels. CyberMind, XMind, SVG, PNG, PDF and
HTML exports contain them.

Write LaTeX in any topic title: `$E=mc^2$` within text, `$$\frac{a}{b}$$` for a large formula.
<kbd>Cmd/Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>E</kbd> starts one. Chemistry works too (`$\ce{2H2 + O2 -> 2H2O}$`).
Write `\$` where a dollar sign must stay one. SVG, PNG, PDF and HTML exports draw formulas; Markdown and
Mermaid flowcharts contain the LaTeX; the other text formats show it as typed.

Press <kbd>F1</kbd> in the app for all shortcuts, <kbd>Cmd/Ctrl</kbd>+<kbd>K</kbd> for the command palette.

## Diagrams

Diagrams and [Mermaid](https://mermaid.js.org) text turn into each other. This text, which GitHub draws
with Mermaid itself:

```mermaid
stateDiagram-v2
  [*] --> Idle
  Idle --> Heating : switch on
  state Heating {
    [*] --> Warming
    Warming --> Boiling : 100 degrees
  }
  state check <<choice>>
  Heating --> check : steam sensor
  check --> KeepWarm : keep warm is set
  check --> Idle : otherwise
  KeepWarm --> Idle : 20 minutes
  Idle --> [*] : unplug
```

looks like this after you paste it into CyberMind, where you can go on editing it:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/shared/pictures/diagrams/kettle-state-dark.svg">
  <img src="site/shared/pictures/diagrams/kettle-state-light.svg" alt="The same state diagram drawn by CyberMind" width="340">
</picture>

The + next to the sheet tabs adds a mind map or a diagram: flowchart, concept map, state, database,
class or sequence diagram. "Turn Into Flowchart" makes a flowchart from a branch, and "Turn Map Into Concept Map"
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
- Sequence diagrams: participants stand side by side and steps follow from top to bottom, so there is
  nothing to tidy up.
  - <kbd>Enter</kbd> on a participant adds the next one, <kbd>Tab</kbd> a message from it. On a message,
    <kbd>Tab</kbd> adds the answer and <kbd>Enter</kbd> another one the same way. Or drag from one
    lifeline to another, or double-click between them.
  - Drag steps up and down and participants sideways, or press <kbd>Alt</kbd> with an arrow key.
  - <kbd>Alt</kbd>+<kbd>O</kbd> adds a note and <kbd>Alt</kbd>+<kbd>A</kbd> an activation until the answer
    or the last selected step, at most to the end of the branch.
    <kbd>Alt</kbd>+<kbd>B</kbd> puts the selected steps into a fragment: a loop, alternative, option,
    parallel steps or a break. <kbd>Alt</kbd>+<kbd>E</kbd> adds a branch to it.
  - The Style tab has the kinds and ends of messages, notes and fragments, and the Diagram tab numbers
    for all messages.
- Paste or open Mermaid text (`flowchart`, `stateDiagram-v2`, `erDiagram`, `classDiagram`,
  `sequenceDiagram`), and copy a diagram or a selection as Mermaid. Lines that are not supported, such as `click`, are listed.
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

## Working together

Share a map, send a link, and edit it with others at the same time. The [video](https://cyberdynecorp.github.io/CyberMind/#together)
shows it in 32 seconds.

- You see who is there and what they have selected. Changes to different things both stay, and notes merge letter by letter.
- Without a connection you go on as usual. The changes are kept on your computer and sent when it is back.
- Undo takes back only what you did.
- People can view or edit. The owner invites them by mail address, for one map or for a whole organization, and can withdraw
  access. "Stop sharing" deletes the map from the server.

**There is no public server and no sign-in yet**, so the published app shows nothing about sharing. The
[documentation](site/docs/src/sharing.md) says how to connect the app to a server, and the
[server's README](crates/cybermind-server/README.md) how to run one. Whoever runs a server can read the maps on it. Without one, the
app is complete except for this.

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

Every package, and the web app, contains the licence texts of the libraries, fonts and icons in it; "Licences…" in the app opens
them. `packaging/licences.py` collects them, and the build stops if one is missing. The scripts need Python 3.11 or newer.

`.github/workflows/packages.yml` builds all three and publishes nothing.
[Publishing a version](site/docs/src/releasing.md) lists all steps, and which of them need the owner. Without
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

Needs [Trunk](https://trunkrs.dev) and Python 3.11 or newer, which collects the licences.

```sh
cd crates/cybermind-app
trunk serve             # http://127.0.0.1:8080
trunk build --release   # static files in dist/
```

`dist/` can be hosted by any static web server, in any folder. The build is single-threaded, so no
special `Cross-Origin-*` headers are needed. Serve `.wasm` as `application/wasm`, compressed, over
HTTPS: browsers allow WebGPU and the clipboard only on secure origins. Without WebGPU the app uses
WebGL2. Maps stay in the browser; only the assistant and the sharing of maps send anything, as described above. The assistant
needs `https://api.anthropic.com` in the `connect-src` of a `Content-Security-Policy`.

## Project site

<https://cyberdynecorp.github.io/CyberMind/> has the documentation, a presentation and the web app. Its
sources are in `site/`; the documentation needs [mdBook](https://rust-lang.github.io/mdBook/), the app Trunk.

```sh
python3 site/build.py --serve               # into site/public, then http://127.0.0.1:8790/CyberMind/
python3 site/build.py --app reuse --serve   # without compiling the app again
cd site/tests && npm ci && npx playwright install --no-shell chromium firefox webkit
npx playwright test                         # tests site/public in three browsers
```

`.github/workflows/pages.yml` builds and tests the site for pull requests and publishes it from `main`.
`site/shared/DESIGN.md` describes the design.

## Command line conversion

```sh
cargo run -p cybermind-core --example convert -- map.xmind map.md
```

## Code

```mermaid
flowchart TD
  app["cybermind-app<br/>editor for desktop and web"]
  agent["cybermind-agent<br/>conversation with Claude"]
  mcp["cybermind-mcp<br/>server for other assistants"]
  update["cybermind-update<br/>new versions"]
  live["cybermind-live<br/>shared maps"] --> sync["cybermind-sync<br/>merging of edits"]
  subgraph core ["cybermind-core, without any user interface"]
    files["Open files"] --> model["Document and undo"]
    model --> layout["Layout"] --> scene["Scene"]
    model --> text["Text formats"]
    tools["Tools for assistants"] --> model
  end
  app --> core
  app --> agent
  app --> update
  app --> live
  sync --> model
  mcp --> tools
  agent --> tools
  scene --> pictures["Screen, SVG, PNG, PDF"]
```

- `crates/cybermind-core`: document model, undo, layout, import and export. Knows nothing of the UI.
  Layout produces a `Scene`, one list of shapes that the canvas, SVG, PNG and PDF all draw, so
  exports look like the screen.
  Topics from XMind carry the JSON and files they came from (`Original`), and `xmind/write.rs`
  changes only the fields that differ from it.
- `crates/cybermind-core/src/tools.rs`: what AI assistants can do with a map. The assistant in the app
  and the MCP server both use it.
- `crates/cybermind-agent`: the conversation with Claude. It hands every tool call to the editor.
- `crates/cybermind-mcp`: the MCP server, and the connection to the open map (`live.rs`).
- `crates/cybermind-sync`: merges the changes of several people to one document.
- `crates/cybermind-live`: a shared map as the app has it open, and its connection to the server.
- `crates/cybermind-server`: the server for sharing, comments and co-editing, with PostgreSQL.
  Nobody needs it to build or run the app. Its [README](crates/cybermind-server/README.md) has settings,
  self-hosting and backups, and [PROTOCOL.md](crates/cybermind-server/PROTOCOL.md) what an app has to send.
- `crates/cybermind-update`: finds, checks and installs new versions.
- `crates/cybermind-app`: the GPUI interface. `editor/` holds the state and panels, `platform/` the
  only code that differs between desktop and web, `commands.rs` the table behind shortcuts, menus
  and palette.

To add an export format, extend `export::Format`. To add a command, extend `Command` and `COMMANDS`.

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
```

Without `--workspace`, Cargo leaves out the server. Tests that need PostgreSQL are listed as ignored; the README of the
server says how to run them.

## Roadmap

State of 30 December 2026. The only release so far is the test version 0.1.0-beta.1. The specifications
are in `openspec/`: what holds today in `specs/`, what is planned in `changes/`.

| | Step | State |
|---|---|---|
| 1 | Mind maps, tasks and timeline, XMind files, exports, assistant, MCP server | Done |
| 2 | Flowcharts, swimlanes and concept maps | Done |
| 3 | State, database and class diagrams | Done |
| 4 | Sequence diagrams | Done |
| 5 | Tasks of a map as a kanban board | Done |
| 6 | [Project site](https://cyberdynecorp.github.io/CyberMind/) with documentation, a presentation and the web app | Done |
| 7 | First release with installers | [Test version](https://github.com/CyberdyneCorp/CyberMind/releases/tag/v0.1.0-beta.1) published |
| 8 | "Connect to Cyberdyne": an optional sign-in to keep files in the cloud (`add-cloud-storage`) | Planned |
| 9 | Sharing, comments and working on one map together (`add-collaboration-server`) | Sharing and co-editing work with a server of your own. Comments in the app and a public server with sign-in are missing |
| 10 | Maps inside CyberArche and other sites (`add-embeds`) | Planned |

```mermaid
flowchart LR
  maps["Mind maps"]:::done --> flow["Flowcharts"]:::done --> structured["State, database,<br/>class diagrams"]:::done
  structured --> sequence["Sequence diagrams"]:::done
  maps --> kanban["Kanban board"]:::done
  structured --> site["Project site"]:::done
  structured --> merge["Sharing and co-editing<br/>with an own server"]:::done
  cloud["Cloud files"]:::next --> sharing["Comments in the app,<br/>public server"]:::next
  merge --> sharing --> embeds["Embeds"]:::next
  classDef done fill:#2f9e63,color:#ffffff,stroke:#1f7a4a
  classDef next fill:#dfe3ee,color:#23262f,stroke:#8b93a7
```

Green is done, grey is planned.

What is missing today:

- **Signed installers that update themselves.** There is only a test version. The installer still needs a try on a real
  Windows computer, and signing needs a decision.
- **Comments** in shared maps. The server has them, the app does not show them yet.
- **A sign-in and a public server**, so that sharing works without a server of your own.
- **Files in the cloud**, with versions.
- **Live maps inside other sites**, among them CyberArche.
- **Packages for Intel Macs and ARM computers**.

Nobody will need the cloud steps: CyberMind stays usable in full without an account or a server
([`local-first`](openspec/specs/local-first/spec.md)).

## Limits

- Working on a map together needs a [server of your own](https://cyberdynecorp.github.io/CyberMind/docs/sharing.html) for now.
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
The licences of all libraries are in the packages, see [Installers](#installers).
