# MoltenVK, the older Vulkan on Metal, kept to compare with KosmicKrisp and for
# Vulkan games that prefer it. Neither DXVK nor vkd3d-proton makes a device on it
# (README.md, Known failures).
need xcodebuild cmake
fetch moltenvk
src="$SRC/moltenvk"
# Its build is wired to its own folder. The dependencies are pinned by commit in
# ExternalRevisions, which the digest of the source covers.
cd "$src"
run dependencies ./fetchDependencies --macos
run build make macos
stage_begin
mkdir -p "$STAGE/lib" "$STAGE/share/vulkan/icd.d"
lipo -thin arm64 "$src/Package/Release/MoltenVK/dynamic/dylib/macOS/libMoltenVK.dylib" -output "$STAGE/lib/libMoltenVK.dylib"
strip -x "$STAGE/lib/libMoltenVK.dylib" 2>/dev/null
cp "$src/MoltenVK/icd/MoltenVK_icd.json" "$STAGE/share/vulkan/icd.d/"
plutil -replace ICD.library_path -string ../../../lib/libMoltenVK.dylib "$STAGE/share/vulkan/icd.d/MoltenVK_icd.json"
license MoltenVK.txt "$src/LICENSE"
for name in SPIRV-Cross SPIRV-Tools cereal Vulkan-Headers; do
  license "$name.txt" "$(find "$src/External/$name" -maxdepth 1 -iname 'LICENSE*' -type f | head -1)"
done
stage_end
