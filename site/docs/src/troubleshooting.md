# Troubleshooting

## The web app

**It stays empty or reports a graphics problem.** The browser needs WebGPU or WebGL2. Update the browser and check that
hardware acceleration is on. Some browsers turn it off in virtual machines.

**A shortcut opens a new tab or window.** The browser keeps that one. [Keyboard and mouse](shortcuts.md) lists the other
shortcut, and <kbd>F1</kbd> shows only those that work.

**Dropping a file does nothing.** Browsers do not allow it here. Use <kbd>Cmd/Ctrl</kbd>+<kbd>O</kbd> for maps and
<kbd>Cmd/Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>I</kbd> for images.

**My map is gone.** The browser keeps the open map for one site, in one profile. It is gone if the website data was cleared, or
if you used a private window. If you opened another map, press <kbd>Cmd/Ctrl</kbd>+<kbd>Z</kbd> before you close the tab.

**Emoji or Chinese text is missing in a PNG or PDF.** Export SVG or a web page, or use the desktop app.

**Pasting does not work.** Browsers allow it only on pages with HTTPS, and may ask for permission.

## The desktop app

**The system does not want to open it.** See [Installing](install.md) for what Mac and Windows say about unsigned apps.

**"Failed to create surface" on Linux.** There is no graphics driver for Vulkan or OpenGL. On Debian and Ubuntu, install
`mesa-vulkan-drivers`.

**The window stays black on Linux.** This happens with the software driver for Vulkan of older systems such as Ubuntu 22.04, mostly
in virtual machines. Start it with OpenGL instead: `VK_ICD_FILENAMES=/none cybermind`.

**The update failed.** The old version is still there and works. The message says what was wrong, such as too little space or a server that did not
answer for 30 seconds.

## Files

**"this file was made by a newer version"** Update CyberMind. The file is fine.

**"the file is not UTF-8 text"** Save it as UTF-8 in a text editor.

**"line … is not valid"** The Mermaid text has a mistake in that line. Nothing was created.

**"Not everything is shown"** The file has parts that CyberMind cannot show. The dialog lists what was kept and what was lost.
See [XMind](xmind.md).

**A format is missing in the Export dialog.** The sheet is a diagram, and the format can hold only outlines.

**"no topic has a start or due date"** The timeline needs at least one [date](tasks.md#dates).

## Editing

**Shapes jump when I add one.** Shapes that you have not moved arrange themselves. Drag a shape once and it stays.

**I cannot add a frame or a summary.** Select topics that are neighbours and have the same parent.

**My link was replaced.** A topic has one link. Files, topics and web addresses share that place.

**A formula is shown as text.** It has a mistake, or there is a space just inside the dollar signs. See
[Equations](images.md#equations).

## The assistant

| Message | What to do |
|---|---|
| The API key was not accepted | Copy the key again, completely |
| There is a problem with billing | Check credit and billing in your Claude Platform account |
| Too many requests for this API key | Wait a moment |
| The document or conversation is too large | Start a new conversation, or use a smaller PDF |
| Claude cannot be reached | Check the internet connection, and firewalls or blockers for `api.anthropic.com` |
| Claude is overloaded or has a problem | Try again in a minute |

## Something else

Look through the [issues on GitHub](https://github.com/CyberdyneCorp/CyberMind/issues) or open a new one. Say what you did, what
happened, and whether you use the web app or the desktop app. Attach a small map that shows the problem, but no private
content: issues are public.
