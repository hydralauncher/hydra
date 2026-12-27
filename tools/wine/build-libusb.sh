#!/bin/bash
# Builds libusb as an arm64 dylib, for wineusb.sys.
. "$(dirname "$0")/lib.sh"
"$HERE/fetch.sh" libusb
rm -rf "$OBJ/libusb"; mkdir -p "$OBJ/libusb"; cd "$OBJ/libusb"
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
say "building libusb"
"$SRC/libusb/configure" --prefix="$DEPS" --host=aarch64-apple-darwin --enable-shared --disable-static \
  CC="clang -arch arm64 $NO_PATHS" CFLAGS=-O2 >configure.log 2>&1 || { tail -30 configure.log; exit 1; }
nice make -s -j"$JOBS" >make.log 2>&1 || { tail -30 make.log; exit 1; }
make -s install >install.log 2>&1
say "libusb is in $DEPS"
