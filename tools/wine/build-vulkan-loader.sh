#!/bin/bash
# Builds the Khronos Vulkan loader as our vulkan-1.dll. Wine's own hands every call straight to the
# Mac's driver and knows no layers, which overlays of stores and tools for developers need. Windows
# programs come with the Khronos loader or find it installed, so it is what they were tested with.
#
# Needs a finished build-wine.sh: headers, import libraries and winegcc come from there.
. "$(dirname "$0")/lib.sh"
check_toolchain
"$HERE/fetch.sh" vulkan-loader vulkan-headers
export PATH="$LLVM_MINGW/bin:$PATH"

src=$SRC/vulkan-loader/loader wine=$OBJ/wine obj=$OBJ/vulkan-loader
version=$(sed -n 's/^#define VK_HEADER_VERSION \([0-9]*\)$/\1/p' "$SRC/vulkan-headers/include/vulkan/vulkan_core.h")
[ -n "$version" ] || die "no version in vulkan_core.h"
[ -x "$wine/tools/winegcc/winegcc" ] || die "run build-wine.sh first"
rm -rf "$obj"; mkdir -p "$obj"

# The loader's assembler for functions that it does not know is left out: Wine's driver offers no such functions.
files=(allocation cJSON debug_utils extension_manual loader_environment generated/vk_loader_core_trampolines gpa_helper
  loader log loader_json settings terminator trampoline unknown_function_handling vk_loader_platform wsi
  loader_windows dirent_on_windows)
flags=(--no-default-config -std=gnu11 -O2 -g -fms-extensions -fno-strict-aliasing -Wall -Wno-unused-function -Wno-unknown-pragmas
  "$NO_PATHS" -I"$wine/include" -I"$SRC/wine/include" -I"$SRC/wine/include/msvcrt" -D_UCRT -D__WINE_PE_BUILD
  -I"$src" -I"$src/generated" -I"$SRC/vulkan-headers/include" -D_WIN32_WINNT=0x0A00 -DWIN32_LEAN_AND_MEAN
  -DVK_USE_PLATFORM_WIN32_KHR -DVK_ENABLE_BETA_EXTENSIONS -DLOADER_ENABLE_VERSIONED -DCM_LOCATE_DEVNODE_NORMAL=0)

say "building the Vulkan loader 1.4.$version"
for arch in aarch64 arm64ec i686; do
  mkdir "$obj/$arch"
  for f in "${files[@]}"; do
    nice "$LLVM_MINGW/bin/$arch-w64-mingw32-clang" "${flags[@]}" -c -o "$obj/$arch/${f##*/}.o" "$src/$f.c"
  done
done

# The same exports as Wine's, which are those of Windows, without the forwards to winevulkan.
sed -E 's/ winevulkan\.[A-Za-z0-9_]+$//' "$SRC/wine/dlls/vulkan-1/vulkan-1.spec" > "$obj/vulkan-1.spec"
cat > "$obj/version.rc" <<RC
#include <windows.h>
1 VERSIONINFO
FILEVERSION 1,4,$version,0
PRODUCTVERSION 1,4,$version,0
FILEOS 0x40004
FILETYPE 2
{ BLOCK "StringFileInfo" { BLOCK "040904E4" {
 VALUE "CompanyName", "The Khronos Group"
 VALUE "FileDescription", "Vulkan Loader, built for Hydra"
 VALUE "FileVersion", "1.4.$version"
 VALUE "LegalCopyright", "Copyright (C) The Khronos Group and others, Apache License 2.0"
 VALUE "OriginalFilename", "vulkan-1.dll"
 VALUE "ProductName", "Vulkan Runtime"
 VALUE "ProductVersion", "1.4.$version" } }
 BLOCK "VarFileInfo" { VALUE "Translation", 0x409, 1252 } }
RC
x86_64-w64-mingw32-windres -O res -o "$obj/version.res" "$obj/version.rc"

cd "$wine"
link() {
  local pe=$1 target=$2 lib libs=(); shift 2
  for lib in dlls/{advapi32/$pe/libadvapi32,cfgmgr32/$pe/libcfgmgr32,user32/$pe/libuser32}.a libs/{winecrt0/$pe/libwinecrt0,compiler-rt/$pe/libcompiler-rt}.a \
             dlls/{ucrtbase/$pe/libucrtbase,kernel32/$pe/libkernel32,ntdll/$pe/libntdll}.a; do
    [ -f "$lib" ] || die "$wine/$lib is missing"; libs+=("$lib")
  done
  mkdir -p "$DEPS/pe/$pe"
  tools/winegcc/winegcc -o "$DEPS/pe/$pe/vulkan-1.dll" --wine-objdir . --cc-cmd="$target-clang" -b "$target" \
    -Wl,--wine-builtin -shared "$obj/vulkan-1.spec" "$@" "$obj/version.res" "${libs[@]}"
}
link aarch64-windows arm64ec-w64-mingw32 -marm64x "$obj"/aarch64/*.o "$obj"/arm64ec/*.o
link i386-windows i686-w64-mingw32 "$obj"/i686/*.o
say "vulkan-1.dll 1.4.$version is in $DEPS/pe"
