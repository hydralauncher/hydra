#!/usr/bin/env bash
# Builds and runs nullstand against a KosmicKrisp driver: once as built, once with
# MESA_KK_DEBUG=no_null_stand_in, and requires both to pass with the same lines.
# Needs glslangValidator on the path.
#   nullstand.sh <libvulkan_kosmickrisp.dylib> <vulkan headers include dir> <out dir>
set -uo pipefail
driver=$1 headers=$2 out=$3
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$out"
glslangValidator -V --target-env vulkan1.2 --vn spirv_nullstand -o "$out/nullstand.h" "$here/nullstand.comp" >/dev/null || exit 2
xcrun clang -arch arm64 -O2 -Wall -Wextra -I "$headers" -I "$out" "$here/nullstand.c" -o "$out/nullstand" || exit 2
"$out/nullstand" "$driver" > "$out/null-on.txt"; on=$?
MESA_KK_DEBUG=no_null_stand_in "$out/nullstand" "$driver" > "$out/null-off.txt"; off=$?
echo "stand-in on: exit $on, $(grep -c WRONG "$out/null-on.txt") wrong lines; off: exit $off, $(grep -c WRONG "$out/null-off.txt") wrong lines"
cat "$out/null-on.txt"
if ! cmp -s "$out/null-on.txt" "$out/null-off.txt"; then echo "DIFFERENT RESULTS"; diff "$out/null-on.txt" "$out/null-off.txt" | head -20; exit 1; fi
[ "$on" -eq 0 ] && [ "$off" -eq 0 ]
