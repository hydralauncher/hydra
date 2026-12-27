# vkd3d-proton: D3D12 on Vulkan. 64-bit only, as D3D12 games are. PE code alone:
# it reaches the Vulkan driver through Wine's winevulkan.
need meson ninja glslang
fetch vkd3d-proton
src="$SRC/vkd3d-proton"
dir="$OBJ/vkd3d-proton-arm64x"
rm -rf "$dir"
run setup meson setup --cross-file "$src/build-arm64x.txt" --buildtype release --strip \
  --prefix "$dir/install" --bindir bin --libdir bin "$dir" "$src"
run build ninja -C "$dir" -j "$JOBS" install
stage_begin
mkdir -p "$STAGE/lib/wine/aarch64-windows"
cp "$dir/install/bin/"{d3d12,d3d12core}.dll "$STAGE/lib/wine/aarch64-windows/"
builtin_dll "$STAGE/lib/wine/aarch64-windows/"*.dll
license vkd3d-proton.txt "$src/COPYING"
license vkd3d-proton-LGPL-2.1.txt "$src/LICENSE"
license dxil-spirv.txt "$src/subprojects/dxil-spirv/LICENSE.MIT"
stage_end
