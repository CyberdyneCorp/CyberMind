## 1. Merging
- [x] 1.1 `cybermind-sync`: document to CRDT and back without loss, for maps and diagrams
- [x] 1.2 Random ids, order keys and the rule for loops
- [x] 1.3 Randomized test: several clients edit offline in any order and end up equal, with a valid tree
- [x] 1.4 Undo of own changes

## 2. Server
- [x] 2.1 Crate with layers, settings, health check, migrations and structured logs without map content
- [x] 2.2 Token check and relationship checks that refuse when there is no answer; fakes for tests
- [ ] 2.3 Relationship model and a setup script that can be run again; the adapter for Pyloros (needs a test installation; until then the relations are in the server's database, design D7)
- [x] 2.4 Share, invite, change and withdraw access, each with a test for the denied case
- [x] 2.5 WebSocket relay, storage, compaction and limits
- [x] 2.6 Pictures and attached files
- [x] 2.7 Comments: threads, replies, mentions, resolving, each with a test for the denied case

## 3. App
- [x] 3.1 Share dialog and joining by invitation
- [x] 3.2 Live changes, people and selections, connection state, offline work
- [x] 3.3 Private assistant changes in shared maps
- [x] 3.4 "Stop sharing"
- [ ] 3.5 Comments: marks on the canvas, a panel with threads, what is new since the last visit
- [ ] 3.6 Versions in Rustdrive (needs `add-cloud-storage`)
- [ ] 3.7 Sign-in instead of a token from outside (needs `add-cloud-storage`)

## 4. Finish
- [x] 4.1 Container image, compose file for self-hosting, backup and restore instructions
- [x] 4.2 Load test with many maps and many people in one map
- [x] 4.3 Security review of access checks, invitations and limits
- [ ] 4.4 README and privacy text
