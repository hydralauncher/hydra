#!/usr/bin/env bash
set -euo pipefail

OUT=${1:?usage: build-libjpeg-linux.sh <out dir>}
VERSION=3.2.2
SHA256=6d47c2b56790451c118a7a5d6a905c7a0f0ca51ba7adeaf5321f576d95ed385a
DOWNLOAD_RETRIES=3

mkdir -p "$OUT"
BUILD=$(mktemp -d)
trap 'rm -rf "$BUILD"' EXIT
curl --proto '=https' -fsSL --retry "$DOWNLOAD_RETRIES" -o "$BUILD/source.tar.gz" \
  "https://github.com/libjpeg-turbo/libjpeg-turbo/releases/download/$VERSION/libjpeg-turbo-$VERSION.tar.gz"
printf '%s  %s\n' "$SHA256" "$BUILD/source.tar.gz" | sha256sum -c -
mkdir "$BUILD/source"
tar -xf "$BUILD/source.tar.gz" -C "$BUILD/source" --strip-components=1
cmake -S "$BUILD/source" -B "$BUILD/build" -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_SKIP_RPATH=1 -DWITH_JPEG8=1 -DREQUIRE_SIMD=1 -DENABLE_STATIC=0 \
  -DWITH_TURBOJPEG=0 -DWITH_TOOLS=0 -DWITH_TESTS=0
cmake --build "$BUILD/build" --parallel "$(nproc)"
cp -L "$BUILD/build/libjpeg.so.8" "$OUT/"
cp "$BUILD/source/LICENSE.md" "$OUT/libjpeg-turbo-LICENSE.md"
cp "$BUILD/source/README.ijg" "$OUT/libjpeg-turbo-README.ijg"
