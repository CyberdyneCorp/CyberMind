## Context

Rustdrive shares only inside one organization and refuses relationships across tenants. Pyloros can hold relationships between any account and an object of ours, and knows who belongs to which organization. CyberArche already co-edits documents with `yrs`, a Rust implementation of the Yjs CRDT, over WebSockets.

In CyberMind, topic ids count up from a number stored in the sheet, and undo restores a snapshot of the whole document. Neither works when several people edit at once.

## Goals / Non-Goals

**Goals:** edits that merge without conflict, access that can be withdrawn at once, a server that one person can run.

**Non-Goals:** our own identity store, or a second file store.

## Decisions

### D1. The server is only for maps that are shared live
Local files and private cloud files never touch it. This keeps the app free to use and the server small.

### D2. `yrs` for merging
It builds for WebAssembly, and CyberArche runs it in production.
*Rejected:* our own operations with server ordering. Merging long offline work would be ours to get right.

### D3. How a map is laid out in the CRDT
- Each topic, shape and connector is a map of fields. The last change to one field wins, so changing the title and the colour of one topic at the same time keeps both.
- Notes are shared text and merge by character.
- A topic stores its parent and an order key between its neighbours. If two moves would form a loop, every client applies the same rule: the later move, by the CRDT's own order, is ignored.
- Pictures and attached files are sent once, stored by their SHA-256, and referenced from the map.

### D4. New ids are random in shared maps
Ids are random numbers below 2^52, so two people cannot create the same one, and JSON tools still read them exactly. Maps that are not shared keep counting.

### D5. Undo takes back only one's own changes
In a shared map, undo uses the undo manager of the CRDT, limited to local changes. Snapshots stay in use elsewhere.

### D6. What is the truth
While a map is shared, the server's copy is the truth: an update log in PostgreSQL that is compacted regularly. The file in Rustdrive gets **versions** of it. They are written by the app of a participant who may write that file, not by the server.
*Reason:* Rustdrive takes its tenant from the user's token, and guests from other organizations have none there. The server therefore needs no storage rights to anyone's drive.
*Consequence:* if only guests edit, the Rustdrive file is behind until a member opens the map. The server copy is always complete.
*Rejected:* forwarding users' tokens from our server to Rustdrive. A leak of the server would then expose whole drives.

### D7. Relationships in Pyloros
Our client owns one object type:

| Relation of `map` | Subject | Gives |
|---|---|---|
| `owner` | user | manage, write, read |
| `editor` | user | write, read |
| `viewer` | user | read |
| `editor_org`, `viewer_org` | organization | the same, for its members |

Checks are made when joining, for every change that is sent, and on a timer for open connections. An answer that cannot be obtained counts as no.

### D8. Invitations instead of a user search
An owner enters an address and gets a link to pass on. It works once, for seven days, and only for an account whose **verified** address matches. The server never says whether an address has an account.
*Rejected:* searching all registered users by address, which would let anyone find out who has an account.

### D9. One crate, three layers
`domain`, `application` (use cases and ports) and `adapters` are modules of `cybermind-server`, in the style of the sister projects. Separate crates can follow if it grows.

### D10. Connection
WebSocket, one per open map. The token travels in a subprotocol and never in the address, which ends up in logs. Updates have a size limit and a rate limit.

### D11. Comments are kept beside the map, not in it
A thread names the topic, shape or connector it belongs to. Threads live in their own tables, and new ones reach open apps through the same connection. They are not part of the CRDT, so a third role can comment without the right to edit, and a map file that is passed on does not carry a private discussion.
The relationship model gets `commenter` and `commenter_org` between viewer and editor. Editors and the owner can comment too.
*Rejected:* comments as fields of a topic. Everyone who may comment would then need the right to change the map.

### D12. Mentions only reach people with access
The list of people to mention holds those who can open the map. For access through an organization it holds members who have opened the map before, so nobody learns the member list from it.

## Risks / Trade-offs

- The operator can read shared maps → said plainly in the share dialog and the README; encrypted disks and backups are the operator's task.
- Several server processes → updates go through PostgreSQL notifications, so no other service is needed. Measure before adding Redis.
- Growth of the update log → compaction, with a test that the compacted map equals the original.
- A hostile client sends a broken tree → the server applies each update to a copy and checks it with the core before passing it on.

## Migration Plan

Sharing uploads the map once and gives its items new ids where needed. "Stop sharing" ends all other access and leaves the owner a normal file with the last state.

## Open Questions

- Does Pyloros accept a member check for organizations that the owner does not belong to? Until verified, owners can share only with their own organizations.
- Should invitations also be sent by mail? This needs a mail service. The first version shows a link to copy.
