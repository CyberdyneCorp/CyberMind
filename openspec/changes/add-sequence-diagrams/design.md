## Context

Positions in a sequence diagram follow from the order of its steps, so it needs neither the layered layout nor stored positions.

## Goals / Non-Goals

**Goals:** quick entry from the keyboard, and an exact Mermaid counterpart.

**Non-Goals:** free placement.

## Decisions

### D1. A body of its own
`Body::Sequence { participants, steps }`, where a step is a message, a note, the start or end of an activation, or a fragment that contains steps. Nesting in the model means that a fragment can never overlap another by half.
*Rejected:* a diagram with nodes and connectors, where the order would have to be guessed from positions.

### D2. Layout is one pass
Widths come from the longest message between two participants, heights from the steps in order.

## Risks / Trade-offs

- A second editing model → selection, title editing, inspector and undo are shared with the other sheets.
