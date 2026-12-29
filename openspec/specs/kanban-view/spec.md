# kanban-view Specification

## Purpose
The task board shows the tasks of a sheet as cards in columns, so that people can plan and move work without leaving the map.

## Requirements

### Requirement: Tasks as cards
The board SHALL show every topic of the open sheet that is a to-do or has progress, with its title, people, due date and priority. This includes topics in closed branches and shapes of diagrams. A focused branch SHALL limit the board to it. Choosing a card SHALL be able to show the topic in the map.

#### Scenario: Map without tasks
- **WHEN** a user opens the board of a map without tasks
- **THEN** it SHALL explain how to make a topic a task

#### Scenario: From the card to the map
- **WHEN** a user double-clicks the card of a topic in a closed branch
- **THEN** the map SHALL open the branch and show the topic selected

### Requirement: Columns
The user SHALL choose columns by progress (to do, in progress, done), person, priority or label. A task with several people or labels SHALL be shown in each matching column, and a task without any in a column for the rest. With other columns, a task SHALL be shown once. Cards SHALL be in the reading order of the map.

#### Scenario: Task for two people
- **WHEN** the board is grouped by person and a task belongs to Ana and Ben
- **THEN** the card SHALL be shown under both names

### Requirement: Moving a card changes the topic
Dragging a card to another column, or moving it there with the keyboard, SHALL change the topic accordingly as one undo step. Afterwards the card SHALL be in that column.

#### Scenario: Finish a task
- **WHEN** a user drags a card to "Done"
- **THEN** the topic SHALL be ticked off and its progress complete in the map, too

#### Scenario: Give a task to someone else
- **WHEN** the board is grouped by person and a card of Ana and Ben is dragged from Ana to Cleo
- **THEN** the task SHALL belong to Ben and Cleo

#### Scenario: Take a task from everyone
- **WHEN** the board is grouped by person and a card of Ana and Ben is dragged from Ana to the column for the rest
- **THEN** the task SHALL belong to nobody

#### Scenario: Keyboard
- **WHEN** a user chooses a card with the arrow keys and moves it one column to the right
- **THEN** the topic SHALL change as if the card had been dragged, and the card SHALL stay chosen

### Requirement: Boards can be exported
The board SHALL be exported as a picture, as PDF and as Mermaid `kanban` text, grouped as on screen. Real Mermaid SHALL show every title as it is in the map, whatever signs it contains.

#### Scenario: Signs with a meaning in Mermaid
- **WHEN** a task is called `"a" *b* _c_ #1` and is exported as Mermaid
- **THEN** the card in the rendered board SHALL say the same

#### Scenario: Backslashes
- **WHEN** a task is called `\\server\share \*.txt` and is exported as Mermaid
- **THEN** the card in the rendered board SHALL have all of its backslashes

#### Scenario: Nothing to export
- **WHEN** a sheet has no tasks and a board is exported
- **THEN** the export SHALL be refused with an explanation

#### Scenario: Thousands of people
- **WHEN** a task belongs to so many people that the Mermaid text of the board by person would exceed 16 MB
- **THEN** that export SHALL be refused with an explanation, and the board SHALL still open without a noticeable wait
