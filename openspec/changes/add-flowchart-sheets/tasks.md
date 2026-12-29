## 1. Sheet kinds
- [ ] 1.1 Move the tree of a sheet into `Body::Map` without a change in behavior; all existing tests pass
- [ ] 1.2 Format version 3, with a test that reads stored version 2 files
- [ ] 1.3 Diagram model: nodes, connectors, groups, checks for broken references, and edit operations with tests

## 2. Drawing and layout
- [ ] 2.1 Node forms, connectors with marks, labels and routes in the scene
- [ ] 2.2 Layered layout in four directions, with groups and lanes; tests for overlap, determinism and cycles
- [ ] 2.3 Benchmark with 1,000 nodes

## 3. Mermaid
- [ ] 3.1 Flowchart reader with a report of what was not understood
- [ ] 3.2 Flowchart writer; test that writing and reading again gives the same diagram

## 4. Editor
- [ ] 4.1 New sheet menu with the kinds of sheets; select, move, resize, align and delete
- [ ] 4.2 Draw connectors by dragging, and add the next shape with the keyboard
- [ ] 4.3 Groups, lanes, Tidy up, and an inspector for shapes and connectors
- [ ] 4.4 Links from topics to sheets, and "Turn Into Flowchart"
- [ ] 4.5 Concept map defaults

## 5. Export and assistants
- [ ] 5.1 Pictures, PDF, web page, Word, PowerPoint, Markdown and XMind exports of diagram sheets
- [ ] 5.2 `read_diagram` and `write_diagram` in the assistant and the MCP server

## 6. Finish
- [ ] 6.1 README and the MCP guide text
- [ ] 6.2 Clippy for native and WebAssembly, XMind round trip, and a check in a real browser
