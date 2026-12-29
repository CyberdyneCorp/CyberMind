## Why

Software teams also need state, database and class diagrams. They are nodes and connectors like flowcharts, with their own boxes and line ends, so the base from `add-flowchart-sheets` carries them.

## What Changes

- **State diagrams**, **entity-relationship (ER) diagrams** and **class diagrams** as new kinds of diagram sheets.
- Each reads and writes its Mermaid counterpart: `stateDiagram-v2`, `erDiagram` and `classDiagram`.
- Assistants can edit all three with the diagram tools.

## Non-goals

- Making SQL or source code from a diagram, or a diagram from a database or source code.
- Full UML. Only what Mermaid can express is covered.

## Capabilities

### New Capabilities
- `state-diagrams`: states, transitions and nested states
- `entity-diagrams`: entities, attributes and cardinalities
- `class-diagrams`: classes, members and relations

### Modified Capabilities

None.

## Impact

- Needs `add-flowchart-sheets`
- `cybermind-core`: node forms, line ends, Mermaid readers and writers; `cybermind-app`: inspector
- Works without an account or a server
