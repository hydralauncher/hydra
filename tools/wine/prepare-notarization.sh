#!/bin/bash
# Checks that the signed runtime meets what Apple's notary service asks for, and packs it.
# Uploads nothing: it prints the commands for a person to run.
#
# Usage: prepare-notarization.sh [output.zip]
. "$(dirname "$0")/lib.sh"
zip=${1:-$BUILD/notarize/hydra-wine-arm64.zip}
root=$(cd "$OUT" && pwd -P)
app=lib/wine/aarch64-unix/wine.app
grep -q '^signing=profile' "$root/BUILDINFO" || die "$OUT is not signed with a profile, see README.md"

say "checking every Mach-O"
bad=0 count=0 team=
fail() { echo "  $1: $2"; bad=1; }
while read -r f; do
  count=$((count + 1)) name=${f#"$root/"}
  info=$(codesign -dvv "$f" 2>&1) || { fail "$name" "not signed"; continue; }
  codesign --verify --strict "$f" 2>/dev/null || fail "$name" "the signature is broken"
  grep -q '^Authority=Developer ID Application: ' <<<"$info" || fail "$name" "not signed with a Developer ID"
  grep -q '^Timestamp=' <<<"$info" || fail "$name" "no secure timestamp"
  grep -q 'flags=.*runtime' <<<"$info" || fail "$name" "no hardened runtime"
  this=$(sed -n 's/^TeamIdentifier=//p' <<<"$info"); : "${team:=$this}"
  [ "$this" = "$team" ] || fail "$name" "team $this, not $team"
  ! codesign -d --entitlements - --xml "$f" 2>/dev/null | grep -q 'get-task-allow' || fail "$name" "allows debuggers (get-task-allow)"
done < <(find "$root" -type f \( -name '*.so' -o -name '*.dylib' -o -perm +111 \) -print0 | xargs -0 file --no-pad | sed -n 's/: Mach-O.*//p' | sort -u)
[ "$count" -gt 0 ] || die "no Mach-O found"
expires=$(security cms -D -i "$root/$app/Contents/embedded.provisionprofile" 2>/dev/null | plutil -extract ExpirationDate raw -o - -)
echo "$count files, team $team, profile expires $expires"
[ $bad = 0 ] || die "not ready"

say "packing"
mkdir -p "$(dirname "$zip")"; rm -f "$zip"
ditto -c -k --keepParent "$root" "$zip"
check=$(mktemp -d); trap 'rm -rf "$check"' EXIT
ditto -xk "$zip" "$check"
codesign --verify --strict "$check"/*/"$app" || die "unpacking breaks the signature"
echo "$zip, $(du -h "$zip" | cut -f1), SHA-256 $(sha256 "$zip")"
cat <<TEXT

Nothing was uploaded. To submit it, with credentials stored before by "xcrun notarytool store-credentials":
  xcrun notarytool submit "$zip" --keychain-profile <name> --wait
  xcrun stapler staple "$root/$app"
Only an app can hold the ticket, so macOS looks up the other files online. Notarizing the app that
contains this runtime covers them too, and makes a separate submission unnecessary.
TEXT
