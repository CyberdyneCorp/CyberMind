# State diagrams

A state diagram shows what something can be, and what changes it from one state to another.

{{#include generated/figure-door.md}}

```text
{{#include ../examples/door.mmd}}
```

## Shapes

The **Style** tab offers **State**, **Start**, **End**, **Choice**, **Fork / Join** and **Note**. Start, End and Fork / Join
are signs without a title.

## States within states

Drop a state on another one to put it inside. The outer state becomes a frame. In Mermaid text these are the braces after
`state Locked`.

## Notes

A note is connected with a dashed line to the state it is about. Connect them as you connect states. In Mermaid text, a
note belongs to at most one state.

## Typing notation

| Text | Meaning |
|---|---|
| `Closed --> Open : push` | A transition with a label |
| `[*] --> Closed` | A start, or an end if it stands on the right |
| `state "Waiting for rain" as wait` | A state with a longer title |
| `state check <<choice>>` | A choice. Also `<<fork>>` and `<<join>>` |
| `state Locked { … }` | States within a state |
| `note right of Open : text` | A note. Also `left of`, and several lines up to `end note` |
| `direction LR` | From left to right |

Concurrent regions, written `--` in Mermaid, are not supported. If a level has several starting points, Mermaid text shows
them as one.
