#!/bin/bash
# Runs a command with the Direct3D implementations of one game.
#
# Usage: with-renderer.sh <renderer>[,<renderer>...] <command...>
#   with-renderer.sh mtld3d,dxmt out/wine-arm64/bin/wine game.exe
#
# This is the reference for how a launcher uses renderer.json; see "Renderers" in README.md.
. "$(dirname "$0")/lib.sh"
[ $# -ge 2 ] || die "usage: with-renderer.sh <renderer>[,<renderer>...] <command...>"
IFS=, read -ra order <<<"$1"; shift

# Those chosen first, in the order given, then what they need.
for ((i = 0; i < ${#order[@]}; i++)); do
  json=$RENDERERS/${order[i]}/renderer.json
  [ -f "$json" ] || die "no renderer ${order[i]} in $RENDERERS"
  while read -r need || [ -n "$need" ]; do
    [[ -z $need || " ${order[*]} " == *" $need "* ]] || order+=("$need")
  done < <(plutil -extract needs json -o - "$json" 2>/dev/null | tr -d '[]"' | tr ',' '\n')
done

path=
for name in "${order[@]}"; do
  dir=$RENDERERS/$name json=$RENDERERS/$name/renderer.json
  [ ! -d "$dir/lib/wine" ] || path+=${path:+:}$dir/lib/wine
  if icd=$(plutil -extract vulkan raw -o - "$json" 2>/dev/null); then export VK_DRIVER_FILES="$dir/$icd"; fi
  while read -r key; do
    [ -z "$key" ] || export "$key=$(plutil -extract "env.$key" raw -o - "$json")"
  done < <(plutil -extract env raw -o - "$json" 2>/dev/null)
done
export WINEDLLPATH_PREPEND="$path"
exec "$@"
