## 1. Sheet kinds
- [x] 1.1 `diagram` on sheets, connector styles, the new shapes and sizes; all existing tests pass
- [x] 1.2 Format version 3, with a test that reads stored version 2 files
- [x] 1.3 Edit operations for shapes, connectors and groups, and checks for broken values, with tests

## 2. Drawing and layout
- [x] 2.1 Node forms, connectors with marks, labels and routes in the scene
- [x] 2.2 Layered layout in four directions, with groups and lanes; tests for overlap, determinism and cycles
- [x] 2.3 Benchmark with 1,000 nodes

## 3. Mermaid
- [x] 3.1 Flowchart reader with a report of what was not understood
- [x] 3.2 Flowchart writer; test that writing and reading again gives the same diagram

## 4. Editor
- [x] 4.1 New sheet menu with the kinds of sheets; select, move, resize, align and delete
- [x] 4.2 Draw connectors by dragging, and add the next shape with the keyboard
- [x] 4.3 Groups, lanes, Tidy up, and an inspector for shapes and connectors
- [x] 4.4 Links from topics to sheets, and "Turn Into Flowchart"
- [x] 4.5 Concept map defaults

## 5. Export and assistants
- [x] 5.1 Pictures, PDF, web page, Word, PowerPoint, Markdown and XMind exports of diagram sheets
- [x] 5.2 `read_diagram` and `write_diagram` in the assistant and the MCP server

## 6. Finish
- [x] 6.1 README and the MCP guide text
- [x] 6.2 Clippy for native and WebAssembly, XMind round trip, and a check in a real browser
