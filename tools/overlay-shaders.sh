#!/usr/bin/env bash
set -euo pipefail

SHADERS="$(cd "$(dirname "${BASH_SOURCE[0]}")/../crates/hydra-overlay-vulkan/shaders" && pwd)"

command -v naga >/dev/null || {
  echo "naga not found: cargo install naga-cli --locked" >&2
  exit 1
}

for stage in vert frag; do
  naga --input-kind glsl --shader-stage "$stage" --keep-coordinate-space \
    --spirv-version 1.0 "$SHADERS/overlay.$stage" "$SHADERS/overlay.$stage.spv"
done
