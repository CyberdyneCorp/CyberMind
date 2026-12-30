# Other assistants (MCP)

`cybermind-mcp` is a server for the [Model Context Protocol](https://modelcontextprotocol.io). Assistants that support this
protocol can read, create, change and export maps with it. It runs on your computer and needs no key from CyberMind. It is
not a part of the web app.

## Set it up

It is part of the [installers](install.md). To [build it](building.md) yourself:

```sh
cargo build --release -p cybermind-mcp
```

The program is then `target/release/cybermind-mcp`. Most assistants take a configuration like this one. Use the full paths on your
computer:

```json
{
  "mcpServers": {
    "cybermind": {
      "command": "/path/to/CyberMind/target/release/cybermind-mcp",
      "args": ["--open", "/path/to/my/maps"]
    }
  }
}
```

With the [installed](install.md) app, `command` is:

| System | Path |
|---|---|
| Mac | `/Applications/CyberMind.app/Contents/MacOS/cybermind-mcp` |
| Windows | `cybermind-mcp.exe` in `%LOCALAPPDATA%\Programs\CyberMind`. Write out the full path |
| Debian, Ubuntu | `/usr/bin/cybermind-mcp` |
| Other Linux | `cybermind-mcp` in `.local/bin` of your home folder. Write out the full path |

- **Folders**: the assistant can use only map files within them. You can give several.
- **`--open`**: adds the map that is open in the desktop app.

At least one of the two is needed. The assistant starts the server itself.

## The open map

1. In the desktop app, press <kbd>Cmd/Ctrl</kbd>+<kbd>J</kbd>.
2. Turn on **Let other assistants use the open map**.

Changes then appear in the app at once, with **Keep** and **Discard** as for [the built-in assistant](assistant.md#keep-or-discard).

## Tools

{{#include generated/tools.md}}

## Safety

- Files outside the given folders cannot be used, also not through links in the file system.
- Only `.cybermind` and `.xmind` files can be changed. Other formats can be read.
- New files and exports never replace existing ones.
- With `--open`, the app listens only on this computer (`127.0.0.1`). It accepts only programs that know a secret, which it
  writes to `live.json` in its [data folder](web-and-desktop.md#where-maps-are-kept).
- What happens to the content of your maps after an assistant has read them depends on that assistant.
