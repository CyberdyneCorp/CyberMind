# Class diagrams

A class diagram shows classes with their members, and the relations between classes.

{{#include generated/figure-drawing.md}}

```text
{{#include ../examples/drawing.mmd}}
```

## Members

Select a class and press <kbd>Alt</kbd>+<kbd>R</kbd> to add a member. <kbd>Enter</kbd> ends it, and <kbd>Enter</kbd> once
more begins the next. Text with parentheses is a method, everything else a field. They are shown in separate parts.

| Text | Meaning |
|---|---|
| `+int size` | A field |
| `+pay(amount) bool` | A method with its result |
| `+` `-` `#` `~` in front | Public, private, protected, package |
| `$` at the end | Static, shown underlined |
| `*` at the end | Abstract, shown in italics |
| `List~int~` | Generic types |

The **Style** tab has buttons for access and scope, and a field for the **stereotype**, such as `interface`. In Mermaid text
this is `<<interface>>`.

## Relations

Select a connector and choose the kind of relation in the **Style** tab.

| Relation | In Mermaid | Read as |
|---|---|---|
| Association | `A --> B` | A knows B |
| Inheritance | <code>A --&#124;> B</code> | A is a kind of B |
| Realization | <code>A ..&#124;> B</code> | A implements B |
| Composition | `A *-- B` | A consists of B |
| Aggregation | `A o-- B` | A has B |
| Dependency | `A ..> B` | A uses B |

The numbers at the ends are in the same tab. In Mermaid they stand in quotes: `Drawing "1" o-- "*" Shape`.

## Namespaces and notes

A [group](diagrams.md#groups) of classes is a `namespace` in Mermaid. Groups of classes have no relations. A note is joined
to at most one class, written `note for Drawing "text"`.

CyberMind draws classes. It does not read source code and does not write any.
