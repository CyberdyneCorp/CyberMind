## Context

`Sheet` is a tree of topics. Its editor, exports and assistant tools assume a root and one parent per topic. Undo stores snapshots that share unchanged topics.

## Goals / Non-Goals

**Goals:** one base that flowcharts, concept maps and the later state, ER and class diagrams share; no change for mind maps.

**Non-Goals:** a general drawing program.

## Decisions

### D1. A diagram uses the same store of topics as a map
A sheet gets an optional `diagram` with its kind and direction; without it, the sheet is a mind map. In a diagram
- a **shape** is a topic, so it has titles with equations, notes, links, pictures, markers and colours, and undo, search, the clipboard, attached files and the marks of an assistant work on it at once;
- the **tree means containment**: topics below the hidden root are shapes, and topics below a frame or lane are in that group. Moving, deleting and copying a group, and the rule that a group cannot contain itself, already exist for branches;
- a **connector** is a relationship, extended by a line, two marks and a route. Maps allow neither loops nor two relationships between the same topics; diagrams allow both.

Kinds of shapes are more values of the existing `Shape`. A hand-placed shape uses the existing `position`, and a wished size is part of its style.
*Rejected:* a second model of nodes, connectors and groups behind an enum. It is the tidier type, but selection, undo, clipboard, search, notes, links, pictures, assistant changes and later co-editing would all have to be written twice.

### D2. Code that assumes a map asks the sheet
Places that only make sense for a tree (structures, floating topics, boundaries, summaries, collapse, outline formats) check whether the sheet is a diagram. Commands that do not apply are not offered.

### D3. Layout is our own layered layout in the core
It is deterministic and builds for WebAssembly. Steps: break cycles, assign layers, reduce crossings, place, route. Groups are laid out from the inside out.
*Rejected:* Graphviz or ELK, which are C and Java. A Rust layout crate can replace single steps if it passes the same tests.

### D4. Automatic until the user moves something
A node has a position only after it was moved by hand. Nodes without one are placed by the layout around those that have one. "Tidy up" clears positions as one undo step.

### D5. Assistants edit diagrams as Mermaid text
Two tools, `read_diagram` and `write_diagram`, use the same reader and writer as import and export. Models write Mermaid well, and one format replaces many small tools. The result is matched to the existing diagram by node id, so positions, notes and styles that Mermaid cannot express survive.

### D6. What Mermaid cannot carry
Manual positions, notes and pictures are not part of Mermaid. The export dialog says so. They are not hidden in comments, because other tools remove them.

## Risks / Trade-offs

- Crossing reduction is a heuristic → tests check overlap and determinism, not beauty; layouts of a fixed set of diagrams are reviewed as pictures.
- Large diagrams → limits on layout sweeps, and a benchmark with 1,000 nodes.
- The compiler does not find code that assumes a map → a test runs every command, export and assistant tool on a diagram sheet and checks the sheet afterwards.

## Migration Plan

Version 2 files have no `diagram`, so they open as maps and are written as version 3 at the next save. Exports to XMind contain diagrams as pictures.
