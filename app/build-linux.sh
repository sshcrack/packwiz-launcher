#!/bin/bash
# Builds the Windows installer on Linux: out/modpack-installer.exe
# With --tests also the tests as Windows programs: out/tests/*.exe
# Needs pnpm and Docker. By building you accept Microsoft's licence for the Windows SDK, which cargo-xwin downloads.
set -euo pipefail
cd "$(dirname "$0")"
cache=${XDG_CACHE_HOME:-$HOME/.cache}/packwiz-launcher-build
mkdir -p "$cache"/{home,cargo} out/tests

pnpm install --frozen-lockfile
pnpm build

docker=(docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/app" -w /app -v "$cache:/cache"
  -e HOME=/cache/home -e CARGO_HOME=/cache/cargo -e RUSTUP_HOME=/cache/rustup
  -e XWIN_CACHE_DIR=/cache/xwin -e XWIN_ACCEPT_LICENSE=1 -e CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-6}"
  "${XWIN_IMAGE:-messense/cargo-xwin:latest}")
cargo() { "${docker[@]}" cargo xwin "$@"; }
# The Rust inside the image is often too old for Tauri.
"${docker[@]}" bash -c 'mkdir -p $CARGO_HOME/bin && cp -u /usr/local/cargo/bin/{rustup,cargo,rustc} $CARGO_HOME/bin/ &&
  rustup toolchain install stable --profile minimal --target x86_64-pc-windows-msvc && rustup default stable'
target=x86_64-pc-windows-msvc
cargo build --release --locked --target $target -p modpack-installer --features custom-protocol
cp target/$target/release/modpack-installer.exe out/
if [ "${1:-}" = --tests ]; then
  # Tauri's build script links the C runtime into the installer; the tests need to be told.
  cargo test --no-run --locked --target $target -p installer-core \
    --config "target.$target.rustflags=['-Ctarget-feature=+crt-static']" 2>&1 | tee out/tests/build.log
  cp "$(sed -n 's/.*Executable .*(\(.*\.exe\)).*/\1/p' out/tests/build.log)" out/tests/installer-core.exe
fi
ls -l out/*.exe
