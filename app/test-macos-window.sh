#!/bin/bash
# For the Mac of the CI, which nobody uses: opens the finished installer of the test pack, installs, starts the shortcut.
# It works in the real home folder. Pictures: out/pictures
set -euo pipefail
cd "$(dirname "$0")"
[ -n "${CI:-}" ] || { echo "Only for the CI."; exit 1; }
mkdir -p out/pictures out/test
shot() { screencapture -x "out/pictures/$1.png" || echo "no picture $1"; }
./make-installer.py out/modpack-installer-macos.zip testpack/config.json src-tauri/icons/icon.ico out/test/installer.zip
ditto -x -k out/test/installer.zip out/test
app="out/test/Test Pack Installer.app"
codesign --verify --deep --strict --verbose=2 "$app"
spctl --assess --verbose "$app" || echo "As expected: Gatekeeper wants to be asked, see README."
python3 -m http.server 8765 --bind 127.0.0.1 --directory testpack 2>/dev/null &
trap "kill $!" EXIT

open "$app"; sleep 6; shot 1-ready
pgrep -x modpack-installer
# The first button is chosen; Return needs the right to send keys, which the CI may not give.
osascript -e 'tell application "System Events" to key code 36' || echo "no keys allowed"
sleep 4; shot 2-running
for _ in $(seq 60); do [ ! -d "$HOME/Applications/Test Pack.app" ] || break; sleep 1; done
sleep 3; shot 3-done
log="$HOME/Library/Logs/me.sshcrack.modpack-installer/installer.log"
grep -v "GET " "$log" || true
if [ -d "$HOME/Applications/Test Pack.app" ]; then
  open "$HOME/Applications/Test Pack.app"; sleep 12; shot 4-prism
  pgrep -x prismlauncher
  open "$app"; sleep 4
  osascript -e 'tell application "System Events" to key code 36' || true
  sleep 3; shot 5-prism-is-open
fi
