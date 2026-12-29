# Hydra for Decky Loader

Hydra's plugin for [Decky Loader](https://decky.xyz): playtime and cloud saves
for games played in Steam's Game Mode.

- `src/`: the frontend, the panel in Steam's Quick Access Menu and the Hydra
  button on Steam's game pages (React, `@decky/ui`).
- `main.py`: Decky's Python side. It runs the backend once per request.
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
`plugin.json`, `package.json`, `LICENSE` and `bin/hydra-decky`.

## Releasing

1. Bump `version` in `package.json` (Decky shows it).
2. On `main`, run the **Release (Decky plugin)** workflow from the Actions
   tab. It builds `Hydra.zip` and uploads it to the builds bucket as
   `decky/releases/<version>/Hydra.zip` and `decky/latest/Hydra.zip`, posts
   it to Discord, and publishes a copy as the GitHub release
   `decky-v<version>`, never marked Latest (Hydra's Latest release is the
   app's).

Pull requests and pushes to `main` that touch `decky/` or
`crates/hydra-decky/` build the zip too: it goes to the builds bucket under
the expiring `neo-` prefix and to Discord, like the app's builds.

## Installing a release

In Decky Loader's settings, turn on Developer mode. In its Developer section,
install a plugin from a URL and paste
`https://builds.hydralauncher.gg/decky/latest/Hydra.zip` (the newest release)
or a release's own link.
