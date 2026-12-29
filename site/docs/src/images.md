# Images and equations

## Images

Select a topic and press <kbd>Cmd/Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>I</kbd>, or paste a copied image. On the desktop
you can also drop image files on the map.

- PNG, JPEG, GIF, WebP, SVG, BMP and TIFF work.
- A topic has one image, above its title.
- Images with a side longer than 2048 pixels are made smaller, so that files stay manageable.
- Animated images stand still.

Drag the handle at the corner of the image in a selected topic to change its size. The proportions stay the same.

The **Style** tab has buttons that make the image smaller or larger, and one that removes it.

## Equations

Write LaTeX between dollar signs in a title or a note.

{{#include generated/figure-waves.md}}

| Write | For |
|---|---|
| `Energy is $E=mc^2$` | A formula within text |
| `$$\frac{a}{b}$$` | A large formula |
| `$\ce{2H2 + O2 -> 2H2O}$` | Chemistry |
| `\$` | A dollar sign that must stay one |

<kbd>Cmd/Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>E</kbd> starts an equation in the selected topic.

Prices are not taken for formulas: there can be no space just inside the dollar signs, and no digit right after the
last one. `$5 and $10` stays as it is.

Formulas work in the titles and notes of topics and shapes. They do not work in labels, or in the titles of lines and
frames. They cannot contain emoji or scripts such as Chinese. If a formula has a mistake, the topic shows what you typed.

SVG, PNG, PDF, web page and Word exports draw the formulas. [File formats](formats.md) says what the others do.
