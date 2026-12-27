# packwiz-launcher

Turns a [packwiz](https://packwiz.infra.link/) modpack into one program for Windows or Linux. There is also code for macOS, which is untested. Whoever runs it and clicks *Install* gets

- [Prism Launcher](https://prismlauncher.org/), if it is missing,
- the pack as an instance in it, updated by packwiz at every start,
- a shortcut that starts the pack.

Running it again repairs that same instance. Worlds, options and screenshots stay as they are.
Players sign in to Microsoft inside Prism Launcher; the installer never sees an account.

- `app/` – the installer. `core/` does the work and has the tests, `src-tauri/` and `src/` are the window.
- `website/` – makes Windows installers in the browser from the latest release of this repository.

## Make an installer

```sh
app/make-installer.py modpack-installer.exe       config.json icon.ico "My Pack Installer.exe"
app/make-installer.py modpack-installer-linux     config.json          "My Pack Installer"
app/make-installer.py modpack-installer-macos.zip config.json icon.ico "My Pack Installer.zip"
```

The launchers come from a build. The icon may be left out; for the Mac it must hold a png of 256 pixels. The script needs only Python and makes every kind on every system.

```json
{
  "name": "My Pack",
  "packwiz_url": "https://example.com/pack/pack.toml",
  "author": "Me",
  "description": "One or two sentences.",
  "logo_url": "https://example.com/logo.png",
  "theme": "dark",
  "background": "deepslate",
  "memory_mb": 6144,
  "instance_id": "my-pack"
}
```

| Field | |
| --- | --- |
| `name`, `packwiz_url` | Required. The address must lead to `pack.toml`. |
| `author`, `description` | Shown in the window if given. |
| `logo_url` | png, jpg, webp, gif, bmp or ico. Also the icon of the instance and the shortcuts. |
| `theme` | `dark` (default) or `light` |
| `background` | Name of a [Minecraft block texture](https://mcasset.cloud/1.21.5/assets/minecraft/textures/block); without internet a bundled one is shown. |
| `base_pack_url` | Zip with a Prism instance (`mmc-pack.json`, `instance.cfg`). Without it the instance is built from the versions in `pack.toml`. |
| `memory_mb` | Maximum memory of the instance. A value the player changed later stays. |
| `instance_id` | Folder name of the instance, by which later runs find it again. Default: the name. Set it if the pack may be renamed. |
| `look` | The pack's own art, see below. Without it the window is small and plain. |

### The pack's own look

With `look` the window is wide and filled by the pack's art. `author`, `theme` and `background` then do not show.

```json
"look": {
  "layout": "edge",
  "pictures": ["art/evening.jpg", "https://example.com/night.jpg"],
  "video": ["art/waves.mp4", "art/waves.webm"],
  "lettering": "art/name.png",
  "font": "art/font.woff2",
  "accent": "#73dbb3",
  "button": "#e6dfcd",
  "text": "#e6dfcd",
  "ground": "#0a1218",
  "note": "Not an official Minecraft product."
}
```

All fields may be left out. Pictures, videos, lettering and font are files beside the config, which `make-installer.py` puts into the installer, or http(s) addresses. Take a file at least for the first picture: it is there at once and without internet. What cannot be loaded is left out.

| Field | |
| --- | --- |
| `layout` | `edge`: words along the left side (default). `foot`: a band below the free picture. `center`: like a title screen. |
| `style` | `pixel`: framed panels and buttons like those of a game. Left out: plain ones. |
| `pictures` | jpg, png or webp. They drift slowly and take turns. The window is 960 × 560; 1920 pixels of width are enough for any screen. |
| `video` | One short silent loop in one or more formats, the first that plays is taken. It shows until *Install* is clicked, then the pictures take turns. mp4 (h264) plays on Windows and macOS, on Linux only with the codec installed; webm (vp9) nearly everywhere. If none plays, the pictures stay. |
| `lettering` | The name as a png or webp. Up to 256 pixels wide it counts as pixel art and grows by whole steps. |
| `font` | woff2, woff, ttf or otf |
| `accent`, `button`, `text`, `ground` | Colours like `#73dbb3`. The ground lies between text and art. A text colour that would be hard to read gives way to black or white. |
| `note` | Small print in the corner |

Nothing moves while the window is hidden or when the system is set to reduced motion. `app/testpack` is a complete example.

## What each system does

**Windows.** Prism Launcher is installed with its own setup for this user. Shortcuts on the desktop and in the Start menu. The program is not signed, so Windows warns about an unknown publisher: *More info → Run anyway*.

**Linux** (x86-64). One program; make it executable (`chmod +x`, or in the file's properties) and start it. It needs glibc 2.35 and WebKitGTK 4.1, that is Ubuntu 22.04, Debian 12, Fedora 37 or newer; if WebKitGTK is missing, it says which package to install. The package of the distribution, AppImages and the Flatpak of Prism Launcher are found, the last with its own data folder. Otherwise the portable Prism is unpacked into `~/.local/share/PrismLauncher`, where Prism keeps its data anyway. The shortcut is an entry in the application menu.

**macOS** 11 or newer, Apple and Intel processors. **Untested: apart from unit tests nothing of this has run on a Mac yet.** Prism Launcher goes into the user's *Applications* folder and so does the shortcut, a small application of its own. The installer is not notarized, so macOS refuses the first start: open *System Settings → Privacy & Security*, scroll down and click *Open Anyway*; on macOS 14 or older a right click on the application and *Open* does it too.

Files, config as JSON, and the length of the JSON as u64 little endian stand at the end of the Windows and Linux programs. The Mac has them in `Contents/Resources/pack`, and `make-installer.py` renews the ad hoc signature.

## Build

On Linux, with pnpm and Docker:

```sh
app/build-linux.sh          # app/out/modpack-installer-linux, --tests runs the tests as well
app/build-windows.sh        # app/out/modpack-installer.exe, --tests also makes the tests as a Windows program
```

On a Mac, with pnpm, Rust and Xcode's command line tools: `app/build-macos.sh` (untested). The CI builds and tests Windows and Linux.

On Windows, with pnpm and Rust:

```sh
cd app
pnpm install && pnpm build
cargo build --release -p modpack-installer --features custom-protocol
```

For work on the window: `PACK=<a finished installer> pnpm tauri dev`.

## Test

```sh
cd app
cargo test -p installer-core
python3 -m unittest test_make_installer.py
./test-install.sh   # Linux: a real installation into a throw-away home
```
