# Web and desktop

Both are the same app with the same features. These are the differences:

| | Web | Desktop |
|---|---|---|
| To start | [Open the app](../app/) | [Build it](building.md); [packages](install.md) are not published yet |
| Save | Downloads a file each time | Writes the file you chose |
| Restore after closing | From the browser's storage (IndexedDB) | From a file in your user folder |
| Drop files on the map | Not possible, use Open or Add Image | Images, maps and other files |
| Key of the assistant | Forgotten when the tab closes | In the keychain of the system |
| [MCP server](mcp.md) for the open map | No | Yes |
| Emoji and scripts such as Chinese in PNG and PDF | Missing | Included |
| <kbd>Cmd/Ctrl</kbd>+<kbd>N</kbd> and <kbd>Cmd/Ctrl</kbd>+<kbd>T</kbd> | Belong to the browser | Work |

For the shortcuts that browsers keep to themselves there is always a second one, such as
<kbd>Cmd/Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>N</kbd> for a new map. <kbd>F1</kbd> shows those that work where you are.

## What the browser needs

CyberMind needs a browser with WebAssembly and either WebGPU or WebGL2. It uses WebGPU if the browser offers it.
Browsers allow WebGPU and the clipboard only on pages with HTTPS, and on your own computer (`127.0.0.1`).

## Where maps are kept

The open map is stored 0.8 seconds after your last change.

| | Place |
|---|---|
| Browser | An IndexedDB database called `cybermind`, for this site and this browser profile |
| Mac | `~/Library/Application Support/CyberMind` |
| Windows | `%APPDATA%\CyberMind` |
| Linux | `$XDG_DATA_HOME/CyberMind`, or `~/.local/share/CyberMind` |

> [!WARNING]
> This storage holds one session, not a library of maps. If you clear the data of the website, or use a private
> window, the map in it is gone. Save a file for everything you want to keep.

Your own themes and the settings of the assistant are in the same place. The key of the assistant is not.
