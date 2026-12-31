# Working with diagrams

A diagram is a sheet of its own beside the maps. There are six kinds: [flowchart](flowcharts.md),
[concept map](concept-maps.md), [state diagram](state-diagrams.md), [database diagram](database-diagrams.md),
[class diagram](class-diagrams.md) and [sequence diagram](sequence-diagrams.md). Sequence diagrams have rules of their
own; the rest of this page is about the other five.

## Begin

- Click **+** beside the sheet tabs and choose a kind. For a flowchart press
  <kbd>Cmd/Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F</kbd>.
- Or start a new file from a diagram [template](structures.md#templates).
- Or paste [Mermaid](mermaid.md) text. It becomes a new sheet.
- Or make one from a map: **Turn Into Flowchart** in the menu of a topic uses its branch, and
  **Turn Map Into Concept Map** uses the whole map. The map stays as it was.

## Add and connect shapes

| To | Do this |
|---|---|
| Add the next shape, already connected | <kbd>Tab</kbd>. With a group selected, it adds a separate shape inside the group, and in state diagrams a connected one |
| Add another one after the same shape | <kbd>Enter</kbd> |
| Add another branch to a decision in a flowchart | Select it and press <kbd>Alt</kbd>+<kbd>E</kbd> |
| Add a separate shape | Double-click empty space |
| Connect two shapes | Drag from a dot around the first to the second, or select both and press <kbd>Cmd/Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd> |
| Connect to a new shape | Drag from a dot and drop on empty space |
| Label a connector | Double-click it |

Titles are edited as in [maps](topics.md#edit-the-title). Shapes can hold notes, links, images, equations, to-dos and labels
like topics.

## Arrange

Shapes arrange themselves. A shape that you drag stays where you put it, while the others go on arranging themselves.
**Tidy Up** (<kbd>Alt</kbd>+<kbd>U</kbd>) forgets all places set by hand.

The **Diagram** tab on the right has the direction: down, right, up or left. It can also line up two or more selected
shapes, and distribute three or more evenly. While you drag one shape, it snaps to the middle of others.

Drag the handle at the corner of a shape to change its size. Double-click the handle, or click **Fit to Contents** in the
**Style** tab, to undo that.

## Connectors

Select a connector to change it in the **Style** tab:

- **Line**: solid, dashed or thick. Database and class diagrams have no thick lines.
- **Route**: curved, straight or right-angled
- **Start** and **End**: which marks are offered depends on the kind of diagram
- **Reverse Direction**

A connector can also lead from a shape to itself.

## Groups

Select shapes and press <kbd>Cmd/Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>B</kbd> to put a titled frame around them. Drag a shape
into a group or out of it. Groups can contain groups. <kbd>Cmd/Ctrl</kbd>+<kbd>Backspace</kbd> takes a group apart and
keeps its shapes. Database diagrams have no groups.

## Take it elsewhere

**Copy** gives other programs the selected shapes as Mermaid text, and **Copy as Mermaid** in the command palette the
whole diagram, or only the selected shapes if there are some. Diagrams export as pictures, PDF, web page, Word, PowerPoint, Mermaid and Markdown. See
[File formats](formats.md).
