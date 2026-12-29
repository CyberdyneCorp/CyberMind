# entity-diagrams Specification

## Purpose
Database diagrams show entities with their attributes and how many of one belong to another, on their own sheets and as Mermaid text.

## Requirements

### Requirement: Entities and attributes
An entity SHALL have a name and a list of attributes, each with a type, a name, an optional comment and marks for primary, foreign and unique keys. Attributes SHALL be added, changed, moved and deleted one by one.

#### Scenario: Composite key
- **WHEN** a user marks two attributes as primary key
- **THEN** both SHALL show the mark

### Requirement: Cardinalities
A relationship SHALL show at each end whether it is exactly one, zero or one, one or more, or zero or more, in crow's foot notation. It SHALL be shown as identifying or non-identifying.

#### Scenario: One customer, many orders
- **WHEN** a user sets "exactly one" at Customer and "zero or more" at Order
- **THEN** the line SHALL show the matching crow's foot marks

### Requirement: Mermaid ER diagrams
The app SHALL read and write `erDiagram`. Writing and reading again SHALL give the same entities, attributes and relationships. Statements that are not understood SHALL be listed and the rest imported.

#### Scenario: Round trip
- **WHEN** a diagram with attributes, keys and comments is copied as Mermaid and pasted
- **THEN** the new sheet SHALL have the same entities, attributes and cardinalities
