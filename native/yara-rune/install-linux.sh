#!/usr/bin/env bash
# Installs YARA 2 for the current user, from an extracted Linux bundle; no root needed.
#   ./install-linux.sh              copy this folder to ~/.local/opt/yara-2, link ~/.local/bin/yara-2,
#                                   and add the app to the desktop's launcher with its icon
#   ./install-linux.sh --uninstall  remove all of that again (your ~/.yara profile is never touched)
# The desktop entry is named after the window's app id (org.freetakteam.Yara2), which is how GNOME and
# other desktops match the YARA 2 window to its icon.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
id=org.freetakteam.Yara2
data=${XDG_DATA_HOME:-$HOME/.local/share}
dest=$HOME/.local/opt/yara-2
bin=$HOME/.local/bin
sizes="32 48 64 128 256 512"

refresh() {
  command -v update-desktop-database > /dev/null && update-desktop-database -q "$data/applications" 2> /dev/null || true
  command -v gtk-update-icon-cache > /dev/null && gtk-update-icon-cache -q -t -f "$data/icons/hicolor" 2> /dev/null || true
}

if [ "${1:-}" = --uninstall ]; then
  rm -rf "$dest" "$data/applications/$id.desktop"
  [ -L "$bin/yara-2" ] && rm -f "$bin/yara-2"
  for n in $sizes; do rm -f "$data/icons/hicolor/${n}x${n}/apps/$id.png"; done
  refresh
  echo "YARA 2 removed. Your profile in ~/.yara is unchanged."
  exit 0
fi

[ -x "$here/yara-rune" ] && [ -x "$here/reticulumd" ] || { echo "Run this from an extracted YARA 2 Linux bundle." >&2; exit 1; }
if [ "$here" != "$dest" ]; then
  rm -rf "$dest" && mkdir -p "$dest"
  cp -a "$here"/. "$dest"/
fi
mkdir -p "$bin" "$data/applications"
ln -sfn "$dest/yara-2" "$bin/yara-2"
for n in $sizes; do
  mkdir -p "$data/icons/hicolor/${n}x${n}/apps"
  cp "$dest/icons/$id-$n.png" "$data/icons/hicolor/${n}x${n}/apps/$id.png"
done
cat > "$data/applications/$id.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=YARA 2
GenericName=Reticulum Chat
Comment=Superfast, lightweight Reticulum chat client (native alpha)
Exec="$dest/yara-2"
Icon=$id
Terminal=false
Categories=Network;Chat;InstantMessaging;
Keywords=Reticulum;LXMF;Mesh;Chat;
StartupWMClass=$id
StartupNotify=true
DESKTOP
refresh
echo "YARA 2 installed in $dest. Start it from your applications, or run: yara-2"
"$dest/yara-2" --check-deps > /dev/null || { echo; "$dest/yara-2" --check-deps; } || true
