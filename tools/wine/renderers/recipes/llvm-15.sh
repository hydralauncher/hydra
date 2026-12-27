# LLVM 15.0.7, static and arm64. DXMT and D9MT write Metal's AIR with it: AIR is
# LLVM bitcode of that generation, so a newer LLVM does not do.
need cmake ninja
fetch llvm-15
# clang fuses a*b+c on arm64 and not on x86_64. Without -ffp-contract=off constant
# folding could give other shader constants than an x86 build of the same code.
flags="-ffp-contract=off -ffile-prefix-map=$SRC/llvm-15=llvm-15"
run configure cmake -G Ninja -B "$OBJ/llvm-15" -S "$SRC/llvm-15/llvm" \
  -DCMAKE_INSTALL_PREFIX="$DEPS/llvm-15" \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_OSX_ARCHITECTURES=arm64 \
  -DCMAKE_OSX_DEPLOYMENT_TARGET="$MACOSX_DEPLOYMENT_TARGET" \
  -DCMAKE_C_FLAGS="$flags" \
  -DCMAKE_CXX_FLAGS="$flags -D_LIBCPP_KEEP_TRANSITIVE_INCLUDES_LLVM23" \
  -DLLVM_HOST_TRIPLE=arm64-apple-darwin \
  -DLLVM_TARGETS_TO_BUILD= \
  -DLLVM_ENABLE_ASSERTIONS=Off \
  -DLLVM_ENABLE_ZSTD=Off \
  -DLLVM_ENABLE_ZLIB=Off \
  -DLLVM_ENABLE_LIBXML2=Off \
  -DLLVM_ENABLE_TERMINFO=Off \
  -DLLVM_BUILD_TOOLS=Off \
  -DLLVM_INCLUDE_TESTS=Off \
  -DLLVM_INCLUDE_BENCHMARKS=Off \
  -DLLVM_INCLUDE_EXAMPLES=Off \
  -DLLVM_VERSION_PRINTER_SHOW_HOST_TARGET_INFO=Off
run build ninja -C "$OBJ/llvm-15" -j "$JOBS" install
