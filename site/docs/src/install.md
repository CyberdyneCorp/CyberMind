# Installing the desktop app

**[Download CyberMind 0.1.0-beta.1](https://github.com/CyberdyneCorp/CyberMind/releases/tag/v0.1.0-beta.1)** for Mac, Windows or Linux, or
[open the app in the browser](../app/) with nothing to install.

> [!IMPORTANT]
> This is a test version. It is not signed, so macOS and Windows warn before they open it, and it does not look for updates: install the
> next version by hand. Keep copies of maps that matter to you.

Packages are only on [GitHub](https://github.com/CyberdyneCorp/CyberMind/releases). If you find an installer for CyberMind elsewhere, it is not from us.

| System | File | For |
|---|---|---|
| Mac | `CyberMind-0.1.0-beta.1-aarch64.dmg` | macOS 11 or newer, Apple silicon (M1 and later) |
| Windows | `CyberMind-0.1.0-beta.1-setup.exe` | Windows 10 or 11, x86-64 |
| Debian, Ubuntu | `cybermind_0.1.0-beta.1_amd64.deb` | Ubuntu 22.04, Debian 12 or newer, x86-64 |
| Other Linux | `CyberMind-0.1.0-beta.1-linux-x86_64.tar.gz` | glibc 2.35 or newer, x86-64 |

For other computers, such as Macs with an Intel processor, [build it](building.md) from the source code.

## Check the download

`SHA256SUMS` lies beside the packages. In the folder with your download, this prints `OK`:

```sh
shasum -a 256 --check --ignore-missing SHA256SUMS   # Mac
sha256sum --check --ignore-missing SHA256SUMS       # Linux
```

On Windows, compare the line for your file with what `Get-FileHash CyberMind-0.1.0-beta.1-setup.exe` prints in PowerShell.
This finds damaged downloads. It does not prove who made a file, because the list comes from the same place.

## Mac

1. Open the `.dmg` and drag CyberMind to Applications.
2. Start it from there. Updates need this, too: an app inside the `.dmg` cannot replace itself.

The app is not signed with an Apple certificate. macOS therefore says that Apple could not check it for malware, and does not open it.
To open it all the same, if you trust it: try once, then go to **System Settings › Privacy & Security**,
scroll down and choose **Open Anyway**. macOS asks this once.

To remove it, move the app to the Bin.

## Windows

> [!NOTE]
> The Windows app has only been tested automatically. Nobody has installed or used it on a real Windows computer yet.

Run the installer. It installs for you only and needs no administrator.

The installer is not signed. SmartScreen may therefore say **Windows protected your PC** and "Unknown publisher". To install it all
the same, if you trust it, choose **More info** and then **Run anyway**. A computer that is managed by a company may not allow this.

To remove it, use **Settings › Apps**.

## Debian and Ubuntu

```sh
sudo apt install ./cybermind_0.1.0-beta.1_amd64.deb
sudo apt remove cybermind      # to remove it
```

`apt` adds the libraries it needs, and refuses the package on a system that is too old. CyberMind does not update itself when it is
installed this way: install the newer `.deb`.

## Other Linux systems

```sh
tar -xf CyberMind-0.1.0-beta.1-linux-x86_64.tar.gz
sh CyberMind/install.sh                                  # for your user, without root
sh ~/.local/share/cybermind-app/uninstall.sh             # to remove it
```

It needs `libxkbcommon`, `libxkbcommon-x11`, `libxcb`, and a graphics driver for Vulkan or OpenGL (Mesa has both). The programs are linked
into `~/.local/bin`. Linux shows no warning about unsigned programs, so check where the file came from.

## After installing

- `.cybermind` files open with a double click.
- Your maps and settings stay when you remove the app. [Where maps are kept](web-and-desktop.md#where-maps-are-kept) lists the folder,
  if you want to delete it.
- The [MCP server](mcp.md) is installed with the app.
- **Licences…** in the command palette shows the licences of all libraries in the app.
- Version 0.1.0-beta.1 never looks for updates. Versions that do will look at every start: that sends nothing about you or your maps, installs nothing
  without asking, and you can turn it off in the same dialog.
