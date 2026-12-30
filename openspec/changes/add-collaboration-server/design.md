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
- Each topic, shape and connector is a set of fields. If two people change one field at once, everyone sees the same one of the two. Changing the title and the colour of one topic at the same time keeps both. The parts of `markers`, `style`, `diagram` and `part` are fields of their own, such as `style.fill`.
- All fields are entries of one flat `yrs` map, with names such as `topic/SHEET/ID:title`. The values are JSON texts, the same as in our files.
  *Rejected:* a `yrs` map inside the map for each topic. If two people bring back the same topic, one of the two maps would replace the other with everything in it.
- Notes are shared text and merge by character. Even an empty note is there from the beginning, so two people who begin one write into the same text. Undoing a new topic leaves the empty text there, so after redo it is still the one that others wrote into.
- Labels, stickers, callouts and rows merge by entry. Each entry has a random key and an order key.
- A topic stores its place in **one** field: its parent, or that it floats, and an order key between its neighbours. Summaries belong to the topic at their end, and boundaries are items of their own with the first and last topic.
- Whoever begins to insert somewhere puts three characters from their client id into the order key. What they insert right after or before it, also in later changes, keeps the key up to these characters. So what one person inserts in a row stays together when someone else inserts at the same point.
- Pictures and attached files are sent once, stored by their SHA-256, and referenced from the map. The crate asks for them through the trait `Files`. As long as one is missing, the document has its digest as contents, and `missing_files` names it. A copy remembers every digest it showed in this way, so a topic can be cut or copied before its picture arrives. Another map does not know these digests: the app must not paste a topic with missing files there.

**Loops.** `yrs` has no order of time that everyone shares, so a place also has a number that is greater than those of all moves its author knew, and the spot where the topic was before. In a loop the move with the highest number is ignored, and of equal ones that of the topic with the highest id. The topic goes back to where it was before, or below the root if that was deleted meanwhile. The next change that anyone makes also writes down where such topics are, so they do not move or appear again later. This is no part of that person's undo step.

**Deleting** sets a field `gone-CLIENT`, only on the topmost topic. If several people delete the same topic, it is back when all of them have undone that. Nothing is removed, so undoing it brings back what others changed in the branch, and a topic that someone moved out at the same time stays. An item exists only while the field `made` of its author is there: if the author undoes making it, fields that others changed do not make half an item.
*Consequence:* deleted content stays in the shared data until the map is shared anew. The size limit counts it.

**From an edit to small changes.** The editor and the assistant change a `Document` as they like, as with `History`. `Shared::change` compares the sheets before and after, and writes only the fields that differ. Topics that were not touched are recognized by their pointer. Entries of lists have no ids in the document, so equal ones are paired first, then connectors between the same shapes, then the rest in order.
*Rejected:* a CRDT change for each command. Every command and tool would exist twice, and one that was forgotten would lose data without anyone noticing.
*Consequence:* a change costs time in proportion to the document: for 5000 topics, less than 20 ms here and about 30 ms for a received one.

**Reading always works.** Whatever the app writes at the same time in several places gives a valid document: ranges shrink to the topics that are left and grow again when others come back, a summary over nothing becomes a subtopic, connectors to deleted shapes are not shown, and of the last two sheets, deleted at once, one stays. This matters because a refused update would part people for good. What differs from the fields in this way is written down only when a change would otherwise lead to something else than its author saw.

**Sequence diagrams.** Participants and steps are topics, so they are placed, deleted and brought back like all others. What a step is (`part`) refers to participants and must fit to where the step is, which changes of others can break. After the tree is made, `Sheet::mend` of the core repairs it, the same code as when topics are pasted or deleted. It looks only at the merged tree, so everyone gets the same:
- Steps of a participant that is gone are not shown. A note across two participants stays at the other one.
- Participants return to the top, and steps below something that is no fragment to the nearest fragment around it.
- A fragment that is nested more than 100 deep continues at the top, right after the outermost one it was in. Nothing is lost, and the order stays.
- A branch is shown only in an alternative or a parallel fragment.
- An end of an activation that comes to be before its start changes places with it. An end without a start is not shown. A start without an end goes on to the end of the sequence, as in the editor.

Deleting one end of an activation, or a fragment with one of them, deletes both ends, wherever others move them meanwhile. An end moved into a fragment that someone deletes goes with it, and only the start is left.

What is not shown stays in the fields, so undoing a deletion brings back also the messages that others added meanwhile. But a hidden branch or end must not appear because of a change that has nothing to do with it, such as a new start before it. If that would happen, the change also deletes it, as part of its undo step. The same goes for all hidden steps when the sheet becomes another kind of diagram. Steps that others add at that moment are plain shapes there. Messages are never connectors, and a sequence shows no connectors.

If people turn one step into different ones at once, it can lack a field. The app never changes the sort of a step like that, except for the two ends of an activation, which have the same fields. Such a step is hidden rather than refused. Numbering is a field of the diagram, and without a kind the sheet is a map, whatever else is there.

*Rejected:* the whole step as one field. Changing the kind of a message and its recipient at once would lose one of the two.
*Rejected:* writing down repairs at once. Everyone would write them at the same time, and undoing a deletion would not bring everything back.

**Broken updates.** `receive` refuses what no CyberMind app writes and then leaves the document as it was:
- A small reader checks the bytes before `yrs` gets them, and allows only the few kinds of content we use.
- The update is applied to a second copy and read there with `Sheet::validate`. Fields that nobody sees are checked too, or undoing a deletion could be refused later.
- The same reader finds out what an update builds on or deletes. If something of that has not arrived, the update waits outside the CRDT, up to 1000 updates and 64 MiB, and is not tried before all is there. An update that nobody can complete costs almost nothing.
- Limits: 8 MiB for one change, 64 MiB for the data of a map without files, 200 000 topics, connectors, boundaries, list entries and sheets together with the deleted ones, 200 levels. What is deeper continues at the root. Undo, and catching up after offline work, can give updates of more than 8 MiB, so `receive` accepts all that fit into a map.

Whether a map is too large depends on the order in which updates arrive, so clients could disagree about the update that crosses the limit. The server decides: it applies every update first, with the same crate, and passes on only what it merged, not what waits. It asks the sender for what is missing. `yrs` can panic on updates that contradict themselves. This is caught, but in the browser it ends the app, which is a second reason for the server to go first. The server must also know whose a client id is; the crate only notices when someone uses its own id. An id belongs to the **person** who first used it in the map, not to one connection: changes made offline before a restart of the app have another id than those after it, and are sent together.
*Consequence:* after a backup was restored, the server refuses changes of others that someone's app still has. Their own are taken.

For all this the crate has `relay`, which takes several updates at once and either merges all or keeps nothing, `authors`, and `open_log`. `relay` returns only what was new, so sending everything again does not make the log longer.

**New fields.** `parts.rs` takes every struct of the model apart without `..`, and so do the tests. A new field or kind of sheet does not compile until someone has decided how it merges.

### D4. New ids are random in shared maps
Ids are random numbers below 2^52, so two people cannot create the same one, and JSON tools still read them exactly. Maps that are not shared keep counting.
A sheet that is shared keeps the ids it has, so links to its topics stay valid. Only new topics get random ids, and sheets without an id or with that of another sheet.

### D5. Undo takes back only one's own changes
Snapshots stay in use for maps that are not shared. In a shared map, a step knows the value of each field before and after it. Undo gives a field its old value back only if it still has the one from the step. If someone else has changed it since, their value stays. If two people set the same value, it counts as that of the step.
One change is one step, and changes with the same key (typing, dragging) are one step together, as with `History`. If nothing is left of a step because others have replaced all of it, undo goes on with the step before, so that one press always does something.
Notes merge by character, so the undo manager of `yrs` takes back changes inside of them.
*Rejected:* that undo manager for everything. If two people set a field at the same time and the one whose value won undoes it, the manager removes the field instead of restoring it. A topic that both had moved was then lost for everyone.
An undo that would make the map too large is refused and changes nothing.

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

The server asks through a port, `Relations`. The adapter for Pyloros needs a test installation and is not written yet. Until then, and for whoever runs the server with another OpenID Connect service, the same relations are in a table of the server's own database.
*Reason:* without it nobody could run the server or try its image. It is about 150 lines and never used together with Pyloros.
*Consequence:* there, the only source for membership of an organization is the token. Whoever leaves it loses access when their token ends, so tokens must be short. The 30 seconds of `map-sharing` need an identity service that is asked. Single members can get access without an invitation only if the server has seen them before.

### D8. Invitations instead of a user search
An owner enters an address and gets a link to pass on. It works once, for seven days, and only for an account whose **verified** address matches. The server never says whether an address has an account.
*Rejected:* searching all registered users by address, which would let anyone find out who has an account.

### D9. One crate, three layers
`domain`, `application` (use cases and ports) and `adapters` are modules of `cybermind-server`, in the style of the sister projects. Separate crates can follow if it grows.

### D10. Connection
WebSocket, one per open map. The token travels in a subprotocol and never in the address, which ends up in logs. Updates have a size limit and a rate limit. Whoever sends too often is read more slowly, so nothing is lost.
A message can have 1 MiB. Larger changes, after offline work, are uploaded with a request of their own, up to the size of a map.
*Reason:* a WebSocket message is held in memory until it is complete, and on a slow line nothing else gets through meanwhile, not even a sign of life. Uploads are few per person and may take long.
`crates/cybermind-server/PROTOCOL.md` describes all messages, requests and refusals.

### D13. One room for each open map
A room is a task on one server that holds the map as `Shared` and does one thing after the other. For changes it checks access, locks the row of the map in PostgreSQL, takes over what other servers stored, merges, stores, commits, and only then confirms and passes on. So all servers have one order of changes and decide alike about limits. If anything fails after merging, the room is thrown away and read anew, and everyone connects again.
Changes that arrive while others are stored are merged and stored together. Reading the document is what costs time, and this way 50 people cost little more than one.
A snapshot replaces the log after 1000 changes, or when the log has more than 1 MiB and half the size of the snapshot.
Every 8 seconds a room compares its number with that in the database. If the map is gone, the room closes, also when the news of it was lost. If the database has gone back, for example after a failover, the room is read anew instead of storing changes that build on ones that are gone.
PostgreSQL ends locks, statements and idle transactions after some seconds, so one server that hangs does not hold up the others.
Access is checked right before the lock, not while holding it: that would need a second connection for each change. So a change that was sent before access was withdrawn can still be stored if it waits for the lock at that moment, which takes 5 seconds at most.
*Rejected:* one server that owns each map. Requests would have to find it, and someone would have to decide when it is gone.

### D14. One change of access at a time
Accepting an invitation, changing or withdrawing access, handing over, stopping and deleting have several steps, and the relationships can be in another service. So they cannot be one transaction. Instead each takes a lock for the map in PostgreSQL, checks again, does its steps and lets go. An invitation is removed last: if something fails before, the same person can try again. Withdrawing someone's access also withdraws an invitation that they have half accepted.
Every request runs in a task that goes on when the client hangs up. A new map is marked as ready once it has an owner. Maps that are not ready after 10 minutes, because a server crashed, are deleted when someone shares the next one.
*Rejected:* undoing the grant when the invitation turns out to be gone. The undo step cannot know what others did meanwhile, and gave access back or took it away.
*Consequence:* whoever holds the lock needs a second connection to the database, so only a fourth of them may be used for locks.

### D15. Limits for each person
Whoever is signed in can do harm by asking for much and reading nothing, so all that is held in memory for a client has a limit:
- What waits for a connection has at most 512 messages and 4 MiB. The end of access has a way of its own and overtakes all that waits.
- About a thread, others hear only the comment that has changed. The first version sent the whole thread each time.
- Files are read from the database in pieces of 1 MiB as the client takes them. One person has at most 4 downloads.
- Open maps have a limit for the whole server, and one person can use a fourth of it. The map counts for whoever opened it.
- The server measures how long it works on the changes of a person. Above half a processor in the long run they have to wait. What is stored already is confirmed without locking or reading the map.
- What one person shares is limited in bytes. It is counted under a lock, so uploads at the same time cannot get past it.
*Rejected:* limits by the number of messages alone. One message can cost a thousand times as much as another.

### D11. Comments are kept beside the map, not in it
A thread names the topic, shape or connector it belongs to. Threads live in their own tables, and new ones reach open apps through the same connection. They are not part of the CRDT, so a third role can comment without the right to edit, and a map file that is passed on does not carry a private discussion.
The relationship model gets `commenter` and `commenter_org` between viewer and editor. Editors and the owner can comment too.
*Rejected:* comments as fields of a topic. Everyone who may comment would then need the right to change the map.

### D12. Mentions only reach people with access
The list of people to mention holds those who can open the map. For access through an organization it holds members who have opened the map before, so nobody learns the member list from it.

### D16. The app has a crate for shared maps, and the editor does not know the difference
`cybermind-live` holds an open shared map (`Live`) without a clock, a network or a window: it takes what was heard and says what is to be sent. So all orders of events can be tested. Requests and the connection are beside it.
The editor changes its document through `Book`, which is either `History` or `Live`. After a change by others it finds its selection again by the names of the parts, because positions in lists move.

### D17. One's own map is put aside
Opening a shared map puts the user's own one aside, with its undo steps and file, and closing brings it back. A map that was just shared starts with an empty undo list.
A shared map is part of the stored session, with the changes that the server does not have yet, so they survive a restart.

### D18. Suggestions of the assistant are a draft
They are made in a copy that only this person sees. Changes of others go into the draft too. Keeping it makes one change of all of them.

### D19. Address and token come from outside until there is a sign-in
The address of the server is in the web page or the environment, and so is the token, see `site/docs/src/sharing.md`. Without them nothing in the app mentions sharing. The sign-in of `add-cloud-storage` replaces the token.
The app accepts plain HTTP only for this computer, so a wrong setting cannot send a token in the clear.

## Risks / Trade-offs

- The operator can read shared maps → said plainly in the share dialog and the README; encrypted disks and backups are the operator's task.
- Several server processes → they tell each other through PostgreSQL notifications that there is something new, and read it from the tables, so no other service is needed. PostgreSQL commits transactions with notifications one after the other: in a measurement, 450 instead of 2900 per second. So notifications about changes and people are collected and sent after the commit. One can get lost if a server crashes in between, so every room also looks by itself every 8 seconds. Measure before adding Redis.
- Memory → an open map is held in memory, twice and together with its fields, on every server where someone has it open. That was measured as 7 to 25 times the stored size, so the largest maps can need more than 1 GB. There is a limit for all together (D15).
- Growth of the update log → compaction, with a test that the compacted map equals the original.
- A hostile client sends a broken tree → the server applies each update to a copy and checks it with the core before passing it on.

## Migration Plan

Sharing uploads the map once and gives ids to sheets that have none. Topics keep theirs. "Stop sharing" ends all other access and leaves the owner a normal file with the last state.

## Open Questions

- How do tokens of Pyloros name the organization, and do access tokens hold the verified address? The server reads `org_id` (can be changed in its settings), `email` and `email_verified`. To be checked with a test installation.
- Does Pyloros accept a member check for organizations that the owner does not belong to? Until verified, owners can share only with their own organizations.
- Should invitations also be sent by mail? This needs a mail service. The first version shows a link to copy.
