# Hydra patches to gpui_ce_apple 0.3.0

Base: gpui_ce_apple 0.3.0 from crates.io, unchanged except for what is listed
here. The root `Cargo.toml` points `[patch.crates-io]` at this folder and
excludes it from the workspace.

It is here and not in hydralauncher/gpui-ce because that fork does not carry
the Apple crates yet. It belongs there, next to the patches it follows.

## src/metal_renderer.rs

Hydra's gpui-ce and gpui_ce_render add fields that the published Apple crate
does not know, so it did not compile against them:

- the pass parameters' `pass_clip` is set to zeros: every pass draws the whole
  target, as before;
- a surface's `opacity` and `corner_radii` come from the scene, where the
  published crate drew every surface opaque with square corners.
