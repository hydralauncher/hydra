#!/usr/bin/env bash
# Compiles the test programs with llvm-mingw into build/renderers/tests, and the
# library that watches presentation with Apple's clang.
set -euo pipefail
. "$(cd "$(dirname "$0")/.." && pwd)/lib/common.sh"
out="$BUILD/tests"
mkdir -p "$out"
cd "$HERE/tests/src"
compile() { # <arch> <program> <flags, sources and libraries...>
  local arch=$1 program=$2
  shift 2
  "$LLVM_MINGW/bin/$arch-w64-mingw32-clang++" -std=c++17 -O2 -Wall -Wextra -Wno-missing-field-initializers \
    -Wno-unused-function -Wno-unused-const-variable -Wno-c99-designator -Wno-c99-extensions -Wno-gnu \
    -fno-exceptions -fno-rtti -static -s -o "$out/$program-$arch.exe" "$@" -luuid -ldxguid -luser32
}
both() { compile x86_64 "$@"; compile i686 "$@"; }
both d3d9 d3d9.cpp -ld3d9
both fixed-d3d9 fixed.cpp -ld3d9
both early-d3d9 early.cpp
both selfread-d3d9 selfread.cpp -ld3d9
both aliased-d3d9 aliased.cpp -ld3d9
both d3d11 d3d11.cpp -ld3d11 -ldxgi
both asks-d3d11 asks11.cpp -ld3d11 -ldxgi
both video-d3d11 video.cpp -ld3d11 -ldxgi -ld3dcompiler
both movie-d3d11 movie.cpp -ld3d11 -ldxgi -lmfplat -lmfreadwrite -lmfuuid -lole32
both shared-d3d11 shared.cpp -ld3d11 -ldxgi
both revoked-d3d11 revoked.cpp -ld3d11 -ld3dcompiler
compile x86_64 d3d12 d3d12.cpp -ld3d12 -ldxgi
compile x86_64 asks-d3d12 asks12.cpp -ld3d12 -ldxgi
both asks-d3d9 asks9.cpp -ld3d9
compile x86_64 modern-d3d12 modern.cpp -ld3d12 -ldxgi
compile x86_64 removed-d3d12 removed.cpp -ld3d12 -ldxgi
compile x86_64 shared-d3d12 shared12.cpp -ld3d12 -ldxgi
compile x86_64 features-vulkan -I "$SRC/vulkan-headers/include" features.cpp
compile x86_64 remade-vulkan -I "$SRC/vulkan-headers/include" remade.cpp
# Clang uses SSE2 for i686. Old games compute with the x87 unit, which Wine's CPU emulator does another way.
compile i686 x87-d3d9 -mno-sse d3d9.cpp -ld3d9
compile i686 x87-fixed-d3d9 -mno-sse fixed.cpp -ld3d9
compile i686 x87-d3d11 -mno-sse d3d11.cpp -ld3d11 -ldxgi
both present-d3d9 -DAPI=d3d9 present.cpp present_d3d9.cpp -ld3d9
both swapchain-d3d9 -DAPI=d3d9 unseen.cpp present_d3d9.cpp -ld3d9
both present-d3d11 -DAPI=d3d11 present.cpp present_d3d11.cpp -ld3d11 -ldxgi
both swapchain-d3d11 -DAPI=d3d11 swapchain.cpp present_d3d11.cpp -ld3d11 -ldxgi
compile x86_64 swapchain-d3d12 -DAPI=d3d12 swapchain.cpp present_d3d12.cpp -ld3d12 -ldxgi
compile x86_64 present-d3d12 -DAPI=d3d12 present.cpp present_d3d12.cpp -ld3d12 -ldxgi
both scene-d3d9 -DAPI=d3d9 scene.cpp scene_d3d9.cpp -ld3d9
both scene-d3d11 -DAPI=d3d11 scene.cpp scene_d3d11.cpp -ld3d11 -ldxgi
compile x86_64 pace-d3d11 pace.cpp -ld3d11 -ldxgi
both siblings-d3d11 siblings.cpp -ld3d11 -ldxgi
both calls-d3d11 calls.cpp -ld3d11 -ldxgi
both burst-d3d11 burst.cpp -ld3d11 -ldxgi
both polls-d3d11 polls.cpp -ld3d11 -ldxgi
compile x86_64 scene-d3d12 -DAPI=d3d12 scene.cpp scene_d3d12.cpp -ld3d12 -ldxgi
xcrun clang -arch arm64 -fobjc-arc -O2 -Wall -Wextra -framework AVFoundation -framework CoreMedia -framework CoreVideo \
  -framework Foundation "$HERE/tests/native/clip.m" -o "$out/clip"
"$out/clip" "$out/clip.mp4"
for name in allocators barriers bodies joined late lateword pipelines samplers zeros; do
  xcrun clang -arch arm64 -O2 -Wall -Wextra -I "$SRC/vulkan-headers/include" "$HERE/tests/native/$name.c" -o "$out/$name"
done
xcrun clang -arch arm64 -fobjc-arc -O2 -Wall -Wextra -Wno-missing-field-initializers -framework Foundation -framework Metal \
  "$HERE/tests/native/specialized.m" -o "$out/specialized"
xcrun clang -arch arm64 -fobjc-arc -O2 -Wall -Wextra -Wno-missing-field-initializers -framework Foundation -framework Metal \
  "$HERE/tests/native/helpers.m" -o "$out/helpers"
xcrun clang -arch arm64 -fobjc-arc -O2 -Wall -Wextra -Wno-missing-field-initializers -I "$SRC/vulkan-headers/include" \
  -framework Foundation -framework Metal -framework QuartzCore "$HERE/tests/native/passes.m" -o "$out/passes"
# hydraglass and hydrasurface, Wine builtins. ARM64EC, like the renderers, for x86_64 programs.
glass="$out/glass/lib/wine"
rm -rf "$out/glass"
mkdir -p "$glass"/{aarch64-windows,i386-windows,aarch64-unix}
for name in glass surface; do
  for pair in arm64ec:aarch64-windows i686:i386-windows; do
    dll="$glass/${pair#*:}/hydra$name.dll"
    "$LLVM_MINGW/bin/${pair%%:*}-w64-mingw32-clang" -O2 -Wall -Wextra -shared -static -s -o "$dll" \
      "$HERE/tests/native/glass.c" "$DEPS/winesdk/lib/wine/${pair#*:}/libwinecrt0.a" -lntdll
    builtin_dll "$dll"
  done
  xcrun clang -arch arm64 -fobjc-arc -O2 -Wall -Wextra -dynamiclib -framework AppKit -framework Metal \
    -framework QuartzCore "$HERE/tests/native/$name.m" -o "$glass/aarch64-unix/hydra$name.so"
done
# How DXMT keeps a display's colours, by itself.
if [ -d "$SRC/dxmt" ]; then
  xcrun clang -arch arm64 -Wall -Wno-unused-function -fblocks -framework Cocoa -framework ColorSync \
    -I "$SRC/dxmt/src/winemetal/unix" "$HERE/tests/native/display.m" -o "$out/display"
fi
ls -l "$out"/*.exe "$glass"/*/*
