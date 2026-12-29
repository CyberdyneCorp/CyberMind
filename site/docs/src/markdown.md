# Maps as Markdown

You can write a map in any text editor and open or paste it. CyberMind also exports this form.

```markdown
{{#include ../examples/trip.md}}
```

This is the result:

{{#include generated/figure-trip.md}}

## Notation

| Write | To get |
|---|---|
| `# Title`, `## Title` | Topics by heading level |
| `- item`, `* item`, `1. item` | Topics. Indented items are subtopics |
| `- [ ] item`, `- [x] item` | A to-do, open or done |
| `> text`, or a paragraph, below a topic | Its note |
| `[Title](https://example.org)` | A topic with a link |
| `(P1)` to `(P7)` at the end | Priority |
| `` `label` `` at the end | A label. `` `@Ana` `` is a person |
| `(2027-06-01 to 2027-06-09)` at the end | Start and due date |
| `(from 2027-06-01)` or `(due 2027-06-09)` | One of the two dates |
| `$E=mc^2$` | An equation |

Labels, priority and dates at the end of a line can come in any order.

If the text has one topic at the top, it becomes the central topic. If there are several, the name of the file does.

Each fenced block with a [Mermaid](mermaid.md) diagram becomes a sheet of its own, named after the heading above it. A block
that is not valid Mermaid stays a part of the text, and so does a `mindmap`. To get a map from that, save it as a `.mmd` file
and open it.

## There and back

A map that you export to Markdown and open again keeps its titles, notes, callouts, links, priorities, labels and dates.
It loses its looks, images and progress. Some things change:

- To-dos come back on topics below the main topics. The central topic and the main topics are written as headings, which have
  no checkbox: an open to-do is lost there, and the mark of a done one becomes a part of the title.
- Stickers become a part of the title.
- The list of relationships at the end comes back as ordinary topics.
