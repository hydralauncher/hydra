#!/bin/bash
# Writes the commits on top of "pristine" back to patches/<name>/.
. "$(dirname "$0")/lib.sh"
for name in "${@:-wine}"; do
  dir=$SRC/$name
  [ -z "$(git -C "$dir" status --porcelain --untracked-files=no)" ] || die "$dir has uncommitted edits"
  rm -f "$HERE/patches/$name"/*.patch
  git -C "$dir" format-patch -q --zero-commit --no-signature -N -o "$HERE/patches/$name" pristine..HEAD
  patch_id "$name" > "$dir/.git/hydra-patch-id"
  say "$name: $(ls "$HERE/patches/$name" | grep -c patch) patches"
done
