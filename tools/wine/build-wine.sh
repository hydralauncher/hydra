#!/bin/bash
# Builds Wine for arm64 macOS with arm64ec, aarch64 and i386 PE modules, and
# installs it into $STAGE.
. "$(dirname "$0")/lib.sh"
check_toolchain
"$HERE/fetch.sh" wine
[ -f "$DEPS/lib/libfreetype.6.dylib" ] || "$HERE/build-freetype.sh"
[ -f "$DEPS/lib/libgnutls.30.dylib" ] || "$HERE/build-gnutls.sh"
[ -f "$DEPS/lib/libusb-1.0.0.dylib" ] || "$HERE/build-libusb.sh"
"$HERE/build-gstreamer.sh"

# Only what is listed is used, so a Homebrew package on the build machine
# cannot change the result.
options=(
  --with-freetype --with-gnutls --with-usb --with-vulkan --with-coreaudio --with-opencl
  --with-gstreamer
  --without-alsa --without-capi --without-cups --without-dbus --without-ffmpeg
  --without-fontconfig --without-gettext --without-gphoto --without-gssapi
  --without-hwloc --without-inotify --without-krb5 --without-netapi
  --without-opengl --without-oss --without-pcap --without-pcsclite --without-pulse
  --without-sane --without-sdl --without-udev --without-v4l2 --without-va
  --without-wayland --without-x
)
mkdir -p "$OBJ/wine"; cd "$OBJ/wine"
# First, before a MinGW from Homebrew: with GNU dlltool's import libraries lld makes normal imports of
# delayed ones. The 32-bit DLLs then all load at start, in an order that crashes the first program.
export PATH="$LLVM_MINGW/bin:$PATH"
# pipe2 is in the macOS 27 SDK but not in older systems, and configure cannot tell.
# The target is part of the command: a make outside of this script does not have our environment.
cc="/usr/bin/clang -arch arm64 -mmacosx-version-min=$MACOSX_DEPLOYMENT_TARGET"
if [ ! -f Makefile ] || ! grep -qF "CC = $cc" Makefile || ! grep -qF -- "$NO_PATHS" Makefile \
  || ! grep -q '^GSTREAMER_LIBS = .*-lgstmedia' Makefile; then
  say "configuring wine"
  # make does not notice other flags, so nothing old may stay.
  cd "$OBJ"; rm -rf "$OBJ/wine"; mkdir "$OBJ/wine"; cd "$OBJ/wine"
  "$SRC/wine/configure" --prefix="$WINE_PREFIX" --host=aarch64-apple-darwin --disable-tests \
    --enable-archs=arm64ec,aarch64,i386 --with-mingw=llvm-mingw "${options[@]}" \
    CC="$cc" OBJC="$cc" CFLAGS="-g -O2 $NO_PATHS" OBJCFLAGS="-g -O2 $NO_PATHS" CROSSCFLAGS="-g -O2 $NO_PATHS" \
    FREETYPE_CFLAGS="-I$DEPS/include/freetype2" FREETYPE_LIBS="-L$DEPS/lib -lfreetype" \
    GNUTLS_CFLAGS="-I$DEPS/include" GNUTLS_LIBS="-L$DEPS/lib -lgnutls" \
    USB_CFLAGS="-I$DEPS/include/libusb-1.0" USB_LIBS="-L$DEPS/lib -lusb-1.0" \
    GSTREAMER_CFLAGS="-I$DEPS/include/gstmedia/gstreamer-1.0 -I$DEPS/include/gstmedia/glib-2.0" \
    GSTREAMER_LIBS="-L$DEPS/lib -lgstmedia" \
    ac_cv_func_pipe2=no \
    ac_cv_lib_soname_gnutls=@loader_path/../../external/libgnutls.30.dylib \
    ac_cv_lib_soname_vulkan=@loader_path/../../external/libvulkan.1.dylib \
    ac_cv_lib_soname_freetype=@loader_path/../../external/libfreetype.6.dylib
fi
grep -q '^GSTREAMER_LIBS = .*-lgstmedia' Makefile && ! grep -q '^DISABLED_SUBDIRS.*winegstreamer' Makefile \
  || die "configure left winegstreamer out, see $OBJ/wine/config.log"
say "building wine"
nice make -s -j"$JOBS"
for arch in aarch64 i386; do
  "$LLVM_MINGW/bin/llvm-readobj" --coff-imports "dlls/ucrtbase/$arch-windows/ucrtbase.dll" | grep -q '^DelayImport' \
    || die "the $arch DLLs have no delay imports"
done
rm -rf "$BUILD/stage"
make -s install DESTDIR="$BUILD/stage"
say "wine is in $STAGE"
