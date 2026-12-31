# File format

A `.cybermind` file is JSON in UTF-8. You can read it, compare versions of it, and write it with your own programs.

```json
{{#include ../examples/minimal.json}}
```

{{#include generated/figure-minimal.md}}

## Document

| Field | Meaning |
|---|---|
| `version` | Version of the format, now 5 |
| `sheets` | At least one sheet |

## Sheet

| Field | Meaning |
|---|---|
| `title` | Name on the tab |
| `root` | Number of the central topic |
| `topics` | All topics of the sheet, as a flat list |
| `next_id` | Higher than every number in use |
| `floating` | Numbers of the floating topics |
| `relationships` | Lines: `from`, `to` and `title`. In diagrams also `style`, and `start` and `end` for the texts at the ends. In maps also `bend`: where the middle of a line bent by hand is, seen from the middle between its topics |
| `structure` | `mind-map`, `logic-right`, `logic-left`, `brace`, `org-down`, `org-up`, `tree`, `timeline`, `fishbone`, `table` or `matrix` |
| `theme` | `aurora`, `midnight`, `neon`, `paper`, `mono`, `ocean`, `sunset`, `forest`, `blueprint` or `candy` |
| `own_theme` | A theme made by the user, used instead |
| `diagram` | Makes the sheet a diagram: `kind` is `flowchart`, `concept-map`, `state`, `entity`, `class` or `sequence`; `direction` is `down`, `up`, `right` or `left`; `numbered` numbers the messages of a sequence |
| `id` | Only on sheets that something links to |

## Topic

Only `id` is needed. Fields that are empty are left out.

| Field | Meaning |
|---|---|
| `id` | A number that is unique on the sheet |
| `parent`, `children` | The tree. Both sides have to agree |
| `title` | Text with LaTeX between dollar signs |
| `note` | Markdown |
| `link` | A text with an address, `{"topic": 7}`, `{"sheet": 2}`, or an attached file with `name` and `data` in Base64 |
| `labels` | Texts. `@` in front makes a person |
| `start`, `due` | Dates such as `2027-05-20` |
| `callouts` | Objects with a `title` |
| `image` | `data` in Base64, `width` and `height` |
| `markers` | `priority` 1 to 7, `progress` 0 to 8 (eighths), `flag`, `star`, `task` (`false` is open, `true` is done), `stickers` |
| `style` | `shape`, `fill`, `text`, `branch`, `font_size`, `bold`, `italic`, `strike`, `size`. Colours are `#rrggbb` or `#rrggbbaa` |
| `structure` | Structure of this branch |
| `collapsed` | Hides the subtopics |
| `position` | Centre of a floating topic, or of a shape placed by hand |
| `offset` | Centre of a topic that was moved by hand, seen from the centre of its parent. Only in maps |
| `boundaries` | Frames: `first` and `last` subtopic, and `title` |
| `summaries` | Brackets: `first` and `last` subtopic, and the number of the summary `topic` |
| `rows` | Attributes of an entity or members of a class |
| `part` | What the topic is in a sequence diagram: `is` is `message`, `note`, `activate`, `deactivate`, `fragment` or `branch`. Without it, a participant |
| `stereotype` | Of a class, such as `interface` |

`original` can appear on several objects. It holds what came from an [XMind file](xmind.md) and cannot be shown.

## Versions

Every version of CyberMind opens the files of earlier versions. It refuses files of later ones and leaves them unchanged.

| Version | New |
|---|---|
| 2 | Links to topics and files, callouts, dates, tables, own themes |
| 3 | Diagrams, links to sheets |
| 4 | State, database and class diagrams |
| 5 | Sequence diagrams |

## Checks

A file is refused if a number has no topic, a topic appears twice, parent and children do not agree, or `next_id` is too low.
The message says what is wrong. The rules are in `Sheet::validate` in `crates/cybermind-core/src/model.rs`.
