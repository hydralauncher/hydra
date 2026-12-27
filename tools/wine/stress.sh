#!/bin/bash
# Repeats tests/stress.c many times on both architectures, and creates and renews prefixes.
#
# Usage: stress.sh [runs of each test]     (default 100, several at a time: see JOBS)
. "$(dirname "$0")/lib.sh"
runs=${1:-100}
work=$BUILD/tests/stress; rm -rf "$work"; mkdir -p "$work"
export WINEPREFIX=$BUILD/prefix/stress WINEDEBUG=-all WINEDLLOVERRIDES=mshtml=
no_windows
trap 'WINEPREFIX=$BUILD/prefix/stress "$OUT/bin/wineserver" -k 2>/dev/null || true' EXIT
arches=(x86_64); ! grep -q '^signing=profile' "$OUT/BUILDINFO" || arches+=(i686)
for arch in "${arches[@]}"; do "$LLVM_MINGW/bin/$arch-w64-mingw32-clang" -O2 -o "$work/$arch.exe" "$HERE/tests/stress.c"; done
"$OUT/bin/wine" wineboot -i >/dev/null 2>&1 </dev/null
export OUT work

# Prints the outcome of one run: ok, wrong, hang (60 s) or the exit code.
one() {
  local rc=0
  perl -e 'alarm 60; exec @ARGV' "$OUT/bin/wine" "$work/$1.exe" "$2" >"$work/$1-$2-$3.txt" 2>&1 </dev/null || rc=$?
  case $rc in 0) rm "$work/$1-$2-$3.txt"; r=ok ;; 1) r=wrong ;; 142) r=hang ;; *) r="exit $rc" ;; esac
  echo "$1 $2: $r" >> "$work/results"
}
# A new prefix, then the renewal that a new runtime causes: both must leave a complete system32.
prefix() {
  export WINEPREFIX=$work/prefix-$1; local step r=ok
  for step in create renew; do
    [ $step = create ] || echo 0 > "$WINEPREFIX/.update-timestamp"
    perl -e 'alarm 120; exec @ARGV' "$OUT/bin/wine" wineboot >/dev/null 2>&1 </dev/null || r="exit $?"
    "$OUT/bin/wineserver" -w
    [ "$(ls "$WINEPREFIX/drive_c/windows/system32" | wc -l)" -gt 700 ] || r="incomplete system32"
    ! grep -q '^signing=profile' "$OUT/BUILDINFO" || [ "$(ls "$WINEPREFIX/drive_c/windows/syswow64" | wc -l)" -gt 700 ] || r="incomplete syswow64"
    echo "prefix $step: $r" >> "$work/results"
  done
  [ "$r" != ok ] || rm -rf "$WINEPREFIX"
}
export -f one prefix
start=$(date +%s)
for arch in "${arches[@]}"; do for test in split smc free starts stack; do for ((i = 0; i < runs; i++)); do echo "one $arch $test $i"; done; done; done \
  | xargs -P "$JOBS" -I{} bash -c '{}'
for ((i = 0; i < runs / 5; i++)); do echo "prefix $i"; done | xargs -P "$JOBS" -I{} bash -c '{}'
sort "$work/results" | uniq -c
echo "$(($(date +%s) - start)) s with $JOBS at a time; output of failed runs in $work"
! grep -qv ': ok$' "$work/results"
