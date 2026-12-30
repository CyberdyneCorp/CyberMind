## ADDED Requirements

### Requirement: Changes appear for everyone
Changes to a shared map SHALL appear for everyone who has it open. All SHALL end up with the same map, whatever the order in which changes arrive.

#### Scenario: Different fields of one topic
- **WHEN** one person renames a topic while another changes its colour
- **THEN** both changes SHALL be kept

#### Scenario: Two people add a topic
- **WHEN** two people add a subtopic to the same topic at the same moment
- **THEN** both topics SHALL be there, in the same order for everyone

#### Scenario: Moves that would form a loop
- **WHEN** one person moves A under B while another moves B under A
- **THEN** everyone SHALL see the same valid map with both topics

#### Scenario: Edit in a deleted branch
- **WHEN** one person deletes a branch while another edits a topic in it
- **THEN** the branch SHALL be deleted for everyone
- **AND** undoing the deletion SHALL bring the edit back too

### Requirement: Sequence diagrams stay sound
Whatever people change in a sequence diagram at the same time, everyone SHALL see the same sequence, in which every message, note and activation belongs to participants that are there. Changes that do not fit together SHALL be repaired, not refused.

#### Scenario: Message to a deleted participant
- **WHEN** one person deletes a participant while another adds a message to it and a note across it and a second participant
- **THEN** the message SHALL NOT be shown, and the note SHALL be at the second participant
- **AND** undoing the deletion SHALL bring back the message, and the note across both

#### Scenario: Half of an activation is deleted
- **WHEN** one person deletes the start of an activation while another moves its end
- **THEN** both ends SHALL be deleted
- **AND** undoing the deletion SHALL bring back both, with the end where it was moved to

#### Scenario: Ends of an activation cross
- **WHEN** two people move the start and the end of an activation so that the end comes first
- **THEN** the two SHALL change places

#### Scenario: Branch in another fragment
- **WHEN** one person turns an alternative into a loop while another adds a branch to it
- **THEN** the branch SHALL NOT be shown, and all other steps SHALL stay

#### Scenario: Fragments nested too deeply
- **WHEN** two people move fragments into each other so that they are nested deeper than the limit together
- **THEN** what is too deep SHALL follow after the outermost fragment, with all of its steps

### Requirement: See the others
The app SHALL show who has the map open and what they have selected. Someone who leaves SHALL disappear after at most 30 seconds.

#### Scenario: Two people in one map
- **WHEN** a person selects a topic
- **THEN** the others SHALL see the selection with that person's name and colour

#### Scenario: Changes of others elsewhere
- **WHEN** others add, move or delete parts of the map while a person works in it
- **THEN** that person's sheet, selection and cursor in a text SHALL stay with what they were on, as long as it exists

### Requirement: Work without a connection
A person SHALL be able to go on editing a shared map that is open while the connection is lost, also after a restart of the desktop app. Their changes SHALL be merged when the connection is back.

#### Scenario: Access ended meanwhile
- **WHEN** a person edited without a connection and lost their right to edit meanwhile
- **THEN** their changes SHALL NOT reach the shared map
- **AND** the app SHALL offer to keep them as a copy

### Requirement: Undo one's own changes
Undo and redo in a shared map SHALL affect only the person's own changes.

#### Scenario: Someone else edited after me
- **WHEN** a person adds a topic, another person renames a different one, and the first person presses undo
- **THEN** only the added topic SHALL be taken back

#### Scenario: Two people changed the same thing
- **WHEN** two people move the same topic at the same moment, and the one whose move everyone sees presses undo
- **THEN** the topic SHALL be back where it was before that move

### Requirement: Viewers cannot change the map
Viewers SHALL see changes as they happen. The app SHALL offer them no editing, and the server SHALL refuse changes from them.

#### Scenario: Modified client
- **WHEN** the client of a viewer sends a change anyway
- **THEN** the server SHALL refuse it and nobody SHALL see it

### Requirement: Assistant in shared maps
Changes made by a person's assistant SHALL count as that person's changes. The others SHALL see them only after the person has kept them.

#### Scenario: Discarded suggestion
- **WHEN** a person discards the changes of their assistant
- **THEN** the others SHALL have seen nothing of them
