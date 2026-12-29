## Context

`add-flowchart-sheets` provides nodes, connectors, groups, layout, editing, exports and the assistant tools.

## Goals / Non-Goals

**Goals:** three diagram kinds by adding node forms and line ends only.

**Non-Goals:** separate editors for each kind.

## Decisions

### D1. Rows are data, not text
Entities and classes have a list of rows (attribute or member) instead of a formatted title, so they can be edited, moved and exported one by one.
*Rejected:* one text field per box. Every export and assistant edit would have to parse it again.

### D2. The kind of a sheet limits what it offers
A diagram has a kind. The kind decides which forms, line ends and Mermaid dialect are offered. The model does not change between kinds.

### D3. Nested states are groups
A composite state is a group with a title, so layout and dragging already work.

## Risks / Trade-offs

- Mermaid's dialects differ in quoting and ids → each has its own reader and writer, sharing only the tokenizer.
- Tall entities make layers uneven → covered by the overlap tests of the layout.
