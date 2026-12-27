#!/bin/bash
# Puts the finished runtime together from the build outputs, signs it, and
# switches $OUT to it in one rename, so $OUT is never half-written.
#
# Signing, from the environment:
#   HYDRA_WINE_PROFILE   provisioning profile that grants
#                        com.apple.developer.cross-architecture-support
#   HYDRA_WINE_IDENTITY  the matching certificate (name or SHA-1)
# Without them the loader is signed ad hoc and runs 64-bit programs only.
. "$(dirname "$0")/lib.sh"
check_toolchain

UNIX=lib/wine/aarch64-unix
PE=lib/wine/aarch64-windows
new="$(dirname "$OUT")/.$(basename "$OUT")-$(date -u +%Y%m%dT%H%M%SZ)"
[ -f "$STAGE/$UNIX/ntdll.so" ] || die "run build-wine.sh first"
mkdir -p "$(dirname "$OUT")"
trap '[ "${done:-}" ] || rm -rf "$new"' EXIT

say "copying"
cp -cR "$STAGE" "$new"
# Headers, import libraries and compilers are for building programs with Wine, not for running them.
rm -rf "$new/include" "$new/share/man" "$new/share/applications"
find "$new/lib/wine" -name '*.a' -delete
for f in function_grep.pl widl winebuild winecpp winedump wineg++ winegcc winemaker wmc wrc; do rm -f "$new/bin/$f"; done
mkdir -p "$new/lib/external" "$new/share/licenses"
libs=(freetype.6 gnutls.30 nettle.8 hogweed.6 gmp.10 tasn1.6 usb-1.0.0 gstmedia.1)
for lib in "${libs[@]}"; do cp -L "$DEPS/lib/lib$lib.dylib" "$new/lib/external/"; done

# The Vulkan loader, and KosmicKrisp as the driver it uses unless VK_DRIVER_FILES says otherwise.
kk=$RENDERERS/kosmickrisp
kk_field() { plutil -extract "$1" raw -o - "$kk/renderer.json"; }
for f in libvulkan.1.dylib libvulkan_kosmickrisp.dylib; do
  [ "$(sha256 "$kk/lib/$f")" = "$(kk_field "files.lib/${f//./\\.}.sha256")" ] || die "$f is not the one in $kk/renderer.json"
  cp "$kk/lib/$f" "$new/lib/external/"
done
mkdir -p "$new/share/vulkan/icd.d"
cp "$kk/$(kk_field vulkan)" "$new/share/vulkan/icd.d/kosmickrisp.json"
chmod -R u+w "$new" # a finished renderer is read-only, its copy must not be
plutil -replace ICD.library_path -string ../../../lib/external/libvulkan_kosmickrisp.dylib "$new/share/vulkan/icd.d/kosmickrisp.json"
cp "$kk/share/licenses/Mesa-MIT.txt" "$new/share/licenses/kosmickrisp-MIT.txt"
cp "$kk/share/licenses/Vulkan-Loader.txt" "$new/share/licenses/vulkan-loader-Apache-2.0.txt"

# Everything finds the bundled libraries next to itself.
for f in "$new"/lib/external/*.dylib "$new/$UNIX"/*.so; do
  up=@loader_path; [ "${f##*.}" = dylib ] || up=@loader_path/../../external
  change=()
  while read -r dep; do change+=(-change "$dep" "$up/${dep##*/}"); done \
    < <(otool -L "$f" | awk -v d="$DEPS/lib/" 'NR > 1 && index($1, d) == 1 { print $1 }')
  [ "${f##*.}" = so ] || change+=(-id "@rpath/${f##*/}")
  ((${#change[@]} == 0)) || install_name_tool "${change[@]}" "$f" 2>/dev/null
done
cp "$SRC/wine/COPYING.LIB" "$new/share/licenses/wine-LGPL-2.1.txt"
cp "$SRC/freetype/docs/FTL.TXT" "$new/share/licenses/freetype-FTL.txt"
cp "$SRC/gnutls/COPYING.LESSERv2" "$new/share/licenses/gnutls-LGPL-2.1.txt"
cp "$SRC/libtasn1/COPYING.LESSERv2" "$new/share/licenses/libtasn1-LGPL-2.1.txt"
cp "$SRC/libusb/COPYING" "$new/share/licenses/libusb-LGPL-2.1.txt"
cp "$SRC/glib/LICENSES/LGPL-2.1-or-later.txt" "$new/share/licenses/glib-LGPL-2.1.txt"
cp "$SRC/gstreamer/COPYING" "$new/share/licenses/gstreamer-LGPL-2.1.txt"
cp "$SRC/ffmpeg/COPYING.LGPLv2.1" "$new/share/licenses/ffmpeg-LGPL-2.1.txt"
cp "$SRC/proxy-libintl/COPYING" "$new/share/licenses/proxy-libintl-LGPL-2.txt"
cp "$SRC/pcre2/LICENCE.md" "$new/share/licenses/pcre2-BSD.txt"
for lib in gmp nettle; do
  cp "$SRC/$lib/COPYING.LESSERv3" "$new/share/licenses/$lib-LGPL-3.0.txt"
  cp "$SRC/$lib/COPYINGv2" "$new/share/licenses/$lib-GPL-2.0.txt"
done

fex=none
if [ -f "$OBJ/fex-unixlib/libarm64ecfex.so" ]; then
  fex="$(source_field fex 3) + $(ls "$HERE/patches/fex" | grep -c patch) patches"
  # The names Wine looks for in system32.
  cp "$(find "$OBJ/fex-arm64ec" -name libarm64ecfex.dll | head -1)" "$new/$PE/xtajit64.dll"
  cp "$(find "$OBJ/fex-wow64" -name libwow64fex.dll | head -1)" "$new/$PE/xtajit.dll"
  cp "$OBJ"/fex-unixlib/lib*fex.so "$new/$UNIX/"
  cp "$SRC/fex/LICENSE" "$new/share/licenses/fex-MIT.txt"
fi

# Writes down how fast a program draws, if HYDRA_FRAME_LOG asks for it.
frames=$RENDERERS/frames
[ "$(sha256 "$frames/lib/libhydraframes.dylib")" = "$(plutil -extract 'files.lib/libhydraframes\.dylib.sha256' raw -o - "$frames/renderer.json")" ] \
  || die "libhydraframes.dylib is not the one in $frames/renderer.json"
cp "$frames/lib/libhydraframes.dylib" "$new/$UNIX/"
chmod u+w "$new/$UNIX/libhydraframes.dylib"

# The Khronos loader takes the place of Wine's vulkan-1.dll. To have that back:
# WINEDLLPATH_PREPEND=<runtime>/lib/vulkan-1-wine
for arch in aarch64 i386; do
  mkdir -p "$new/lib/vulkan-1-wine/$arch-windows"
  mv "$new/lib/wine/$arch-windows/vulkan-1.dll" "$new/lib/vulkan-1-wine/$arch-windows/"
  cp "$DEPS/pe/$arch-windows/vulkan-1.dll" "$new/lib/wine/$arch-windows/" || die "run build-vulkan-loader.sh first"
done
cp "$SRC/vulkan-loader/LICENSE.txt" "$new/share/licenses/vulkan-1-Apache-2.0.txt"

say "stripping debug info"
find "$new/lib/wine" "$new/lib/vulkan-1-wine" -type f \( -name '*.dll' -o -name '*.exe' -o -name '*.drv' -o -name '*.sys' -o -name '*.cpl' \
  -o -name '*.acm' -o -name '*.ocx' -o -name '*.ax' -o -name '*.com' -o -name '*.tlb' -o -name '*.ds' -o -name '*.vxd' -o -name '*.msstyles' \) -print0 \
  | xargs -0 -n 40 -P "$JOBS" "$LLVM_MINGW/bin/llvm-strip" --strip-debug
find "$new/$UNIX" "$new/bin" "$new/lib/external" -type f \( -name '*.so' -o -name '*.dylib' -o -perm +111 \) ! -path '*/wine.app/*' -print0 \
  | xargs -0 file | awk -F: '/Mach-O/ { print $1 }' | sort -u | while read -r f; do strip -S "$f" 2>/dev/null; done

app="$new/$UNIX/wine.app"
if [ "${HYDRA_WINE_PROFILE:-}" ]; then
  identity="${HYDRA_WINE_IDENTITY:?set it to the certificate of the profile}"
  mode=profile
  granted=$(security cms -D -i "$HYDRA_WINE_PROFILE" 2>/dev/null)
  app_id=$(plutil -extract Entitlements.com\\.apple\\.application-identifier raw -o - - <<<"$granted")
  team=$(plutil -extract TeamIdentifier.0 raw -o - - <<<"$granted")
  [ "$(plutil -extract 'Entitlements.com\.apple\.developer\.cross-architecture-support' raw -o - - <<<"$granted")" = true ] \
    || die "the profile does not grant com.apple.developer.cross-architecture-support"
  cp "$HYDRA_WINE_PROFILE" "$app/Contents/embedded.provisionprofile"
  plutil -replace CFBundleIdentifier -string "${app_id#*.}" "$app/Contents/Info.plist"
  cp "$HERE/entitlements/profile.plist" "$new/.entitlements"
  plutil -insert 'com\.apple\.application-identifier' -string "$app_id" "$new/.entitlements"
  plutil -insert 'com\.apple\.developer\.team-identifier' -string "$team" "$new/.entitlements"
else
  identity=-
  mode=adhoc
  # Patch 0024 takes a 4GB __PAGEZERO as "no entitlement": relink the loader so.
  clang -arch arm64 -o "$app/Contents/MacOS/wine" "$OBJ/wine/loader/main.o" \
    -Wl,-segalign,0x4000,-pagezero_size,0x100000000,-no_fixup_chains \
    -Wl,-sectcreate,__TEXT,__info_plist,"$app/Contents/Info.plist"
  cp "$HERE/entitlements/adhoc.plist" "$new/.entitlements"
fi

plutil -convert xml1 "$new/.entitlements"  # without the comments
! grep -q '<!--' "$new/.entitlements" || die "the entitlements still have comments"

strip -S "$app/Contents/MacOS/wine" 2>/dev/null || true

# Nothing that is shipped may show who built it, or where. The first check comes before the signing, as that takes long.
no_traces() {
  say "checking for paths and names of this computer"
  { grep -rlaiF -e "$PARENT" -e "$HOME" -e "/Users/$(id -un)" -e "$(scutil --get LocalHostName)" "$new" || true; } \
    | sed "s|^$new/||" | sort | { ! grep .; } || die "these files show where they were built"
}
no_traces

say "signing ($mode)"
sign=(codesign --force --sign "$identity"); [ "$mode" = adhoc ] || sign+=(--options runtime --timestamp)
sign_file() {
  local message
  message=$("${sign[@]}" "$@" 2>&1) && return
  case $message in
    *errSecInternalComponent*) die "codesign cannot reach the key from this session: run this script in Terminal" ;;
    *) die "codesign: $message" ;;
  esac
}
find "$new" -type f ! -path '*/wine.app/*' \( -name '*.so' -o -name '*.dylib' -o -perm +111 \) -print0 | xargs -0 file \
  | awk -F: '/Mach-O/ { print $1 }' | sort -u | while read -r f; do sign_file "$f"; done
sign_file --entitlements "$new/.entitlements" "$app"
codesign --verify --strict "$app"

say "checking the minimum macOS of each binary"
# What comes from the renderers may ask for less, never for more.
find "$new" -type f \( -name '*.so' -o -name '*.dylib' -o -perm +111 \) -print0 | xargs -0 file | awk -F: '/Mach-O/ { print $1 }' \
  | sort -u | while read -r f; do
    vtool -show-build "$f" | awk -v f="${f#"$new"/}" -v want="$MACOSX_DEPLOYMENT_TARGET" '
      $1 == "minos" || $1 == "version" { v = $2; exit }
      END {
        split(v, a, "."); split(want, b, ".")
        newer = a[1] + 0 > b[1] + 0 || (a[1] + 0 == b[1] + 0 && a[2] + 0 > b[2] + 0)
        if (v == "") print f ": none"
        else if (newer || (f !~ /^lib\/external\/|libhydraframes/ && v != want)) print f ": " v
      }'; done \
  | { ! grep .; } || die "these binaries are not for macOS $MACOSX_DEPLOYMENT_TARGET"

say "checking that it stands alone"
find "$new" -type f \( -name '*.so' -o -name '*.dylib' -o -perm +111 \) -print0 | xargs -0 file | awk -F: '/Mach-O/ { print $1 }' \
  | sort -u | while read -r f; do otool -L "$f" | awk -v f="$f" 'NR > 1 && $1 !~ /^(@|\/usr\/lib\/|\/System\/)/ { print f ": " $1 }'; done \
  | { ! grep .; } || die "the runtime links to files outside of it"
rm "$new/.entitlements"

cat > "$new/BUILDINFO" <<INFO
name=hydra-wine-arm64
built=$(date -u +%Y-%m-%dT%H:%M:%SZ)
wine=$(source_field wine 3) + $(ls "$HERE/patches/wine" | grep -c patch) patches
fex=$fex
freetype=$(source_field freetype 3)
gnutls=$(source_field gnutls 3) (nettle $(source_field nettle 3), gmp $(source_field gmp 3))
libusb=$(source_field libusb 3)
gstreamer=$(source_field gstreamer 3) (glib $(source_field glib 3), ffmpeg $(source_field ffmpeg 3), windows codecs $(cat "$DEPS/lib/libgstmedia.codecs"))
vulkan_loader=$(kk_field sources.vulkan-loader.version)
vulkan_1_dll=$(source_field vulkan-loader 3)
kosmickrisp=$(kk_field sources.mesa.version) $(kk_field sources.mesa.commit)
llvm_mingw=$("$LLVM_MINGW/bin/clang" --version | head -1)
xcode=$(xcodebuild -version | paste -sd' ' -)
deployment_target=$MACOSX_DEPLOYMENT_TARGET
pe_archs=arm64ec,aarch64,i386
signing=$mode
scripts=$(git -C "$HERE" rev-parse HEAD)
wine_patch_id=$(patch_id wine)
fex_patch_id=$(patch_id fex)
INFO

# Prefixes hold copies of our DLLs, FEX included. Wine renews them when the time of wine.inf changes.
touch "$new/share/wine/wine.inf"
no_traces

done=1
ln -s "$(basename "$new")" "$new.link"
mv -fh "$new.link" "$OUT"
# Keep the build before this one: something may still be running from it.
ls -d "$(dirname "$OUT")/.$(basename "$OUT")"-2* | grep -v '\.symbols$' | sort | tail -r | tail -n +3 \
  | while read -r old; do [ ! -w "$old" ] || rm -rf "$old" "$old.symbols"; done # one that is read-only is in use elsewhere
say "installed $OUT ($(du -shL "$OUT" | cut -f1 | tr -d ' '))"
cat "$OUT/BUILDINFO"
