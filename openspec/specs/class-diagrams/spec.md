# class-diagrams Specification

## Purpose
Class diagrams show classes with their members and relations, on their own sheets and as Mermaid text.

## Requirements

### Requirement: Classes and members
A class SHALL have a name, an optional stereotype, attributes and methods. Members SHALL show their visibility and whether they are static or abstract.

#### Scenario: Interface
- **WHEN** a user gives a class the stereotype "interface"
- **THEN** it SHALL be shown above the name

### Requirement: Class relations
Classes SHALL be joined by inheritance, realization, composition, aggregation, association or dependency, each with its own line and end. Relations SHALL support a label and multiplicities at both ends.

#### Scenario: Composition
- **WHEN** a user joins Order and Line by composition with "1" and "*"
- **THEN** the line SHALL have a filled diamond at Order and both multiplicities

### Requirement: Mermaid class diagrams
The app SHALL read and write `classDiagram`. Writing and reading again SHALL give the same classes, members and relations. Statements that are not understood SHALL be listed and the rest imported.

#### Scenario: Generic type
- **WHEN** a user pastes a class named `List~T~`
- **THEN** the class SHALL be shown as `List<T>`
- **AND** it SHALL be written so that Mermaid shows `List<T>` too
