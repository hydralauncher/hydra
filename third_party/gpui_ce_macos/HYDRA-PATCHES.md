# Hydra patches to gpui_ce_macos 0.3.0

Base: gpui_ce_macos 0.3.0 from crates.io, unchanged except for what is listed
here. The root `Cargo.toml` points `[patch.crates-io]` at this folder and
excludes it from the workspace.

It is here and not in hydralauncher/gpui-ce because that fork does not carry
the Apple crates yet. It belongs there.

## src/platform.rs

`did_finish_launching` called the launch callback while it held the platform's
lock. Hydra opens its window in that callback, which takes the same lock, so
the app hung before its first window. The callback is now taken out of the
state and called with the lock released.
