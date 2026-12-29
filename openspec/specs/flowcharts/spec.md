# flowcharts Specification

## Purpose
Draw processes with the usual flowchart shapes and swimlanes, from scratch or from a branch of a mind map.

## Requirements

### Requirement: Flowchart shapes
A flowchart SHALL offer shapes for process, decision, start and end, input and output, database, document, subprocess, preparation, connection point and note. Changing the shape of a step SHALL keep its content and connectors.

#### Scenario: Step becomes a decision
- **WHEN** a user changes a process to a decision
- **THEN** its title and connectors SHALL stay

### Requirement: Swimlanes
A flowchart SHALL be able to have lanes along its direction, each with a title. Every shape in a lane SHALL be drawn inside it. Dragging a shape to another lane SHALL move it there.

#### Scenario: Handing work over
- **WHEN** a connector joins shapes in two lanes
- **THEN** both shapes SHALL stay in their lanes and the connector SHALL cross the border

### Requirement: Flowchart from a branch
A user SHALL be able to turn a branch of a mind map into a new flowchart sheet. The mind map SHALL stay as it was.

#### Scenario: Turn a branch into a flowchart
- **WHEN** a user picks "Turn Into Flowchart" on a topic with subtopics
- **THEN** a new sheet SHALL hold one shape per topic, joined from parent to child
- **AND** the topic SHALL link to the new sheet, unless it already has a link
