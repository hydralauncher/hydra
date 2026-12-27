#!/bin/bash
# Builds what winegstreamer.dll needs to play media: GStreamer with the few plugins Wine uses, linked
# with GLib, PCRE2 and FFmpeg into one arm64 dylib. There is no plugin folder to find or scan, and no registry.
#
# H.264, AAC and MPEG audio are decoded by macOS (VideoToolbox and AudioToolbox). FFmpeg decodes what macOS
# does not. Everything in it is LGPL-2.1-or-later or freer.
#
#   HYDRA_WINE_MEDIA_WINDOWS_CODECS=0  leaves out the decoders of WMV, VC-1 and WMA, which patents may cover
. "$(dirname "$0")/lib.sh"
sources=(pcre2 proxy-libintl glib ffmpeg gstreamer gst-plugins-base gst-plugins-good gst-plugins-bad gst-plugins-ugly gst-libav)
"$HERE/fetch.sh" "${sources[@]}"
windows_codecs=${HYDRA_WINE_MEDIA_WINDOWS_CODECS:-1}

M=$OBJ/media          # objects
ROOT=$M/root          # static libraries and headers
LIB=$DEPS/lib/libgstmedia.1.dylib

stamp=$({ for s in "${sources[@]}"; do patch_id "$s"; done; sha256 "$HERE/build-gstreamer.sh"
  echo "$windows_codecs $MACOSX_DEPLOYMENT_TARGET"; } | sha256)
if [ -f "$LIB" ] && [ "$(cat "$M/stamp" 2>/dev/null)" = "$stamp" ]; then say "GStreamer is ready"; exit; fi
rm -rf "$M"; mkdir -p "$ROOT/lib/pkgconfig" "$M/bin"

# Only what is built here may be found, whatever Homebrew has installed.
for tool in meson ninja; do ln -s "$(command -v $tool)" "$M/bin/$tool"; done
ln -s "$(command -v pkgconf || command -v pkg-config)" "$M/bin/pkg-config"
export PATH="$ROOT/bin:$M/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export PKG_CONFIG_LIBDIR="$ROOT/lib/pkgconfig:$ROOT/lib/gstreamer-1.0/pkgconfig" PKG_CONFIG_PATH=
unset CFLAGS LDFLAGS CPPFLAGS
sdk=$(xcrun --show-sdk-path)
export SDKROOT=$sdk

run() { local log=$1; shift; nice "$@" >"$M/$log.log" 2>&1 || { tail -40 "$M/$log.log"; die "$log failed, see $M/$log.log"; }; }

say "building pcre2"
mkdir "$M/pcre2"
( cd "$M/pcre2"
  run pcre2-configure "$SRC/pcre2/configure" --prefix="$ROOT" --host=aarch64-apple-darwin --disable-shared --enable-static \
    --disable-pcre2grep-libz --disable-pcre2grep-libbz2 CC="clang -arch arm64 $NO_PATHS" CFLAGS=-O2
  run pcre2-make make -s -j"$JOBS" install )

# macOS has libffi, but no .pc file for it.
cat >"$ROOT/lib/pkgconfig/libffi.pc" <<PC
Name: libffi
Description: libffi of macOS
Version: 3.4.0
Libs: -lffi
Cflags: -I$sdk/usr/include/ffi
PC

cat >"$M/native.ini" <<INI
[binaries]
c = ['clang', '-arch', 'arm64', '$NO_PATHS']
cpp = ['clang++', '-arch', 'arm64', '$NO_PATHS']
objc = ['clang', '-arch', 'arm64', '$NO_PATHS']
objcpp = ['clang++', '-arch', 'arm64', '$NO_PATHS']
pkg-config = '$M/bin/pkg-config'
INI

# meson_build <source> [option...]
meson_build() {
  local name=$1; shift
  say "building $name"
  run "$name-setup" meson setup "$M/$name" "$SRC/$name" --native-file "$M/native.ini" --prefix="$ROOT" --libdir=lib \
    --buildtype=release --default-library=static --wrap-mode=nodownload -Db_ndebug=if-release "$@"
  # They also keep the folders they were configured for, and nothing reads those.
  find "$M/$name" -name config.h -exec sed -i '' "s|\"$ROOT|\"$WINE_PREFIX|g" {} +
  sed -i '' -E "s|(-D[A-Z_]+=[\\\\]*\")$ROOT|\\1$WINE_PREFIX|g" "$M/$name/build.ninja"
  run "$name-build" ninja -C "$M/$name" -j"$JOBS" install
}

meson_build proxy-libintl
# GLib looks for libintl with the compiler, not with pkg-config.
export CPATH=$ROOT/include LIBRARY_PATH=$ROOT/lib
meson_build glib -Dauto_features=disabled -Dtests=false -Dintrospection=disabled -Dnls=disabled -Dglib_debug=disabled

say "building ffmpeg"
# Decoders only, and no H.264, HEVC or AAC among them. MPEG-1, MPEG-2 and MPEG-4 part 2 are free of patents.
decoders=(mpeg1video mpeg2video mpeg4 msmpeg4v1 msmpeg4v2 msmpeg4v3 cinepak indeo2 indeo3 indeo4 indeo5 mjpeg msvideo1 msrle
  adpcm_ms adpcm_ima_wav)
[ "$windows_codecs" = 0 ] || decoders+=(wmv1 wmv2 wmv3 vc1 wmav1 wmav2 wmapro wmavoice wmalossless)
mkdir "$M/ffmpeg"
( cd "$M/ffmpeg"
  run ffmpeg-configure "$SRC/ffmpeg/configure" --prefix="$ROOT" --arch=arm64 --cc="clang -arch arm64 $NO_PATHS" --enable-static --disable-shared \
    --enable-pic --disable-autodetect --disable-everything --disable-programs --disable-doc --disable-network --disable-avdevice \
    --disable-swscale --disable-debug --enable-avfilter $(printf ' --enable-decoder=%s' "${decoders[@]}")
  grep -q '^#define CONFIG_GPL 0' config.h && grep -q '^#define CONFIG_NONFREE 0' config.h || die "FFmpeg is not LGPL"
  run ffmpeg-make make -s -j"$JOBS" install )

common=(-Dauto_features=disabled -Dtests=disabled -Dnls=disabled -Ddoc=disabled -Dpackage-name="GStreamer for Hydra's Wine"
  -Dpackage-origin=https://github.com/hydralauncher/hydra)
no_debug=(-Dglib_debug=disabled -Dgobject-cast-checks=disabled -Dglib-asserts=disabled)
meson_build gstreamer "${common[@]}" "${no_debug[@]}" -Dgst_parse=false -Dregistry=false -Dtracer_hooks=false -Doption-parsing=true \
  -Dc_args=-DGST_FULL_STATIC_COMPILATION
meson_build gst-plugins-base "${common[@]}" "${no_debug[@]}" -Dplayback=enabled -Dtypefind=enabled -Daudioconvert=enabled \
  -Daudioresample=enabled -Dvideoconvertscale=enabled -Dgl=enabled -Dgl_api=opengl -Dgl_platform=cgl -Dgl_winsys=cocoa
meson_build gst-plugins-good "${common[@]}" "${no_debug[@]}" -Daudioparsers=enabled -Davi=enabled -Ddeinterlace=enabled \
  -Did3demux=enabled -Dapetag=enabled -Disomp4=enabled -Dvideofilter=enabled -Dwavparse=enabled -Dosxaudio=enabled
meson_build gst-plugins-bad "${common[@]}" "${no_debug[@]}" -Dmpegdemux=enabled -Dvideoparsers=enabled -Dgl=enabled -Dapplemedia=enabled
meson_build gst-plugins-ugly "${common[@]}" "${no_debug[@]}" -Dasfdemux=enabled
meson_build gst-libav -Ddoc=disabled -Dtests=disabled

say "linking ${LIB##*/}"
plugins=(coreelements playback typefindfunctions audioconvert audioresample videoconvertscale audioparsers avi deinterlace id3demux
  apetag isomp4 videofilter wavparse osxaudio mpegpsdemux videoparsersbad applemedia asf libav)
{
  echo '#include <gst/gst.h>'
  for p in "${plugins[@]}"; do echo "GST_PLUGIN_STATIC_DECLARE($p);"; done
  echo 'void gst_init_static_plugins(void) {'
  for p in "${plugins[@]}"; do echo "  GST_PLUGIN_STATIC_REGISTER($p);"; done
  echo '}'
} >"$M/plugins.c"
archives=() pcs=()
for p in "${plugins[@]}"; do
  [ -f "$ROOT/lib/gstreamer-1.0/libgst$p.a" ] || die "no plugin $p"
  pcs+=("gst$p")
done
clang -arch arm64 -O2 -c "$M/plugins.c" -o "$M/plugins.o" $(pkg-config --cflags gstreamer-1.0)
printf '%s\n' '_gst_*' '_g_*' '__gst_*' >"$M/exports"
# All of the libraries that winegstreamer uses, not only what the plugins need of them.
whole=(); for l in gstreamer-1.0 gstbase-1.0 gstvideo-1.0 gstaudio-1.0 gsttag-1.0 gobject-2.0 glib-2.0; do whole+=("-Wl,-force_load,$ROOT/lib/lib$l.a"); done
clang -arch arm64 -dynamiclib -o "$M/${LIB##*/}" "$M/plugins.o" "${whole[@]}" -install_name "$LIB" -Wl,-dead_strip \
  -Wl,-S -Wl,-exported_symbols_list,"$M/exports" $(pkg-config --static --libs "${pcs[@]}" gstreamer-1.0 gstreamer-video-1.0 \
  gstreamer-audio-1.0 gstreamer-tag-1.0 | tr ' ' '\n' | awk '/^-Wl,-rpath/ { next } $0 == "-framework" { getline f; $0 = $0 " " f } NF && !seen[$0]++') \
  >"$M/link.log" 2>&1 || { tail -40 "$M/link.log"; die "the link failed"; }
otool -L "$M/${LIB##*/}" | awk 'NR > 2 && $1 !~ /^(\/usr\/lib\/|\/System\/)/ { print $1 }' | { ! grep .; } || die "it links to something else"
# Only its name does, which assemble.sh changes.
! otool -L "$M/${LIB##*/}" | sed 1,2d | grep -F "$BUILD" && ! grep -qF -e "$OBJ" -e "$SRC" "$M/${LIB##*/}" || die "it shows where it was built"
! nm -a "$M/${LIB##*/}" | grep -E ' _ff_(h264|hevc|aac)_decoder$' || die "it has a decoder that macOS should provide"
mkdir -p "$DEPS/lib" "$DEPS/include/gstmedia"
cp "$M/${LIB##*/}" "$LIB"; ln -sf "${LIB##*/}" "$DEPS/lib/libgstmedia.dylib"
cp -R "$ROOT/include/gstreamer-1.0" "$ROOT/include/glib-2.0" "$DEPS/include/gstmedia/"
cp "$ROOT/lib/glib-2.0/include/glibconfig.h" "$DEPS/include/gstmedia/glib-2.0/"
echo "$windows_codecs" >"$DEPS/lib/libgstmedia.codecs"
echo "$stamp" >"$M/stamp"
say "GStreamer is in $LIB ($(du -h "$LIB" | cut -f1 | tr -d ' '))"
