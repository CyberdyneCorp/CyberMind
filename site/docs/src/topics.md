# Topics

Everything in a map is a topic. One is the central topic, all others are below it or [float](#floating-topics) beside it.

## Add

| | Shortcut |
|---|---|
| Subtopic | <kbd>Tab</kbd> or <kbd>Insert</kbd> |
| Topic after this one | <kbd>Enter</kbd> |
| Topic before this one | <kbd>Shift</kbd>+<kbd>Enter</kbd> |
| Topic between this one and its parent | <kbd>Cmd/Ctrl</kbd>+<kbd>Enter</kbd> |
| Floating topic | <kbd>Cmd/Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Enter</kbd>, or double-click empty space |

You can also paste. Every line of a text becomes a topic, and indented lines become subtopics. Lists in
[Markdown](markdown.md) work as well.

## Edit the title

Press <kbd>Space</kbd> or <kbd>F2</kbd>, or double-click the topic.

- <kbd>Enter</kbd> ends the title.
- <kbd>Shift</kbd>+<kbd>Enter</kbd> or <kbd>Alt</kbd>+<kbd>Enter</kbd> starts a new line in it.
- <kbd>Tab</kbd> ends it and adds a subtopic.
- <kbd>Esc</kbd> brings back the old title.

Titles can contain [equations](images.md#equations).

## Select

- Click a topic, or move with the arrow keys.
- <kbd>Shift</kbd>-click or <kbd>Cmd/Ctrl</kbd>-click adds a topic to the selection.
- <kbd>Shift</kbd>+<kbd>Up</kbd> and <kbd>Shift</kbd>+<kbd>Down</kbd> extend the selection.
- Hold <kbd>Shift</kbd> or <kbd>Cmd/Ctrl</kbd> and drag over empty space to select everything in a rectangle.

Colours, markers and most other settings change all selected topics together.

## Move

Drag a topic to one of these places. After a moment the map shows how it will be; let go to keep it, or press
<kbd>Esc</kbd> to leave everything as it was. A label at the pointer says what letting go does.

- The middle of another topic: it becomes a subtopic there.
- The edge of another topic: it goes before or after it.
- Empty space: it stays there with everything below it, still connected to its parent. Nothing else moves.
- Empty space with <kbd>Alt</kbd> held (<kbd>Option</kbd> on a Mac): it leaves its parent and becomes a [floating topic](#floating-topics).

**Back to Automatic Place** in the menu of a topic undoes a place chosen by hand. Cells of tables and summaries have fixed places,
so they always become floating. XMind files do not keep these places.

<kbd>Alt</kbd>+<kbd>Up</kbd> and <kbd>Alt</kbd>+<kbd>Down</kbd> change the order from the keyboard. **Sort Subtopics
A–Z** in the menu of a topic sorts what is directly below it. Sorting removes the
[frames and summaries](connections.md) of these subtopics, because they belong to neighbours.

## Copy

<kbd>Cmd/Ctrl</kbd>+<kbd>C</kbd>, <kbd>X</kbd> and <kbd>V</kbd> copy, cut and paste topics with everything below them.
<kbd>Cmd/Ctrl</kbd>+<kbd>D</kbd> puts a copy next to the original. Other programs receive the topics as indented text.

## Delete

<kbd>Delete</kbd> removes a topic with everything below it. <kbd>Cmd/Ctrl</kbd>+<kbd>Backspace</kbd> removes only the
topic and gives its subtopics to its parent.

## Floating topics

A floating topic has no parent and stays where you put it. It can have subtopics. Drag it onto a topic to make it a part
of the tree, or choose **Detach from Parent** in the menu of any topic to set it free. The central topic stays where it is.

## What a topic can hold

- a [shape, colours and text style](themes.md#one-topic)
- a [to-do, dates, priority, progress, flags and stickers](tasks.md)
- [labels and people](tasks.md#labels-and-people)
- a [note](notes.md), a [link or an attached file](notes.md#links)
- an [image and equations](images.md)
- [callouts](connections.md#callouts)
