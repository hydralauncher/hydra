# Development

Notes for the people working on Hydra: how to build, run, test and release
it. The public build guide is at
[hydralauncher.gg/docs](https://hydralauncher.gg/docs/building-from-source).

Hydra is a game launcher: a Rust backend and a
[GPUI CE](https://crates.io/crates/gpui-ce) UI, one codebase for Windows and
Linux (macOS builds everything but the torrent bridge so far). It replaces
the Electron app, keeps the same account and data, and uses a fraction of
the memory.

The repository is one Cargo workspace: the crates, the assets and locales
they embed, the sidecar binaries, the build tools and the docs. Beside it,
[`web/`](../web/README.md) holds Hydra in the browser, a Vite + React app with
its own Node toolchain. Both apps draw the same interface and share the
locale files.

## Requirements

- Rust 1.85+ (edition 2024).
- CMake on Windows, to build the bundled SDL gamepad backend.
- FFmpeg 7 or 8 and dav1d, found through `pkg-config`.
  - Windows: vcpkg `ffmpeg[core,avcodec,avformat,swscale,swresample,network]` +
    `dav1d`, and LLVM (for FFmpeg's bindings); `tools/env-windows.ps1` puts
    them on the path.
  - Linux: see "Building on Linux" below.
  - macOS: `brew install ffmpeg pkg-config`.
- The API URLs and analytics settings at build time: copy [`.env.example`](../.env.example) to `.env`
  (gitignored) and fill it in, or set the variables in the environment.
  hydra-core, hydra-gpui and hydra-update read them when they compile, so
  rebuild them (`cargo clean -p hydra-core -p hydra-gpui -p hydra-update`)
  after changing them.

### Building on Linux

Ubuntu 24.04 packages (other distributions have the same libraries under
their own names):

```sh
sudo apt install build-essential pkg-config clang libclang-dev cmake ninja-build \
  nasm xz-utils curl ca-certificates patchelf libdav1d-dev zlib1g-dev libasound2-dev \
  libfontconfig1-dev libxkbcommon-dev \
  libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libdbus-1-dev libssl-dev \
  libpipewire-0.3-dev libudev-dev libva-dev libvdpau-dev
export HYDRA_FFMPEG_PREFIX="$HOME/.local/hydra-ffmpeg"
bash tools/package/build-ffmpeg-linux.sh
export PKG_CONFIG_PATH="$HYDRA_FFMPEG_PREFIX/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
export LD_LIBRARY_PATH="$HYDRA_FFMPEG_PREFIX/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
cargo build -p hydra-gpui             # target/debug/hydra
```

`build-ffmpeg-linux.sh` builds FFmpeg 8.0.1 from its checksum-pinned source
into an empty prefix of its own; running it again does nothing until the
version or flags change. `libpipewire-0.3-dev` is for capturing Wayland
windows (`hydra-capture`'s `pipewire` feature). The libtorrent bridge is
prebuilt; `hydra-torrent`'s build script copies it next to the binary, so
ship it in the same folder as `hydra`. In WSL, build in a WSL folder, not
under `/mnt/c`.

### Sidecars

Debug builds find these in the repository; packages carry them beside the
executable.

| Sidecar | Where | How to get it |
|---|---|---|
| 7-Zip (`7z.exe`/`7z.dll`, `7zzs`, `7zz`) and umu-run | `binaries/` | committed. `7z.exe` and `7z.dll` are the official 7-Zip x64 build (26.06), unchanged, so they are files Windows already knows; a rebuilt or modified copy is new to Smart App Control and may be blocked. Replace them only with another official build |
| The libtorrent bridge | `crates/hydra-torrent/bridge/prebuilt/` | committed; `bridge/prebuilt.ps1 update` rebuilds it (the "Torrent bridge prebuilts" workflow does on every platform) |
| Legendary (Epic) | `legendary/<win32\|linux>/x64/` | `python tools/package/prepare-legendary.py [--platform win32\|linux]` (downloads the pinned release, and on Linux its private Python and glibc, and checks their hashes; `package-windows.ps1` and `package-linux.sh` run it; the Linux bundle needs a Linux host for its symlinks), or point `HYDRA_LEGENDARY_DIR` at one |
| The Epic prerequisite runner (Linux) | `binaries/epic-prerequisite-runner/x64/` | `tools/package/build-epic-prerequisite-runner.sh` (rustup's `x86_64-pc-windows-gnu` target and mingw) |

Without Legendary the app runs; Epic says what is missing.
`HYDRA_DEV_PACKAGE_PROBE=1` logs where each sidecar resolves.

## Run

```sh
cargo run -p hydra-gpui                                   # target/debug/hydra
cargo run -p hydra-gpui -- --path /game/steam/1091500     # open a route
cargo run -p hydra-gpui -- --locale pt-BR --size 1440x900
tools/bundle.sh                                           # macOS .app (dev build)
tools/package/package-linux.sh                            # release AppImage
```

Windows: `tools/package/package-windows.ps1` (release zip). Both strip the
build machine's paths and check the package for them.

On Windows, `. tools/env-windows.ps1` first; `--features console` keeps a
console for the logs.

Games launched by Hydra can show achievement and screenshot cards inside the game.
Alt+H opens or closes the diagnostic panel without taking input from the game.
The panel plots recent frame times and overlay draws per second.
If the game cannot draw the overlay, Hydra uses its regular notification path.
The browser cannot access the game's local rendering surface.

The in-game overlay is two libraries of its own: the DirectX hook DLL
(`hydra-overlay-hook`, Windows) and the Vulkan layer (`hydra-overlay-vulkan`,
Windows and Linux). Run `cargo build --workspace` once so
`hydra_overlay_hook.dll`, `hydra_overlay_vulkan.dll` (`libhydra_overlay_vulkan.so`
on Linux) sit beside `target/debug/hydra`; without them games launch without
the overlay. Hydra copies the layer to a versioned folder of its data directory
(`%LOCALAPPDATA%\hydra-neo\overlay`, `~/.local/share/hydra-neo/overlay`) and
registers it for the current user: `hydra_overlay.json` enables the layer when
`HYDRA_OVERLAY=1` (set for games Hydra launches directly) or when `SteamAppId`
matches a game Hydra is launching or tracking. `HYDRA_OVERLAY_DISABLE=1` turns
the layer off. To remove it, delete the `hydra_overlay.json` value under
`HKCU\Software\Khronos\Vulkan\ImplicitLayers` (Windows) or
`~/.local/share/vulkan/implicit_layer.d/hydra_overlay.json` (Linux). `tools/overlay-shaders.sh` regenerates the layer's SPIR-V from its GLSL.

Big Picture on Windows uses SDL's controller drivers and mapping database.
Set `SDL_GAMECONTROLLERCONFIG_FILE` to an SDL mapping file before launching
Hydra to add or override mappings for a device.

Arguments: `--path <route>`, `--locale <code>`, `--size WxH`, `--hidden`
(no visible window, for scripted runs), `--quit-after <seconds>`.

Optional environment:

| Variable | Effect |
|---|---|
| `HYDRA_USER_DATA` | The data folder (use a copy for tests, never someone's real data). |
| `HYDRA_MUTE=1` | No sound. |
| `HYDRA_LIBRARY_SYNC_DRY_RUN`, `HYDRA_STEAM_SYNC_DRY_RUN`, `HYDRA_EPIC_DRY_RUN` | Keep the integrations' writes local. With `HYDRA_EPIC_DRY_RUN=1` and no Legendary, Epic's Connect still opens the Epic sign-in window and stops before `auth --code` and the link. |
| `HYDRA_CLOUD_SAVE_DRY_RUN=1` | Every cloud save network write (v2 uploads, restores, snapshot and data deletions; emulation save uploads, restores, renames and deletions) is logged and skipped. Use it in every UI test. |
| `HYDRA_TORRENT_DRY_RUN=1` | The torrent engine never starts: torrent requests are logged and answered like an idle engine, so nothing downloads, seeds or reaches trackers and the DHT. `HYDRA_LIBRARY_SYNC_DRY_RUN` turns it on too. |
| `HYDRA_SOUVENIR_DRY_RUN=1` | The grouped souvenir worker's upload reservation, picture upload and achievements PUT are answered locally and logged (`achievements.txt`), and every other souvenir write (delete, visibility, like, report) is skipped. `=<error code>` (e.g. `subscription/active-subscription-required`) makes the reservation fail with that code instead. `HYDRA_LIBRARY_SYNC_DRY_RUN` and `HYDRA_DEV_SOUVENIR_SYNC_MOCK` turn it on too. |
| `HYDRA_GAMIFICATION_MOCK=1` | The profile's Missions tab with sample progress and missions; its reads, claims and swaps are answered in memory (never the API), and the GAMIFICATION flag is on. |
| `HYDRA_GAMIFICATION_MOCK_FRAMES=<base URL or folder>` | With the gamification mock, where the avatar frames' assets are: `<base>/<key>.webp` (still or animated image) or `<base>/<key>.webm` (transparent loop; with a folder, the file that exists decides, else the collection's kind; `metal-gold`, `orbit-duo`, `pulse-purple`, `neon-sign`, `bolt-yellow` and `sakura-pink` are owned, `orbit-duo` equipped). The shop, owned-frames, buy and equip calls of the frames are answered in memory over the 12 real collections (names follow `locale`; the coins `HYDRA_GAMIFICATION_MOCK_COINS` are debited by purchases), and the own profile gets `equippedFrame`. `HYDRA_GAMIFICATION_MOCK_EQUIPPED=<key>` (or `none`) starts with another frame equipped (or none). Unset, no asset loads and the profile shows no frame. |
| `HYDRA_GAMIFICATION_MOCK_OWNED_ALL=1` | With the frames mock, the user owns every frame of the catalogue (a long owned-frames list). |
| `HYDRA_GAMIFICATION_MOCK_LATENCY_MS=<ms>` | With the frames mock, every call of the frames waits this long before answering (the loading states). |
| `HYDRA_GAMIFICATION_MOCK_OWNED_ERROR=1` | With the frames mock, loading the owned frames answers 500 (the edit modal with the list failed). |
| `HYDRA_GAMIFICATION_MOCK_EQUIP_ERROR=1` | With the frames mock, equipping or unequipping a frame answers 409 `gamification/frame-unavailable` (the failed Save). |
| `HYDRA_GAMIFICATION_MOCK_SHOP_FORGETS_OWNED=1` | With the frames mock, the shop lists every frame as not owned, so buying an owned one answers `wasPurchased: false` and charges nothing (the neutral "Already in your collection" toast). |
| `HYDRA_GAMIFICATION_MOCK_OFF_SHOP=<slug,slug>` | With the frames mock, collections taken off the shop: the shop list leaves them out and buying a frame of one that isn't owned answers 409 `gamification/frame-unavailable`. |
| `HYDRA_GAMIFICATION_MOCK_OFF_INVENTORY=<slug,slug>` | With the frames mock, collections taken off the inventory: the owned frames and the equipped frame (own profile included) leave them out, and equipping one of their frames answers 409 `gamification/frame-unavailable`. |
| `HYDRA_STEAM_PATH=<folder>` | Use this folder as the Steam install (a fixture copy), so tests never read or write the real one. |
| `HYDRA_CHAT_MOCK=1` | Fake conversations in the chat window (nothing is sent). |
| `HYDRA_CLOUD_SAVE_MOCK=<state>` | Sample cloud save data, no network (see `src/cloud_save/ui.rs`). |
| `HYDRA_DEV_*` | Screens and states opened for checks (each is read where it applies; search `crates/` for the name). |
| `HYDRA_ANALYTICS_DEBUG=1` | Prints every analytics event instead of sending it, in any build. Nothing is stored. |
| `HYDRA_UPDATE_RELEASES_FEED` | The release feed the updater reads (default: the API's `/neo/releases`); `off` turns it off. With `HYDRA_UPDATE_PUBLIC_KEY` and `HYDRA_UPDATE_INSTALL_DIR` (a fixture folder) it drives the whole update against a local feed. |

## Releasing

The **Release** workflow (`.github/workflows/release.yml`, run by hand)
ships the version in `VERSION`: bump it in
a pull request first. It builds the shipping packages, uploads them to the
builds bucket under `neo/releases/<version>/`, signs the manifest
(`tools/release/manifest.py`) and creates the GitHub release `v<version>`.
Inputs: the channel (`stable`, or `beta` for a prerelease version, which
only "Get updates early" receives), the rollout schedule (percentages, one
step per interval; the default `100` ships to everyone at once), whether early access gets it at once, and an optional
minimum version.

**Code signing:** the Release workflow's `sign-windows` job code-signs the
Windows zip, stable and beta, with the HYDRA SOFTWARE LTDA certificate
(SSL.com eSigner). Smart App Control blocks unsigned programs and DLLs that
Windows doesn't already know, so `tools/package/sign-windows.ps1` signs
every one in the package except files signed by their maker (Microsoft,
the Python Software Foundation) and the unchanged public files in
`tools/package/public-binaries.json` (7-Zip, and Legendary's folder). Each
signing counts against the plan (240 a year), so signed copies are kept in
the builds bucket under `neo/signing-cache/`, named by the hash of the
unsigned file: a file that didn't change since an earlier release reuses
its copy, and most releases sign `Hydra Neo.exe` only. The job stops before
signing more than 20 files. The eSigner secrets (`ES_*`) live in the
`release` environment; without them the zip ships unsigned, with a
warning. Where that environment has required reviewers, a release waits
twice for approval, before signing and before publishing: open the run in
GitHub Actions and choose **Review deployments** each time. Per-commit
packages stay unsigned.

**AUR:** after a stable release, the Release workflow moves the AUR package
`hydra-launcher-bin` to it (`.github/workflows/aur.yml`, from
`packaging/aur/PKGBUILD`), in the `release` environment too. To retry, or
to ship a PKGBUILD change for the same version, run **AUR package** by hand
with the version: `pkgrel` goes up when only the PKGBUILD changed.

**Release control** (`release-control.yml`) halts, resumes or reschedules
a release's rollout, and pulls or unpulls a version, without a new build.
The apps see a change within about five minutes.

An install keeps its old files until the new build ran for a minute or quit
cleanly; a build that fails to start three times is rolled back. Outcomes go
to the API's `hydra_api.neo_update_outcomes` metric unless the user turned
update reports off.

## Validating work

1. **Never drive a visible window with real input** on a machine someone is
   using. Run with `--hidden`, or on Linux under a private X server
   (`Xvfb :93 -screen 0 1600x1000x24`, then `DISPLAY=:93 GDK_BACKEND=x11`
   with `WAYLAND_DISPLAY` unset), with `HYDRA_USER_DATA` on a data copy, and
   drive it with `xdotool`. Without `GDK_BACKEND=x11`, GTK opens on the
   Wayland desktop instead.
2. **Watch memory and frame time**: the `HYDRA_FRAME_STATS=1` and
   `GPUI_DAMAGE_STATS=1` counters.

## Layout

```
Cargo.toml                    workspace (shared dependency versions, profiles)
VERSION                       the app version (read by hydra-core, hydra-gpui, tools/package)
crates/hydra-gpui/            the app (binary `hydra`)
  src/main.rs                 startup, windows, arguments
  src/shell.rs                the main window: title bar, sidebar, routes, layers
  src/pages/                  the pages (catalogue, library, profile, settings, ...)
  src/game/                   the game page
  src/big_picture/            Big Picture mode
  src/components/             shared widgets (buttons, modals, menus, scroll area, ...)
  src/services/               API, realtime, notifications, integrations, ...
  assets/                     icons, images and fonts embedded in the binary
crates/hydra-core/            main-process logic (API client, library, achievements, ...)
crates/hydra-db/              local data in LevelDB (imports an Electron install's data)
crates/hydra-i18n/            the locale files with i18next semantics
crates/hydra-media/           image loader, video engine
crates/hydra-store/           Steam store client, Hydra API artwork, Steam HTML
crates/hydra-launch/          launching games, process watching
crates/hydra-downloads/, hydra-torrent/, hydra-archive/, hydra-cloud-save/,
hydra-emulators/, hydra-epic/, hydra-capture/
  (hydra-torrent/bridge/ is the C++ libtorrent bridge)
assets/                       the locales (shared with web/), Big Picture's
                              locales and sounds, emulation and cloud gift art
web/                          Hydra in the browser (Vite + React; web/README.md)
resources/                    the app and tray icons, sounds, Legendary's and umu's notices
about.toml, about.hbs         cargo-about's settings and template (the packages' Rust licenses)
binaries/                     sidecars (see "Sidecars")
epic-prerequisite-runner/     the Windows helper Epic prerequisites run through on Linux
packaging/                    the Linux desktop file, the macOS icon
tools/
  bundle.sh                   macOS .app bundle for local testing
  env-windows.ps1             Windows build environment (vcpkg, FFmpeg)
  package/                    release packages (Windows zip, AppImage, deb)
  run-hidden.ps1, window-shot.ps1   hidden test runs and window captures (Windows)
```

Icons in `crates/hydra-gpui/assets/icons/` are added by hand. Take the SVG
from Octicons, Phosphor or Lucide at the size it is drawn, keeping its
`width`, `height` and `viewBox`. Write every `currentColor` as `#ffffff`, and
give the root `<svg>` an `xmlns="http://www.w3.org/2000/svg"` and a
`fill="#ffffff"` when it has none (GPUI tints the alpha mask, so any opaque
color works). Save it as `<name>.svg`; Big Picture's Phosphor icons are
`bp-<name>.svg`, with `-bold` or `-fill` for the other weights.

## Conventions

- The UI thread only touches UI state. Network, disk and decoding run on
  workers; results come back through `ui_thread::spawn` / `ui_thread::invoke`.
- HTTP goes through reqwest with rustls and ring.
