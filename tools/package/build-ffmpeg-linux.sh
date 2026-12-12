#!/usr/bin/env bash
set -euo pipefail

PREFIX=${HYDRA_FFMPEG_PREFIX:?set HYDRA_FFMPEG_PREFIX to the FFmpeg install prefix}
VERSION=8.0.1
SHA256=05ee0b03119b45c0bdb4df654b96802e909e0a752f72e4fe3794f487229e5a41
DOWNLOAD_RETRIES=3
CONFIGURE=(
  --enable-shared --disable-static --disable-programs --disable-doc --disable-debug
  --disable-autodetect --enable-zlib --enable-openssl --enable-libdav1d --enable-vaapi --enable-vdpau
)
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
elif [ -f "$PREFIX/.build-id" ] && [[ $(cat "$PREFIX/.build-id") =~ ^[0-9]+([.][0-9]+)+[[:space:]][0-9a-f]{64}[[:space:]]--enable-shared[[:space:]] ]]; then
  : # Existing prefixes created before the ownership marker was introduced.
else
  CONTENTS=$(find "$PREFIX" -mindepth 1 -maxdepth 1 -print -quit)
  if [ -n "$CONTENTS" ]; then
    echo "refusing non-empty unmanaged FFmpeg prefix: $PREFIX; choose a dedicated empty directory" >&2
    exit 1
  fi
fi
ID="$VERSION $SHA256 ${CONFIGURE[*]}"
if [ "$(cat "$PREFIX/.build-id" 2>/dev/null)" = "$ID" ]; then
  exit 0
fi
ARCHIVE="$PREFIX/src/ffmpeg-$VERSION.tar.xz"
if [ -L "$ARCHIVE" ] || [ -L "$ARCHIVE.part" ]; then
  echo "refusing symlinked FFmpeg archive in $PREFIX/src" >&2
  exit 1
fi
printf '%s\n' "$MARKER_CONTENT" > "$MARKER"
mkdir -p "$PREFIX/src"
if ! printf '%s  %s\n' "$SHA256" "$ARCHIVE" | sha256sum -c --status - 2>/dev/null; then
  curl -fsSL --retry "$DOWNLOAD_RETRIES" "https://ffmpeg.org/releases/ffmpeg-$VERSION.tar.xz" -o "$ARCHIVE.part"
  printf '%s  %s\n' "$SHA256" "$ARCHIVE.part" | sha256sum -c -
  mv "$ARCHIVE.part" "$ARCHIVE"
fi
BUILD=$(mktemp -d)
trap 'rm -rf "$BUILD"' EXIT
tar -xf "$ARCHIVE" -C "$BUILD" --strip-components=1
rm -rf "$PREFIX/lib" "$PREFIX/include" "$PREFIX/share" "$PREFIX/licenses" "$PREFIX/.build-id"
cd "$BUILD"
./configure --prefix="$PREFIX" --libdir="$PREFIX/lib" "${CONFIGURE[@]}"
make -j"$(nproc)"
make install
for lib in "$PREFIX"/lib/lib*.so.*; do
  # shellcheck disable=SC2016
  [ -L "$lib" ] || patchelf --set-rpath '$ORIGIN' "$lib"
done
mkdir -p "$PREFIX/licenses"
cp COPYING.LGPLv2.1 "$PREFIX/licenses/FFmpeg-LGPL-2.1.txt"
{
  printf 'FFmpeg %s, unmodified, is distributed under the GNU LGPL version 2.1 or later.\n' "$VERSION"
  printf 'Source: https://ffmpeg.org/releases/ffmpeg-%s.tar.xz\nSHA-256: %s\n' "$VERSION" "$SHA256"
  printf 'Configured with: %s\n' "${CONFIGURE[*]}"
  printf 'The shared libraries in this folder may be replaced with compatible builds.\n'
} > "$PREFIX/licenses/FFmpeg-NOTICE.txt"
printf '%s\n' "$ID" > "$PREFIX/.build-id"
