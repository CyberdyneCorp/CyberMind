## Why

Maps and diagrams belong next to the text that explains them. CyberArche documents should show them, and stay up to date when the map changes.

## What Changes

- The owner of a shared map can create an **embed link**: a read-only page that shows one sheet and follows its changes.
- CyberArche's existing embed block shows such a page today, because it accepts any HTTPS address. **No change to CyberArche is needed for the first step.**
- A second step adds a CyberMind block to CyberArche for maps that are visible only to signed-in people. It is specified and built in the CyberArche repository.
- Without a server, a diagram can be copied as Mermaid into CyberArche's Mermaid block, or exported as a picture.

## Non-goals

- Editing inside the embedded page. "Open in CyberMind" leads to the editor.
- Embedding local files or private cloud files that were not shared.
- Showing the map in CyberArche's own whiteboard.

## Capabilities

### New Capabilities
- `map-embeds`: read-only pages of a map for other websites

### Modified Capabilities

None.

## Impact

- `cybermind-server`: embed links and pages; `cybermind-app`: "Embed" in the share dialog
- Needs `add-collaboration-server`
- CyberArche: nothing for step one; its own change for step two
