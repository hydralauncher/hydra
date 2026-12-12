#!/usr/bin/env bash
# Builds the Epic prerequisite runner (epic-prerequisite-runner/), the small
# Windows PE that installs an Epic game's prerequisites inside its Proton
# prefix, into binaries/epic-prerequisite-runner/x64, where
# Hydra's debug builds and package-linux.sh look for it.
#
# A locked release build for x86_64-pc-windows-gnu, the build folder
# remapped and no PE timestamp, then a PE32+ x64 check.
#
# Needs rustup's x86_64-pc-windows-gnu target and mingw
# (gcc-mingw-w64-x86-64; CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER picks
# another linker).
#
# Usage: tools/package/build-epic-prerequisite-runner.sh
set -euo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
SOURCE="$REPO/epic-prerequisite-runner"
OUT="$REPO/binaries/epic-prerequisite-runner/x64"
TARGET=x86_64-pc-windows-gnu
NAME=epic-prerequisite-runner.exe

export CARGO_INCREMENTAL=0 SOURCE_DATE_EPOCH=0
# The same remaps as package-linux.sh, so Cargo's registry and rustup's
# folders (panic locations) don't carry the home folder either:
# check-package.py fails the package otherwise, and scrub-paths.py only
# rewrites homes under /home/<name> (a CI container's is /github/home).
# The last matching prefix wins, so the general ones come first.
HOME_DIR=${HOME:?}
CARGO_HOME_DIR=${CARGO_HOME:-$HOME_DIR/.cargo}
RUSTUP_HOME_DIR=${RUSTUP_HOME:-$HOME_DIR/.rustup}
flags=(
  "--remap-path-prefix=$HOME_DIR=/user"
  "--remap-path-prefix=$RUSTUP_HOME_DIR=/rustup"
  "--remap-path-prefix=$CARGO_HOME_DIR=/cargo"
  "--remap-path-prefix=$REPO=/hydra"
  -C link-arg=-Wl,--no-insert-timestamp
)
CARGO_ENCODED_RUSTFLAGS=$(IFS=$'\x1f'; echo "${flags[*]}")
export CARGO_ENCODED_RUSTFLAGS
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="${CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER:-x86_64-w64-mingw32-gcc}"
cargo build --locked --release --target "$TARGET" \
  --manifest-path "$SOURCE/Cargo.toml" --target-dir "$SOURCE/target" \
  --bin epic-prerequisite-runner

BIN="$SOURCE/target/$TARGET/release/$NAME"
# PE32+ for x64: "MZ", "PE\0\0" at e_lfanew, machine 0x8664, optional header
# magic 0x20b (od reads the little-endian fields on an x86 host)
field() { od -An -v -t "$1" -j "$2" -N "$3" "$BIN" | tr -d ' \n'; }
pe=$(field u4 60 4)
if [ "$(field x1 0 2)" != 4d5a ] || [ "$(field x1 "$pe" 4)" != 50450000 ] ||
  [ "$(field x2 $((pe + 4)) 2)" != 8664 ] || [ "$(field x2 $((pe + 24)) 2)" != 020b ]; then
  echo "$BIN is not a PE32+ x64 executable" >&2
  exit 1
fi
mkdir -p "$OUT"
cp "$BIN" "$OUT/$NAME"
echo "$OUT/$NAME"
