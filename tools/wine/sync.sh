#!/bin/bash
# Repeats the test of semaphores and events (tests/sync.c) on all architectures, and lets programs write garbage into
# the memory that they share with wineserver while the others run (it is out of reach for i686). No windows.
#   sync.sh <rounds> [programs at a time, default 6]
. "$(dirname "$0")/lib.sh"
set +e
rounds=${1:?rounds} jobs=${2:-6}
work=$BUILD/tests/sync-$$; mkdir -p "$work"
export WINEPREFIX=${HYDRA_WINE_TEST_PREFIX:-$BUILD/prefix/sync} WINEDEBUG=${WINEDEBUG:--all} WINEDLLOVERRIDES="mscoree,mshtml=;winemenubuilder.exe=d"
no_windows
WINE=$OUT/bin/wine
mkdir -p "$WINEPREFIX"
trap '"$OUT/bin/wineserver" -k 2>/dev/null; rm -rf "$work"' EXIT
archs="x86_64 aarch64"; codesign -d --entitlements - "$OUT"/lib/wine/aarch64-unix/wine.app 2>/dev/null | grep -q cross-arch && archs="$archs i686"
for arch in $archs; do "$LLVM_MINGW/bin/$arch-w64-mingw32-clang" -O2 -o "$work/sync-$arch.exe" "$HERE/tests/sync.c" -lntdll; done
"$OUT/bin/wineserver" -p; limit 120 "$WINE" wineboot >/dev/null 2>&1
server=$(lsof -t "/tmp/.wine-$(id -u)/server-$(stat -f '%Xd-%Xi' "$WINEPREFIX" | tr A-F a-f)/lock" 2>/dev/null | head -1)
[ -n "$server" ] || die "no wineserver for $WINEPREFIX"

one() { # <arch> <number>
  limit 300 "$WINE" "$work/sync-$1.exe" > "$work/$1-$2.txt" 2>&1 && return
  echo "FAILED: $1 round $2, exit $?, load $(sysctl -n vm.loadavg)"; tail -40 "$work/$1-$2.txt"; echo x >> "$work/failed"
}
damage() { # <arch> <number>
  local log=$work/damage-$1-$2.txt in=$work/in-$1-$2 pid address
  mkfifo "$in"; limit 60 "$WINE" "$work/sync-$1.exe" damage 4 < "$in" > "$log" 2>&1 & pid=$!
  exec 7> "$in"
  for _ in $(seq 200); do grep -q ready "$log" && break; sleep 0.05; done
  # the only shared mapping of this size, in the program or in its child
  address=$(for p in $pid $(pgrep -P $pid); do vmmap "$p" 2>/dev/null; done | sed -nE 's/^shared memory +([0-9a-f]+)-[0-9a-f]+ +\[ *4352K.*/\1/p' | head -1)
  echo "0x${address:-0}" >&7; exec 7>&-
  wait "$pid" 2>/dev/null
  for _ in $(seq 160); do [ "$(grep -c '^use ' "$log")" = 2 ] && break; sleep 0.05; done
  [ "$(grep -c '^use ok' "$log")" = 2 ] && grep -q 'first type [123]' "$log" && return
  echo "FAILED: damage $1 round $2 (memory at ${address:-?})"; cat "$log"; echo x >> "$work/failed"
}
start=$SECONDS
for ((n = 1; n <= rounds; n++)); do
  for arch in $archs; do
    while [ "$(jobs -rp | wc -l)" -ge "$jobs" ]; do sleep 0.1; done
    one $arch $n &
    if [ "${WINE_FAST_SYNC:-1}" != 0 ] && [ $arch != i686 ] && ((n % 10 == 1)); then damage $arch $n & fi
  done
done
for p in $(jobs -p); do wait "$p" || :; done
kill -0 "$server" 2>/dev/null || { echo "FAILED: wineserver ended"; echo x >> "$work/failed"; }
echo "$rounds rounds of each of $archs in $((SECONDS - start)) s, $(cat "$work"/damage-* 2>/dev/null | grep -c '^writing') with damaged memory, $(cat "$work/failed" 2>/dev/null | wc -l | tr -d ' ') failed, wineserver used $(ps -o time= -p "$server" | tr -d ' ')"
[ ! -s "$work/failed" ]
