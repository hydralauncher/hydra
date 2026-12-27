#!/bin/bash
# Runs a command in the prefix of one game launcher, with what launchers.json says that launcher needs.
# Also use it for the launcher's installer: that is what needs .NET.
#
# Usage: WINEPREFIX=... with-launcher.sh <ea|epic|ubisoft> <command...>
#   WINEPREFIX=... with-launcher.sh ea out/wine-arm64/bin/wine EAappInstaller.exe /quiet
. "$(dirname "$0")/lib.sh"
[ $# -ge 2 ] || die "usage: WINEPREFIX=... with-launcher.sh <launcher> <command...>"
[ -d "${WINEPREFIX:?set it to the prefix of the launcher}/drive_c" ] || die "$WINEPREFIX is not a prefix"
name=$1; shift
field() { plutil -extract "$name.$1" "$2" -o - "$HERE/launchers.json"; }
mono=$(field mono raw 2>/dev/null) || die "$name is not in launchers.json"
renderers=$(field renderers json | tr -d '[]"\\ ')

# Wine Mono, Wine's .NET. The package is not part of the runtime: fetch.sh checks the hash of our pinned copy each time.
if [ "$mono" = true ] && [ ! -d "$WINEPREFIX/drive_c/windows/mono/mono-2.0" ]; then
  "$HERE/fetch.sh" wine-mono >&2
  url=$(source_field wine-mono 4)
  "$OUT/bin/wine" msiexec /i "Z:$DL/${url##*/}" /qn >&2 || die "Wine Mono was not installed"
  [ -d "$WINEPREFIX/drive_c/windows/mono/mono-2.0" ] || die "Wine Mono was not installed"
  say "Wine Mono is installed" >&2
fi
exec "$HERE/with-renderer.sh" "$renderers" "$@"
