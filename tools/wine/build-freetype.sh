#!/bin/bash
# Builds FreeType as an arm64 dylib. Homebrew's is built for the host's macOS
# only, so its deployment target would be too new.
. "$(dirname "$0")/lib.sh"
"$HERE/fetch.sh" freetype
# longjmp() of macOS sets the signal mask of all threads, and so could unblock
# signals that Wine has blocked in another one. FreeType leaves its rasterizer
# with it; the variants with an underscore leave the mask alone.
JMP="-Dsetjmp=_setjmp -Dlongjmp=_longjmp"
mkdir -p "$OBJ/freetype"; cd "$OBJ/freetype"
[ -f config.mk ] || GNUMAKE=/usr/bin/make "$SRC/freetype/configure" --quiet --prefix="$DEPS" --disable-static \
  --with-zlib=yes --with-bzip2=no --with-png=no --with-harfbuzz=no --with-brotli=no \
  CC="clang -arch arm64 $NO_PATHS $JMP" ZLIB_CFLAGS=" " ZLIB_LIBS="-lz"
nice /usr/bin/make -s -j"$JOBS"
/usr/bin/make -s install
# Wine's build tools link it, so its install name stays absolute here;
# assemble.sh rewrites it in the copy that ships.
codesign -s - -f "$DEPS/lib/libfreetype.6.dylib"
say "freetype is in $DEPS"
