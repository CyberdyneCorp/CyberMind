# File formats

## Open

<kbd>Cmd/Ctrl</kbd>+<kbd>O</kbd> opens these files. On the desktop you can also drop them on the window.

| Format | Files | What arrives |
|---|---|---|
| CyberMind | `.cybermind`, `.json` | Everything |
| XMind | `.xmind` | See [XMind](xmind.md) |
| Markdown | `.md`, `.markdown` | See [Maps as Markdown](markdown.md) |
| Mermaid | `.mmd` | See [Mermaid](mermaid.md) |
| OPML | `.opml`, `.xml` | Titles, notes (`_note`), web links, to-dos (`_status`) |
| FreeMind, Freeplane | `.mm`, `.xml` | Titles, notes, links, text and fill colours, collapsed branches, and icons for to-do, star and priority |
| Plain text | `.txt` | One topic for each line. Indentation makes subtopics |

Text files have to be UTF-8. OPML and FreeMind files with more than 200 levels are refused. In Markdown and plain
text, deeper levels move up to the last one that fits.

## Export

<kbd>Cmd/Ctrl</kbd>+<kbd>E</kbd> shows the formats that fit the open sheet. For text formats there is a button that copies the
result instead of saving it.

{{#include generated/figure-export.md}}

{{#include generated/formats.md}}

**One sheet or branch** means the open sheet. If a branch has the [focus](window.md#large-maps), only that branch is exported.

## What is lost

Only `.cybermind` files keep everything. Keep one as your original and treat all others as copies.

### Pictures: SVG, PNG, PDF

They look like the screen, with formulas and images. PNG is drawn at twice the size, up to 12,000 pixels for the longer
side. In the browser, PNG and PDF have no emoji and no scripts outside the built-in font, such as Chinese. SVG has them,
and so do PNG and PDF from the desktop app.

### Web page

One `.html` file with everything inside and no scripts: the map as an outline that can be folded, with images, formulas, notes,
callouts, and attached files as downloads.

### Word

The map as a picture, then headings and nested lists with notes, images and formulas.

### PowerPoint

The map on the first slide, then a slide for every topic with subtopics, a note or an image. A list of more than eleven lines
goes on over several slides. Notes become speaker notes. The text on the slides
can be edited. Formulas appear there as LaTeX.

### Task timeline

The [timeline](tasks.md#the-timeline) as PDF. At least one topic needs a date.

### Markdown

Titles, notes, callouts, web links, to-dos, priority, labels, dates and stickers. Relationships are a list at the end. No
images, colours, progress or flags. Diagrams become a Mermaid block. See [Maps as Markdown](markdown.md).

### Mermaid, PlantUML, Graphviz

Mermaid `mindmap` and PlantUML have the titles as a tree. Mermaid `flowchart` and Graphviz also have relationships and fill
colours, and PlantUML has fill colours. Formulas stay LaTeX. For diagrams see
[Mermaid](mermaid.md#write).

### OPML, FreeMind

OPML has titles, notes, web links and to-dos. FreeMind also has colours, priority, collapsed branches, relationships and links
between topics.

### CSV

One row for each topic, with the columns `id`, `parent`, `level`, `title`, `labels`, `priority`, `progress`, `task`, `start`,
`due`, `link` and `note`. Text that a spreadsheet would take for a formula gets a `'` in front.

### Plain text

Titles, indented with tabs.

## Convert without the app

With the [source code](building.md) you can convert files from the command line:

```sh
cargo run --release -p cybermind-core --example convert -- map.xmind map.md
```

The ending of the second name decides the format. It converts the first sheet, except into the two formats that contain all
sheets. For `.mmd` it writes a `mindmap`, and for `.pdf` the picture of the map.
