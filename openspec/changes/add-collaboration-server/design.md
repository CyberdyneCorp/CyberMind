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
All of this is in the crate `cybermind-sync`, which knows nothing of servers and networks.
- Each topic, shape and connector is a set of fields. If two people change one field at once, everyone sees the same one of the two. Changing the title and the colour of one topic at the same time keeps both. The parts of `markers`, `style` and `diagram` are fields of their own, such as `style.fill`.
- All fields are entries of one flat `yrs` map, with names such as `topic/SHEET/ID:title`. The values are JSON texts, the same as in our files.
  *Rejected:* a `yrs` map inside the map for each topic. If two people bring back the same topic, one of the two maps would replace the other with everything in it.
- Notes are shared text and merge by character. Even an empty note is there from the beginning, so two people who begin one write into the same text.
- Labels, stickers, callouts and rows merge by entry. Each entry has a random key and an order key.
- A topic stores its place in **one** field: its parent, or that it floats, and an order key between its neighbours. Summaries belong to the topic at their end, and boundaries are items of their own with the first and last topic.
- Order keys end in random characters, so what one person inserts stays together when someone else inserts at the same point.
- Pictures and attached files are sent once, stored by their SHA-256, and referenced from the map. The crate asks for them through the trait `Files`. As long as one is missing, the document has its digest as contents, and `missing_files` names it.

**Loops.** `yrs` has no order of time that everyone shares, so a place also has a number that is greater than those of all moves its author knew, and the spot where the topic was before. In a loop the move with the highest number is ignored, and of equal ones that of the topic with the highest id. The topic goes back to where it was before, or below the root if that was deleted meanwhile. The next change that anyone makes to the sheet writes down what everyone sees, so an ignored move does not come back later.

**Deleting** sets the field `gone`, only on the topmost topic. Nothing is removed, so undoing it brings back what others changed in the branch, and a topic that someone moved out at the same time stays. An item exists only while the field `made` of its author is there: if the author undoes making it, fields that others changed do not make half an item.
*Consequence:* deleted content stays in the shared data until the map is shared anew. The size limit counts it.

**From an edit to small changes.** The editor and the assistant change a `Document` as they like, as with `History`. `Shared::change` compares the sheets before and after, and writes only the fields that differ. Topics that were not touched are recognized by their pointer. Entries of lists have no ids in the document, so equal ones are paired first, then connectors between the same shapes, then the rest in order.
*Rejected:* a CRDT change for each command. Every command and tool would exist twice, and one that was forgotten would lose data without anyone noticing.
*Consequence:* a change costs time in proportion to the document: for 5000 topics, less than 20 ms here and about 30 ms for a received one.

**Reading always works.** Whatever the app writes at the same time in several places gives a valid document: ranges shrink to the topics that are left, a summary over nothing becomes a subtopic, connectors to deleted shapes are not shown, and of the last two sheets, deleted at once, one stays. This matters because a refused update would part people for good.

**Broken updates.** `receive` refuses what no CyberMind app writes and then leaves the document as it was:
- A small reader checks the bytes before `yrs` gets them, and allows only the few kinds of content we use.
- The update is applied to a second copy and read there with `Sheet::validate`. Fields that nobody sees are checked too, or undoing a deletion could be refused later.
- An update that needs others that have not arrived waits outside the CRDT, up to 1000 updates and 64 MiB.
- Limits: 8 MiB for an update, 64 MiB for the data of a map without files, 100 000 topics with the deleted ones, 200 levels. What is deeper continues at the root.

Whether a map is too large depends on the order in which updates arrive, so clients could disagree about the update that crosses the limit. The server decides: it applies every update first, with the same crate, and passes on only what it accepted. `yrs` can panic on updates that contradict themselves. This is caught, but in the browser it ends the app, which is a second reason for the server to go first. The server must also tie the client id in the updates to the connection; the crate only notices when someone uses its own id.

**New fields.** `parts.rs` takes every struct of the model apart without `..`, and so do the tests. A new field or kind of sheet does not compile until someone has decided how it merges.

### D4. New ids are random in shared maps
Ids are random numbers below 2^52, so two people cannot create the same one, and JSON tools still read them exactly. Maps that are not shared keep counting.
A sheet that is shared keeps the ids it has, so links to its topics stay valid. Only new topics get random ids, and sheets without an id or with that of another sheet.

### D5. Undo takes back only one's own changes
In a shared map, undo uses the undo manager of the CRDT, limited to local changes. Snapshots stay in use elsewhere. One change is one step, and changes with the same key (typing, dragging) are one step together, as with `History`.
If someone else has changed the same field since, their value stays.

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

Sharing uploads the map once and gives ids to sheets that have none. Topics keep theirs. "Stop sharing" ends all other access and leaves the owner a normal file with the last state.

## Open Questions

- Does Pyloros accept a member check for organizations that the owner does not belong to? Until verified, owners can share only with their own organizations.
- Should invitations also be sent by mail? This needs a mail service. The first version shows a link to copy.
