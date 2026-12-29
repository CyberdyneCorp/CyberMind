# diagram-sheets Specification

## Purpose
Let a file hold diagrams beside mind maps, with shapes, connectors, groups, automatic layout, exports and access for AI assistants.

## Requirements

### Requirement: Diagram sheets beside mind maps
A file SHALL be able to hold mind map sheets and diagram sheets in any order. A new sheet SHALL let the user choose its kind.

#### Scenario: Mixed file
- **WHEN** a user adds a flowchart to a file with a mind map, saves it and opens it again
- **THEN** both sheets SHALL be as they were saved

#### Scenario: File from an earlier version
- **WHEN** a user opens a file of format version 2
- **THEN** every sheet SHALL open as a mind map with nothing lost

### Requirement: Content of shapes
A shape SHALL be able to hold the same content as a topic: a title with equations, a note, a link, a picture, labels, markers and its own colours.

#### Scenario: Equation in a decision
- **WHEN** a user types `Is $x > 0$?` as the title of a decision
- **THEN** the shape SHALL show the equation and grow to fit it

### Requirement: Connectors
A connector SHALL join two shapes, or a shape to itself, and SHALL follow them when they move or change size. It SHALL support a label, a solid, dashed or thick line, a mark at each end, and a straight, curved or right-angled route. Several connectors between the same shapes SHALL be told apart on the canvas.

#### Scenario: Moving a joined shape
- **WHEN** a user moves a shape that has connectors
- **THEN** each connector SHALL still end at the edge of the shape

#### Scenario: Deleting a joined shape
- **WHEN** a user deletes a shape
- **THEN** its connectors SHALL be deleted with it
- **AND** one undo SHALL bring all of them back

### Requirement: Groups
Shapes SHALL be able to belong to a titled group, and groups SHALL be able to contain groups. Moving a group SHALL move everything in it.

#### Scenario: Group cannot contain itself
- **WHEN** a user drags a group into a group that is inside it
- **THEN** nothing SHALL change

### Requirement: Automatic layout
Shapes that were not placed by hand SHALL be arranged automatically from top to bottom, bottom to top, left to right or right to left. The same diagram SHALL always get the same layout, and shapes SHALL NOT overlap. "Tidy Up" SHALL arrange all shapes again as one undo step.

#### Scenario: Diagram with a loop
- **WHEN** a diagram contains a connector back to an earlier step
- **THEN** the layout SHALL finish and show every shape and connector

#### Scenario: Shape placed by hand
- **WHEN** a user has moved a shape and then adds another
- **THEN** the moved shape SHALL stay where it was put

### Requirement: Editing with keyboard and pointer
The editor SHALL let a user add a shape joined to the selected one, draw a connector by dragging from the edge of a shape, select several shapes, move, resize, align, copy, paste and delete them, and undo each action.

#### Scenario: Next step by keyboard
- **WHEN** a shape is selected and the user presses Tab
- **THEN** a new joined shape SHALL appear with its title ready for typing

### Requirement: Links to sheets
A topic or shape SHALL be able to link to another sheet of the file. Following the link SHALL open that sheet.

#### Scenario: Linked sheet was deleted
- **WHEN** a user follows a link to a sheet that no longer exists
- **THEN** the app SHALL say so and stay on the current sheet

### Requirement: Export of diagrams
Diagram sheets SHALL export as SVG, PNG, PDF and web page, as pictures in Word, PowerPoint and XMind files, and as a Mermaid code block in Markdown. Formats that hold only an outline SHALL NOT be offered for a diagram sheet.

#### Scenario: Diagram in an XMind file
- **WHEN** a file with a mind map and a flowchart is exported to XMind
- **THEN** the flowchart SHALL be a sheet that shows it as a picture
- **AND** the user SHALL be told that it cannot be edited in XMind

### Requirement: Diagrams for AI assistants
Assistants SHALL be able to read and change a diagram as Mermaid text, in the app and through MCP. Changes SHALL be marked until the user keeps or discards them, as in mind maps. Shapes that keep their id SHALL keep their position, note and style.

#### Scenario: Assistant adds a step
- **WHEN** an assistant writes back a diagram with one more step
- **THEN** only the new shape and its connectors SHALL be marked as added

#### Scenario: Invalid diagram text
- **WHEN** an assistant writes text that is not a valid diagram
- **THEN** the diagram SHALL stay as it was
- **AND** the answer SHALL name the line that is wrong
