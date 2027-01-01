# Hydra for Decky Loader

Hydra's plugin for [Decky Loader](https://decky.xyz): playtime and cloud saves
for games played in Steam's Game Mode.

- `src/`: the frontend, Hydra's own item in Steam's Quick Access Menu and the
  Hydra button on Steam's game pages (React, `@decky/ui`). Where that menu
  isn't or can't take the item (`src/side-item.tsx`), as in VR, the plugin is in
  Decky's window.
- `py_modules/hydra_plugin.py`: Decky's Python side. It runs the backend once
  per request. `main.py` only loads it.
- The backend is `crates/hydra-decky`, a Linux x86_64 binary built from this
  repository's Rust workspace. The zip carries it in `bin/`.

## Building

```sh
cd decky
pnpm install
pnpm lint
pnpm typecheck
pnpm build                       # dist/index.js
cargo build --release -p hydra-decky   # on Linux, from the repository root
```

The plugin zip holds one folder, `Hydra/`, with `dist/index.js`, `main.py`,
`py_modules/hydra_plugin.py`, `plugin.json`, `package.json`, `LICENSE` and
`bin/hydra-decky`.

## Updates

The plugin updates itself: a minute after it loads and then every six hours it
reads `decky/latest/update.json`, and downloads a newer release. Once no game
runs and the panel is closed it replaces its files and has Decky load it again
(`src/update.ts`, `crates/hydra-decky/src/update.rs`). `update.json` is signed
with the key of the app's releases and has the zip's hash. Builds of pull
requests don't have the public key, so they never update.

The launcher still installs the plugin and updates it when it starts.

Decky gives `Hydra/` and `plugin.json` to root, so the plugin can't replace
everything. A release that changes `main.py` or `plugin.json`, or adds a file or
folder next to them, reaches people through the launcher only. The zip's
`package.json` has only what Decky and the launcher read, filled up with spaces
to 512 bytes: it is written over in place, and that is one disk sector, which a
disk isn't expected to write by halves. Should it break even so, Decky doesn't
load the plugin, and the launcher installs it again when it starts.

## Usage data

The plugin sends usage and error events to Hydra's PostHog, with `app` =
`decky`. It has no switch of its own: **Share usage data** in Hydra's settings
on the desktop turns it off here too, and deletes what waits to be sent.

- `plugin_active`, once a day: signed in or not, Hydra Cloud or not, how many
  games, Decky Loader's version, the device.
- `game_session`, `game_added`, `save_location` and `cloud_save` (the event the
  launcher sends too: `action` = `restore` and `result` = `ok` is a restored
  save).
- `ui_summary`, an hour after the first of them: how often each screen was
  shown, each button pressed (`screen:button`) and each toast shown. The share
  with detail (`detailPercent`) sends every screen and click as well.
- `command_failed` and `$exception`, by the error share (`errorsPercent`).

No event has a game's name or id, a title someone typed, or a path. The names
of screens, buttons and toasts are the lists in `src/usage.ts`: a new button
needs an entry there and a `click` call.

The backend collects a request's events and returns them with its answer;
`hydra_plugin.py` holds them and hands them to a run of their own every few
minutes (`crates/hydra-decky/src/usage.rs`,
`crates/hydra-analytics/src/once.rs`). Each is held with the account it belongs to, and dropped once another one is signed
in. A run on its way when the switch goes off is ended.

The **Analytics control** workflow sets the plugin's share. Only builds of
`main` and releases send anything. With `HYDRA_ANALYTICS_DEBUG=1` the backend
prints the events to its stderr instead: run its `usage` command by hand to see
them.

## Releasing

1. Bump `version` in `package.json` (Decky shows it).
2. On `main`, run the **Release (Decky plugin)** workflow from the Actions
   tab. It builds `Hydra.zip` and uploads it to the builds bucket as
   `decky/releases/<version>/Hydra.zip` and `decky/latest/Hydra.zip`, posts
   it to Discord, offers it to the installed plugins
   (`decky/latest/update.json`), and publishes a copy as the GitHub release
   `decky-v<version>`, never marked Latest (Hydra's Latest release is the
   app's). The release job waits for an approval, as the app's does: the
   signing key is in the `release` environment.

Pull requests and pushes to `main` that touch `decky/` or
`crates/hydra-decky/` build the zip too: it goes to the builds bucket under
the expiring `neo-` prefix and to Discord, like the app's builds.

## Installing a release

In Decky Loader's settings, turn on Developer mode. In its Developer section,
install a plugin from a URL and paste
`https://builds.hydralauncher.gg/decky/latest/Hydra.zip` (the newest release)
or a release's own link.
