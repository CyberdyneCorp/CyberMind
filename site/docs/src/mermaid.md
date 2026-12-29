# Mermaid

[Mermaid](https://mermaid.js.org) is a text notation for diagrams that many wikis and code platforms show as pictures.
CyberMind reads and writes it, without using the Mermaid program itself.

## Read

- **Paste** the text into the map. A diagram becomes a new sheet, and a `mindmap` is added below the selected topic.
- **Open** a file that ends in `.mmd`.
- **Open** a Markdown file. Each diagram in it becomes a sheet, and the headings and lists become a map. A
  `mindmap` block stays text there.

| First line | Becomes |
|---|---|
| `flowchart` or `graph` | [Flowchart](flowcharts.md) |
| `stateDiagram-v2` or `stateDiagram` | [State diagram](state-diagrams.md) |
| `erDiagram` | [Database diagram](database-diagrams.md) |
| `classDiagram` | [Class diagram](class-diagrams.md) |
| `sequenceDiagram` | [Sequence diagram](sequence-diagrams.md) |
| `mindmap` | Mind map |

Other kinds, such as Gantt and pie charts, cannot be read yet.

If the text has a mistake, CyberMind names the line and creates nothing. Lines that are correct but not supported are left
out, and a dialog lists them.

## Write

- **Export** a sheet as Mermaid or as Markdown with a Mermaid block. In the Export dialog, the button beside a text format
  copies it instead.
- **Copy** shapes, and paste them into any other program as Mermaid text.

The [task board](tasks.md#the-task-board) can be written as `kanban`, which cannot be read back.

Mind maps can be written as `mindmap`, or as `flowchart`, which also has relationships, colours and formulas.

Mermaid text cannot hold everything. It leaves out notes from the **Notes** tab, images, and places and sizes set by hand.
Keep the `.cybermind` file as your original.

## Flowcharts

| Text | Meaning |
|---|---|
| `flowchart LR` | Direction: `TB` or `TD`, `BT`, `LR`, `RL` |
| `a[Text] --> b` | An arrow |
| `a --- b`, `a -.-> b`, `a ==> b` | Without a head, dashed, thick |
| `a --o b`, `a --x b`, `a <--> b` | Circle, cross, both ends |
| <code>a -->&#124;Yes&#124; b</code> or `a -- Yes --> b` | A label |
| `a & b --> c --> d` | Several at once, and chains |
| `subgraph one["Title"]` … `end` | A group. With `class one lane` it is a swimlane |
| `style a fill:#ffd9a8,stroke:#333,color:#111` | Colours. Also with `classDef`, `class` and `:::` |
| `%% text` | A comment, not kept |

Colours are hex values, or one of twenty common names such as `orange`. Of styles, only `fill`, `stroke` and `color` are used.

Not supported and listed when you open the text: `click`, `linkStyle`, `direction` within a subgraph, `accTitle` and `accDescr`.

## Shapes of flowcharts

{{#include generated/mermaid-shapes.md}}

## Other diagrams

The pages about [state](state-diagrams.md#typing-notation), [database](database-diagrams.md#attributes),
[class](class-diagrams.md#members) and [sequence diagrams](sequence-diagrams.md#typing-notation) show their notation. Left out and listed:

- in state diagrams: concurrent regions, `hide`, `scale`, `click` and `direction` within a state
- in class diagrams: `click`, `callback` and `link`

A text can have at most 20,000 parts.
