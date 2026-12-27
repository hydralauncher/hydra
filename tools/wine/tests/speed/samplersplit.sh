#!/usr/bin/env bash
# Builds and runs samplersplit against a KosmicKrisp driver: once as built, once with
# MESA_KK_DEBUG=no_sampler_split, and requires both to pass with the same lines.
#   samplersplit.sh <libvulkan_kosmickrisp.dylib> <vulkan headers include dir> <dir with vulkan.h of the test shaders> <out dir>
# With a fifth argument "mutant" the driver is one that must fail: the script succeeds only if it does.
set -uo pipefail
driver=$1 headers=$2 shaders=$3 out=$4 mutant=${5:-}
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$out"
xcrun clang -arch arm64 -O2 -Wall -Wextra -I "$headers" -I "$shaders" "$here/samplersplit.c" -o "$out/samplersplit" || exit 2
"$out/samplersplit" "$driver" > "$out/split-on.txt"; on=$?
MESA_KK_DEBUG=no_sampler_split "$out/samplersplit" "$driver" > "$out/split-off.txt"; off=$?
echo "split on: exit $on, $(grep -c WRONG "$out/split-on.txt") wrong; off: exit $off, $(grep -c WRONG "$out/split-off.txt") wrong"
if [ "$mutant" = mutant ]; then
  if [ "$on" -ne 0 ] && [ "$off" -eq 0 ]; then echo "mutant caught"; exit 0; fi
  echo "MUTANT NOT CAUGHT"; exit 1
fi
if ! cmp -s "$out/split-on.txt" "$out/split-off.txt"; then echo "DIFFERENT RESULTS"; diff "$out/split-on.txt" "$out/split-off.txt" | head -20; exit 1; fi
[ "$on" -eq 0 ] && [ "$off" -eq 0 ]
