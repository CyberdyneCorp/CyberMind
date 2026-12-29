# concept-maps Specification

## Purpose
Show how ideas relate through labelled links, without one of them having to be the central one.

## Requirements

### Requirement: Labelled links between ideas
A concept map SHALL join ideas with labelled links. An idea SHALL be able to have any number of links in both directions, and no idea SHALL have to be the central one.

#### Scenario: Idea with two origins
- **WHEN** a user links both "Sun" and "Water" to "Plant growth"
- **THEN** both links SHALL be shown with their own labels

#### Scenario: Label right after linking
- **WHEN** a user draws a link in a concept map
- **THEN** its label SHALL be ready for typing

### Requirement: Concept map from a mind map
A user SHALL be able to turn a mind map into a new concept map sheet. Its relationships SHALL become links with their labels, and the mind map SHALL stay as it was.

#### Scenario: Relationships are kept
- **WHEN** a mind map with a relationship titled "depends on" is turned into a concept map
- **THEN** the concept map SHALL have a link labelled "depends on" between the same ideas
