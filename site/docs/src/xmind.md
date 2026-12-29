# XMind

CyberMind opens and writes `.xmind` files. It reads the current format and the older one of XMind 8. It always writes the
current one.

## What cannot be shown is kept

XMind has things that CyberMind does not show. When a file has some, the dialog **Not everything is shown** lists them, and
the **Notes** tab says at which topics they are. They stay in the map, also in `.cybermind` files, and return to the
file when you export to XMind again.

This is true for: audio notes, numbering, other markers, other structures, details of tasks such as dependencies, images in
other formats, links to files and to other sheets, colours and fonts in notes, formatting within titles, and subtopics of
callouts.

## What is lost

- **From XMind 8**: audio notes and details of tasks. The dialog says so when you open such a file.
- **Into XMind**: emoji stickers, because XMind has no equivalent.
- **Diagrams** become sheets with a picture. They cannot be edited in XMind.

## What looks different

- People become labels.
- XMind has equations only above a title. Formulas within text appear there as LaTeX.
- Of a theme, CyberMind uses colours, shapes, sizes and lines. It keeps the rest.

> [!TIP]
> Work with a `.cybermind` file and export to XMind when somebody needs it. Then you keep diagrams and stickers.

XMind is a product of its own maker. CyberMind is not connected with it.
