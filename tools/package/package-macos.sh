#!/usr/bin/env bash
# Release build of Hydra for macOS (Apple silicon, macOS 26 or newer):
#   Hydra-Neo-<version>-<commit>-macos-arm64.dmg   (first install: drag to Applications)
#   Hydra-Neo-<version>-<commit>-macos-arm64.zip   (what the updater installs)
#
# Both hold the same self-contained Hydra.app:
#   Contents/MacOS       hydra, and the tools it runs: 7zz and
#                        legendary/legendary
#   Contents/Frameworks  the libraries it links: the torrent bridge, FFmpeg
#                        and dav1d (LGPL and BSD, from build-ffmpeg-macos.sh;
#                        never Homebrew's GPL FFmpeg)
#   Contents/Resources   the icon, Hydra's license and notice, licenses/
#                        (NOTICE lists them) and Legendary's
# With --engine also Contents/Resources/wine and wine-renderers, unpacked from
# an archive of package-wine-runtime.py and signed already: nothing in there is
# touched. That archive's source goes to everyone who gets the package (LGPL).
# The build stops when Valve has another Steam installer than the one that
# Hydra accepts (check-steam-installer.sh), which needs the network.
# Only code goes in the first two, or codesign can't seal the bundle, and
# nothing is a link, but in the engine: the updater refuses links.
#
# check-macos-bundle.py then goes through every Mach-O (arm64, the oldest
# macOS, no library from outside the bundle) and check-package.py looks for
# this machine's paths, as in the other packages.
#
# Needs Xcode's command line tools, HYDRA_FFMPEG_PREFIX from
# build-ffmpeg-macos.sh, Python 3 and cargo-about (CI must have it). The
# official Legendary is downloaded and checked by prepare-legendary.py.
#
# Usage: tools/package/package-macos.sh [--out <dir>] [--target <dir>]
#          [--skip-build] [--skip-legendary] [--licenses-html <path>]
#          [--formats dmg,zip] [--notarize] [--engine <hydra-wine archive>]
#          [--test-version <version>]
#
# --test-version makes a build for testing the Mac engine: its own name, bundle
# id, link scheme and data folder, and it never updates itself.
#
# Signing, from the environment:
#   HYDRA_MACOS_SIGN_IDENTITY  the certificate's name or SHA-1 ("Developer ID
#                              Application: ..."). Unset: signed ad hoc, for
#                              this machine only (Gatekeeper refuses a
#                              downloaded copy).
#   HYDRA_MACOS_KEYCHAIN       the keychain file that holds it (default: the
#                              keychain search list)
# --notarize sends the app and the dmg to Apple, waits and staples the
# tickets, with one of:
#   HYDRA_NOTARY_PROFILE       a profile saved by `notarytool store-credentials`
#   HYDRA_NOTARY_KEY, HYDRA_NOTARY_KEY_ID, HYDRA_NOTARY_ISSUER
#                              an App Store Connect API key (.p8 file, id, issuer)
# Nothing is ever sent without --notarize.
set -euo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
OUT="$REPO/target/package"
TARGET="${CARGO_TARGET_DIR:-$REPO/target}"
SKIP_BUILD=0
SKIP_LEGENDARY=0
NOTARIZE=0
FORMATS=dmg,zip
LICENSES_HTML=""
ENGINE=""
TEST_VERSION=""
IDENTITY=${HYDRA_MACOS_SIGN_IDENTITY:-}
# also in build-ffmpeg-macos.sh and tools/torrent-bridge-triplets
export MACOSX_DEPLOYMENT_TARGET=26.0
while [ $# -gt 0 ]; do
  case "$1" in
    --out) OUT=$2; shift 2 ;;
    --target) TARGET=$2; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    --skip-legendary) SKIP_LEGENDARY=1; shift ;;
    --licenses-html) LICENSES_HTML=$2; shift 2 ;;
    --formats) FORMATS=$2; shift 2 ;;
    --engine) ENGINE=$2; shift 2 ;;
    --test-version) TEST_VERSION=$2; shift 2 ;;
    --notarize) NOTARIZE=1; shift ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
want() { [[ ",$FORMATS," == *",$1,"* ]]; }
fail() { echo "$1" >&2; exit 1; }

[ "$(uname -sm)" = "Darwin arm64" ] || fail "this packages on Apple silicon only"
if [ -n "$ENGINE" ]; then
  [ -s "$ENGINE" ] || fail "no engine at $ENGINE"
  ENGINE=$(cd "$(dirname "$ENGINE")" && pwd)/$(basename "$ENGINE")
  # before a long build
  "$HERE/check-steam-installer.sh"
fi
[[ -z "$TEST_VERSION" || "$TEST_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "$TEST_VERSION is not a version"
# never from the caller's environment alone
unset HYDRA_MAC_TEST_VERSION
[ -n "$TEST_VERSION" ] && export HYDRA_MAC_TEST_VERSION=$TEST_VERSION
# without the API there is no catalogue, which a tester would take for a bug
if [ -n "$TEST_VERSION" ] && [ -z "${MAIN_VITE_API_URL:-}" ] && ! grep -qE '^MAIN_VITE_API_URL=.' "$REPO/.env" 2>/dev/null; then
  fail "a test version needs MAIN_VITE_API_URL and the other addresses of .env.example"
fi
FFMPEG_PREFIX=${HYDRA_FFMPEG_PREFIX:?set HYDRA_FFMPEG_PREFIX to the FFmpeg install prefix}
FFMPEG_PREFIX=$(cd "$FFMPEG_PREFIX" && pwd -P)
[ -f "$FFMPEG_PREFIX/licenses/FFmpeg-NOTICE.txt" ] || fail "no FFmpeg in $FFMPEG_PREFIX; run build-ffmpeg-macos.sh"
if [ -n "$LICENSES_HTML" ]; then
  [ -s "$LICENSES_HTML" ] || fail "pre-generated licenses HTML is missing or empty: $LICENSES_HTML"
fi
NOTARY_ARGS=()
if [ "$NOTARIZE" = 1 ]; then
  [ -n "$IDENTITY" ] || fail "--notarize needs HYDRA_MACOS_SIGN_IDENTITY: Apple refuses ad-hoc signatures"
  if [ -n "${HYDRA_NOTARY_PROFILE:-}" ]; then
    NOTARY_ARGS=(--keychain-profile "$HYDRA_NOTARY_PROFILE")
  elif [ -n "${HYDRA_NOTARY_KEY:-}" ] && [ -n "${HYDRA_NOTARY_KEY_ID:-}" ] && [ -n "${HYDRA_NOTARY_ISSUER:-}" ]; then
    NOTARY_ARGS=(--key "$HYDRA_NOTARY_KEY" --key-id "$HYDRA_NOTARY_KEY_ID" --issuer "$HYDRA_NOTARY_ISSUER")
  else
    fail "--notarize needs HYDRA_NOTARY_PROFILE, or HYDRA_NOTARY_KEY, HYDRA_NOTARY_KEY_ID and HYDRA_NOTARY_ISSUER"
  fi
fi
mkdir -p "$OUT" "$TARGET"
OUT=$(cd "$OUT" && pwd)
TARGET=$(cd "$TARGET" && pwd)

HOME_DIR=${HOME:?}
CARGO_HOME_DIR=${CARGO_HOME:-$HOME_DIR/.cargo}
RUSTUP_HOME_DIR=${RUSTUP_HOME:-$HOME_DIR/.rustup}

if [ "$SKIP_BUILD" = 0 ]; then
  # as in package-linux.sh: the last matching prefix wins
  remaps=("$HOME_DIR=/user" "$RUSTUP_HOME_DIR=/rustup" "$CARGO_HOME_DIR=/cargo"
    "$CARGO_HOME_DIR/git/checkouts=/cargo/git" "$REPO=/src" "$TARGET=/target")
  flags=()
  for remap in "${remaps[@]}"; do flags+=("--remap-path-prefix=$remap"); done
  # rustc strips with its own objcopy, which misaligns the string table of
  # anything built for macOS 15 or newer; dyld then refuses the proc macros
  # (and would refuse a library in the package). Apple's strip, below, doesn't.
  # A flag and not CARGO_PROFILE_RELEASE_STRIP: Cargo still strips proc macros.
  flags+=("-Cstrip=none")
  # shellcheck disable=SC2206
  [ -n "${RUSTFLAGS:-}" ] && flags+=($RUSTFLAGS)
  CARGO_ENCODED_RUSTFLAGS=$(IFS=$'\x1f'; echo "${flags[*]}")
  export CARGO_ENCODED_RUSTFLAGS
  unset RUSTFLAGS
  export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$HOME_DIR=/user -ffile-prefix-map=$REPO=/src -ffile-prefix-map=$TARGET=/target"
  export CXXFLAGS="${CXXFLAGS:-} -ffile-prefix-map=$HOME_DIR=/user -ffile-prefix-map=$REPO=/src -ffile-prefix-map=$TARGET=/target"
  export CARGO_TARGET_DIR="$TARGET"
  # only the FFmpeg built for the package
  export PKG_CONFIG_LIBDIR="$FFMPEG_PREFIX/lib/pkgconfig"
  unset PKG_CONFIG_PATH
  start=$(date +%s)
  (cd "$REPO" && cargo build --locked --release -p hydra-gpui)
  echo "build took $(( ($(date +%s) - start) / 60 )) min"
fi
BIN="$TARGET/release/hydra"
[ -x "$BIN" ] || fail "no release build at $BIN"

VERSION=$(tr -d '[:space:]' < "$REPO/VERSION")
[ -n "$VERSION" ] || fail "no version in $REPO/VERSION"
COMMIT=$(git -C "$REPO" rev-parse --short HEAD 2>/dev/null || echo local)
NAME="Hydra-Neo-$VERSION-$COMMIT-macos-arm64"
APP_NAME=Hydra
SHOWN="Hydra $VERSION"
TESTS=""
if [ -n "$TEST_VERSION" ]; then
  NAME="Hydra-Mac-Test-$TEST_VERSION-$COMMIT-macos-arm64"
  APP_NAME="Hydra Mac Test"
  TESTS=" $TEST_VERSION (test)"
fi
WORK="$OUT/$NAME"
rm -rf "$WORK"
APP="$WORK/$APP_NAME.app"
CONTENTS="$APP/Contents"
MACOS="$CONTENTS/MacOS"
FRAMEWORKS="$CONTENTS/Frameworks"
RESOURCES="$CONTENTS/Resources"
mkdir -p "$MACOS" "$FRAMEWORKS" "$RESOURCES/licenses"

# ---- the engine ------------------------------------------------------------
MINIMUM=$MACOSX_DEPLOYMENT_TARGET
if [ -n "$ENGINE" ]; then
  mkdir "$WORK/engine"
  zstd --quiet --long=27 -dc "$ENGINE" | tar -xf - -C "$WORK/engine"
  # a later run has to be able to delete them
  find "$WORK/engine" -type d -exec chmod u+w {} +
  needs=$(sed -n 's/^deployment_target=//p' "$WORK/engine/BUILDINFO")
  [[ "$needs" =~ ^[0-9]+(\.[0-9]+)*$ ]] || fail "the engine doesn't say which macOS it needs"
  MINIMUM=$(printf '%s\n' "$MINIMUM" "$needs" | sort -V | tail -1)
fi

# ---- Info.plist and resources ----------------------------------------------
# CFBundleVersion only takes numbers: a prerelease's `-beta.1` stays out of it
sed -e "s/@VERSION@/$VERSION/" -e "s/@BUNDLE_VERSION@/${VERSION%%-*}/" \
  -e "s/@MINIMUM_SYSTEM@/$MINIMUM/" \
  "$REPO/packaging/macos/Info.plist" > "$CONTENTS/Info.plist"
if [ -n "$TEST_VERSION" ]; then
  set_key() { plutil -replace "$1" -string "$2" "$CONTENTS/Info.plist"; }
  set_key CFBundleName "$APP_NAME"
  set_key CFBundleDisplayName "$APP_NAME"
  set_key CFBundleIdentifier gg.hydralauncher.hydra.mactest
  set_key CFBundleShortVersionString "$TEST_VERSION"
  set_key CFBundleVersion "$TEST_VERSION"
  # links stay with the user's own Hydra
  set_key CFBundleURLTypes.0.CFBundleURLName gg.hydralauncher.hydra.mactest
  set_key CFBundleURLTypes.0.CFBundleURLSchemes.0 hydralauncher-mac-test
fi
plutil -lint -s "$CONTENTS/Info.plist"
printf 'APPL????' > "$CONTENTS/PkgInfo"
cp "$REPO/packaging/macos/icon.icns" "$RESOURCES/icon.icns"
# Hydra's license and notice (Apache 2.0, sections 4(a) and 4(d))
cp "$REPO/LICENSE" "$REPO/NOTICE" "$RESOURCES/"
cp "$FFMPEG_PREFIX"/licenses/* "$RESOURCES/licenses/"
cp "$REPO/binaries/7-Zip-License-24.09.txt" "$RESOURCES/licenses/7-Zip-License.txt"
cp "$REPO/binaries/7-Zip-NOTICE.txt" "$REPO/binaries/LGPL-2.1.txt" "$RESOURCES/licenses/"
cp "$REPO/crates/hydra-archive/LICENSE-UNRAR" "$RESOURCES/licenses/"
cp "$REPO/crates/hydra-launch/src/mac_wine/fixes/LICENSES.txt" "$RESOURCES/licenses/game-fixes-LICENSES.txt"
BRIDGE="$REPO/crates/hydra-torrent/bridge/prebuilt/arm64-osx"
cp "$BRIDGE/THIRD_PARTY_NOTICES.txt" "$RESOURCES/licenses/torrent-bridge-THIRD_PARTY_NOTICES.txt"
cp "$REPO/crates/hydra-gpui/assets/fonts/OFL.txt" "$RESOURCES/licenses/OFL-NotoSans.txt"
cp "$REPO/crates/hydra-gpui/assets/fonts/OFL-SpaceGrotesk.txt" "$RESOURCES/licenses/"
# keep in sync with ABOUT_VERSION in .github/workflows/build.yml
ABOUT_INSTALL="cargo install --locked cargo-about@0.9.3 --features cli"
if [ -n "$LICENSES_HTML" ]; then
  cp "$LICENSES_HTML" "$RESOURCES/licenses/THIRD-PARTY-RUST.html"
elif command -v cargo-about >/dev/null; then
  (cd "$REPO" && cargo about generate --locked --fail -o "$RESOURCES/licenses/THIRD-PARTY-RUST.html" about.hbs)
elif [ -n "${CI:-}" ]; then
  fail "cargo-about isn't installed ($ABOUT_INSTALL)"
else
  echo "warning: cargo-about isn't installed ($ABOUT_INSTALL): this package has no licenses/THIRD-PARTY-RUST.html" >&2
fi

# ---- executables -----------------------------------------------------------
cp "$BIN" "$MACOS/hydra"
# debug info only (its paths too): crash backtraces keep function names
strip -S "$MACOS/hydra"
lipo "$REPO/binaries/7zz" -thin arm64 -output "$MACOS/7zz"
if [ "$SKIP_LEGENDARY" = 0 ]; then
  python3 -I "$HERE/prepare-legendary.py" --platform darwin --arch arm64
fi
LEGENDARY="$REPO/legendary/darwin/arm64/legendary"
if [ -x "$LEGENDARY" ]; then
  mkdir -p "$MACOS/legendary" "$RESOURCES/legendary"
  cp "$LEGENDARY" "$MACOS/legendary/"
  cp "$REPO/resources/legendary/LICENSE" "$REPO/resources/legendary/NOTICE.md" "$RESOURCES/legendary/"
else
  echo "warning: no legendary/darwin/arm64 (--skip-legendary without a prepared one): Epic won't work in this package" >&2
fi

# ---- libraries: what hydra links, and what those link ----------------------
cp "$BRIDGE/lib/libhydra_torrent_bridge.dylib" "$FRAMEWORKS/"
linked() { otool -L "$1" | tail -n +2 | awk '{print $1}'; }
queue=("$MACOS/hydra")
next=0
while [ "$next" -lt ${#queue[@]} ]; do
  file=${queue[$next]}
  next=$((next + 1))
  while IFS= read -r library; do
    case "$library" in
      "$FFMPEG_PREFIX"/*)
        name=$(basename "$library")
        # the file has the full version in its name, the links the major one
        if [ ! -e "$FRAMEWORKS/$name" ]; then
          cp -L "$library" "$FRAMEWORKS/$name"
          chmod 755 "$FRAMEWORKS/$name"
          install_name_tool -id "@rpath/$name" "$FRAMEWORKS/$name" 2>/dev/null
          strip -x "$FRAMEWORKS/$name" 2>/dev/null
          queue+=("$FRAMEWORKS/$name")
        fi
        install_name_tool -change "$library" "@rpath/$name" "$file" 2>/dev/null
        ;;
    esac
  done < <(linked "$file")
done
while IFS= read -r rpath; do
  install_name_tool -delete_rpath "$rpath" "$MACOS/hydra" 2>/dev/null
done < <(otool -l "$MACOS/hydra" | awk '/LC_RPATH/{found=1} found && $1=="path"{print $2; found=0}')
install_name_tool -add_rpath "@executable_path/../Frameworks" "$MACOS/hydra" 2>/dev/null

executables=(Contents/MacOS/hydra Contents/MacOS/7zz)
[ -e "$MACOS/legendary/legendary" ] && executables+=(Contents/MacOS/legendary/legendary)
python3 -I "$HERE/fix-modes.py" "$APP" "${executables[@]}"
python3 -I "$HERE/scrub-paths.py" "$APP" "$HOME_DIR"
# nothing the sources carried along (quarantine, Finder info)
xattr -cr "$APP"

if [ -n "$ENGINE" ]; then
  # after everything that changes files: its signatures have to stay
  mv "$WORK/engine/renderers" "$RESOURCES/wine-renderers"
  mv "$WORK/engine" "$RESOURCES/wine"
  loader="$RESOURCES/wine/lib/wine/aarch64-unix/wine.app"
  codesign --verify --strict "$loader" || fail "the engine's signature is broken"
fi

# ---- signature: the inner code first, the bundle last ----------------------
sign_args=(--force)
if [ -n "$IDENTITY" ]; then
  # notarization wants the hardened runtime and a secure timestamp
  sign_args+=(--sign "$IDENTITY" --timestamp --options runtime)
  [ -n "${HYDRA_MACOS_KEYCHAIN:-}" ] && sign_args+=(--keychain "$HYDRA_MACOS_KEYCHAIN")
else
  # without a team, the hardened runtime would refuse the app's own libraries
  sign_args+=(--sign -)
fi
sign() { codesign "${sign_args[@]}" "$@"; }
for library in "$FRAMEWORKS"/*.dylib; do sign "$library"; done
sign --identifier gg.hydralauncher.hydra.7zz "$MACOS/7zz"
if [ -e "$MACOS/legendary/legendary" ]; then
  sign --identifier gg.hydralauncher.hydra.legendary \
    --entitlements "$REPO/packaging/macos/legendary-entitlements.plist" "$MACOS/legendary/legendary"
fi
sign --entitlements "$REPO/packaging/macos/entitlements.plist" "$APP"

codesign --verify --deep --strict --verbose=1 "$APP"
python3 -I "$HERE/check-macos-bundle.py" "$APP" "$FFMPEG_PREFIX" "$TARGET" "$REPO"
python3 -I "$HERE/check-package.py" "$APP" "$HOME_DIR"

# Every program starts as it is signed, which only running it shows: the
# hardened runtime without a team, for example, refuses the app's own
# libraries. None of these opens a window or reads the user's files.
starts() { # <text it prints> <program> [arguments]
  local wanted=$1 answer
  shift
  answer=$(env -i PATH=/usr/bin:/bin HOME="$TRIAL" TMPDIR="$TRIAL" "$@" 2>&1 < /dev/null) \
    || fail "$1 doesn't start: $answer"
  [[ "$answer" == *"$wanted"* ]] || fail "$1 answered: $answer"
}
TRIAL=$(mktemp -d)
trap 'rm -rf "$TRIAL"' EXIT
starts "$SHOWN" "$MACOS/hydra" --version
# a build for tests must not be taken for the other, nor the other way round
built=$(env -i HOME="$TRIAL" "$MACOS/hydra" --version)
if [ -n "$TESTS" ]; then
  [[ "$built" == "$SHOWN"*"$TESTS" ]] || fail "not a build for this test: $built"
else
  [ "$built" = "$SHOWN" ] || fail "not this version: $built"
fi
starts "7-Zip" "$MACOS/7zz" i
[ -e "$MACOS/legendary/legendary" ] && starts "legendary version" "$MACOS/legendary/legendary" --version
echo "every program of the app starts"

# ---- notarization ----------------------------------------------------------
# notarize <file sent> <file stapled>
notarize() {
  local answer id
  answer=$(xcrun notarytool submit "$1" "${NOTARY_ARGS[@]}" --wait --output-format json) || true
  id=$(python3 -I -c 'import json,sys; print(json.loads(sys.argv[1]).get("id", ""))' "$answer" 2>/dev/null || true)
  if ! python3 -I -c 'import json,sys; sys.exit(json.loads(sys.argv[1]).get("status") != "Accepted")' "$answer" 2>/dev/null; then
    echo "Apple didn't accept $(basename "$1"): $answer" >&2
    [ -n "$id" ] && xcrun notarytool log "$id" "${NOTARY_ARGS[@]}" >&2
    return 1
  fi
  xcrun stapler staple "$2"
  xcrun stapler validate "$2"
}
zip_app() { ditto -c -k --norsrc --noextattr --noqtn --noacl --keepParent "$APP" "$1"; }
if [ "$NOTARIZE" = 1 ]; then
  zip_app "$WORK/notarize.zip"
  notarize "$WORK/notarize.zip" "$APP"
  rm "$WORK/notarize.zip"
  spctl --assess --type execute --verbose=2 "$APP"
fi

results=()
if want zip; then
  # made after stapling, so an updated app starts without asking Apple
  rm -f "$OUT/$NAME.zip"
  zip_app "$OUT/$NAME.zip"
  results+=("$OUT/$NAME.zip ($(du -m "$OUT/$NAME.zip" | cut -f1) MB)")
fi
if want dmg; then
  ROOT="$WORK/dmg"
  mkdir "$ROOT"
  cp -Rc "$APP" "$ROOT/"
  ln -s /Applications "$ROOT/Applications"
  rm -f "$OUT/$NAME.dmg"
  hdiutil create -quiet -volname "$APP_NAME" -fs APFS -format ULMO -srcfolder "$ROOT" "$OUT/$NAME.dmg"
  if [ -n "$IDENTITY" ]; then
    dmg_args=(--force --sign "$IDENTITY" --timestamp)
    [ -n "${HYDRA_MACOS_KEYCHAIN:-}" ] && dmg_args+=(--keychain "$HYDRA_MACOS_KEYCHAIN")
    codesign "${dmg_args[@]}" "$OUT/$NAME.dmg"
  fi
  [ "$NOTARIZE" = 1 ] && notarize "$OUT/$NAME.dmg" "$OUT/$NAME.dmg"
  hdiutil verify -quiet "$OUT/$NAME.dmg"
  results+=("$OUT/$NAME.dmg ($(du -m "$OUT/$NAME.dmg" | cut -f1) MB)")
fi
[ -n "$IDENTITY" ] || echo "warning: signed ad hoc (no HYDRA_MACOS_SIGN_IDENTITY): for this machine only" >&2
printf '%s\n' "$APP ($(du -sm "$APP" | cut -f1) MB)" "${results[@]}"
