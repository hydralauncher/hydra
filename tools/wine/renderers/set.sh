#!/usr/bin/env bash
# A set: renderers from different commits of this folder, installed together.
#
#   set.sh <name>                    builds sets/<name>.json to build/renderers/<name>
#   set.sh --check <name> <folder>   compares an installed folder with the set
#
# Each renderer is built by the build.sh and with the patches of the commit that the set
# names, in a build folder of that commit. JOBS and HYDRA_WINE_IDENTITY work as in build.sh.
set -euo pipefail
if ((BASH_VERSINFO[0] < 4)); then
  exec "${HOMEBREW_PREFIX:-/opt/homebrew}/bin/bash" "$0" "$@"
fi
. "$(dirname "$0")/lib/common.sh"
RECIPE=set
if [ "${1:-}" = --check ]; then
  [ $# = 3 ] || die "usage: set.sh --check <name> <folder>"
  exec "$PYTHON" "$HERE/lib/set.py" "$HERE/sets/$2.json" "$3"
fi
[ $# = 1 ] || die "usage: set.sh <name>"
[ -f "$HERE/sets/$1.json" ] || die "no set $1"
target="$BUILD/$1"
[ ! -e "$target" ] || die "$target is there already"
out="$BUILD/.$1.new"
top="$(git -C "$HERE" rev-parse --show-toplevel)"
inside="$(git -C "$HERE" rev-parse --show-prefix)"
rm -rf "$out"
mkdir -p "$out"
while read -r commit names; do
  work="$BUILD/sets/$commit"
  rm -rf "$work/tree"
  mkdir -p "$work/tree" "$DEPS"
  # At its own depth, since a recipe takes the project's licence from the top.
  git -C "$top" archive "$commit" LICENSE "$inside" | tar -x -C "$work/tree"
  # LLVM and Wine's SDK take long and are the same for all. LLVM's licence is in its source.
  ln -sfn "$DEPS" "$work/deps"
  if [ -f "$DEPS/llvm-15/.done" ]; then
    mkdir -p "$work/src"
    ln -sfn "$SRC/llvm-15" "$work/src/llvm-15"
  fi
  # shellcheck disable=SC2086
  HYDRA_MAC_ROOT="$ROOT" RENDERERS_BUILD="$work" RENDERERS_OUT="$out" LLVM_MINGW="$LLVM_MINGW" JOBS="$JOBS" \
    "$work/tree/${inside}build.sh" $names
done < <("$PYTHON" "$HERE/lib/set.py" "$HERE/sets/$1.json")
"$PYTHON" "$HERE/lib/set.py" "$HERE/sets/$1.json" "$out"
mv "$out" "$target"
say "installed $target"
