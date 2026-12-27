#!/bin/bash
# Builds FEX's two Wine modules: libarm64ecfex.dll (x86_64 programs) and
# libwow64fex.dll (i386 programs). Both are PE files, built with llvm-mingw.
. "$(dirname "$0")/lib.sh"
check_toolchain
"$HERE/fetch.sh" fex
export PATH="$PATH:$LLVM_MINGW/bin"
for target in arm64ec wow64; do
  case $target in arm64ec) triple=arm64ec-w64-mingw32 ;; wow64) triple=aarch64-w64-mingw32 ;; esac
  say "building FEX for $target"
  [ -f "$OBJ/fex-$target/build.ninja" ] || cmake -S "$SRC/fex" -B "$OBJ/fex-$target" -G Ninja \
    -DCMAKE_BUILD_TYPE=RelWithDebInfo -DCMAKE_TOOLCHAIN_FILE="$SRC/fex/Data/CMake/toolchain_mingw.cmake" \
    -DMINGW_TRIPLE=$triple -DENABLE_LTO=False -DENABLE_ASSERTIONS=False -DBUILD_TESTING=False \
    -DENABLE_JEMALLOC_GLIBC_ALLOC=False -DTUNE_CPU=none -DTUNE_ARCH=armv8.4-a -DENABLE_CCACHE=False \
    -DCMAKE_C_FLAGS="$NO_PATHS" -DCMAKE_CXX_FLAGS="$NO_PATHS" -DCMAKE_ASM_FLAGS="$NO_PATHS"
  nice cmake --build "$OBJ/fex-$target" -j "$JOBS"
done

# The host half: per-thread JIT write protection, hardware TSO, and mmap.
say "building the FEX unixlib"
[ -f "$OBJ/fex-unixlib/build.ninja" ] || cmake -S "$SRC/fex/Source/Windows/UnixLib" -B "$OBJ/fex-unixlib" -G Ninja \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_COMPILER=/usr/bin/clang++ -DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_CXX_FLAGS="$NO_PATHS"
nice cmake --build "$OBJ/fex-unixlib" -j "$JOBS"
find "$OBJ"/fex-* \( -name 'lib*fex.dll' -o -name 'lib*fex.so' \) -exec ls -l {} +
