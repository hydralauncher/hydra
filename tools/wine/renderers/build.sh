#!/usr/bin/env bash
# Builds the renderers from pinned source and installs them to out/renderers/<name>.
#
#   build.sh              everything
#   build.sh <name>...    these, with what they need
#   build.sh --sign [<name>...]   signs what is installed again, without building
#   build.sh --list
#
# JOBS (default 4), LLVM_MINGW, RENDERERS_BUILD and RENDERERS_OUT change the defaults.
# HYDRA_WINE_IDENTITY signs with that certificate instead of ad hoc.
set -euo pipefail
if ((BASH_VERSINFO[0] < 4)); then
  exec "${HOMEBREW_PREFIX:-/opt/homebrew}/bin/bash" "$0" "$@"
fi
. "$(dirname "$0")/lib/common.sh"

# In build order. A dependency is built when deps/<name> is missing.
declare -A needs=(
  [llvm-15]="" [winesdk]=""
  [dxmt]="llvm-15 winesdk"
  [mtld3d]="winesdk"
  [d9mt]="llvm-15 winesdk"
  [kosmickrisp]=""
  [vkd3d-proton]="winesdk"
  [dxvk]="winesdk"
  [moltenvk]=""
  [frames]=""
)
all=(dxmt mtld3d kosmickrisp vkd3d-proton d9mt dxvk moltenvk frames)

[ "${1:-}" != --list ] || { printf '%s\n' "${all[@]}"; exit; }
if [ "${1:-}" = --sign ]; then
  shift
  [ $# -gt 0 ] || set -- "${all[@]}"
  for RECIPE in "$@"; do
    [ -f "$OUT/$RECIPE/renderer.json" ] || die "$RECIPE is not in $OUT"
    stage_begin
    cp -cRp "$OUT/$RECIPE/." "$STAGE/"
    rm "$STAGE/renderer.json"
    stage_end
  done
  exit
fi
[ $# -gt 0 ] || set -- "${all[@]}"

build() {
  local dep
  [ -n "${needs[$1]+x}" ] || die "no renderer $1; see build.sh --list"
  for dep in ${needs[$1]}; do
    [ -f "$DEPS/$dep/.done" ] || build "$dep"
  done
  # A subshell, so that a recipe cannot leave its directory or variables behind.
  (
    RECIPE=$1
    say "building"
    . "$HERE/recipes/$1.sh"
  )
  [ ! -d "$DEPS/$1" ] || touch "$DEPS/$1/.done"
}
for name in "$@"; do build "$name"; done
