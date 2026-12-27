#!/bin/bash
# Builds GnuTLS with its own GMP, Nettle and libtasn1 for arm64: Wine's TLS (schannel,
# and winhttp and wininet through it), certificates (crypt32) and bcrypt use it.
. "$(dirname "$0")/lib.sh"
"$HERE/fetch.sh" gmp nettle libtasn1 gnutls

# Only the libraries above may be found, whatever Homebrew has installed.
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
export PKG_CONFIG=/usr/bin/false
export CC="clang -arch arm64 $NO_PATHS" CXX="clang++ -arch arm64 $NO_PATHS" CPPFLAGS="-I$DEPS/include" CFLAGS=-O2 CXXFLAGS=-O2 LDFLAGS="-L$DEPS/lib"
common=(--prefix="$DEPS" --host=aarch64-apple-darwin --enable-shared --disable-static)

build() {
  local name=$1; shift
  say "building $name"
  rm -rf "$OBJ/$name"; mkdir -p "$OBJ/$name"
  (
    cd "$OBJ/$name"
    "$SRC/$name/configure" "${common[@]}" "$@" >configure.log 2>&1 || { tail -30 configure.log; exit 1; }
    nice make -s -j"$JOBS" >make.log 2>&1 || { tail -30 make.log; exit 1; }
    make -s install >install.log 2>&1 || { tail -30 install.log; exit 1; }
  )
}

build gmp --disable-cxx
# The test vectors catch a miscompiled bignum or cipher; they take seconds.
nice make -s -j"$JOBS" -C "$OBJ/gmp" check >"$OBJ/gmp/check.log" 2>&1 || die "gmp fails its own tests"
build nettle --disable-documentation --disable-openssl --enable-arm64-crypto
nice make -s -j"$JOBS" -C "$OBJ/nettle" check >"$OBJ/nettle/check.log" 2>&1 || die "nettle fails its own tests"
build libtasn1 --disable-doc
# The folder of its system-wide settings would be in $DEPS otherwise.
build gnutls --sysconfdir=/etc --disable-cxx --disable-doc --disable-tools --disable-tests --disable-nls \
  --disable-libdane --with-included-unistring --without-p11-kit \
  --without-idn --without-zlib --without-brotli --without-zstd --without-tpm --without-tpm2 \
  --without-leancrypto \
  LIBTASN1_CFLAGS="-I$DEPS/include" LIBTASN1_LIBS="-L$DEPS/lib -ltasn1" \
  GMP_CFLAGS="-I$DEPS/include" GMP_LIBS="-L$DEPS/lib -lgmp" \
  NETTLE_CFLAGS="-I$DEPS/include" NETTLE_LIBS="-L$DEPS/lib -lnettle" \
  HOGWEED_CFLAGS="-I$DEPS/include" HOGWEED_LIBS="-L$DEPS/lib -lhogweed -lnettle -lgmp"

for lib in gmp.10 nettle.8 hogweed.6 tasn1.6 gnutls.30; do
  otool -L "$DEPS/lib/lib$lib.dylib" | tail -n +2 | awk '{ print $1 }' \
    | grep -vE "^($DEPS/lib|/usr/lib|/System/Library)/" && die "lib$lib links to something else" || true
done
say "GnuTLS is in $DEPS"
