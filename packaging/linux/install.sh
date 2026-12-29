#!/bin/sh
# Installs CyberMind for the current user. The app can then update itself.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
app=$data/cybermind-app
mkdir -p "$app/licences" "$HOME/.local/bin" "$data/applications" "$data/icons/hicolor/scalable/apps" "$data/mime/packages"
install -m 755 "$here/cybermind" "$here/cybermind-mcp" "$here/uninstall.sh" "$app/"
install -m 644 "$here/licences/"* "$app/licences/"
install -m 644 "$here/cybermind.svg" "$data/icons/hicolor/scalable/apps/"
install -m 644 "$here/cybermind.xml" "$data/mime/packages/"
sed "s|^Exec=cybermind|Exec=\"$app/cybermind\"|" "$here/cybermind.desktop" > "$data/applications/cybermind.desktop"
ln -sf "$app/cybermind" "$app/cybermind-mcp" "$HOME/.local/bin/"
if command -v update-mime-database >/dev/null; then update-mime-database "$data/mime"; fi
if command -v update-desktop-database >/dev/null; then update-desktop-database "$data/applications"; fi
echo "CyberMind is installed in $app"
echo "To remove it: sh \"$app/uninstall.sh\""
