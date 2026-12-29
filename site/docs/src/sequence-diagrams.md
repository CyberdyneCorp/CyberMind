# Sequence diagrams

A sequence diagram shows who sends what to whom, and in which order. Participants stand side by side, and time runs from
top to bottom.

{{#include generated/figure-checkout.md}}

```text
{{#include ../examples/checkout.mmd}}
```

## Add participants and messages

| To | Do this |
|---|---|
| Add the next participant | <kbd>Enter</kbd> on a participant |
| Send a message | <kbd>Tab</kbd> on the sender, or drag from one lifeline to another, or double-click between them |
| Answer a message | <kbd>Tab</kbd> on the message |
| Add another message the same way | <kbd>Enter</kbd> on the message |
| Add a note | <kbd>Alt</kbd>+<kbd>O</kbd> |
| Show that a participant is busy | <kbd>Alt</kbd>+<kbd>A</kbd> adds an activation. It ends at the answer or at the last selected step |

The **Style** tab has the kinds of messages: call, answer, asynchronous and lost. It also has the ends of messages and the
place of a note. The **Diagram** tab numbers all messages.

## Change the order

Drag messages and notes up or down, and participants to the side. Or select them and press <kbd>Alt</kbd> with an arrow
key. Everything else moves by itself, so there is nothing to tidy up.

## Fragments

Select steps and press <kbd>Alt</kbd>+<kbd>B</kbd> to put them into a frame. It can be a loop, an alternative, an option,
parallel steps or a break. <kbd>Alt</kbd>+<kbd>E</kbd> adds another branch to an alternative or to parallel steps.
<kbd>Cmd/Ctrl</kbd>+<kbd>Backspace</kbd> takes the frame away and keeps its steps.

## Typing notation

| Text | Meaning |
|---|---|
| `participant s as Ticket shop` | A participant. Also `actor` |
| `v->>s: Two tickets` | A call |
| `s-->>v: Tickets` | An answer |
| `v-)s: Hello` | A message that nobody waits for |
| `v-xs: Hello` | A message that is lost |
| `Note over v,s: text` | A note. Also `left of` and `right of` |
| `activate s`, `deactivate s` | Begin and end of an activation |
| `alt`, `opt`, `loop`, `par`, `break` … `end` | Fragments. `else` and `and` begin the next branch |
| `autonumber` | Numbers for all messages |

Not supported and listed when you open the text: `box`, `rect`, `critical`, `create`, `destroy`, links and titles. Steps inside
such blocks are kept.
