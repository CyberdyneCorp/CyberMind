## Why

A topic has one parent, so a mind map cannot show steps that branch, merge and loop back. People who plan in CyberMind have to redraw the process in another tool. Mermaid text is the common format for such diagrams in READMEs, in CyberArche and with AI assistants, but CyberMind only reads Mermaid mind maps.

## What Changes

- A file can hold **diagram sheets** next to mind map sheets: shapes joined by connectors, with groups and automatic layout.
- **Flowcharts**, including swimlanes.
- **Concept maps**: ideas joined by labelled links, each with any number of links.
- Mermaid flowcharts can be pasted, edited on the canvas and copied back.
- A topic can link to a sheet, and a branch can be turned into a flowchart.
- AI assistants (built in and through MCP) can read and edit diagrams.
- The file format becomes version 3. Version 2 files open unchanged. Older apps refuse version 3 files, as they do today.

## Non-goals

- Freehand drawing and whiteboards.
- State, database, class and sequence diagrams (`add-structured-diagrams`, `add-sequence-diagrams`).
- Reading or writing draw.io, Visio or Lucidchart files.
- Every Mermaid styling feature. What is not understood is listed on import.

## Capabilities

### New Capabilities
- `diagram-sheets`: sheets of shapes, connectors and groups, their editing, layout, export and assistant tools
- `flowcharts`: flowchart shapes, swimlanes, and making a flowchart from a branch
- `concept-maps`: labelled links between ideas
- `mermaid-diagrams`: reading and writing Mermaid text

### Modified Capabilities

None. The existing editor has no specifications yet.

## Impact

- `cybermind-core`: model, layout, scene, import, export, tools
- `cybermind-app`: canvas, inspector, sheet tabs, commands
- `cybermind-mcp`: serves the new tools
- Works without an account or a server
