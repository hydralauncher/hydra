# D9MT: another D3D9 on Metal, DXVK's front-end with a Metal 4 backend. 64-bit
# only here: upstream has no i386 build of the arm64 bridge.
#   aarch64-windows  ARM64EC, not ARM64X, so for x86_64 programs only
#   aarch64-unix     d9mtmetal.so
need cmake ninja glslangValidator spirv-cross
fetch d9mt dxbc-spirv
src="$SRC/d9mt"
# Upstream's scripts look for their dependencies in fixed places.
mkdir -p "$src/third_party" "$src/toolchains"
rm -rf "$src/third_party/dxbc-spirv"
cp -Rc "$SRC/dxbc-spirv" "$src/third_party/dxbc-spirv"
for patch in "$src"/patches/dxbc-spirv/*.patch; do
  patch -p1 -s -N -d "$src/third_party/dxbc-spirv" <"$patch" || die "$patch does not apply"
done
export LLVM_MINGW D9MT_LLVM="$DEPS/llvm-15" D9MT_JOBS="$JOBS" D9MT_NO_CCACHE=1 SMOKE=0
bash="$BREW/bin/bash"
cd "$src"
run driver env ARCH=arm64ec "$bash" scripts/build-driver.sh
run bridge env ARCH=arm64 "$bash" scripts/build-bridge.sh
stage_begin
wine="$STAGE/lib/wine"
mkdir -p "$wine"/{aarch64-windows,aarch64-unix}
cp build/driver-arm64ec/d3d9.dll build/bridge-arm64/d9mtmetal.dll "$wine/aarch64-windows/"
arm64ec-w64-mingw32-strip "$wine/aarch64-windows/d3d9.dll"
builtin_dll "$wine/aarch64-windows/d3d9.dll"
cp build/bridge-arm64/d9mtmetal.so "$wine/aarch64-unix/"
strip -x "$wine/aarch64-unix/d9mtmetal.so"
license D9MT.txt LICENSE
license D9MT-bridge.txt bridge/LICENSE
license D9MT-bridge-LGPL-2.1.txt bridge/COPYING.LIB
license D9MT-notices.md THIRD_PARTY_NOTICES.md
cp LICENSES/* "$STAGE/share/licenses/"
stage_end
