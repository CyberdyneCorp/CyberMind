## ADDED Requirements

### Requirement: Another branch
A command SHALL add another shape after the selected one, with a connector, however many it has already.

#### Scenario: Decision
- **WHEN** a user adds a branch to a decision with two connectors
- **THEN** a third connector SHALL lead to a new shape

### Requirement: Titles of lanes stay readable
Connectors that enter or leave a lane through its title SHALL go straight there and pass behind the text. Tidying up SHALL leave room for them to bend before it.

#### Scenario: Shape in a lane below others
- **WHEN** a connector comes from a shape above the lane
- **THEN** its bends and its label SHALL be outside the title of the lane
