## Context

Positions in a sequence diagram follow from the order of its steps, so it needs neither the layered layout nor stored positions.

## Goals / Non-Goals

**Goals:** quick entry from the keyboard, and an exact Mermaid counterpart.

**Non-Goals:** free placement.

## Decisions

### D1. Steps are nested topics
Participants and steps are topics of the sheet, in their order. `Content.part` says what a step is: a message, a note, the start or end of an activation, a fragment, or the line where its next branch begins. The steps of a fragment are its children. Nesting in the model means that a fragment can never overlap another by half.

A participant is a topic without a part, below the root. Steps name participants by id; deleting a participant deletes its steps, and an activation never loses only one of its ends. `Diagram.numbered` numbers the messages. Files get format version 5, and older files open as before.

Branches are steps between the others and not a level of their own, so a step moves from one branch to another like past any other step.
*Rejected:* a separate `Body::Sequence { participants, steps }`. Selection, title editing, styles, notes, search, copying, undo and the marks for changes of an assistant all work on topics, and would have to be written a second time.
*Rejected:* a diagram with nodes and connectors, where the order would have to be guessed from positions.

### D2. Layout is one pass
Widths come from the longest message between two participants, heights from the steps in order.

### D3. Mermaid
The four kinds of messages are written as `->>`, `-->>`, `-)` and `-x`. Mermaid has more arrows; they are read as the nearest kind and listed. Fragments, notes, activations, `actor` and `autonumber` are read and written. `box`, `rect`, `critical` and `par_over`, `create`, `destroy`, links, titles and the start and step of numbers are listed as not supported, and the steps inside of blocks are kept.

## Risks / Trade-offs

- Commands for shapes that can be put anywhere, such as aligning, do not fit → `Command::fits` leaves them out, and sequences have their own ways to add and move.
