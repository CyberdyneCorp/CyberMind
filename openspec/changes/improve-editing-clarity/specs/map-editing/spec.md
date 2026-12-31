## ADDED Requirements

### Requirement: Moving without changing the hierarchy
Dragging a topic of a map to empty space SHALL move it with everything below it and keep its parent, its order and its line. No other topic SHALL move. The place SHALL be kept in the file and when several people edit the map, and end when the topic gets another parent or place in the order. A command SHALL bring it back to its automatic place. Cells of tables and summaries, which have fixed places, SHALL become floating instead.

#### Scenario: Topic dragged to empty space
- **WHEN** a user drags a topic with a parent to empty space
- **THEN** it SHALL stay there, connected to the same parent
- **AND** undo SHALL bring back its place

### Requirement: Detaching on purpose
A topic SHALL become floating only when the user holds Alt while dropping it in empty space, or uses a command for it.

#### Scenario: Drop with Alt
- **WHEN** a user holds Alt and drops a topic in empty space
- **THEN** it SHALL have no parent and stay where it was dropped

### Requirement: Naming the result of a drag
While topics are dragged, a label at the pointer SHALL say what letting go does: move into a topic, change the order, move and keep the parent, or detach.

#### Scenario: Over another topic
- **WHEN** a dragged topic is over the middle of another one
- **THEN** the label SHALL name that topic as the new parent before the map makes room

### Requirement: Stable sides
The side of a branch in a mind map SHALL depend only on the topics and their order, not on what they show or whether they are closed.

#### Scenario: Callout added
- **WHEN** a user adds a callout, note or image to a topic
- **THEN** every branch SHALL stay on its side

### Requirement: Relationships beside topics
A relationship and its title SHALL avoid topics that it does not connect, if there is a way nearby. The user SHALL be able to bend it by dragging the line or its title. The bend SHALL stay in other structures, in the file and in exports, and a command SHALL remove it.

#### Scenario: Topic in between
- **WHEN** a relationship connects two topics with a third one between them
- **THEN** the line and its title SHALL not cover the third one

### Requirement: Typing in view
While a title is typed, the topic and the field SHALL stay in the visible part of the map if they fit in it.

#### Scenario: Equation at the edge
- **WHEN** a user types an equation in a topic at the edge of the window
- **THEN** the map SHALL move so that the topic and the field are visible

### Requirement: Truthful menus
Menus SHALL name the keys that work, and leave out commands that do nothing in the open sheet. While a dialog is open, commands of the map SHALL do nothing.

#### Scenario: Key behind a dialog
- **WHEN** a user presses Tab while a dialog is open
- **THEN** the map SHALL not change
