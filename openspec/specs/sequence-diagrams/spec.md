# sequence-diagrams Specification

## Purpose
Sequence diagrams show who sends what to whom and in which order, on their own sheets and as Mermaid text.

## Requirements

### Requirement: Participants and messages
A sequence diagram SHALL show participants and actors from left to right and messages in order from top to bottom. A message SHALL be a call, a reply, an asynchronous message or a lost message, and SHALL be able to go to its own sender. Messages SHALL be numbered if the user wants it.

#### Scenario: Move a message
- **WHEN** a user drags a message above the one before it
- **THEN** the order and the numbers SHALL change to match

#### Scenario: Delete a participant
- **WHEN** a user deletes a participant that has messages
- **THEN** these messages SHALL be deleted with it
- **AND** one undo SHALL bring all of them back

### Requirement: Activations, notes and fragments
The diagram SHALL support activations, notes beside or across participants, and fragments for loops, alternatives, options, parallel steps and breaks. Fragments SHALL be able to contain fragments, at most 100 deep. No edit SHALL leave the end of an activation without its start, or make a diagram that cannot be opened again.

#### Scenario: Alternative with two branches
- **WHEN** a user adds an alternative with the branches "in stock" and "sold out"
- **THEN** a frame SHALL surround the steps of both branches, with a line and a title for each

#### Scenario: Move the end of an activation above its start
- **WHEN** a user drags the end of an activation above the step where it starts
- **THEN** the activation SHALL go from there to where it started before

#### Scenario: Branches of two fragments
- **WHEN** a user drags selected branches of two alternatives
- **THEN** both SHALL stay in their own fragments

### Requirement: Mermaid sequence diagrams
The app SHALL read and write `sequenceDiagram`. Writing and reading again SHALL give the same participants and steps. Statements that are not understood SHALL be listed and the rest imported.

#### Scenario: Round trip with nesting
- **WHEN** a diagram with a loop inside an alternative is copied as Mermaid and pasted
- **THEN** the new sheet SHALL have the same steps in the same fragments
