#!/bin/bash
# Builds the Linux installer: out/modpack-installer-linux, and with --tests runs the tests. Needs pnpm and Docker.
# Built on Ubuntu 22.04, the oldest system with WebKitGTK 4.1, so that it runs on newer ones as well.
set -euo pipefail
cd "$(dirname "$0")"
cache=${XDG_CACHE_HOME:-$HOME/.cache}/packwiz-launcher-build
mkdir -p "$cache"/{home,cargo} out

pnpm install --frozen-lockfile
pnpm build

docker build -q -t packwiz-launcher-linux - <<'DOCKER'
FROM ubuntu:22.04
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
  build-essential ca-certificates cmake curl pkg-config libwebkit2gtk-4.1-dev && rm -rf /var/lib/apt/lists/*
DOCKER
run() {
  docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/app" -w /app -v "$cache:/cache" \
    -e HOME=/cache/home -e CARGO_HOME=/cache/cargo -e RUSTUP_HOME=/cache/rustup -e CARGO_TARGET_DIR=/cache/target-linux \
    -e CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-6}" -e PATH=/cache/cargo/bin:/usr/bin:/bin packwiz-launcher-linux "$@"
}
run bash -c 'command -v rustup >/dev/null || curl -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal
  rustup toolchain install stable --profile minimal && rustup default stable'
run cargo build --release --locked -p modpack-installer -p linux-start --features modpack-installer/custom-protocol
[ "${1:-}" != --tests ] || run cargo test --locked -p installer-core
built=$cache/target-linux/release
cat "$built/linux-start" "$built/modpack-installer" > out/modpack-installer-linux
chmod +x out/modpack-installer-linux
ls -l out/modpack-installer-linux
