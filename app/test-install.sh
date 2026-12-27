#!/bin/bash
# Installs the test pack with the real Prism Launcher from the internet into a throw-away home, twice. For Linux and the Mac.
# test-install.sh [<folder that stays, for a look at the result>]
set -euo pipefail
cd "$(dirname "$0")"
cargo build --locked -p installer-core --example install
program=$(realpath "${CARGO_TARGET_DIR:-target}")/debug/examples/install
home=${1:-$(mktemp -d)}
mkdir -p "$home"; home=$(realpath "$home")
python3 -m http.server 8765 --bind 127.0.0.1 --directory testpack 2>/dev/null &
server=$!
trap 'kill $server; [ -n "${1:-}" ] || rm -rf "$home"' EXIT
sleep 1

run() { env -u XDG_DATA_HOME -u XDG_CONFIG_HOME HOME="$home" "$program" testpack/config.json "$home/settings"; }
if [ "$(uname)" = Darwin ]; then
  data="$home/Library/Application Support/PrismLauncher" shortcut="$home/Applications/Test Pack.app/Contents/MacOS/start"
else
  data="$home/.local/share/PrismLauncher" shortcut="$home/.local/share/applications/packwiz-launcher-test-pack.desktop"
fi
run
instance="$data/instances/test-pack"
grep -q "MaxMemAlloc=2048" "$instance/instance.cfg"
grep -q "packwiz_bootstrap.jar http://127.0.0.1:8765/pack.toml" "$instance/instance.cfg"
[ -f "$data/icons/test-pack.png" ]
cat "$shortcut"

mkdir -p "$instance/minecraft/saves/World"
echo mine > "$instance/minecraft/saves/World/level.dat"
run
[ "$(cat "$instance/minecraft/saves/World/level.dat")" = mine ]
[ "$(ls "$data/instances")" = test-pack ]
echo "Installed twice, one instance, the world is still there."
