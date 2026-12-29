## Why

Sequence diagrams show who calls whom, and in which order. Their order in time is the content, so shapes that can be put anywhere do not fit.

## What Changes

- **Sequence diagrams** as their own kind of sheet: participants from left to right, messages from top to bottom.
- Reads and writes Mermaid `sequenceDiagram`.

## Non-goals

- Placing participants or messages freely.
- Running, recording or checking real calls.

## Capabilities

### New Capabilities
- `sequence-diagrams`: participants, messages, activations, notes and fragments

### Modified Capabilities

None.

## Impact

- Needs the sheet kinds, exports and assistant tools of `add-flowchart-sheets`
- Works without an account or a server
