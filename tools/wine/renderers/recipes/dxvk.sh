# DXVK: D3D8 to D3D11 on Vulkan, and the DXGI that vkd3d-proton presents with.
# PE code alone, as vkd3d-proton.
need meson ninja glslang
fetch dxvk
src="$SRC/dxvk"
stage_begin
for target in arm64x:aarch64-windows win32:i386-windows; do
  cross="${target%%:*}"
  arch="${target##*:}"
  file="$src/build-$cross.txt"
  [ "$cross" != win32 ] || file="$(i686_cross "$file" dxvk-win32)"
  dir="$OBJ/dxvk-$cross"
  rm -rf "$dir"
  run "setup-$cross" meson setup --cross-file "$file" --buildtype release --strip \
    --prefix "$dir/install" --bindir bin --libdir bin -Db_ndebug=if-release "$dir" "$src"
  run "build-$cross" ninja -C "$dir" -j "$JOBS" install
  mkdir -p "$STAGE/lib/wine/$arch"
  cp "$dir/install/bin/"*.dll "$STAGE/lib/wine/$arch/"
done
builtin_dll "$STAGE"/lib/wine/*/*.dll
license DXVK.txt "$src/LICENSE"
license dxbc-spirv.txt "$src/subprojects/dxbc-spirv/LICENSE"
stage_end
