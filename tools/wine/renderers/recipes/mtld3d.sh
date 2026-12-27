# mtld3d: D3D9 on Metal, and D3D8 for 32-bit games.
#   aarch64-windows  ARM64X, each crate built for ARM64EC and for ARM64
#   i386-windows     i386
#   aarch64-unix     mtld3d.so, which translates and submits on threads of its own
PATH="$PATH:$HOME/.cargo/bin" # where rustup and its cargo and rustc proxies are
need make rustup
fetch mtld3d
src="$SRC/mtld3d"

# A Rust toolchain of our own: the build adds targets and puts linkers into the
# cargo folder, which the user's should not get.
rust=1.100.1
export RUSTUP_HOME="$DEPS/rust/rustup" CARGO_HOME="$DEPS/rust/cargo"
export RUSTUP_TOOLCHAIN="$rust" CARGO_BUILD_JOBS="$JOBS"
host=aarch64-apple-darwin
mkdir -p "$CARGO_HOME/bin"
run rustup rustup toolchain install "$rust" --profile minimal --component llvm-tools --no-self-update \
  --target "i686-pc-windows-msvc,aarch64-pc-windows-msvc,arm64ec-pc-windows-msvc,$host"
tools="$(rustup run "$rust" rustc --print sysroot)/lib/rustlib/$host/bin"
# LLD and llvm-ar take their role from the name they run under.
ln -sf "$tools/rust-lld" "$CARGO_HOME/bin/lld-link"
ln -sf "$tools/llvm-ar" "$CARGO_HOME/bin/llvm-lib"
export PATH="$CARGO_HOME/bin:$PATH"

# The Makefile checks for a whole Mach9 Wine, of which the build itself uses
# winebuild and the link libraries. These names satisfy the check.
sdk="$OBJ/mtld3d-winesdk"
rm -rf "$sdk"
cp -R "$DEPS/winesdk" "$sdk"
mkdir -p "$sdk/lib/wine/aarch64-unix" "$sdk/lib/wine/d3d9/mtld3d"
touch "$sdk/lib/wine/aarch64-unix/compatdb.so"
ln -s winebuild "$sdk/bin/wine"
ln -s winebuild "$sdk/bin/wineserver"

# HYBRID_PLACEHOLDER_CHECK is off, because Wine 11.23's winebuild gives an ARM64X
# placeholder no ARM64EC metadata and x86_64 programs refuse such a file. Hydra
# puts the DLL itself into the prefix, which serves as its own placeholder.
run build make -C "$src" windows-i686 windows-arm64x unix-arm64 PROD=1 \
  RUST_STABLE="$rust" WINE_SDK="$sdk" LLVM_MINGW="$LLVM_MINGW" ARM64X_LLD="$LLVM_MINGW/bin/lld-link" \
  HYBRID_PLACEHOLDER_CHECK=true

stage_begin
wine="$STAGE/lib/wine"
mkdir -p "$wine"/{aarch64-windows,i386-windows,aarch64-unix}
cp "$src/windows/target/arm64x/production/"{d3d9,mtld3d}.dll "$wine/aarch64-windows/"
cp "$src/windows/target/i686-pc-windows-msvc/production/"{d3d8,d3d9,mtld3d}.dll "$wine/i386-windows/"
builtin_dll "$wine"/*-windows/*.dll
cp "$src/unix/target/$host/production/mtld3d.so" "$wine/aarch64-unix/"
strip -x "$wine/aarch64-unix/mtld3d.so"
license mtld3d.txt "$src/LICENSE"
{
  "$PYTHON" "$HERE/lib/crates.py" "$host" "$src/unix"
  "$PYTHON" "$HERE/lib/crates.py" i686-pc-windows-msvc "$src/windows"
} >"$STAGE/share/licenses/mtld3d-crates.txt" || die "the licences of the crates could not be read"
stage_end
