# Flowcharts and swimlanes

A flowchart shows the steps of a process and the decisions between them.

{{#include generated/figure-order.md}}

The same flowchart as [Mermaid](mermaid.md) text. Paste it into CyberMind to get the picture above:

```text
{{#include ../examples/order.mmd}}
```

## Shapes

Select a shape and choose another one in the **Style** tab. Its title and connectors stay.

{{#include generated/figure-shapes.md}}

There is also **Text**, which has no outline. [Mermaid](mermaid.md#shapes-of-flowcharts) lists how each shape is written.

## Swimlanes

Lanes show who does what. They lie next to each other along the direction of the flowchart, and arrows cross from one
to the next.

{{#include generated/figure-lanes.md}}

Press <kbd>Alt</kbd>+<kbd>N</kbd> to add a lane. If shapes are selected, they go into it. Drag a shape to another lane to
move it there.

In Mermaid text, a lane is a `subgraph` with the class `lane`. Other programs show it as an ordinary group.

```text
{{#include ../examples/lanes.mmd}}
```

A larger example, a radio repair with three lanes:

{{#include generated/figure-repair.md}}

## From a map

**Turn Into Flowchart** in the menu of a topic makes a new sheet with one shape for each topic of the branch, connected
from parent to child. The topic then links to the new sheet, unless it already has a link.
