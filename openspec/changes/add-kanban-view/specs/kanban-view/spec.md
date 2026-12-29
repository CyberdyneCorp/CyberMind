## ADDED Requirements

### Requirement: Tasks as cards
The board SHALL show every topic of the open mind map that is a task or has progress, once, with its title, people, due date and priority. Choosing a card SHALL be able to show the topic in the map.

#### Scenario: Map without tasks
- **WHEN** a user opens the board of a map without tasks
- **THEN** it SHALL explain how to make a topic a task

### Requirement: Columns
The user SHALL choose columns by progress (to do, in progress, done), person, priority or label. A task with several people or labels SHALL be shown in each matching column, and a task without any in a column for the rest.

#### Scenario: Task for two people
- **WHEN** the board is grouped by person and a task belongs to Ana and Ben
- **THEN** the card SHALL be shown under both names

### Requirement: Moving a card changes the topic
Dragging a card to another column SHALL change the topic accordingly as one undo step.

#### Scenario: Finish a task
- **WHEN** a user drags a card to "Done"
- **THEN** the topic SHALL be ticked off and its progress complete in the map, too

#### Scenario: Give a task to someone else
- **WHEN** the board is grouped by person and a card of Ana and Ben is dragged from Ana to Cleo
- **THEN** the task SHALL belong to Ben and Cleo
