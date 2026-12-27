# Shared settings for the runtime build. Source it; do not run it.
set -euo pipefail
export LC_ALL=C

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# <parent>/runtime/tools/wine -> <parent>
PARENT="$(cd "$HERE/../../.." && pwd)"
BUILD="${HYDRA_WINE_BUILD:-$PARENT/build/runtime}"
OUT="${HYDRA_WINE_OUT:-$PARENT/out/wine-arm64}"
# The folders that tools/wine/renderers makes. The Vulkan loader and driver come from there.
RENDERERS="${HYDRA_RENDERERS:-$PARENT/out/renderers}"
LLVM_MINGW="${LLVM_MINGW:-$PARENT/toolchain/llvm-mingw}"
JOBS="${JOBS:-6}"
# os_set_custom_x18_abi_enabled(), which Wine needs, first shipped in 26.4.
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-26.4}"

DL="$BUILD/dl"
SRC="$BUILD/src"
OBJ="$BUILD/obj"
# Wine keeps the folder it was configured for in its binaries, so that is a neutral one, inside $BUILD/stage.
WINE_PREFIX=/opt/hydra-wine
STAGE="$BUILD/stage$WINE_PREFIX"
DEPS="$BUILD/deps"
# For every compiler: file names in what we ship don't show where it was built.
NO_PATHS="-ffile-prefix-map=$BUILD=."

export PATH="/opt/homebrew/opt/bison/bin:/opt/homebrew/opt/flex/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"

say() { printf '==> %s\n' "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

# source_field <name> <column>: kind=1 name=2 version=3 url=4 sha256=5
source_field() {
  awk -F'\t' -v n="$1" -v c="$2" '$1 !~ /^#/ && $2 == n { print $c; f = 1 } END { exit !f }' "$HERE/sources.tsv" \
    || die "$1 is not in sources.tsv"
}

sha256() { shasum -a 256 "$@" | cut -d' ' -f1; }

# The compiler decides what is in the binaries, so it is pinned like the sources.
check_toolchain() {
  [ "$(cat "$LLVM_MINGW/.hydra-sha256" 2>/dev/null)" = "$(source_field llvm-mingw 5)" ] \
    || die "$LLVM_MINGW is not checked yet: run fetch.sh llvm-mingw"
}

# Hash of a git tree and its submodules, independent of file times and paths.
git_tree_sha256() {
  git -C "$1" ls-files --recurse-submodules -s | sha256
}

# Identifies a source and the patches on it: changes when either does.
patch_id() {
  {
    awk -F'\t' -v n="$1" '$1 !~ /^#/ && $2 == n' "$HERE/sources.tsv"
    [ ! -d "$HERE/patches/$1" ] || find "$HERE/patches/$1" -name '*.patch' | sort | while read -r p; do cat "$p"; done
  } | sha256
}

# For tests with HYDRA_WINE_NO_WINDOWS=1, after they have set WINEDLLOVERRIDES. A new prefix has no registry yet that could
# name another driver, and the window that wineboot shows meanwhile takes the focus from what somebody does on the Mac.
no_windows() { [ -z "${HYDRA_WINE_NO_WINDOWS:-}" ] || export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:+$WINEDLLOVERRIDES;}winemac.drv=d"; }

# winemac.drv needs a login session with graphics. A shell under ssh, launchd or
# an agent has none, so have LaunchServices start the script again in the user's.
in_gui_session() {
  if [ "$(launchctl managername)" = Aqua ] || [ -n "${HYDRA_WINE_IN_GUI:-}" ]; then return; fi
  local app log tail v
  app=$BUILD/tests/Run-${0##*/}.app log=$BUILD/tests/${0##*/}.log
  rm -rf "$app" "$log" "$log.exit"; mkdir -p "$app/Contents/MacOS"
  plutil -create xml1 "$app/Contents/Info.plist"
  plutil -insert CFBundleExecutable -string run "$app/Contents/Info.plist"
  plutil -insert CFBundleIdentifier -string gg.hydra.runtime-test "$app/Contents/Info.plist"
  plutil -insert CFBundlePackageType -string APPL "$app/Contents/Info.plist"
  plutil -insert LSUIElement -bool true "$app/Contents/Info.plist"
  {
    echo '#!/bin/bash'
    echo 'export HYDRA_WINE_IN_GUI=1'
    for v in HYDRA_WINE_BUILD HYDRA_WINE_OUT HYDRA_RENDERERS HYDRA_WINE_TEST_PREFIX LLVM_MINGW WINEDEBUG WINEDLLOVERRIDES; do
      [ -z "${!v:-}" ] || printf 'export %s=%q\n' "$v" "${!v}"
    done
    printf '%q ' "$HERE/${0##*/}" "$@"; printf '> %q 2>&1\necho $? > %q\n' "$log" "$log.exit"
  } > "$app/Contents/MacOS/run"
  chmod +x "$app/Contents/MacOS/run"
  : > "$log"
  tail -f "$log" & tail=$!
  open -g -n -W "$app"
  sleep 1; kill $tail
  exit "$(cat "$log.exit")"
}

# limit <seconds> <command...>: macOS has no timeout(1)
limit() { perl -e 'alarm shift; exec @ARGV or die "exec: $!\n"' "$@"; }
