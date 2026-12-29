# mermaid-diagrams Specification

## Purpose
Exchange diagrams with other tools as Mermaid text, in both directions and without silent losses.

## Requirements

### Requirement: Read Mermaid flowcharts
The app SHALL turn Mermaid `flowchart` and `graph` text into a diagram sheet, from a file, from pasted text, or from a code block in Markdown. It SHALL understand directions, shapes, connector styles, labels, chains, subgraphs and colours of nodes.

#### Scenario: Paste a flowchart
- **WHEN** a user pastes `flowchart LR` with `A[Start] --> B{Ready?}` and `B -- yes --> C[Go]`
- **THEN** a sheet SHALL show three shapes from left to right, and the label "yes" on the second connector

#### Scenario: Statement that is not understood
- **WHEN** the text has a statement that CyberMind does not support, such as `click`
- **THEN** the rest SHALL be imported
- **AND** the user SHALL see which lines were left out

#### Scenario: Text that is not valid
- **WHEN** the text cannot be read as a diagram
- **THEN** nothing SHALL be created
- **AND** the message SHALL name the line

### Requirement: Write Mermaid flowcharts
Flowcharts and concept maps SHALL export as Mermaid text that Mermaid accepts. Reading the text again SHALL give the same shapes, connectors, labels and groups. The export SHALL say that notes, pictures and positions set by hand are not included.

#### Scenario: Title with special characters
- **WHEN** a title contains quotes, brackets or a line break
- **THEN** the exported text SHALL be valid Mermaid
- **AND** reading it again SHALL give the same title

### Requirement: Copy as Mermaid
A user SHALL be able to copy the open diagram, or the selected shapes, as Mermaid text.

#### Scenario: Copy a selection
- **WHEN** a user copies two joined shapes of a larger diagram as Mermaid
- **THEN** the text SHALL hold only these shapes and the connectors between them
