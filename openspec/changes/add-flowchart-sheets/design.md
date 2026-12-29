## Context

`Sheet` is a tree of topics. Its editor, exports and assistant tools assume a root and one parent per topic. Undo stores snapshots that share unchanged topics.

## Goals / Non-Goals

**Goals:** one base that flowcharts, concept maps and the later state, ER and class diagrams share; no change for mind maps.

**Non-Goals:** a general drawing program.

## Decisions

### D1. A sheet has a body, and a mind map is one kind of body
`Sheet { title, theme, original, body }` with `Body::Map(Map)` and `Body::Diagram(Diagram)`. A sheet without a kind in the file is a map, so version 2 files load as they are.
*Rejected:* extra parents on topics. Every tree operation, layout and export would have to deal with cycles.

### D2. A diagram is nodes, connectors and groups
- `Node { id, content, form, position, size, group }`. `content` is the same type that topics have, so equations, notes, links, pictures and colours work at once.
- `form` says what kind of node it is. Later changes add entity, class and state forms.
- `Connector { id, from, to, label, line, start_mark, end_mark, route }`.
- `Group { id, title, parent, kind }`, where the kind is a frame or a lane.

Nodes are kept behind `Arc` in a map, like topics, so undo stays cheap.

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
- Code that assumes a tree → the compiler finds it once `Sheet` no longer has a root. This refactoring lands first, without a change in behavior.

## Migration Plan

Version 2 files open as maps and are written as version 3 at the next save. Exports to XMind contain diagrams as pictures.
