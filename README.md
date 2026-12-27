# packwiz-launcher

Turns a [packwiz](https://packwiz.infra.link/) modpack into one Windows program. Whoever runs it and clicks *Install* gets

- [Prism Launcher](https://prismlauncher.org/), if it is missing,
- the pack as an instance in it, updated by packwiz at every start,
- a shortcut on the desktop and in the Start menu that starts the pack.

Running it again repairs that same instance. Worlds, options and screenshots stay as they are.
Players sign in to Microsoft inside Prism Launcher; the installer never sees an account.

- `app/` – the installer. `core/` does the work and has the tests, `src-tauri/` and `src/` are the window.
- `website/` – makes installers in the browser from the latest release of this repository.

## Make an installer

```sh
app/make-installer.py modpack-installer.exe config.json icon.ico "My Pack Installer.exe"
```

The icon may be left out. `modpack-installer.exe` comes from a build or from the releases. The script needs only Python.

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
| `author`, `description` | Shown in the window. |
| `logo_url` | png, jpg, webp, gif, bmp or ico. Also the icon of the instance and the shortcuts. |
| `theme` | `dark` (default) or `light` |
| `background` | Name of a [Minecraft block texture](https://mcasset.cloud/1.21.5/assets/minecraft/textures/block); without internet a bundled one is shown. |
| `base_pack_url` | Zip with a Prism instance (`mmc-pack.json`, `instance.cfg`). Without it the instance is built from the versions in `pack.toml`. |
| `memory_mb` | Maximum memory of the instance. A value the player changed later stays. |
| `instance_id` | Folder name of the instance, by which later runs find it again. Default: the name. Set it if the pack may be renamed. |

The config is appended to the exe as JSON, followed by its length as u64 little endian.
The exe is not signed, so Windows warns about an unknown publisher: *More info → Run anyway*.

## Build

On Linux, with pnpm and Docker:

```sh
app/build-linux.sh          # app/out/modpack-installer.exe
app/build-linux.sh --tests  # also the tests as a Windows program
```

On Windows, with pnpm and Rust:

```sh
cd app
pnpm install && pnpm build
cargo build --release -p modpack-installer --features custom-protocol
```

For work on the window: `PACK_CONFIG=pack.json pnpm tauri dev`.

## Test

```sh
cd app
cargo test -p installer-core
python3 -m unittest test_make_installer.py
```
