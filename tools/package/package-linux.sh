#!/usr/bin/env bash
# Release build of Hydra for Linux:
#   Hydra-Neo-<version>-<commit>-x86_64.AppImage   (linuxdeploy)
#   Hydra-Neo-<version>-<commit>-amd64.deb         (dpkg-deb, dpkg-shlibdeps)
#
# Both carry the sidecars beside the executable, where Hydra looks for them
# (current_exe's folder: usr/bin in the AppImage, /opt/hydra-neo in the deb);
# paths below are in the repository: libhydra_torrent_bridge.so,
# libhydra_overlay_vulkan.so, umu-run, 7zzs, legendary/ (legendary/linux/x64
# with resources/legendary's LICENSE and NOTICE.md) and epic/
# (binaries/epic-prerequisite-runner/x64, and the umu-database map from
# crates/hydra-epic/data with its license and notice). licenses/ holds the
# third-party license texts (NOTICE lists them); THIRD-PARTY-RUST.html in it
# comes from cargo-about, which CI must have.
#
# The executable carries no build-machine paths: every local prefix (the
# home folder, Cargo's registry and git checkouts, rustup, the repository,
# the target folder) is remapped (--remap-path-prefix, and
# -ffile-prefix-map for C code), all derived from this machine at run time;
# check-package.py fails the run if the home folder or the user name is
# still in the package.
#
# The desktop's own GTK/GL/audio stack stays on the system
# (the GL drivers must match the host). The
# AppImage bundles FFmpeg, dav1d and the rest (linuxdeploy); the deb carries
# FFmpeg privately and declares the remaining system libraries. Both need
# the build machine's glibc or newer.
#
# Needs what README.md lists ("Building on Linux"), HYDRA_FFMPEG_PREFIX from
# build-ffmpeg-linux.sh, Python 3, linuxdeploy for the AppImage
# (set LINUXDEPLOY to its AppImage, or have linuxdeploy on PATH; this script
# doesn't fetch it) and dpkg-dev for the deb. Legendary comes from
# legendary/linux/x64, which tools/package/prepare-legendary.py downloads and
# verifies first (the pinned Legendary, python-build-standalone and Debian's
# libc6; --skip-legendary packages what is already there), and the prerequisite runner from
# binaries/epic-prerequisite-runner/x64
# (build-epic-prerequisite-runner.sh: rustup's x86_64-pc-windows-gnu target
# and gcc-mingw-w64-x86-64), and the Wine helpers from
# binaries/wine-helpers/x64 and x86 (build-wine-helpers.sh, the same
# toolchain plus i686-pc-windows-gnu and gcc-mingw-w64-i686);
# each is skipped with a warning when missing.
#
# Usage: tools/package/package-linux.sh [--out <dir>] [--target <dir>]
#          [--skip-build] [--skip-vulkan-layer] [--skip-legendary] [--debug] [--formats appimage,deb]
#          [--deb-level <0-9>] [--licenses-html <path>]
#   --debug packages target/debug/hydra (build or not): for checking the
#   packaging itself, never for sharing.
set -euo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
OUT="$REPO/target/package"
TARGET="${CARGO_TARGET_DIR:-$REPO/target}"
SKIP_BUILD=0
SKIP_VULKAN_LAYER=0
SKIP_LEGENDARY=0
PROFILE=release
FORMATS=appimage,deb
DEB_LEVEL=9
LICENSES_HTML=""
LAYER_TARGET=x86_64-unknown-linux-gnu
LAYER_GLIBC=2.31
while [ $# -gt 0 ]; do
  case "$1" in
    --out) OUT=$2; shift 2 ;;
    --target) TARGET=$2; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    --skip-vulkan-layer) SKIP_VULKAN_LAYER=1; shift ;;
    --skip-legendary) SKIP_LEGENDARY=1; shift ;;
    --debug) PROFILE=debug; shift ;;
    --formats) FORMATS=$2; shift 2 ;;
    --deb-level)
      [ $# -ge 2 ] || { echo "--deb-level requires a value (0-9)" >&2; exit 2; }
      DEB_LEVEL=$2
      shift 2
      ;;
    --licenses-html)
      [ $# -ge 2 ] || { echo "--licenses-html requires a path" >&2; exit 2; }
      LICENSES_HTML=$2
      shift 2
      ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
case "$DEB_LEVEL" in
  0|1|2|3|4|5|6|7|8|9) ;;
  *) echo "invalid --deb-level: $DEB_LEVEL (expected 0-9)" >&2; exit 2 ;;
esac
if [ -n "$LICENSES_HTML" ]; then
  [ -f "$LICENSES_HTML" ] && [ -s "$LICENSES_HTML" ] || {
    echo "pre-generated licenses HTML is missing or empty: $LICENSES_HTML" >&2
    exit 1
  }
  LICENSES_HTML="$(cd "$(dirname "$LICENSES_HTML")" && pwd)/$(basename "$LICENSES_HTML")"
fi
want() { [[ ",$FORMATS," == *",$1,"* ]]; }
FFMPEG_PREFIX=${HYDRA_FFMPEG_PREFIX:?set HYDRA_FFMPEG_PREFIX to the FFmpeg install prefix}
FFMPEG_PREFIX=$(cd "$FFMPEG_PREFIX" && pwd)
export PKG_CONFIG_PATH="$FFMPEG_PREFIX/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
export LD_LIBRARY_PATH="$FFMPEG_PREFIX/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
ffmpeg_libs=(avcodec avdevice avfilter avformat avutil swresample swscale)
for lib in "${ffmpeg_libs[@]}"; do
  [ -e "$FFMPEG_PREFIX/lib/lib$lib.so" ] || {
    echo "missing lib$lib.so in $FFMPEG_PREFIX/lib; run build-ffmpeg-linux.sh" >&2
    exit 1
  }
done
mkdir -p "$OUT" "$TARGET"
OUT=$(cd "$OUT" && pwd)
TARGET=$(cd "$TARGET" && pwd)

if want appimage; then
  LINUXDEPLOY=${LINUXDEPLOY:-$(command -v linuxdeploy || command -v linuxdeploy-x86_64.AppImage || true)}
  if [ -z "$LINUXDEPLOY" ] || [ ! -x "$LINUXDEPLOY" ]; then
    echo "linuxdeploy not found: set LINUXDEPLOY to linuxdeploy-x86_64.AppImage" >&2
    exit 1
  fi
fi
if want deb; then
  for tool in dpkg-deb dpkg-shlibdeps patchelf; do
    command -v "$tool" >/dev/null || { echo "$tool not found (dpkg-dev, patchelf)" >&2; exit 1; }
  done
fi

HOME_DIR=${HOME:?}
CARGO_HOME_DIR=${CARGO_HOME:-$HOME_DIR/.cargo}
RUSTUP_HOME_DIR=${RUSTUP_HOME:-$HOME_DIR/.rustup}

if [ "$SKIP_BUILD" = 0 ]; then
  # The last matching prefix wins, so the general ones come first.
  remaps=("$HOME_DIR=/user" "$RUSTUP_HOME_DIR=/rustup" "$CARGO_HOME_DIR=/cargo"
    "$CARGO_HOME_DIR/git/checkouts=/cargo/git")
  # No remap per registry source folder: "$CARGO_HOME_DIR=/cargo" already covers
  # them, and adding one only when the folder exists changes the flags (so every
  # crate rebuilds) between a fresh machine and a restored CI cache.
  remaps+=("$REPO=/src" "$TARGET=/target")
  # CARGO_ENCODED_RUSTFLAGS (0x1f-separated) keeps paths with spaces whole
  flags=()
  for remap in "${remaps[@]}"; do flags+=("--remap-path-prefix=$remap"); done
  # shellcheck disable=SC2206
  [ -n "${RUSTFLAGS:-}" ] && flags+=($RUSTFLAGS)
  CARGO_ENCODED_RUSTFLAGS=$(IFS=$'\x1f'; echo "${flags[*]}")
  export CARGO_ENCODED_RUSTFLAGS
  unset RUSTFLAGS
  export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$HOME_DIR=/user -ffile-prefix-map=$REPO=/src"
  export CXXFLAGS="${CXXFLAGS:-} -ffile-prefix-map=$HOME_DIR=/user -ffile-prefix-map=$REPO=/src"
  export CARGO_TARGET_DIR="$TARGET"
  profile_args=(--release)
  [ "$PROFILE" = debug ] && profile_args=()
  start=$(date +%s)
  (cd "$REPO" && cargo build --locked -p hydra-gpui -p hydra-profile-cef "${profile_args[@]}")
  if [ "$SKIP_VULKAN_LAYER" = 0 ]; then
    (cd "$REPO" && cargo zigbuild --locked --target "$LAYER_TARGET.$LAYER_GLIBC" -p hydra-overlay-vulkan "${profile_args[@]}")
  fi
  echo "build took $(( ($(date +%s) - start) / 60 )) min"
fi

BIN="$TARGET/$PROFILE/hydra"
[ -x "$BIN" ] || { echo "no $PROFILE build at $BIN" >&2; exit 1; }

LAYER="$TARGET/$LAYER_TARGET/$PROFILE/libhydra_overlay_vulkan.so"
[ -f "$LAYER" ] || { echo "no overlay Vulkan layer at $LAYER" >&2; exit 1; }
bash "$HERE/check-glibc.sh" "$LAYER" "$LAYER_GLIBC"

# the app's version: root VERSION file
VERSION=$(tr -d '[:space:]' < "$REPO/VERSION")
[ -n "$VERSION" ] || { echo "no version in $REPO/VERSION" >&2; exit 1; }
COMMIT=$(git -C "$REPO" rev-parse --short HEAD 2>/dev/null || echo local)
NAME="Hydra-Neo-$VERSION-$COMMIT"
WORK="$OUT/$NAME"
rm -rf "$WORK"
mkdir -p "$WORK"

# ---- the payload: what sits beside the executable in every format --------
PAYLOAD="$WORK/payload"
mkdir -p "$PAYLOAD"
cp "$BIN" "$PAYLOAD/hydra"
[ -f "$REPO/web/dist-embed/embed.html" ] || { echo "no web profile at $REPO/web/dist-embed (yarn build:embed in web/)" >&2; exit 1; }
cp -r "$REPO/web/dist-embed" "$PAYLOAD/profile-web"
cp "$TARGET/$PROFILE/hydra-profile-cef-helper" "$PAYLOAD/"
if [ -n "${CEF_PATH:-}" ] && [ -f "$CEF_PATH/archive.json" ]; then
  CEF_DIR="$CEF_PATH"
else
  CEF_DIR=$(dirname "$(find "$TARGET/$PROFILE/build" -path '*/cef_*/archive.json' | head -1)")
fi
[ -f "$CEF_DIR/libcef.so" ] || { echo "no CEF runtime under $TARGET/$PROFILE/build" >&2; exit 1; }
cef_files=()
for f in "$CEF_DIR"/*; do
  case "$(basename "$f")" in
    include|libcef_dll|cmake|CMakeLists.txt|archive.json|*.a) ;;
    *) cp -r "$f" "$PAYLOAD/"; cef_files+=("$(basename "$f")") ;;
  esac
done
cp "$REPO/crates/hydra-torrent/bridge/prebuilt/x64-linux/lib/libhydra_torrent_bridge.so" "$PAYLOAD/"
cp "$LAYER" "$PAYLOAD/"
# umu-run and 7zzs are found beside the executable first
cp "$REPO/binaries/umu/umu-run" "$REPO/binaries/7zzs" "$PAYLOAD/"
# Hydra's license and notice (Apache 2.0, sections 4(a) and 4(d))
cp "$REPO/LICENSE" "$REPO/NOTICE" "$PAYLOAD/"
mkdir -p "$PAYLOAD/licenses" "$PAYLOAD/lib"
cp "$FFMPEG_PREFIX"/licenses/* "$PAYLOAD/licenses/"
# The other third-party license texts, beside FFmpeg's (NOTICE lists them).
# Legendary's are in legendary/ below.
# 7-Zip (7zzs is 24.09), and the LGPL text its license points to
cp "$REPO/binaries/7-Zip-License-24.09.txt" "$PAYLOAD/licenses/7-Zip-License.txt"
cp "$REPO/binaries/7-Zip-NOTICE.txt" "$REPO/binaries/LGPL-2.1.txt" "$PAYLOAD/licenses/"
# umu-run (GPL 3) and the libraries in its zipapp
mkdir -p "$PAYLOAD/licenses/umu"
cp "$REPO/resources/umu/LICENSE" "$REPO/resources/umu/NOTICE.md" "$PAYLOAD/licenses/umu/"
# UnRAR, compiled into the executable (hydra-archive's rar feature)
cp "$REPO/crates/hydra-archive/LICENSE-UNRAR" "$PAYLOAD/licenses/"
# the torrent bridge's libraries
cp "$REPO/crates/hydra-torrent/bridge/prebuilt/x64-linux/THIRD_PARTY_NOTICES.txt" \
  "$PAYLOAD/licenses/torrent-bridge-THIRD_PARTY_NOTICES.txt"
# the fonts embedded in the executable (SIL Open Font License)
cp "$REPO/crates/hydra-gpui/assets/fonts/OFL.txt" "$PAYLOAD/licenses/OFL-NotoSans.txt"
cp "$REPO/crates/hydra-gpui/assets/fonts/OFL-SpaceGrotesk.txt" "$PAYLOAD/licenses/"
# the Rust crates' licenses (cargo-about with about.toml and about.hbs). CI
# must have it; a local run without it only warns.
# keep in sync with ABOUT_VERSION in .github/workflows/build.yml
ABOUT_INSTALL="cargo install --locked cargo-about@0.9.3 --features cli"
if [ -n "$LICENSES_HTML" ]; then
  cp "$LICENSES_HTML" "$PAYLOAD/licenses/THIRD-PARTY-RUST.html"
elif command -v cargo-about >/dev/null; then
  (cd "$REPO" && cargo about generate --locked --fail -o "$PAYLOAD/licenses/THIRD-PARTY-RUST.html" about.hbs)
elif [ -n "${CI:-}" ]; then
  echo "cargo-about isn't installed ($ABOUT_INSTALL)" >&2
  exit 1
else
  echo "warning: cargo-about isn't installed ($ABOUT_INSTALL): this package has no licenses/THIRD-PARTY-RUST.html" >&2
fi
# the umu-database map Hydra reads at run time (GPL 3, so a file and not
# part of the executable), with its license and notice, in epic/
mkdir -p "$PAYLOAD/epic"
cp "$REPO/crates/hydra-epic/data/epic-umu-map.json" "$REPO/crates/hydra-epic/data/UMU-DATABASE-LICENSE" \
  "$REPO/crates/hydra-epic/data/UMU-DATABASE-NOTICE.md" "$PAYLOAD/epic/"
for lib in "${ffmpeg_libs[@]}"; do
  cp -a "$FFMPEG_PREFIX"/lib/lib"$lib".so.* "$PAYLOAD/lib/"
done
executables=(hydra hydra-profile-cef-helper umu-run 7zzs)
# Legendary and the Epic prerequisite runner, in legendary/ and epic/ beside
# the executable, where Hydra looks for them
if [ "$SKIP_LEGENDARY" = 0 ]; then
  python3 -I "$HERE/prepare-legendary.py" --platform linux --arch x64
fi
LEGENDARY="$REPO/legendary/linux/x64"
if [ -x "$LEGENDARY/legendary" ]; then
  mkdir -p "$PAYLOAD/legendary"
  for item in legendary legendary.pyz managed.py managed-legendary.pyz managed-native \
    managed-runtime.json python-runner python glibc licenses .runtime-files.json; do
    [ -e "$LEGENDARY/$item" ] && cp -a "$LEGENDARY/$item" "$PAYLOAD/legendary/"
  done
  cp "$REPO/resources/legendary/LICENSE" "$REPO/resources/legendary/NOTICE.md" "$PAYLOAD/legendary/"
else
  echo "warning: no legendary/linux/x64 (--skip-legendary without a prepared one): Epic installs won't work in this package" >&2
fi
RUNNER="$REPO/binaries/epic-prerequisite-runner/x64"
if [ -f "$RUNNER/epic-prerequisite-runner.exe" ]; then
  mkdir -p "$PAYLOAD/epic"
  cp "$RUNNER/epic-prerequisite-runner.exe" "$PAYLOAD/epic/"
  [ -f "$RUNNER/.build.json" ] && cp "$RUNNER/.build.json" "$PAYLOAD/epic/"
else
  echo "warning: no binaries/epic-prerequisite-runner/x64 (build-epic-prerequisite-runner.sh): Epic games' prerequisites won't install in this package" >&2
fi
HELPERS="$REPO/binaries/wine-helpers"
if [ -f "$HELPERS/x64/hydra-wine-helper.exe" ] && [ -f "$HELPERS/x64/hydra_achievement_hook.dll" ]; then
  mkdir -p "$PAYLOAD/wine"
  cp "$HELPERS/x64/hydra-wine-helper.exe" "$HELPERS/x64/hydra_achievement_hook.dll" "$PAYLOAD/wine/"
else
  echo "warning: no binaries/wine-helpers/x64 (build-wine-helpers.sh): Proton games start without the achievement hook or UniverseLAN in this package" >&2
fi
if [ -f "$HELPERS/x86/hydra-wine-helper32.exe" ] && [ -f "$HELPERS/x86/hydra_achievement_hook32.dll" ]; then
  mkdir -p "$PAYLOAD/wine"
  cp "$HELPERS/x86/hydra-wine-helper32.exe" "$HELPERS/x86/hydra_achievement_hook32.dll" "$PAYLOAD/wine/"
else
  echo "warning: no binaries/wine-helpers/x86 (build-wine-helpers.sh): 32-bit Proton games start without the achievement hook in this package" >&2
fi
python3 -I "$HERE/fix-modes.py" "$PAYLOAD" "${executables[@]}"
python3 -I "$HERE/scrub-paths.py" "$PAYLOAD" "$HOME_DIR"
python3 -I "$HERE/check-package.py" "$PAYLOAD" "$HOME_DIR"

DESKTOP_COMMENT="Game launcher"
desktop_file() { # $1 = Exec command
  cat <<DESKTOP
[Desktop Entry]
Name=Hydra
Comment=$DESKTOP_COMMENT
Exec=$1 %U
Terminal=false
Type=Application
Icon=hydra-neo
StartupWMClass=hydra-neo
MimeType=x-scheme-handler/hydralauncher;
Categories=Game;
DESKTOP
}
ICON="$REPO/crates/hydra-gpui/resources/hydra.png"
results=()

# ---- AppImage --------------------------------------------------------------
if want appimage; then
  APPDIR="$WORK/AppDir"
  mkdir -p "$APPDIR/usr/lib" "$APPDIR/usr/share/applications" \
    "$APPDIR/usr/share/icons/hicolor/256x256/apps"
  cp -a "$PAYLOAD" "$APPDIR/usr/bin"
  # linuxdeploy bundles the bridge into usr/lib (the executable's rpath)
  mv "$APPDIR/usr/bin/libhydra_torrent_bridge.so" "$APPDIR/usr/lib/"
  mv "$APPDIR/usr/bin/lib/"* "$APPDIR/usr/lib/"
  rmdir "$APPDIR/usr/bin/lib"
  for f in "${cef_files[@]}"; do mv "$APPDIR/usr/bin/$f" "$APPDIR/usr/lib/"; done
  desktop_file hydra > "$APPDIR/usr/share/applications/hydra-neo.desktop"
  cp "$ICON" "$APPDIR/usr/share/icons/hicolor/256x256/apps/hydra-neo.png"

  WEBKIT_LIBDIR=$(pkg-config --variable=libdir webkit2gtk-4.1)
  WEBKIT_HELPERS="$WEBKIT_LIBDIR/webkit2gtk-4.1"
  [[ "$WEBKIT_HELPERS" == /usr/* ]] || { echo "WebKitGTK's helpers aren't under /usr: $WEBKIT_HELPERS" >&2; exit 1; }
  BUNDLED_HELPERS="$APPDIR/usr${WEBKIT_HELPERS#/usr}"
  mkdir -p "$BUNDLED_HELPERS/injected-bundle"
  cp "$WEBKIT_HELPERS/WebKitWebProcess" "$WEBKIT_HELPERS/WebKitNetworkProcess" "$BUNDLED_HELPERS/"
  [ -e "$WEBKIT_HELPERS/WebKitGPUProcess" ] && cp "$WEBKIT_HELPERS/WebKitGPUProcess" "$BUNDLED_HELPERS/"
  cp "$WEBKIT_HELPERS/injected-bundle/libwebkit2gtkinjectedbundle.so" "$BUNDLED_HELPERS/injected-bundle/"
  cp -L "$WEBKIT_LIBDIR/libwebkit2gtk-4.1.so.0" "$APPDIR/usr/lib/"
  python3 -I "$HERE/relocate-webkit.py" "$APPDIR/usr/lib/libwebkit2gtk-4.1.so.0" "$WEBKIT_HELPERS"
  cat > "$WORK/AppRun" <<'APPRUN'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
cd "$here/usr" || exit 1
exec "$here/usr/bin/hydra" "$@"
APPRUN
  chmod 755 "$WORK/AppRun"

  EXCLUDES=(
    "libgtk-3.so*" "libgdk-3.so*" "libglib-2.0.so*" "libgio-2.0.so*" "libgobject-2.0.so*"
    "libgmodule-2.0.so*" "libgthread-2.0.so*" "libgdk_pixbuf-2.0.so*" "libcairo.so*"
    "libcairo-gobject.so*" "libpango-1.0.so*" "libpangocairo-1.0.so*" "libpangoft2-1.0.so*"
    "libharfbuzz.so*" "libatk-1.0.so*" "libatk-bridge-2.0.so*" "libatspi.so*" "libepoxy.so*"
    "libsystemd.so*" "libdbus-1.so*" "libwayland-*.so*" "libxkbcommon*.so*"
    "libX*.so*" "libxcb*.so*" "libGL*.so*" "libEGL*.so*" "libdrm*.so*" "libgbm.so*"
    "libvulkan.so*" "libasound.so*" "libpulse*.so*" "libpipewire*.so*" "libva*.so*"
    "libvdpau.so*" "libOpenCL.so*" "libfontconfig.so*" "libfreetype.so*" "libexpat.so*"
    "libz.so*" "libstdc++.so*" "libgcc_s.so*"
    "libnss3.so*" "libnssutil3.so*" "libsmime3.so*" "libssl3.so*" "libsoftokn3.so*"
    "libfreebl3.so*" "libfreeblpriv3.so*" "libnssdbm3.so*" "libnssckbi.so*"
    "libnspr4.so*" "libplc4.so*" "libplds4.so*"
  )
  args=()
  for pattern in "${EXCLUDES[@]}"; do args+=(--exclude-library "$pattern"); done
  mkdir -p "$APPDIR/usr/lib/nss"
  for lib in libnss3.so libnssutil3.so libsmime3.so libssl3.so libsoftokn3.so libfreebl3.so \
    libfreeblpriv3.so libnssdbm3.so libnssckbi.so libnspr4.so libplc4.so libplds4.so; do
    path=$(ldconfig -p | awk -v l="$lib" '$1 == l && /x86-64/ { print $NF; exit }')
    if [ -z "$path" ]; then
      echo "$lib not found: install libnss3 and libnspr4" >&2
      exit 1
    fi
    cp -L "$path" "$APPDIR/usr/lib/nss/"
  done
  cat > "$WORK/AppRun" <<'APPRUN'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
system_nss() {
  for ldconfig in ldconfig /sbin/ldconfig /usr/sbin/ldconfig; do
    cache=$("$ldconfig" -p 2>/dev/null) && break
  done
  for lib in libnss3.so libnssutil3.so libsmime3.so libsoftokn3.so libnspr4.so libplc4.so libplds4.so; do
    printf '%s\n' "$cache" | grep -qF "$lib (libc6,x86-64)" || return 1
  done
}
if ! system_nss; then
  LD_LIBRARY_PATH="$here/usr/lib/nss${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  export LD_LIBRARY_PATH
fi
exec "$here/usr/bin/hydra" "$@"
APPRUN
  chmod 755 "$WORK/AppRun"
  args+=(--custom-apprun "$WORK/AppRun")

  # no FUSE needed (containers, CI): AppImages extract themselves and run
  OUTPUT="$NAME-x86_64.AppImage"
  # linuxdeploy only looks at usr/bin's own files (not legendary/)
  (
    cd "$WORK"
    export OUTPUT NO_STRIP=1 ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1
    # the bridge sits beside the executable in a build ($ORIGIN), in usr/lib here
    export LD_LIBRARY_PATH="$APPDIR/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
    "$LINUXDEPLOY" \
      --appdir "$APPDIR" \
      --executable "$APPDIR/usr/bin/hydra" \
      --library "$APPDIR/usr/lib/libhydra_torrent_bridge.so" \
      --deploy-deps-only "$BUNDLED_HELPERS" \
      --deploy-deps-only "$BUNDLED_HELPERS/injected-bundle" \
      --custom-apprun "$WORK/AppRun" \
      --desktop-file "$APPDIR/usr/share/applications/hydra-neo.desktop" \
      --icon-file "$APPDIR/usr/share/icons/hicolor/256x256/apps/hydra-neo.png" \
      "${args[@]}" \
      --output appimage
  )
  python3 -I "$HERE/relocate-webkit.py" --check "$APPDIR/usr/lib/libwebkit2gtk-4.1.so.0" "$WEBKIT_HELPERS"
  # scan only usr/lib for libraries newly bundled by linuxdeploy ($PAYLOAD in usr/bin was already checked above)
  python3 -I "$HERE/check-package.py" "$APPDIR/usr/lib" "$HOME_DIR"
  mv "$WORK/$OUTPUT" "$OUT/"
  results+=("$OUT/$OUTPUT ($(du -m "$OUT/$OUTPUT" | cut -f1) MB, $(ls "$APPDIR/usr/lib" | wc -l) bundled libraries)")
fi

# ---- deb -------------------------------------------------------------------
# The deb: the app in /opt/<product>, a /usr/bin link, the
# desktop file with the hydralauncher:// handler (category Game) and the
# hicolor icon; its after-install script refreshes the desktop database.
if want deb; then
  DEB_ROOT="$WORK/deb"
  PREFIX=/opt/hydra-neo
  mkdir -p "$DEB_ROOT/opt" "$DEB_ROOT/usr/bin" "$DEB_ROOT/usr/share/applications" \
    "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps" "$DEB_ROOT/DEBIAN"
  cp -a "$PAYLOAD" "$DEB_ROOT$PREFIX"
  # shellcheck disable=SC2016
  patchelf --set-rpath '$ORIGIN:$ORIGIN/lib' "$DEB_ROOT$PREFIX/hydra"
  ln -s "$PREFIX/hydra" "$DEB_ROOT/usr/bin/hydra-neo"
  desktop_file "$PREFIX/hydra" > "$DEB_ROOT/usr/share/applications/hydra-neo.desktop"
  cp "$ICON" "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps/hydra-neo.png"
  chmod 644 "$DEB_ROOT/usr/share/applications/hydra-neo.desktop" \
    "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps/hydra-neo.png"
  find "$DEB_ROOT" -type d -exec chmod 755 {} +

  SHLIBS="$WORK/shlibdeps"
  mkdir -p "$SHLIBS/debian"
  printf 'Source: hydra-neo\n\nPackage: hydra-neo\nArchitecture: amd64\n' > "$SHLIBS/debian/control"
  shlib_args=(-e"$DEB_ROOT$PREFIX/hydra" -e"$DEB_ROOT$PREFIX/libhydra_torrent_bridge.so")
  for file in "$DEB_ROOT$PREFIX"/lib/*.so.*; do
    [ -L "$file" ] || shlib_args+=(-e"$file")
  done
  depends=$(cd "$SHLIBS" && dpkg-shlibdeps -O --ignore-missing-info \
    -l"$DEB_ROOT$PREFIX" -l"$DEB_ROOT$PREFIX/lib" "${shlib_args[@]}" 2>"$WORK/shlibdeps.log" \
    | sed -n 's/^shlibs:Depends=//p')
  [ -n "$depends" ] || { cat "$WORK/shlibdeps.log" >&2; echo "dpkg-shlibdeps found no Depends" >&2; exit 1; }
  installed_size=$(du -sk --exclude=DEBIAN "$DEB_ROOT" | cut -f1)
  cat > "$DEB_ROOT/DEBIAN/control" <<CONTROL
Package: hydra-neo
Version: $VERSION
Architecture: amd64
Maintainer: Los Broxas
Installed-Size: $installed_size
Depends: $depends
Recommends: python3 (>= 3.10), xdg-utils
Section: games
Priority: optional
Homepage: https://hydralauncher.gg
Description: Hydra game launcher
 The native build of the Hydra launcher (Rust and GPUI).
CONTROL
  for script in postinst postrm; do
    cat > "$DEB_ROOT/DEBIAN/$script" <<'SCRIPT'
#!/bin/sh
set -e
# the hydralauncher:// handler and the icon (dpkg triggers do this too when
# desktop-file-utils and the icon theme are installed)
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
SCRIPT
    chmod 755 "$DEB_ROOT/DEBIAN/$script"
  done
  chmod 644 "$DEB_ROOT/DEBIAN/control"
  DEB="$NAME-amd64.deb"
  # xz at level $DEB_LEVEL (default 9; dpkg-deb's own default is 6)
  dpkg-deb --root-owner-group -Zxz -z"$DEB_LEVEL" --build "$DEB_ROOT" "$OUT/$DEB" >/dev/null
  results+=("$OUT/$DEB ($(du -m "$OUT/$DEB" | cut -f1) MB; Depends: $depends)")
fi

printf '%s\n' "${results[@]}"
