## ADDED Requirements

### Requirement: Comment on a part of a map
Editors, commenters and the owner of a shared map SHALL be able to start a thread on a topic, shape or connector, and to reply. A comment SHALL show its author and time. It SHALL appear for everyone who has the map open.

#### Scenario: Comment on a shape
- **WHEN** a person comments on a shape
- **THEN** the shape SHALL show a mark with the number of open threads for everyone

#### Scenario: Viewer tries to comment
- **WHEN** the client of a viewer sends a comment
- **THEN** the server SHALL refuse it

#### Scenario: Commenter tries to edit
- **WHEN** the client of a commenter sends a change to the map
- **THEN** the server SHALL refuse it

### Requirement: Resolve threads
Everyone who may comment SHALL be able to resolve a thread and open it again. Resolved threads SHALL be hidden from the canvas and stay readable in the list.

#### Scenario: Resolved
- **WHEN** a person resolves the only thread of a topic
- **THEN** the mark on the topic SHALL disappear
- **AND** the thread SHALL be listed as resolved, with who resolved it

### Requirement: Change and delete one's own comments
A person SHALL be able to change and delete their own comments. The owner of the map SHALL be able to delete any comment. A changed comment SHALL say that it was changed.

#### Scenario: Comment of someone else
- **WHEN** a person who is not the owner tries to change or delete the comment of another person
- **THEN** the server SHALL refuse

### Requirement: Mention people
A comment SHALL be able to mention people who have access to the map. The app SHALL show them what mentions them and what is new when they open the map.

#### Scenario: Person without access
- **WHEN** a comment names an account that has no access to the map
- **THEN** the server SHALL refuse the mention with the same answer as for an account that does not exist

### Requirement: Comments of deleted parts
A thread SHALL stay readable after its topic, shape or connector was deleted, and SHALL be shown on it again when the deletion is undone.

#### Scenario: Topic is deleted
- **WHEN** a topic with an open thread is deleted
- **THEN** the thread SHALL be listed under parts that no longer exist

### Requirement: Comments are not part of the file
Comments SHALL NOT be written to map files, exports or embedded pages. Comments SHALL be deleted with the shared map. Before sharing stops, the app SHALL say that the comments will be deleted and offer to save them as Markdown.

#### Scenario: Stop sharing
- **WHEN** an owner stops sharing a map that has comments
- **THEN** the app SHALL first offer to save them
