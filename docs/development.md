# Development

Notes for the people working on Hydra: how to build, run, test and release
it. The public build guide is at
[hydralauncher.gg/docs](https://hydralauncher.gg/docs/building-from-source).

Hydra is a game launcher: a Rust backend and a
[GPUI CE](https://crates.io/crates/gpui-ce) UI, one codebase for Windows,
Linux and macOS (Apple silicon, where it runs Windows games in a test version). It
replaces the Electron app, keeps the same account and data, and uses a
fraction of the memory.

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
  - macOS: see "Building on macOS" below.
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

### Building on macOS

Apple silicon, macOS 26 or newer, with Xcode (Metal's shader compiler comes
with it, not with the command line tools):

```sh
brew install meson ninja pkgconf
export HYDRA_FFMPEG_PREFIX="$HOME/.local/hydra-ffmpeg"
bash tools/package/build-ffmpeg-macos.sh
export PKG_CONFIG_PATH="$HYDRA_FFMPEG_PREFIX/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
cargo build -p hydra-gpui             # target/debug/hydra
```

`build-ffmpeg-macos.sh` builds the same LGPL FFmpeg as Linux, and dav1d.
Homebrew's `ffmpeg` works for a local build, but it is a GPL build:
`package-macos.sh` refuses it.

Don't set `MACOSX_DEPLOYMENT_TARGET` to 15 or newer for a release build
without `-Cstrip=none`: the `strip` Rust 1.95 ships writes a misaligned
string table for those targets, and macOS 27 refuses to load the proc macros
("mis-aligned LINKEDIT string pool", which Cargo reports as "can't find
crate"). `package-macos.sh` strips with Apple's `strip` instead.

There is no tray on macOS, so `--hidden` alone doesn't hide the window.
`HYDRA_MAIN_TEST=1280x800` with `--hidden` opens it at the edge of the desktop
without focus.

### Windows games on macOS

`crates/hydra-launch/src/mac_wine` runs a Windows executable on Hydra's own
Wine (`tools/wine`). It uses the first runtime it finds: `HYDRA_MAC_WINE=<folder>`,
the one Hydra downloaded, the one in the app bundle. Nothing is published yet
(`pin.json` is `null`), so a development build needs the variable. A release build ignores it, and
`HYDRA_MAC_WINE_PIN`, unless `mac-wine/developer.json` in the data folder holds
`{"allowEnvironment": true}`. Renderers come from
`HYDRA_MAC_RENDERERS=<folder>`, or a `renderers` folder beside the runtime, and
`presets.json` says which ones the settings offer. DXMT (Direct3D 10 and 11) and
vkd3d-proton (12) can't share a process, because each needs its own `dxgi.dll`. A
preset's `d3d12` list therefore replaces its `renderers` for a game that uses
Direct3D 12. `mac_wine/direct3d.rs` tells such a game by its launch options, by the
Agility SDK beside it, and by the DLLs that it and its own DLLs import. A game that
only loads `d3d12.dll` by name, as Unity does, counts as Direct3D 11 unless its
launch options say otherwise.

Each game has its own shader caches in `<userData>/mac-wine/shader-cache/<game>/<renderer>-<build>`,
where the renderer's `renderer.json` puts them. A launch deletes those of older builds.
The frame limit and Retina mode are fields of the game's record (`macWineFrameRate`,
`macWineRetina`); Retina mode is a registry value of the whole prefix.

Every game gets a prefix of its own, in the data folder by default. Its processes
are found by their `WINEPREFIX`, so Hydra never touches those of another Wine.

`mac_wine/run_log` keeps a folder for each run in `<userData>/mac-runs`:
`summary.json`, `hydra.log`, `wine.log`, the renderers' logs and `performance.jsonl`,
one line a second. It never opens the game's process; what an engine or a renderer
doesn't tell, the summary calls "not covered". Everything passes `redact.rs` before
it is written. The game's own output (`game-output.log`) can hold anything, so exports
leave it out. The setting is `macRunLogs`, on by default in a test version only.

A test version is a package for testers with the engine inside, a name and a data
folder of its own (`hydralauncher-mac-test`), and no updates. An account is used as
in every other build. It needs the addresses of
`.env.example`; `mac-test-guide.md` is what a tester reads.

```sh
tools/package/package-macos.sh --engine <hydra-wine archive> --test-version 0.0.1 --formats dmg
```

The end-to-end test launches real Windows programs. It needs a runtime and
llvm-mingw, and a desktop session: Wine opens no window from a background one,
such as SSH.

```sh
HYDRA_MAC_WINE=<runtime> LLVM_MINGW=<llvm-mingw> HYDRA_MAC_WINE_TEST=<work folder> \
  cargo test -p hydra-launch --test mac_wine -- --ignored --nocapture
```

`HYDRA_MAC_WINE_D3D=<folder>`, with `d3d9-x86_64.exe`, `d3d11-x86_64.exe` and
`d3d12-x86_64.exe` in it, also runs every renderer preset and checks which DLL
the program loaded. `HYDRA_MAC_WINE_INSTALLERS=<folder>` runs the installers of
the real programs in `tests/mac_wine/installers.tsv` instead.

`HYDRA_MAC_WINE_WINDOWLESS=1` with `HYDRA_MAC_WINE_D3D` runs only the renderer
presets and Retina mode, with hidden windows, so it can run while somebody uses the Mac.
With `HYDRA_MAC_WINE_LOGS=1` instead of `HYDRA_MAC_WINE_D3D` it checks the run logs and their export.

32-bit programs run once the runtime is signed with its provisioning profile
(`signing=profile` in its `BUILDINFO`). Until then Hydra refuses them.

#### Fixes for single games

`mac_wine/fixes.rs` knows settings for single games: launch arguments, variables, DLL
overrides, a renderer preset, the Windows version, registry values, small display sizes
(`EmulateModeset`) and faster x87 math for named programs, a last resort that is never on
by itself, because results differ. They are data
in `mac_wine/fixes/`: `mac.json` is ours, `imported.json` is generated. A fix says where it
comes from, under which license, why, and whether it was tested on a Mac. Tested fixes
are on; the user can turn untested ones on in the game's Compatibility settings
(`macWineFixes` in the game's record). The user's own launch options win over a fix.

`imported.json` comes from git checkouts of umu-protonfixes and Proton. The converter
parses their scripts and never runs them:

```sh
python3 -I tools/mac-fixes/convert.py --umu <umu-protonfixes> --proton <Proton> \
  --out crates/hydra-launch/src/mac_wine/fixes/imported.json --report <report.json>
```

It leaves out fixes that change files or touch copy protection or anti-cheat, those that
need a patch or component we don't have, and all that it can't express as settings. The
report has the reason for every script.

To mark an imported fix as tested, play the same part of the game twice on the same
runtime, with the fix off and then on, and record both. When the fix is what makes the
difference, move its entry to `mac.json` with the same `id` and `source`, set `state` to
`tested` (or `harmful`) and fill in `tested` with the runtime, the date and the result. When
nothing changes, it stays untested.

Hydra doesn't ship Microsoft's components. Wine has its own version of most of
them (Direct3D's shader compilers and D3DX, the Visual C++ runtime, XACT, DirectPlay,
DirectMusic, MSXML). It has none of MFC, the core fonts, WebView2 or the .NET
Framework.

#### Games that need Steam

"Start Windows Steam with this game" in a Steam game's options (`macWineSteam`, off by
default) starts Valve's Windows client in the game's prefix before the game, waits until
it is signed in, and closes it after the game. The user installs it, signs in to it and
removes it in the Compatibility settings. When Steam can't be used, Hydra says why and
offers to play without it this once (`launch_game_without_steam`).

`mac_wine/steam.rs` keeps the client in `<userData>/mac-wine/steam-client` and links it
into the prefixes. The runtime's `tools/wine/steam.sh` does the same by hand and can share
the folder (`HYDRA_STEAM=<folder>`; Hydra doesn't offer to remove such a folder). One
client runs at a time. The runtime has to have the patch that lets Steam draw its windows,
or its sign-in window stays black.

Wine doesn't protect the login that Steam saves, so who can read the folder can use the
account:

- the user signs in in Steam's own window; never handle a Steam password, code or token;
- the folder is only the user's (0700) and excluded from Time Machine;
- cloud saves never read or write it, also not through a prefix's links
  (`hydra_db::paths::is_in_mac_steam_client`); use that check in any other code that
  copies or uploads files of a prefix;
- Steam runs with Wine's log off, and Hydra logs nothing that Steam wrote.

The installer is pinned by its SHA-256. When Valve publishes another one, new
installations stop with a message until `INSTALLER_SHA256` is updated.

`HYDRA_MAC_WINE_WINDOWLESS=1 HYDRA_MAC_WINE_STANDIN=1` checks all of this with hidden
windows and a program of the test in place of Valve's client, so it needs no account.
`HYDRA_MAC_WINE_STEAM=<folder>` instead installs the real client in that folder and checks
everything up to signing in.

#### The downloaded runtime

The first Windows game downloads the runtime that `mac_wine/pin.json` names.
`mac_wine/managed.rs` explains the checks, the folders and what is kept. To
publish one:

1. Build a runtime and its renderers, all signed with the Developer ID certificate.
2. `tools/package/package-wine-runtime.py --release …` (its header has the
   arguments) writes the archive, the source the LGPL asks for, the manifest and
   `pin.json`. Without `--release` it also packs ad hoc builds, for tests.
3. `tools/release/manifest.py sign <manifest> --key <the updater's private key>`.
4. Upload the archive, the source archive, the manifest and its `.sig` to one
   folder. Keep every version that a released Hydra pins.
5. Put that folder's address in `pin.json` and commit it over
   `crates/hydra-launch/src/mac_wine/pin.json`. The next Hydra brings the runtime.

To test against a feed on this Mac, point `HYDRA_MAC_WINE_PIN` at another
`pin.json` whose manifest is on `http://127.0.0.1:<port>/`, and set
`HYDRA_UPDATE_PUBLIC_KEY` to the key that signed it. Such a feed also works in a
test run (`HYDRA_TEST_MODE`).

### Tests on Linux and Windows

No pull request runs the tests. Before merging something that touches shared
code, push the branch and run them by hand:

```sh
gh workflow run build.yml --ref <branch> -f tests-only=true
gh run watch "$(gh run list --workflow build.yml --branch <branch> --event workflow_dispatch --limit 1 --json databaseId --jq '.[0].databaseId')" --exit-status
```

It builds no packages and publishes nothing. Without `tests-only`, or when a pull
request opens, the same workflow uploads packages to R2 and posts them to Discord.

### Sidecars

Debug builds find these in the repository; packages carry them beside the
executable.

| Sidecar | Where | How to get it |
|---|---|---|
| 7-Zip (`7z.exe`/`7z.dll`, `7zzs`, `7zz`) and umu-run | `binaries/` | committed. `7z.exe` and `7z.dll` are the official 7-Zip x64 build (26.06), unchanged, so they are files Windows already knows; a rebuilt or modified copy is new to Smart App Control and may be blocked. Replace them only with another official build |
| The libtorrent bridge | `crates/hydra-torrent/bridge/prebuilt/` | committed; `bridge/prebuilt.ps1 update` rebuilds it (the "Torrent bridge prebuilts" workflow does on every platform) |
| Legendary (Epic) | `legendary/<win32\|linux>/x64/`, `legendary/darwin/arm64/` | `python tools/package/prepare-legendary.py [--platform win32\|linux\|darwin]` (downloads the pinned release, and on Linux its private Python and glibc, and checks their hashes; the package scripts run it; the Linux bundle needs a Linux host for its symlinks), or point `HYDRA_LEGENDARY_DIR` at one |
| The Epic prerequisite runner (Linux) | `binaries/epic-prerequisite-runner/x64/` | `tools/package/build-epic-prerequisite-runner.sh` (rustup's `x86_64-pc-windows-gnu` target and mingw) |
| The save stats library (reads game saves for profile stats) | `binaries/save-stats/` | `python tools/save-stats.py fetch` (the version `tools/save-stats.json` pins; `fetch latest` for the newest, `use <file>` for a local build). A running debug build takes a new file the next time it reads saves. `python tools/save-stats.py pin` moves packages to the newest version |

Without the save stats library no save stats are sent.
Without Legendary the app runs; Epic says what is missing.
`HYDRA_DEV_PACKAGE_PROBE=1` logs where each sidecar resolves.

## Run

```sh
cargo run -p hydra-gpui                                   # target/debug/hydra
cargo run -p hydra-gpui -- --path /game/steam/1091500     # open a route
cargo run -p hydra-gpui -- --locale pt-BR --size 1440x900
tools/bundle.sh                                           # macOS .app (dev build)
tools/package/package-linux.sh                            # release AppImage
tools/package/package-macos.sh                            # release .dmg and .zip
```

Windows: `tools/package/package-windows.ps1` (release zip). All three strip the
build machine's paths and check the package for them.

`package-macos.sh` signs ad hoc unless `HYDRA_MACOS_SIGN_IDENTITY` names a
Developer ID certificate; `--notarize` then has Apple check the package and
staples the ticket (its header lists the variables). An ad-hoc package runs on
the Mac that built it; for everyone else it has to be signed and notarized.
It ends by starting every program of the signed app (`hydra --version` for
Hydra itself): a library that the signature or a path keeps from loading only
shows there.

On Windows, `. tools/env-windows.ps1` first; `--features console` keeps a
console for the logs.

Games launched by Hydra can show achievement and screenshot cards inside the game.
Alt+H opens or closes the diagnostic panel without taking input from the game.
The panel plots recent frame times and overlay draws per second.
If the game cannot draw the overlay, Hydra uses its regular notification path.
The browser cannot access the game's local rendering surface.

The in-game overlay is three libraries of its own: the hook DLL
(`hydra-overlay-hook`, Windows: DirectX 9 to 12 and OpenGL), the Vulkan layer
(`hydra-overlay-vulkan`, Windows and Linux) and the preloaded OpenGL library
(`hydra-overlay-gl`, Linux: GLX and EGL, also under Wine). Run
`cargo build --workspace` once so `hydra_overlay_hook.dll` and
`hydra_overlay_vulkan.dll` (`libhydra_overlay_vulkan.so` and
`libhydra_overlay_gl.so` on Linux) sit beside `target/debug/hydra`; without them
games launch without the overlay. 32-bit games need the 32-bit builds of the
same libraries: build them with `--target i686-pc-windows-msvc` (or
`i686-unknown-linux-gnu`) and copy them beside `hydra` with `32` at the end of
the name (`hydra_overlay_hook32.dll`, `libhydra_overlay_gl32.so`).
The Linux OpenGL library goes through `LD_PRELOAD`. Steam starts its own games,
so for native ones with the overlay on Hydra puts it in the game's launch
options (`localconfig.vdf`) and takes it out when the overlay is turned off or an
anti-cheat is found. Steam rewrites that file on exit, so Hydra waits for Steam
to close. Steam from Flatpak or Snap is left alone. Emulators and recompiled ports get the overlay too,
except emulators installed as a Flatpak, whose sandbox can't see it. Hydra copies the layer to a versioned folder of its data directory
(`%LOCALAPPDATA%\hydra-neo\overlay`, `~/.local/share/hydra-neo/overlay`) and
registers it for the current user: `hydra_overlay.json` (`hydra_overlay32.json` for 32-bit games) enables the layer when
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
| `HYDRA_SAVE_STATS_LIBRARY=<file>` | Debug builds load the save stats library from this path, and again when it changes. |
| `HYDRA_LIBRARY_SYNC_DRY_RUN`, `HYDRA_STEAM_SYNC_DRY_RUN`, `HYDRA_EPIC_DRY_RUN` | Keep the integrations' writes local. With `HYDRA_EPIC_DRY_RUN=1` and no Legendary, Epic's Connect still opens the Epic sign-in window and stops before `auth --code` and the link. |
| `HYDRA_CLOUD_SAVE_DRY_RUN=1` | Every cloud save network write (v2 uploads, restores, snapshot and data deletions; emulation save uploads, restores, renames and deletions) is logged and skipped. Use it in every UI test. |
| `HYDRA_TORRENT_DRY_RUN=1` | The torrent engine never starts: torrent requests are logged and answered like an idle engine, so nothing downloads, seeds or reaches trackers and the DHT. `HYDRA_LIBRARY_SYNC_DRY_RUN` turns it on too. |
| `HYDRA_SOUVENIR_DRY_RUN=1` | The grouped souvenir worker's upload reservation, picture upload and achievements PUT are answered locally and logged (`achievements.txt`), and every other souvenir write (delete, visibility, like, report) is skipped. `=<error code>` (e.g. `subscription/active-subscription-required`) makes the reservation fail with that code instead. `HYDRA_LIBRARY_SYNC_DRY_RUN` and `HYDRA_DEV_SOUVENIR_SYNC_MOCK` turn it on too. |
| `HYDRA_GAMIFICATION_MOCK=1` | The profile's Missions tab with sample progress and missions; its reads, claims and swaps are answered in memory (never the API), and the GAMIFICATION flag is on. |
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
(`tools/release/manifest.py`) and creates the GitHub release `v<version>`
with the manifest and a copy of the packages.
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
warning. The environment takes runs from `main` only and asks for no
approval. Per-commit packages stay unsigned.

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
packaging/                    the Linux desktop file, the macOS icon, Info.plist and entitlements
tools/
  bundle.sh                   macOS .app bundle for local testing
  env-windows.ps1             Windows build environment (vcpkg, FFmpeg)
  package/                    release packages (Windows zip, AppImage, deb, macOS dmg and zip)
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
