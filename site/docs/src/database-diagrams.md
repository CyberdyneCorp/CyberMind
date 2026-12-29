# Database diagrams

A database diagram, also called entity-relationship diagram, shows entities with their attributes, and how many of one
belong to how many of another.

{{#include generated/figure-library.md}}

```text
{{#include ../examples/library.mmd}}
```

## Attributes

Select an entity and press <kbd>Alt</kbd>+<kbd>R</kbd> to add an attribute. Type it as in Mermaid:

| Text | Meaning |
|---|---|
| `int id PK` | Type, name and key |
| `int author_id FK` | `PK` is a primary key, `FK` a foreign key, `UK` unique |
| `string isbn UK "on the back"` | With a comment |
| `name` | A name alone gets the type `string` |

<kbd>Enter</kbd> ends the row, and <kbd>Enter</kbd> once more begins the next. To change a row, click the entity and then the
row. <kbd>Alt</kbd>+<kbd>Up</kbd> and <kbd>Alt</kbd>+<kbd>Down</kbd> move it. The **Style** tab has buttons for the keys.

{{#include generated/figure-rows.md}}

## Relationships

A new relationship is one to many. Change its ends in the **Style** tab:

| End | In Mermaid, left and right |
|---|---|
| Exactly One | `\|\|` and `\|\|` |
| Zero or One | `\|o` and `o\|` |
| One or More | `}\|` and `\|{` |
| Zero or More | `}o` and `o{` |

`--` between them is a solid line and `..` a dashed one. The label follows a colon. Words work too, such as
`Book one or more to zero or many Loan : "is lent in"`.

A title with spaces is written `book["Printed book"]`.

CyberMind draws databases. It does not connect to them, and it does not read or write SQL.
