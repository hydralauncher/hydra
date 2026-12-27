# DXMT: D3D10, D3D11 and D3D12 on Metal.
#   aarch64-windows  ARM64X, from upstream's build-arm64ec.txt
#   i386-windows     i386, no D3D12
#   aarch64-unix     winemetal.so, from the ARM64X build: DXMT builds it as the
#                    native side of that cross build
need meson ninja xxd glslang
need_metal
fetch dxmt
src="$SRC/dxmt"
common=(--buildtype release --strip -Dnative_llvm_path="$DEPS/llvm-15" -Dwine_install_path="$DEPS/winesdk")

setup() { # <build folder> <cross file> <options...>
  local dir="$OBJ/$1" cross="$2"
  shift 2
  rm -rf "$dir"
  run "setup-$(basename "$dir")" meson setup --cross-file "$cross" --prefix "$dir/install" \
    "${common[@]}" "$@" "$dir" "$src"
}
setup dxmt-arm64x "$src/build-arm64ec.txt" -Denable_d3d12=true -Denable_nvapi=true -Denable_nvngx=true
run build-arm64x ninja -C "$OBJ/dxmt-arm64x" -j "$JOBS"
run install-arm64x meson install -C "$OBJ/dxmt-arm64x"

# Only the DLLs. This tree's winemetal.so would be an x86_64 one.
setup dxmt-i386 "$(i686_cross "$src/build-win32.txt" dxmt-win32)"
run build-i386 ninja -C "$OBJ/dxmt-i386" -j "$JOBS" \
  src/dxgi/dxgi.dll src/d3d11/d3d11.dll src/d3d10/d3d10core.dll src/winemetal/winemetal.dll

sjlj=$("$LLVM_MINGW/bin/llvm-nm" "$OBJ/dxmt-i386/src/d3d11/d3d11.dll" | grep -c Unwind_SjLj || true)
[ "$sjlj" = 0 ] || die "the i386 DLLs were built with SJLJ exceptions"

stage_begin
wine="$STAGE/lib/wine"
mkdir -p "$wine"/{aarch64-windows,i386-windows,aarch64-unix}
cp "$OBJ/dxmt-arm64x/install/aarch64-windows/"*.dll "$wine/aarch64-windows/"
for dll in dxgi/dxgi d3d11/d3d11 d3d10/d3d10core winemetal/winemetal; do
  cp "$OBJ/dxmt-i386/src/$dll.dll" "$wine/i386-windows/"
done
"$LLVM_MINGW/bin/i686-w64-mingw32-strip" "$wine/i386-windows/"*.dll
builtin_dll "$wine"/*-windows/*.dll
cp "$OBJ/dxmt-arm64x/src/winemetal/unix/winemetal.so" "$wine/aarch64-unix/"
strip -x "$wine/aarch64-unix/winemetal.so"
license DXMT.txt "$src/LICENSE"
license DXMT-LGPL-2.1.txt "$src/COPYING.LIB"
license DXMT-MIT-until-0.80.txt "$src/LICENSE.OLD"
license DXVK.txt "$src/src/util/dxvk.LICENSE"
license LLVM.txt "$SRC/llvm-15/llvm/LICENSE.TXT"
stage_end
