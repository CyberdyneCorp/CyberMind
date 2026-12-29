#!/bin/sh
# Removes what install.sh installed. Maps, settings and the stored session stay.
set -eu
data=${XDG_DATA_HOME:-$HOME/.local/share}
app=$data/cybermind-app
for name in cybermind cybermind-mcp; do
  link=$HOME/.local/bin/$name
  if [ "$(readlink "$link" 2>/dev/null)" = "$app/$name" ]; then rm "$link"; fi
done
rm -f "$data/applications/cybermind.desktop" "$data/mime/packages/cybermind.xml" \
  "$data/icons/hicolor/scalable/apps/cybermind.svg"
rm -rf "$app"
if command -v update-mime-database >/dev/null; then update-mime-database "$data/mime"; fi
if command -v update-desktop-database >/dev/null; then update-desktop-database "$data/applications"; fi
echo "CyberMind is removed. Your maps and settings are still in $data/CyberMind"
