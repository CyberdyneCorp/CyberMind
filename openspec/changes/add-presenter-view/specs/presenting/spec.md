## ADDED Requirements

### Requirement: Presenter view
In the desktop app, the user SHALL be able to show the slides in a window of their own, which SHALL contain nothing but the slide and the progress. It SHALL open on another screen than the main window if there is one. The main window SHALL then show the current slide, what comes next, the notes and the time since the start. The choice SHALL be kept for the next time.

#### Scenario: Notes stay private
- **WHEN** a user presents with the presenter view
- **THEN** the notes, the overview and the controls SHALL be shown only in the main window

#### Scenario: Pointing
- **WHEN** the user moves the laser pointer over the slide in the main window
- **THEN** it SHALL be shown at the same place of the slide in the window of the audience

#### Scenario: Closing the window of the audience
- **WHEN** the window of the audience is closed
- **THEN** the presentation SHALL end and the editor SHALL be shown again

### Requirement: Drawing on slides
The user SHALL be able to draw on a slide with a pen in several colours, take back the last line and erase all lines of the slide. The lines SHALL be shown again when the user returns to the slide, and SHALL NOT become part of the document.

#### Scenario: Another slide
- **WHEN** a user draws on a slide, goes on to another slide and comes back
- **THEN** the lines SHALL be shown on the first slide only

### Requirement: Controls under the pointer
The controls SHALL NOT disappear while the pointer is on them.

#### Scenario: Resting on a button
- **WHEN** the pointer rests on the controls for longer than they are usually shown
- **THEN** they SHALL still be shown
