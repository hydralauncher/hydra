#!/usr/bin/env bash
# FFmpeg and dav1d for Hydra's macOS package, from their checksum-pinned
# sources: the same FFmpeg version and LGPL configuration as
# build-ffmpeg-linux.sh (never Homebrew's build, which is GPL), for arm64 and
# the macOS version the app supports. TLS and hardware decoding come from the
# system (Secure Transport, VideoToolbox), so nothing else is bundled.
#
# Needs Xcode's command line tools, pkg-config, meson and ninja.
# HYDRA_FFMPEG_PREFIX is an empty folder of its own; running it again does
# nothing until a version or a flag changes. HYDRA_BUILD_JOBS limits the
# parallel jobs.
set -euo pipefail

PREFIX=${HYDRA_FFMPEG_PREFIX:?set HYDRA_FFMPEG_PREFIX to the FFmpeg install prefix}
# keep in sync with build-ffmpeg-linux.sh
VERSION=8.0.1
SHA256=05ee0b03119b45c0bdb4df654b96802e909e0a752f72e4fe3794f487229e5a41
DAV1D_VERSION=1.5.5
DAV1D_SHA256=ca96b1d0ba3f01f55de7231d775892b64994ba061aaeeaaa4f662a390b3abf9e
DOWNLOAD_RETRIES=3
JOBS=${HYDRA_BUILD_JOBS:-$(sysctl -n hw.ncpu)}
export MACOSX_DEPLOYMENT_TARGET=26.0
# room for package-macos.sh to rewrite the libraries' install names
LINK_FLAGS="-arch arm64 -Wl,-headerpad_max_install_names"
# the prefix that FFmpeg's libraries name, instead of the build machine's folder
RECORDED_PREFIX=/hydra-ffmpeg
CONFIGURE=(
  --enable-shared --disable-static --disable-programs --disable-doc --disable-debug
  --disable-autodetect --enable-zlib --enable-securetransport --enable-libdav1d
  --enable-videotoolbox --arch=arm64 --cc=clang
)
DAV1D_CONFIGURE=(
  --buildtype=release --default-library=shared
  -Denable_tools=false -Denable_tests=false
)

[ "$(uname -sm)" = "Darwin arm64" ] || { echo "this builds on Apple Silicon only" >&2; exit 1; }
for tool in pkg-config meson ninja; do
  command -v "$tool" >/dev/null || { echo "$tool not found (brew install pkgconf meson ninja)" >&2; exit 1; }
done
mkdir -p "$PREFIX"
PREFIX=$(cd "$PREFIX" && pwd -P)
MARKER="$PREFIX/.hydra-ffmpeg-managed"
MARKER_CONTENT="Hydra Neo FFmpeg prefix v1"
for path in src lib include share licenses .build-id .hydra-ffmpeg-managed; do
  if [ -L "$PREFIX/$path" ]; then
    echo "refusing FFmpeg prefix with symlink: $PREFIX/$path" >&2
    exit 1
  fi
done
if [ -e "$MARKER" ]; then
  if [ ! -f "$MARKER" ] || [ "$(cat "$MARKER")" != "$MARKER_CONTENT" ]; then
    echo "invalid FFmpeg prefix marker: $MARKER" >&2
    exit 1
  fi
elif [ -n "$(find "$PREFIX" -mindepth 1 -maxdepth 1 -print -quit)" ]; then
  echo "refusing non-empty unmanaged FFmpeg prefix: $PREFIX; choose a dedicated empty directory" >&2
  exit 1
fi
ID="$VERSION $SHA256 ${CONFIGURE[*]} dav1d $DAV1D_VERSION $DAV1D_SHA256 ${DAV1D_CONFIGURE[*]} macOS $MACOSX_DEPLOYMENT_TARGET $LINK_FLAGS $RECORDED_PREFIX"
if [ "$(cat "$PREFIX/.build-id" 2>/dev/null)" = "$ID" ]; then
  exit 0
fi
printf '%s\n' "$MARKER_CONTENT" > "$MARKER"
mkdir -p "$PREFIX/src"

# fetch <url> <sha256>: the verified archive's path, downloaded when missing
fetch() {
  local archive
  archive="$PREFIX/src/$(basename "$1")"
  if [ -L "$archive" ] || [ -L "$archive.part" ]; then
    echo "refusing symlinked archive in $PREFIX/src" >&2
    return 1
  fi
  if ! printf '%s  %s\n' "$2" "$archive" | shasum -a 256 -c --status - 2>/dev/null; then
    curl -fsSL --retry "$DOWNLOAD_RETRIES" "$1" -o "$archive.part"
    printf '%s  %s\n' "$2" "$archive.part" | shasum -a 256 -c - >&2
    mv "$archive.part" "$archive"
  fi
  printf '%s\n' "$archive"
}
FFMPEG_URL="https://ffmpeg.org/releases/ffmpeg-$VERSION.tar.xz"
DAV1D_URL="https://downloads.videolan.org/pub/videolan/dav1d/$DAV1D_VERSION/dav1d-$DAV1D_VERSION.tar.xz"
FFMPEG_ARCHIVE=$(fetch "$FFMPEG_URL" "$SHA256")
DAV1D_ARCHIVE=$(fetch "$DAV1D_URL" "$DAV1D_SHA256")

BUILD=$(mktemp -d)
trap 'rm -rf "$BUILD"' EXIT
mkdir "$BUILD/ffmpeg" "$BUILD/dav1d"
tar -xf "$FFMPEG_ARCHIVE" -C "$BUILD/ffmpeg" --strip-components=1
tar -xf "$DAV1D_ARCHIVE" -C "$BUILD/dav1d" --strip-components=1
rm -rf "${PREFIX:?}"/{lib,include,share,licenses,.build-id}

cd "$BUILD/dav1d"
CFLAGS="-arch arm64" LDFLAGS="$LINK_FLAGS" meson setup build \
  --prefix "$PREFIX" --libdir lib "${DAV1D_CONFIGURE[@]}"
ninja -C build -j "$JOBS" install

cd "$BUILD/ffmpeg"
# only the dav1d built above, never a library Homebrew has
export PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig"
unset PKG_CONFIG_PATH
./configure --prefix="$PREFIX" --libdir="$PREFIX/lib" "${CONFIGURE[@]}" \
  --extra-cflags="-arch arm64" --extra-ldflags="$LINK_FLAGS"
grep -qx '#define CONFIG_GPL 0' config.h && grep -qx '#define CONFIG_NONFREE 0' config.h || {
  echo "this FFmpeg configuration isn't LGPL" >&2
  exit 1
}
python3 -I - "$PREFIX" "$RECORDED_PREFIX" <<'PY'
import pathlib, sys
config = pathlib.Path("config.h")
config.write_text(config.read_text().replace(sys.argv[1], sys.argv[2]))
PY
make -j"$JOBS"
make install

mkdir -p "$PREFIX/licenses"
cp COPYING.LGPLv2.1 "$PREFIX/licenses/FFmpeg-LGPL-2.1.txt"
cp "$BUILD/dav1d/COPYING" "$PREFIX/licenses/dav1d-BSD-2-Clause.txt"
{
  printf 'FFmpeg %s, unmodified, is distributed under the GNU LGPL version 2.1 or later.\n' "$VERSION"
  printf 'Source: %s\nSHA-256: %s\n' "$FFMPEG_URL" "$SHA256"
  printf 'Configured with: %s\n' "${CONFIGURE[*]}"
  printf 'The shared libraries in this folder may be replaced with compatible builds.\n'
  printf '\ndav1d %s, unmodified, is distributed under the BSD 2-Clause license.\n' "$DAV1D_VERSION"
  printf 'Source: %s\nSHA-256: %s\n' "$DAV1D_URL" "$DAV1D_SHA256"
} > "$PREFIX/licenses/FFmpeg-NOTICE.txt"
printf '%s\n' "$ID" > "$PREFIX/.build-id"
