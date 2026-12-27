# What the renderers need of Wine at build time, and no Wine: winebuild, which
# marks DLLs as builtins, and the static libraries that set up a DLL's unix calls.
# These interfaces are the same in every Wine 11, so the renderers do not have to
# be rebuilt for the Wine they run under.
need bison flex
fetch wine
mkdir -p "$OBJ/winesdk"
libs=(winecrt0 ntdll dbghelp)
archs=(aarch64-windows i386-windows)
if [ ! -f "$OBJ/winesdk/Makefile" ]; then
  cd "$OBJ/winesdk"
  # arm64ec with aarch64 gives ARM64X archives, which hold both halves.
  run configure "$SRC/wine/configure" --enable-archs=i386,arm64ec,aarch64 \
    --disable-tests --without-x --without-freetype --without-gnutls --without-gstreamer \
    --without-vulkan --without-sdl --without-cups --without-ffmpeg
fi
targets=(tools/winebuild/winebuild)
for arch in "${archs[@]}"; do
  targets+=("libs/winecrt0/$arch/libwinecrt0.a" "dlls/ntdll/$arch/libntdll.a" "dlls/dbghelp/$arch/libdbghelp.a")
done
run build make -C "$OBJ/winesdk" -j "$JOBS" "${targets[@]}"
sdk="$DEPS/winesdk"
rm -rf "$sdk"
mkdir -p "$sdk/bin"
cp "$OBJ/winesdk/tools/winebuild/winebuild" "$sdk/bin/"
for arch in "${archs[@]}"; do
  mkdir -p "$sdk/lib/wine/$arch"
  for lib in "${libs[@]}"; do
    cp "$OBJ"/winesdk/{libs,dlls}/"$lib/$arch/lib$lib.a" "$sdk/lib/wine/$arch/" 2>/dev/null || true
    [ -f "$sdk/lib/wine/$arch/lib$lib.a" ] || die "no lib$lib.a for $arch"
  done
done
