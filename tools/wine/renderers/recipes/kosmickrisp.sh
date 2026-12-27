# KosmicKrisp, Mesa's Vulkan driver on Metal 4, and the Khronos Vulkan loader.
# vkd3d-proton and DXVK run on it, through Wine's winevulkan.
#
# Two stages. Mesa compiles the driver's own kernels with tools that link LLVM,
# which exist here only as Homebrew libraries for this Mac's macOS. Stage 1 builds
# just those tools. Stage 2 builds the driver without LLVM and with the tools of
# stage 1, so that it links system libraries only and runs from macOS 26.
need cmake ninja pkg-config bison flex
for formula in glslang llvm libclc spirv-llvm-translator spirv-tools; do
  [ -d "$BREW/opt/$formula" ] || die "missing formula: brew install $formula"
done
fetch vulkan-headers vulkan-loader mesa

run headers cmake -G Ninja -S "$SRC/vulkan-headers" -B "$OBJ/vulkan-headers" \
  -DCMAKE_INSTALL_PREFIX="$DEPS/vulkan-headers" -DVULKAN_HEADERS_ENABLE_MODULE=OFF
run headers-install cmake --install "$OBJ/vulkan-headers"
run loader-setup cmake -G Ninja -S "$SRC/vulkan-loader" -B "$OBJ/vulkan-loader" \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_C_COMPILER=/usr/bin/clang \
  -DVulkanHeaders_DIR="$DEPS/vulkan-headers/share/cmake/VulkanHeaders" -DUPDATE_DEPS=OFF -DBUILD_TESTS=OFF
run loader-build cmake --build "$OBJ/vulkan-loader" -j "$JOBS"

venv="$DEPS/mesa-python"
if ! "$venv/bin/python3" -c 'import mako, mesonbuild, packaging, yaml' 2>/dev/null; then
  rm -rf "$venv"
  "$PYTHON" -m venv "$venv"
  run python env PIP_USER=0 "$venv/bin/python3" -m pip install --disable-pip-version-check \
    --require-hashes --only-binary :all: -r "$HERE/recipes/mesa-python.txt"
fi
meson=("$venv/bin/python3" -m mesonbuild.mesonmain)

tools="$OBJ/mesa-tools"
rm -rf "$tools"
cat >"$OBJ/mesa-tools.ini" <<EOF
[binaries]
c = '/usr/bin/clang'
cpp = '/usr/bin/clang++'
objc = '/usr/bin/clang'
llvm-config = '$BREW/opt/llvm/bin/llvm-config'
bison = '$BREW/opt/bison/bin/bison'
EOF
(
  unset MACOSX_DEPLOYMENT_TARGET
  export PATH="$venv/bin:$PATH" PKG_CONFIG_PATH="$BREW/lib/pkgconfig:$BREW/share/pkgconfig"
  run tools-setup "${meson[@]}" setup "$tools" "$SRC/mesa" --native-file "$OBJ/mesa-tools.ini" \
    --buildtype=release -Dplatforms=macos -Dvulkan-drivers=kosmickrisp -Dgallium-drivers= \
    -Dopengl=false -Dzstd=disabled -Dmesa-clc=enabled -Dprecomp-compiler=enabled
  run tools-build ninja -C "$tools" -j "$JOBS" \
    src/compiler/clc/mesa_clc src/compiler/spirv/vtn_bindgen2 src/kosmickrisp/clc/kk_clc
)

driver="$OBJ/mesa-driver"
rm -rf "$driver"
min="-mmacosx-version-min=$MACOSX_DEPLOYMENT_TARGET"
cat >"$OBJ/mesa-driver.ini" <<EOF
[binaries]
c = '/usr/bin/clang'
cpp = '/usr/bin/clang++'
objc = '/usr/bin/clang'
mesa_clc = '$tools/src/compiler/clc/mesa_clc'
vtn_bindgen2 = '$tools/src/compiler/spirv/vtn_bindgen2'
kk_clc = '$tools/src/kosmickrisp/clc/kk_clc'
glslangValidator = '$BREW/bin/glslangValidator'
bison = '$BREW/opt/bison/bin/bison'
flex = '/usr/bin/flex'
cmake = 'false'

[built-in options]
c_args = ['$min']
cpp_args = ['$min']
objc_args = ['$min']
c_link_args = ['$min', '-framework', 'CoreGraphics']
cpp_link_args = ['$min', '-framework', 'CoreGraphics']
objc_link_args = ['$min', '-framework', 'CoreGraphics']
EOF
(
  # Homebrew off the path, so that no library of it gets into the driver.
  NINJA="$(command -v ninja)"
  export NINJA PKG_CONFIG_LIBDIR= PATH="$venv/bin:/usr/bin:/bin:/usr/sbin:/sbin"
  run driver-setup "${meson[@]}" setup "$driver" "$SRC/mesa" --native-file "$OBJ/mesa-driver.ini" \
    --prefix="$driver/install" --buildtype=release -Dplatforms=macos \
    -Dvulkan-drivers=kosmickrisp -Dgallium-drivers= -Dopengl=false \
    -Dmesa-clc=system -Dprecomp-compiler=system -Dllvm=disabled -Dspirv-tools=disabled \
    -Dzstd=disabled -Dexpat=disabled -Dxmlconfig=disabled -Dvalgrind=disabled \
    -Dlibunwind=disabled -Dlmsensors=disabled -Ddisplay-info=disabled
  run driver-build "$NINJA" -C "$driver" -j "$JOBS" install
)

stage_begin
mkdir -p "$STAGE/lib" "$STAGE/share/vulkan/icd.d"
cp -L "$OBJ/vulkan-loader/loader/libvulkan.1.dylib" "$driver/install/lib/libvulkan_kosmickrisp.dylib" "$STAGE/lib/"
chmod u+w "$STAGE/lib/"*
for lib in libvulkan.1.dylib libvulkan_kosmickrisp.dylib; do
  install_name_tool -id "@rpath/$lib" "$STAGE/lib/$lib" 2>/dev/null
  strip -x "$STAGE/lib/$lib" 2>/dev/null
done
icd="$STAGE/share/vulkan/icd.d/kosmickrisp_mesa_icd.aarch64.json"
cp "$driver/install/share/vulkan/icd.d/kosmickrisp_mesa_icd.aarch64.json" "$icd"
# Relative to the manifest, so that the folder can be moved.
plutil -replace ICD.library_path -string ../../../lib/libvulkan_kosmickrisp.dylib "$icd"
license Mesa.rst "$SRC/mesa/docs/license.rst"
license Mesa-MIT.txt "$SRC/mesa/licenses/MIT"
# The software floats in the driver. The notice is the comment the file starts with.
sed '/\*\//q' "$SRC/mesa/src/compiler/glsl/float64.glsl" >"$OBJ/softfloat.txt"
grep -q 'Redistributions in binary form' "$OBJ/softfloat.txt" || die "float64.glsl has lost its notice"
license Berkeley-SoftFloat.txt "$OBJ/softfloat.txt"
license Vulkan-Loader.txt "$SRC/vulkan-loader/LICENSE.txt"
stage_end
