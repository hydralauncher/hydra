#!/usr/bin/env bash
# Builds and runs quadsplit against a KosmicKrisp driver: as built, with
# MESA_KK_DEBUG=no_sampler_split, and with no_quad_gradients. The first two have to be right in
# every case, marked or not; the third has to fail. Needs glslangValidator on the path.
#   quadsplit.sh <libvulkan_kosmickrisp.dylib> <vulkan headers include dir> <out dir>
set -uo pipefail
driver=$1 headers=$2 out=$3
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$out"
: > "$out/quadsplit.h"
gen() { glslangValidator -V --target-env vulkan1.2 -S "$1" "${@:3}" --vn "spirv_quad_$2" -o "$out/part.h" "$here/quadsplit.glsl" >/dev/null && cat "$out/part.h" >> "$out/quadsplit.h"; }
gen vert vert -DSTAGE=0 || exit 2
for kind in 0 1 2 3 4; do
  gen frag "${kind}_marked" -DSTAGE=1 -DKIND=$kind '-DINDEX(i)=nonuniformEXT(i)' && gen frag "${kind}_unmarked" -DSTAGE=1 -DKIND=$kind '-DINDEX(i)=i' &&
    gen frag "${kind}_loop" -DSTAGE=1 -DKIND=$kind -DLOOP '-DINDEX(i)=i' || exit 2
done
rm -f "$out/part.h"
xcrun clang -arch arm64 -O2 -Wall -Wextra -I "$headers" -I "$out" "$here/quadsplit.c" -o "$out/quadsplit" || exit 2
"$out/quadsplit" "$driver" > "$out/quad-on.txt"; on=$?
MESA_KK_DEBUG=no_sampler_split "$out/quadsplit" "$driver" > "$out/quad-off.txt"; off=$?
MESA_KK_DEBUG=no_quad_gradients "$out/quadsplit" "$driver" > "$out/quad-old.txt"; old=$?
echo "as built: exit $on, $(tail -1 "$out/quad-on.txt"); no_sampler_split: exit $off, $(tail -1 "$out/quad-off.txt"); no_quad_gradients: exit $old, $(tail -1 "$out/quad-old.txt")"
grep -h "WRONG" "$out/quad-on.txt" "$out/quad-off.txt" | head -40
# Without the gradients the fault has to show, or the test proves nothing
[ "$old" -ne 0 ] || { echo "COUNTER-CHECK DID NOT FAIL"; exit 1; }
[ "$on" -eq 0 ] && [ "$off" -eq 0 ]
