## Why

A review of the app ([issue 24](https://github.com/CyberdyneCorp/CyberMind/issues/24)) found places where the result of an action is hard to predict: dragging a topic to empty space cut it off from its parent, a callout sent another branch to the other side, relationships ran over topics and could not be moved, and menus named keys that do nothing.

## What Changes

- Dragging a topic to empty space moves it with its branch and keeps its parent. With Alt held, or with "Detach from Parent", it becomes floating. A label at the pointer says what letting go does.
- The sides of a mind map depend on the number of topics, not on their heights.
- Relationships go around topics, and can be bent with the mouse. "Back to Automatic Place" undoes both.
- The field for a title stays in view while it grows.
- Menus on the Mac show the right keys and only what works in the open sheet. "Add Branch" works in flowcharts.
- Lines bend before the title of a lane, and the title is never covered.
- The task board follows a card into another column.

## Impact

- Data model: `offset` of a topic and `bend` of a relationship, both optional, also in shared maps. The version of the file format stays: earlier versions open such files and ignore the two fields, and lose them when they save.
- Maps with branches of very different heights can have other sides than before.
- `layout.rs`, `layout/by_hand.rs`, `layout/relationships.rs`, `diagram/route.rs`, `editor/rearrange.rs`, `editor/drag.rs`, `cybermind-sync`

## Non-goals

- Bending the connectors of diagrams by hand. Their shapes can be placed.
- Places by hand in XMind files. XMind arranges the topics itself.
