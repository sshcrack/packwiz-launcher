#!/bin/bash
# Builds the installer for the Mac on a Mac: out/modpack-installer-macos.zip, for Apple and Intel processors.
# Untested so far. Needs pnpm, Rust and Xcode's command line tools.
set -euo pipefail
cd "$(dirname "$0")"
export MACOSX_DEPLOYMENT_TARGET=11.0
pnpm install --frozen-lockfile
pnpm build
targets=(aarch64-apple-darwin x86_64-apple-darwin)
rustup target add "${targets[@]}"
for target in "${targets[@]}"; do
  cargo build --release --locked --target "$target" -p modpack-installer --features custom-protocol
done

app="out/macos/Modpack Installer.app"
rm -rf out/macos
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create $(printf 'target/%s/release/modpack-installer ' "${targets[@]}") -output "$app/Contents/MacOS/modpack-installer"
python3 -c 'import importlib.util as u, pathlib, sys
s = u.spec_from_file_location("m", "make-installer.py"); m = u.module_from_spec(s); s.loader.exec_module(m)
pathlib.Path(sys.argv[1]).write_bytes(m.icns(m.pngs(pathlib.Path("src-tauri/icons/icon.ico").read_bytes())))' "$app/Contents/Resources/icon.icns"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>modpack-installer</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundleIdentifier</key><string>me.sshcrack.modpack-installer</string>
<key>CFBundleName</key><string>Modpack Installer</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.2.0</string>
<key>CFBundleVersion</key><string>0.2.0</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
# Ad hoc: make-installer.py can renew it after it has put a pack inside.
codesign --force --sign - "$app"
codesign --verify --strict "$app"
rm -f out/modpack-installer-macos.zip
ditto -c -k --norsrc --keepParent "$app" out/modpack-installer-macos.zip
ls -l out/*.zip
