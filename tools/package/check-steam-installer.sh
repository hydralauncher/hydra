#!/usr/bin/env bash
# Hydra for macOS only installs the SteamSetup.exe that it knows by its hash.
# Valve can publish another one at any time, and then no user can install
# Windows Steam. This fails when that has happened: look at the new installer,
# then change INSTALLER_SHA256.
set -euo pipefail

REPO=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
SOURCE="$REPO/crates/hydra-launch/src/mac_wine/steam.rs"
value() { sed -n "s/^const $1: &str = \"\(.*\)\";\$/\1/p" "$SOURCE"; }
fail() { printf '\nERROR: %s\n\n' "$1" >&2; exit 1; }

url=$(value INSTALLER) pinned=$(value INSTALLER_SHA256)
[ -n "$url" ] && [ -n "$pinned" ] || fail "no installer or hash found in $SOURCE"
file=$(mktemp)
trap 'rm -f "$file"' EXIT
curl --fail --silent --show-error --location --max-time 120 --max-filesize 67108864 --output "$file" "$url" ||
  fail "Valve's SteamSetup.exe couldn't be downloaded, so its hash isn't checked"
found=$(shasum -a 256 "$file" | cut -d' ' -f1)
[ "$found" = "$pinned" ] ||
  fail "Valve has published another SteamSetup.exe. Pinned: $pinned. Now: $found. With this build nobody can install Windows Steam."
echo "SteamSetup.exe still has the pinned hash"
