# presenting Specification

## Purpose
Presenting a sheet to an audience: how slides are made from a map, how they are shown, and what the person who presents can do meanwhile.

## Requirements

### Requirement: Slides from the map
The app SHALL present the open sheet without preparation. There SHALL be one slide for every topic with subtopics, in the reading order of the map and also in closed branches, and the whole map at the end. A diagram SHALL be shown as a whole, with a step for each shape unless it is a sequence diagram. Presenting SHALL NOT change the document.

#### Scenario: Closed branch
- **WHEN** a user presents a map in which a branch is closed
- **THEN** the topics in that branch SHALL have their slides
- **AND** the branch SHALL still be closed afterwards

#### Scenario: Change by someone else
- **WHEN** a shared map changes while a user presents it
- **THEN** the slides SHALL show the change and the user SHALL stay at the same topic

### Requirement: One point after the other
Going on SHALL highlight the next subtopic of the slide, and after the last one open the next slide. The user SHALL choose whether later subtopics are dimmed or hidden, or all are shown at once. Going back SHALL take the same way in reverse.

#### Scenario: Back to the slide before
- **WHEN** a user goes back from the start of a slide
- **THEN** the slide before SHALL be shown with all its subtopics

### Requirement: Looks and movement
The user SHALL choose between slides and a flight over the map, between a black, midnight and light look and the theme of the map, and how the topics of a slide are arranged. The choices SHALL be kept for the next time.

#### Scenario: Going deeper
- **WHEN** the next slide belongs to a topic of the current one
- **THEN** the view SHALL zoom into that topic

### Requirement: Control during a meeting
The user SHALL be able to go to any slide from an overview, go to the slide of a topic by clicking it, let slides change by themselves, turn the screen black, point with a laser pointer, see the notes of the current topic, and see the time since the start. The controls SHALL disappear while the pointer rests. The keys of common remote controls (Page Up, Page Down, F5, full stop) SHALL work.

#### Scenario: Start in the middle
- **WHEN** a user selects a topic and presents from the selection
- **THEN** the presentation SHALL start at that topic

#### Scenario: End
- **WHEN** a user ends the presentation
- **THEN** the editor SHALL be shown as before, with the topic selected at which the presentation ended
