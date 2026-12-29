| Tool | What it does | Changes the map |
| --- | --- | --- |
| `read_map` | Shows the sheets of a map and the topics of one sheet as an indented outline with topic numbers, notes, markers and connections. | no |
| `search_topics` | Finds topics whose title, note, labels or link contain a text, ignoring case. | no |
| `add_topics` | Adds one or more topics with their subtopics below a topic. Returns their numbers. | yes |
| `update_topics` | Changes titles, notes, links, callouts, labels, people, dates, to-dos, priority or progress of topics. Only the given fields change; an empty text or list clears a field. | yes |
| `move_topics` | Moves topics with everything below them to another parent or position. | yes |
| `delete_topics` | Deletes topics with everything below them. | yes |
| `connect_topics` | Draws a relationship line from one topic to another, across branches. | yes |
| `group_topics` | Puts a titled frame around neighbouring topics with the same parent, or a bracket that leads to a summary topic. | yes |
| `set_sheet` | Changes the title, structure or theme of a sheet. | yes |
| `add_sheet` | Adds a sheet with a new map or diagram to the document. | yes |
| `read_diagram` | Shows a diagram sheet as Mermaid text. Every shape is called n and its number. Notes and other details follow after the diagram. | no |
| `write_diagram` | Replaces the contents of a diagram sheet with a whole Mermaid text. Shapes that keep their names from read_diagram, such as n7, keep their notes, pictures and positions; use new names for new shapes. Shapes that are left out are deleted. Subgraphs are groups, and subgraphs of the class `lane` are swimlanes. In state, ER and class diagrams, use names such as n7 with titles: `state "Title" as n7`, `n7["Title"]`, `class n7["Title"]`. In sequence diagrams, use `participant n7 as Title` or `actor n7 as Title` before the messages; steps that stay the same keep their notes. | yes |

With folders, there are three more:

| Tool | What it does |
| --- | --- |
| `list_maps` | Lists the map files in the allowed folders. |
| `create_map` | Creates a new map file from an outline. Does not replace existing files. |
| `export_map` | Converts a map to another format. Without `output`, text formats and PNG images are returned directly, which is a way to look at the map. |
