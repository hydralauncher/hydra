# Shared by build.sh and the recipes. Sourced, not run. Needs bash 4 or newer.

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ROOT="${HYDRA_MAC_ROOT:-$(cd "$HERE/../../../.." && pwd)}"
BUILD="${RENDERERS_BUILD:-$ROOT/build/renderers}"
OUT="${RENDERERS_OUT:-$ROOT/out/renderers}"
LLVM_MINGW="${LLVM_MINGW:-$ROOT/toolchain/llvm-mingw}"
BREW="${HOMEBREW_PREFIX:-/opt/homebrew}"
JOBS="${JOBS:-4}"
SRC="$BUILD/src"
OBJ="$BUILD/obj"
DEPS="$BUILD/deps"
LOG="$BUILD/log"
PYTHON="${PYTHON:-$BREW/bin/python3}"

# The oldest macOS the renderers run on. Metal 4 needs 26 as well.
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-26.0}"
# A caller's flags would end up in only some of the builds.
unset CFLAGS CXXFLAGS CPPFLAGS LDFLAGS CC CXX AR
# Apple's clang first for the Mach-O side. llvm-mingw goes last, for its
# prefixed cross tools only: it has a plain `clang` too.
export PATH="$BREW/bin:$BREW/opt/bison/bin:/usr/bin:/bin:/usr/sbin:/sbin:$LLVM_MINGW/bin"
export CCACHE_DIR="$BUILD/ccache"
mkdir -p "$SRC" "$OBJ" "$DEPS" "$LOG" "$OUT"

say() { printf '[%s] %s\n' "${RECIPE:-renderers}" "$*"; }
die() { say "error: $*" >&2; exit 1; }

# run <log name> <command...>: quiet unless it fails.
run() {
  local log="$LOG/$RECIPE-$1.log"
  shift
  if ! nice "$@" >"$log" 2>&1; then
    tail -n 60 "$log" >&2
    die "failed: $* (full log: $log)"
  fi
}

fetch() { "$PYTHON" "$HERE/lib/fetch.py" "$SRC" "$@"; }

need() {
  local tool
  for tool in "$@"; do
    command -v "$tool" >/dev/null || die "$tool not found; see README.md, Requirements"
  done
}

need_metal() {
  xcrun -sdk macosx metal --version >/dev/null 2>&1 ||
    die "no Metal compiler; run: xcodebuild -downloadComponent MetalToolchain"
}

# stage_begin: an empty $STAGE, which stage_end swaps in for out/renderers/<name>.
stage_begin() {
  STAGE="$OUT/.$RECIPE.new"
  rm -rf "$STAGE"
  mkdir -p "$STAGE/share/licenses"
}

# Signs the stage's Mach-O files, with HYDRA_WINE_IDENTITY (a certificate's name or SHA-1)
# as the runtime is, or ad hoc. The hardened runtime and a timestamp, which codesign gets
# from Apple's server, are what notarization asks for. The key stays in the keychain.
sign_stage() {
  local identity="${HYDRA_WINE_IDENTITY:--}" options=() file message
  [ "$identity" = - ] || options=(--options runtime --timestamp)
  while IFS= read -r file; do
    message=$(codesign --force --sign "$identity" "${options[@]}" "$file" 2>&1) || case $message in
      *errSecInternalComponent*) die "codesign cannot reach the key from this session: run build.sh --sign in Terminal" ;;
      *) die "codesign: $message" ;;
    esac
  done < <(find "$STAGE" -type f \( -name '*.so' -o -name '*.dylib' \))
}

# stage_end: take our paths out, sign and check every binary, write renderer.json and swap the stage in.
stage_end() {
  "$PYTHON" "$HERE/lib/neutral.py" "$STAGE" "$BUILD" "$HERE" "$HOME"
  sign_stage
  "$PYTHON" "$HERE/lib/stage.py" "$HERE/manifest.json" "$RECIPE" "$STAGE"
  rm -rf "${OUT:?}/$RECIPE"
  mv "$STAGE" "$OUT/$RECIPE"
  say "installed $OUT/$RECIPE"
}

# i686_cross <meson cross file> <name>: the same with llvm-mingw's tools, and prints where.
# Homebrew's i686 GCC has SJLJ exceptions, for which every function with something to
# destroy registers itself in thread-local storage, 32-bit games' draws included.
i686_cross() {
  sed "s|'i686-w64-|'$LLVM_MINGW/bin/i686-w64-|" "$1" >"$OBJ/$2.txt"
  grep -q "$LLVM_MINGW/bin/i686-w64-mingw32-gcc" "$OBJ/$2.txt" || die "no i686 compiler in $1"
  echo "$OBJ/$2.txt"
}

license() { cp "$2" "$STAGE/share/licenses/$1"; }

# Marks a DLL as a Wine builtin, as `winebuild --builtin` does.
builtin_dll() { "$DEPS/winesdk/bin/winebuild" --builtin "$@"; }
