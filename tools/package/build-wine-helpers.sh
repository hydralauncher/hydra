#!/usr/bin/env bash
# Builds what Hydra starts inside a game's Wine/Proton prefix on Linux into
# binaries/wine-helpers/x64 and binaries/wine-helpers/x86, where Hydra's debug
# builds and package-linux.sh look for them: hydra-wine-helper.exe (starts
# the game, the UniverseLAN server and loads the achievement hook) and
# hydra_achievement_hook.dll, both from crates/hydra-achievement-hook, for
# x86_64-pc-windows-gnu, and the same pair for i686-pc-windows-gnu as
# hydra-wine-helper32.exe and hydra_achievement_hook32.dll (the 32-bit
# games: GTA IV and Max Payne 3).
#
# Needs rustup's x86_64-pc-windows-gnu and i686-pc-windows-gnu targets and
# mingw (gcc-mingw-w64-x86-64 and gcc-mingw-w64-i686;
# CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER and
# CARGO_TARGET_I686_PC_WINDOWS_GNU_LINKER pick other linkers).
#
# Usage: tools/package/build-wine-helpers.sh
set -euo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
TARGET_DIR="$REPO/target/wine-helpers"

export CARGO_INCREMENTAL=0 SOURCE_DATE_EPOCH=0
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
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="${CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER:-x86_64-w64-mingw32-gcc}"
export CARGO_TARGET_I686_PC_WINDOWS_GNU_LINKER="${CARGO_TARGET_I686_PC_WINDOWS_GNU_LINKER:-i686-w64-mingw32-gcc}"

check_pe() {
  local file=$1 machine=$2 pe
  pe=$(od -An -v -t u4 -j 60 -N 4 "$file" | tr -d ' \n')
  if [ "$(od -An -v -t x1 -j 0 -N 2 "$file" | tr -d ' \n')" != 4d5a ] ||
    [ "$(od -An -v -t x1 -j "$pe" -N 4 "$file" | tr -d ' \n')" != 50450000 ] ||
    [ "$(od -An -v -t x2 -j $((pe + 4)) -N 2 "$file" | tr -d ' \n')" != "$machine" ]; then
    echo "$file is not a PE file for machine $machine" >&2
    exit 1
  fi
}

build() {
  local target=$1 out=$2 machine=$3 suffix=$4 built name
  local target_flags=("${flags[@]}" "${@:5}")
  CARGO_ENCODED_RUSTFLAGS=$(IFS=$'\x1f'; echo "${target_flags[*]}") \
    cargo build --locked --release --target "$target" --target-dir "$TARGET_DIR" \
    --manifest-path "$REPO/Cargo.toml" -p hydra-achievement-hook
  built="$TARGET_DIR/$target/release"
  mkdir -p "$out"
  for name in hydra-wine-helper hydra_achievement_hook; do
    local extension=exe
    [ "$name" = hydra_achievement_hook ] && extension=dll
    check_pe "$built/$name.$extension" "$machine"
    cp "$built/$name.$extension" "$out/$name$suffix.$extension"
    echo "$out/$name$suffix.$extension"
  done
}

build x86_64-pc-windows-gnu "$REPO/binaries/wine-helpers/x64" 8664 ""
build i686-pc-windows-gnu "$REPO/binaries/wine-helpers/x86" 014c 32 -C link-arg=-static-libgcc
