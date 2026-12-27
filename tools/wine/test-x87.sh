#!/bin/bash
# Compares the fast x87 functions of FEX with the 128-bit ones they stand in for, without Wine. See tests/x87same.cpp.
# Then does the same with two deliberate mistakes, which the comparison has to find.
#
#   test-x87.sh [seconds for each instruction] [seed]      HYDRA_FEX=<folder> for another FEX source tree
. "$(dirname "$0")/lib.sh"
fex=${HYDRA_FEX:-$SRC/fex} seconds=${1:-3} seed=${2:-1}
T=$BUILD/tests/x87same; rm -rf "$T"; mkdir -p "$T/o" "$T/include"

# What fextl asks of a Linux system. Nothing here allocates with it.
printf '%s\n' '#pragma once' '#include <malloc/malloc.h>' '#include <stdlib.h>' '#define MADV_HUGEPAGE 0' '#define MADV_NOHUGEPAGE 0' \
  '#define malloc_usable_size malloc_size' \
  'static inline void *memalign(size_t a, size_t s) { void *p; return posix_memalign(&p, a < 8 ? 8 : a, s) ? 0 : p; }' >"$T/include/malloc.h"
flags=(-O2 -w -DARCHITECTURE_arm64=1 "-DFEXCORE_PRESERVE_ALL_ATTR=__attribute__((preserve_all))" -DFEXCORE_HAS_PRESERVE_ALL_ATTR=1
  -DSOFTFLOAT_BUILTIN_CLZ=1 "-DINLINE=static inline" -DINLINE_LEVEL=4 -DSOFTFLOAT_FAST_INT64=1 -DSOFTFLOAT_FAST_DIV32TO16=1
  -DSOFTFLOAT_FAST_DIV64TO32=1 -I"$T/include" -I"$fex/FEXCore/include" -I"$fex/External/SoftFloat-3e/include"
  -I"$fex/External/SoftFloat-3e/include/SoftFloat-3e" -I"$fex/External/cephes/include" -I"$SRC/fex/External/fmt/include")
for f in $(sed -n 's/^ *src\/\([^ )]*\.c\).*/\1/p' "$fex/External/SoftFloat-3e/CMakeLists.txt"); do
  clang "${flags[@]}" -c "$fex/External/SoftFloat-3e/src/$f" -o "$T/o/$f.o"
done
for f in "$fex"/External/cephes/src/128bit/*.c; do clang "${flags[@]}" -fno-builtin -c "$f" -o "$T/o/${f##*/}.o"; done
cxx() { clang++ -std=c++20 "${flags[@]}" "$@"; }
cxx -c "$fex/External/cephes/src/128bit/Impl.cpp" -o "$T/o/Impl.o"
ar rcs "$T/float.a" "$T"/o/*.o 2>/dev/null
build() { local out=$1; shift; cxx "$@" -I"$fex/FEXCore/Source" "$HERE/tests/x87same.cpp" "$T/float.a" -o "$T/$out"; }

python3 -I "$fex/FEXCore/Scripts/x87_fast_tables.py" | cmp - "$fex/FEXCore/Source/Common/X87FastTables.inc" || die "the tables are not what the script makes"
build same
"$T/same" "$seconds" "$JOBS" "$seed" || die "the fast functions differ"

build wrong-bit -DWRONG_BIT
! "$T/wrong-bit" 1 "$JOBS" >"$T/wrong-bit.log" || die "a wrong last bit was not found"
say "found: a wrong last bit ($(sed -n 's/^fsin .*, \([0-9]* wrong\).*/fsin: \1/p' "$T/wrong-bit.log"))"
# 1/5! wrong by 2^-72
mkdir -p "$T/bad/Common"; cp "$fex"/FEXCore/Source/Common/X87Fast.h "$T/bad/Common/"
sed 's/U128(0x0222222222222222ULL, 0x2222222222222222ULL)/U128(0x0222222222222222ULL, 0x2322222222222222ULL)/' \
  "$fex/FEXCore/Source/Common/X87FastTables.inc" >"$T/bad/Common/X87FastTables.inc"
build wrong-constant -I"$T/bad"
! "$T/wrong-constant" 1 "$JOBS" >"$T/wrong-constant.log" || die "a wrong constant was not found"
grep -q '^fsin: the difference is above' "$T/wrong-constant.log" || die "a wrong constant was found for another reason"
say "found: a constant wrong by 2^-72"
