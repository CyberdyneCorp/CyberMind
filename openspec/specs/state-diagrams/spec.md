# state-diagrams Specification

## Purpose
State diagrams show what something can be and what changes it, on their own sheets and as Mermaid text.

## Requirements

### Requirement: States and transitions
A state diagram SHALL offer states, start and end points, choices, forks and joins, notes, and labelled transitions, including one from a state to itself. A state SHALL be able to contain other states.

#### Scenario: Nested states
- **WHEN** a user drags a state into another state
- **THEN** the outer state SHALL surround it and grow as needed

### Requirement: Mermaid state diagrams
The app SHALL read and write `stateDiagram-v2`. Writing and reading again SHALL give the same states and transitions. Statements that are not understood SHALL be listed and the rest imported.

#### Scenario: Start and end
- **WHEN** a user pastes `[*] --> Idle` and `Idle --> [*]`
- **THEN** the sheet SHALL show a start point, the state "Idle" and an end point
