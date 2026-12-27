#!/bin/bash
# Runs the exit tests on the installed runtime, in a prefix of its own.
#
# HYDRA_WINE_NO_WINDOWS=1 makes the prefix one that never shows a window; leave out window, glcontext, quit, vulkan and renderers then.
# Usage: test.sh [step...]   (prefix boot aarch64 x86_64 x86 x87 x87exact x87fuzz fpstate faults smc codeentry heaplock links sound dsound races signed monopatch i386 refuse32 stats sync suspend inline callret critsec regressions launchers memory4g writecopy cycles halftone timers crash nativefault unhandled generated foreign datagram serverexit together watch breadth zones endings stdio choice steamcloud steamscript steamplay bigdll window glcontext quit menu media tls vulkan pictures renderers rosetta; default: all)
. "$(dirname "$0")/lib.sh"

in_gui_session "$@"

export WINEPREFIX="${HYDRA_WINE_TEST_PREFIX:-$BUILD/prefix/test}"
export WINEDEBUG="${WINEDEBUG:--all}"
# No Mono or Gecko: their installers wait for a click.
export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:-mscoree,mshtml=}"
no_windows
WINE=$OUT/bin/wine
BIN=$BUILD/tests
failed=()
mkdir -p "$BIN" "$(dirname "$WINEPREFIX")"
trap '"$OUT/bin/wineserver" -k 2>/dev/null || true' EXIT

for t in console window; do for arch in aarch64 x86_64 i686; do
  exe=$BIN/$t-$arch.exe
  [ "$exe" -nt "$HERE/tests/$t.c" ] || "$LLVM_MINGW/bin/$arch-w64-mingw32-clang" -O2 -fms-extensions -o "$exe" \
    "$HERE/tests/$t.c" -lgdi32 -luser32
done; done

build() { [ "$BIN/$1-x86_64.exe" -nt "$HERE/tests/$1.c" ] || "$LLVM_MINGW/bin/x86_64-w64-mingw32-clang" -O2 -w -o "$BIN/$1-x86_64.exe" "$HERE/tests/$1.c" "${@:2}"; }
build tls -municode -lwinhttp -lwininet -lws2_32 -lcrypt32 -lsecur32
mkdir -p "$BIN/include/wine"; cp "$SRC/wine/include/wine/vulkan.h" "$BIN/include/wine/"
build vulkan -I"$BIN/include" -luser32
build x87
build menu -luser32
build threads
[ "$BIN/threads-i686.exe" -nt "$HERE/tests/threads.c" ] || "$LLVM_MINGW/bin/i686-w64-mingw32-clang" -O2 -w -o "$BIN/threads-i686.exe" "$HERE/tests/threads.c"
build x86 -fms-extensions
for arch in aarch64 x86_64 i686; do
  [ "$BIN/sync-$arch.exe" -nt "$HERE/tests/sync.c" ] || "$LLVM_MINGW/bin/$arch-w64-mingw32-clang" -O2 -w -o "$BIN/sync-$arch.exe" "$HERE/tests/sync.c" -lntdll
  for t in foreign datagram suspend inline media critsec faults regressions launchers watch program; do
    [[ $t-$arch =~ (suspend|critsec|faults|regressions|launchers)-aarch64 ]] || [ "$BIN/$t-$arch.exe" -nt "$HERE/tests/$t.c" ] || "$LLVM_MINGW/bin/$arch-w64-mingw32-clang" -O2 -w -o "$BIN/$t-$arch.exe" "$HERE/tests/$t.c" -lgdi32 -luser32 -lws2_32 -lole32 -lstrmiids -luuid -lsynchronization
  done
done
for arch in x86_64 i686; do
  [ "$BIN/fpstate-$arch.exe" -nt "$HERE/tests/fpstate.c" ] || "$LLVM_MINGW/bin/$arch-w64-mingw32-clang" -O1 -w -msse2 -o "$BIN/fpstate-$arch.exe" "$HERE/tests/fpstate.c"
  [ "$BIN/x87exact-$arch.exe" -nt "$HERE/tests/x87exact.c" ] || "$LLVM_MINGW/bin/$arch-w64-mingw32-clang" -O1 -w -msse2 -o "$BIN/x87exact-$arch.exe" "$HERE/tests/x87exact.c"
  [ "$BIN/x87fuzz-$arch.exe" -nt "$HERE/tests/x87fuzz.c" ] || "$LLVM_MINGW/bin/$arch-w64-mingw32-clang" -O1 -w -msse2 -o "$BIN/x87fuzz-$arch.exe" "$HERE/tests/x87fuzz.c"
  dir=$BIN/smc-$arch; mkdir -p "$dir"
  [ "$dir/smc.exe" -nt "$HERE/tests/smc.c" ] && [ -f "$dir/mono-2.0-bdwgc.dll" ] || {
    "$LLVM_MINGW/bin/$arch-w64-mingw32-clang" -O2 -w -shared -DMONO -o "$dir/mono-2.0-bdwgc.dll" "$HERE/tests/smc.c"
    "$LLVM_MINGW/bin/$arch-w64-mingw32-clang" -O2 -w -o "$dir/smc.exe" "$HERE/tests/smc.c"
  }
  dir=$BIN/callret-$arch; mkdir -p "$dir"
  [ "$dir/callret.exe" -nt "$HERE/tests/callret.c" ] && [ -f "$dir/mono-2.0-bdwgc.dll" ] || {
    "$LLVM_MINGW/bin/$arch-w64-mingw32-clang" -O2 -w -shared -DMONO -o "$dir/mono-2.0-bdwgc.dll" "$HERE/tests/callret.c"
    "$LLVM_MINGW/bin/$arch-w64-mingw32-clang" -O2 -w -o "$dir/callret.exe" "$HERE/tests/callret.c"
  }
done
build present -ld3d9 -ld3d11 -ld3d12 -ldxgi -lgdi32 -luser32
[ "$BIN/present-i686.exe" -nt "$HERE/tests/present.c" ] || "$LLVM_MINGW/bin/i686-w64-mingw32-clang" -O2 -w -o "$BIN/present-i686.exe" \
  "$HERE/tests/present.c" -ld3d9 -ld3d11 -ld3d12 -ldxgi -lgdi32 -luser32

step() {
  local name=$1; shift
  printf '\n=== %s: %s\n' "$name" "$*"
  if "$@"; then echo "=== $name: PASS"; else echo "=== $name: FAIL (exit $?)"; failed+=("$name"); fi
}

# Mono's changes of its calls, followed in the translations and not
monopatch() {
  local dir=$BIN/monopatch-$1; mkdir -p "$dir"
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -shared -DMONO -o "$dir/mono-2.0-bdwgc.dll" "$HERE/tests/monopatch.c" -Wl,--export-all-symbols \
    && "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -o "$dir/monopatch.exe" "$HERE/tests/monopatch.c" || return 1
  limit 120 "$WINE" "$dir/monopatch.exe" && FEX_MONOCALLREPATCH=0 limit 120 "$WINE" "$dir/monopatch.exe" 20000 1000
}
smc() { limit 60 "$WINE" "$BIN/smc-$1/smc.exe" && limit 60 "$WINE" "$BIN/smc-$1/smc.exe" mono; }
callret() {
  local s
  for s in 1 0; do
    FEX_CALLRETURNSTUBS=$s limit 60 "$WINE" "$BIN/callret-$1/callret.exe" && FEX_CALLRETURNSTUBS=$s limit 60 "$WINE" "$BIN/callret-$1/callret.exe" mono || return 1
  done
}
with_stats() { FEX_PROFILESTATS=1 limit 60 "$WINE" "$@"; }
# The fast x87 against FEX's 80-bit routines
x87exact() {
  local d
  for d in 1 0; do FEX_X87DOUBLES=$d limit 240 "$WINE" "$BIN/x87exact-$1.exe" | tr -d '\r' >"$BIN/x87exact-$1-$d.txt" || return 1; done
  echo "$(wc -l <"$BIN/x87exact-$1-0.txt" | tr -d ' ') combinations of operation and settings"
  [ "$(wc -l <"$BIN/x87exact-$1-0.txt")" -gt 2000 ] && diff "$BIN/x87exact-$1-1.txt" "$BIN/x87exact-$1-0.txt" | head -40
  cmp -s "$BIN/x87exact-$1-1.txt" "$BIN/x87exact-$1-0.txt"
}
# Random programs must store the same with and without the fast path, and the test must see a real difference.
x87fuzz() {
  local d out=$BIN/x87fuzz-$1-$2
  for d in 1 0; do FEX_X87DOUBLES=$d limit 120 "$WINE" "$BIN/x87fuzz-$1.exe" 1 400 50 $2 >"$out-$d.txt" || return 1; done
  FEX_X87REDUCEDPRECISION=1 limit 60 "$WINE" "$BIN/x87fuzz-$1.exe" 1 10 50 $2 >"$out-reduced.txt" || true
  echo "$(wc -l <"$out-0.txt" | tr -d ' ') sums of 50 programs, different: $(diff "$out-1.txt" "$out-0.txt" | grep -c '^<')"
  [ "$(wc -l <"$out-0.txt")" -eq 400 ] && cmp -s "$out-1.txt" "$out-0.txt" && ! cmp -s <(head -10 "$out-0.txt") <(head -10 "$out-reduced.txt")
}
runs32() { grep -q '^signing=profile' "$OUT/BUILDINFO"; }

# Both halves of the prefix are there if the build can run 32-bit programs.
make_prefix() {
  local w=$WINEPREFIX/drive_c/windows n32
  rm -rf "$WINEPREFIX"
  WINEDEBUG=err+all limit 240 "$WINE" wineboot -i 2>&1 | { grep -v 'fixme:' || true; }
  if [ "${HYDRA_WINE_NO_WINDOWS:-}" ]; then
    "$WINE" reg add 'HKCU\Software\Wine\Drivers' /v Graphics /d null /f >/dev/null 2>&1
    "$OUT/bin/wineserver" -k; "$OUT/bin/wineserver" -w
  fi
  "$OUT/bin/wineserver" -w
  n32=$(ls "$w/syswow64" 2>/dev/null | wc -l | tr -d ' ')
  echo "$(ls "$w/system32" | wc -l | tr -d ' ') files in system32, $n32 in syswow64"
  [ -f "$WINEPREFIX/system.reg" ] && [ -f "$w/system32/kernel32.dll" ] || return 1
  ! runs32 || { [ "$n32" -gt 500 ] && [ -f "$w/syswow64/kernel32.dll" ] && grep -q '^\[Software\\\\Wow6432Node\\\\Microsoft' "$WINEPREFIX/system.reg"; }
}

# Programs that start at the same time, before wineserver is up, all end.
together() {
  local round i p pids left
  # a program of its own: cmd.exe takes longer to load, and then they do not meet
  echo 'int main(void) { return 0; }' >"$BIN/together.c"
  "$LLVM_MINGW/bin/aarch64-w64-mingw32-clang" -O2 -o "$BIN/together.exe" "$BIN/together.c" || return 1
  for round in 1 2 3; do
    "$OUT/bin/wineserver" -k; "$OUT/bin/wineserver" -w; pids=()
    for i in {1..24}; do "$WINE" "$BIN/together.exe" >/dev/null 2>&1 & pids+=($!); done
    for i in {1..300}; do
      left=0; for p in "${pids[@]}"; do ! kill -0 "$p" 2>/dev/null || left=$((left + 1)); done
      [ $left -gt 0 ] || break; sleep 0.1
    done
    [ $left -eq 0 ] || { echo "round $round: $left of 24 programs are stuck"; "$OUT/bin/wineserver" -k; kill -9 "${pids[@]}" 2>/dev/null; return 1; }
  done
  echo "3 rounds of 24 programs"
}

# Once the prefix exists, a start logs no error and the services run.
boot() {
  local log=$BIN/boot.log
  WINEDEBUG=err+all limit 60 "$WINE" cmd /c 'ping -n 5 127.0.0.1 >nul & net start' 2>&1 | tr -d '\r' | tee "$log"
  grep -q 'Plug and Play' "$log" && ! grep ':err:' "$log"
}

# Kills wineserver, which ends a program that waits for it and one that computes.
server_exit() {
  local pids=() p bad=0
  cp "$BIN/suspend-x86_64.exe" "$BIN/serverexit.exe"
  "$WINE" "$BIN/serverexit.exe" 60000 >/dev/null 2>&1 & pids+=($!)
  "$WINE" cmd /c 'ping -n 60 127.0.0.1' >/dev/null 2>&1 & pids+=($!)
  sleep 5
  for p in "${pids[@]}"; do kill -0 "$p" || { echo "a program did not start"; bad=1; }; done
  "$OUT/bin/wineserver" -k9
  sleep 2
  for p in "${pids[@]}"; do ! kill -0 "$p" 2>/dev/null || { echo "process $p is still there"; kill -9 "$p"; bad=1; }; done
  wait
  return $bad
}

# 32-bit programs get 4 GB without asking for it, and 2 GB when that is turned off.
memory4g() {
  "$LLVM_MINGW/bin/i686-w64-mingw32-clang" -O2 -w -o "$BIN/address-space.exe" "$HERE/tests/address-space.c" || return 1
  limit 60 "$WINE" "$BIN/address-space.exe" 4 && WINE_LARGE_ADDRESS_AWARE=0 limit 60 "$WINE" "$BIN/address-space.exe" 2
}

# winedbg breaks into the program that crashed; its thread must not end the program with another code. 5 is the low byte of c0000005.
crash() {
  local i codes=
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -o "$BIN/crash-$1.exe" "$HERE/tests/crash.c" || return 1
  "$WINE" reg add 'HKCU\Software\Wine\WineDbg' /v ShowCrashDialog /t REG_DWORD /d 0 /f >/dev/null 2>&1
  for i in 1 2 3 4 5 6 7 8 9 10; do limit 30 "$WINE" "$BIN/crash-$1.exe" >/dev/null 2>&1 && codes+=" 0" || codes+=" $?"; done
  echo "exit codes:$codes"
  [ "$codes" = " 5 5 5 5 5 5 5 5 5 5" ]
}

# Exceptions below code without unwind data, in an ARM64 program and in one that could load x86_64 code.
# steam-play.sh, with a Steam and games of ours. Nothing of the real Steam is touched.
steamscript() { # steam.sh with a stand-in: which ends count as a clean one
  local dir=$BIN/steamscript bad=0 notes mark t said; rm -rf "$dir"; mkdir -p "$dir"
  local -x HYDRA_STEAM=$dir/steam WINEPREFIX=$dir/prefix HYDRA_STEAM_WAIT=60 WINEDLLOVERRIDES="mscoree=;winemac.drv=d"
  local client="$HYDRA_STEAM/prefix/drive_c/Program Files (x86)"; notes=$WINEPREFIX/drive_c/notes.txt
  mkdir -p "$client/Steam/logs" "$client/Common Files/Steam" "$HYDRA_STEAM/prefix/drive_c/users/$(id -un)/AppData/Local/Steam"
  "$LLVM_MINGW/bin/x86_64-w64-mingw32-clang" -O2 -w -o "$client/Steam/steam.exe" "$HERE/tests/steam.c" -luser32 -lgdi32 || return 1
  printf 'Windows Registry Editor Version 5.00\n\n[HKEY_CURRENT_USER\\Software\\Valve]\n' | tee "$HYDRA_STEAM"/reg{0,1,2}.reg >/dev/null; echo stand-in > "$HYDRA_STEAM/machine-guid"
  limit 120 "$WINE" wineboot -i >/dev/null 2>&1; limit 60 "$WINE" reg add 'HKCU\Software\Wine\Drivers' /v Graphics /d null /f >/dev/null 2>&1
  "$OUT/bin/wineserver" -k; "$OUT/bin/wineserver" -w
  marked() { mark=$(ls "$HYDRA_STEAM/cloud/unfinished" 2>/dev/null); [ "${mark:+yes}" = "$1" ] && echo "ok: $2" || { echo "FAIL: $2: \"$mark\""; cat "$notes"; bad=1; }; }
  starts() { rm -f "$notes"; limit 120 "$HERE/steam.sh" start "$WINEPREFIX" >/dev/null && grep -q 'starts without a game' "$notes" || { echo "FAIL: start"; cat "$notes"; bad=1; }; }
  ends() { "$OUT/bin/wineserver" -k; "$OUT/bin/wineserver" -w; }
  starts; marked yes "marked while it runs"
  limit 120 "$HERE/steam.sh" stop "$WINEPREFIX"; grep -q 'steam: ends' "$notes" || { echo "FAIL: Steam did not end"; bad=1; }
  marked '' "stop, and Steam ends by itself: no mark"
  starts; ends; marked yes "killed: the mark stays"
  limit 60 "$HERE/steam.sh" stop "$WINEPREFIX" >/dev/null; marked yes "stop without a session leaves it"
  "$WINE" cmd /c 'ping -n 30 127.0.0.1' >/dev/null 2>&1 & sleep 3; limit 60 "$HERE/steam.sh" stop "$WINEPREFIX" >/dev/null; marked yes "stop without a Steam in the session leaves it, too"; ends
  # the sign-in of the killed one is still in the registry, among values that are Steam's own
  "$WINE" reg add 'HKCU\Software\Valve\Steam' /v AutoLoginUser /d somebody /f >/dev/null 2>&1; "$WINE" reg add 'HKCU\Software\Valve\Steam\ActiveProcess' /v SteamClientDll /d its.dll /f >/dev/null 2>&1
  mkdir -p "$dir/out/bin"; cp "$OUT/BUILDINFO" "$dir/out/"; printf '#!/bin/bash\nexec "%s/bin/wineserver" "$@"\n' "$OUT" > "$dir/out/bin/wineserver"
  printf '#!/bin/bash\ncase "$*" in *ActiveUser*"/d 0"*) exit 1 ;; esac\nexec "%s" "$@"\n' "$WINE" > "$dir/out/bin/wine"; chmod +x "$dir"/out/bin/*; rm -f "$notes"
  said=$(HYDRA_WINE_OUT=$dir/out limit 120 "$HERE/steam.sh" start "$WINEPREFIX" 2>&1) && { echo "FAIL: started with the old sign-in"; bad=1; }
  [[ $said == *'cannot reset'* ]] && [ ! -e "$notes" ] && echo "ok: the old sign-in can't be reset, so Steam does not start" || { echo "FAIL: with the old sign-in: $said"; bad=1; }; ends
  starts; "$WINE" reg query 'HKCU\Software\Valve\Steam' /s 2>/dev/null | tr -d '\r' > "$dir/values"
  grep -q 'AutoLoginUser.*somebody' "$dir/values" && grep -q 'SteamClientDll.*its.dll' "$dir/values" && grep -q 'ActiveUser.*0x1' "$dir/values" && echo "ok: a new Steam started, and the other values are still there" || { echo "FAIL: Steam's values"; cat "$dir/values"; bad=1; }
  touch "$client/Steam/uploads"; t=$SECONDS; limit 120 "$HERE/steam.sh" stop "$WINEPREFIX"
  grep -q 'still uploads' "$notes" && ! grep -q 'steam: ends' "$notes" || { echo "FAIL: Steam was not busy at the end of stop"; bad=1; }
  marked yes "signed out, but busy when stop gives up after $((SECONDS - t)) s: the mark stays"; ends; rm "$client/Steam/uploads"
  rm -f "$notes"; rm -rf "$HYDRA_STEAM/cloud"; echo "no folder" > "$HYDRA_STEAM/cloud"; limit 120 "$HERE/steam.sh" start "$WINEPREFIX" >/dev/null 2>&1 && { echo "FAIL: started without the rule"; bad=1; }
  [ ! -e "$notes" ] && echo "ok: Steam does not start if its records can't be put in order" || { echo "FAIL: Steam started all the same"; bad=1; }
  ends; rm -rf "$dir"; return $bad
}

steamplay() {
  local dir=$BIN/steamplay bad=0 kind lib notes; rm -rf "$dir"; mkdir -p "$dir"
  local -x HYDRA_STEAM=$dir/steam WINEPREFIX=$dir/prefix HYDRA_STEAM_WAIT=30 WINEDLLOVERRIDES="mscoree=;winemac.drv=d"
  local client="$HYDRA_STEAM/prefix/drive_c/Program Files (x86)"; lib=$client/Steam/steamapps notes=$WINEPREFIX/drive_c/notes.txt
  mkdir -p "$lib" "$client/Steam/logs" "$client/Common Files/Steam" "$HYDRA_STEAM/prefix/drive_c/users/$(id -un)/AppData/Local/Steam"
  "$LLVM_MINGW/bin/x86_64-w64-mingw32-clang" -O2 -w -o "$client/Steam/steam.exe" "$HERE/tests/steam.c" -luser32 -lgdi32 || return 1
  printf 'Windows Registry Editor Version 5.00\n\n[HKEY_CURRENT_USER\\Software\\Valve]\n' | tee "$HYDRA_STEAM"/reg{0,1,2}.reg >/dev/null; echo stand-in > "$HYDRA_STEAM/machine-guid"
  limit 120 "$WINE" wineboot -i >/dev/null 2>&1; limit 60 "$WINE" reg add 'HKCU\Software\Wine\Drivers' /v Graphics /d null /f >/dev/null 2>&1
  "$OUT/bin/wineserver" -k; "$OUT/bin/wineserver" -w
  for kind in quits launcher; do
    mkdir -p "$dir/$kind/steamapps"; cp "$client/Steam/steam.exe" "$dir/$kind/game.exe"
    printf '"AppState"\n{\n\t"appid"\t\t"%s"\n\t"StateFlags"\t\t"4"\n\t"installdir"\t\t"The %s game"\n}\n' ${#kind} $kind > "$dir/$kind/steamapps/appmanifest_${#kind}.acf"
  done
  echo '"AppState" { }' > "$dir/quits/steamapps/appmanifest_228980.acf" # steamcmd puts it there, it is no game
  touch "$dir/quits/quits"; cp "$dir/quits/game.exe" "$dir/launcher/launcher.exe"; touch "$dir"/{quits,launcher}/steamapps/*.acf
  local user=$WINEPREFIX/drive_c/users/$(id -un) userdata=$client/Steam/userdata/1/5/remote f # not the Documents of the Mac
  [ ! -L "$user/Documents" ] || rm "$user/Documents"; mkdir -p "$user/Documents"
  local -x WINEDLLPATH_PREPEND=$RENDERERS/dxmt/lib/wine
  has() { grep -q "$1" "$notes" && echo "ok: $1" || { echo "FAIL: no \"$1\""; bad=1; }; }
  clean() { [ -z "$(ls "$lib/common")$(ls "$lib" | grep acf)" ] && [ ! -e "$HYDRA_STEAM/playing" ] && [ -f "$dir/quits/game.exe" ] && [ -f "$dir/launcher/game.exe" ] && echo "ok: the library is as before" || { echo "FAIL: something is left in the library, or a game is gone"; bad=1; }; }
  mkdir -p "$client/Steam/userdata/1/5"; printf '"5"\n{\n\t"saves/slot"\n\t{\n\t\t"root"\t\t"4"\n\t\t"persiststate"\t\t"0"\n\t}\n}\n' > "$client/Steam/userdata/1/5/remotecache.vdf"
  # a game that ends by itself
  limit 120 "$HERE/steam-play.sh" start "$WINEPREFIX" "$dir/quits" one two || { echo "FAIL: start returned $?"; bad=1; }
  cat "$notes"; has 'app 5, with arguments, d3d11.dll DXMT, d3d12.dll DXMT'; has 'd3d11.dll of its own'; has 'steam: ends'; clean; rm "$notes"
  [ -z "$(ls "$HYDRA_STEAM/cloud/unfinished")" ] && [ ! -e "$client/Steam/userdata/1/5/remotecache.vdf" ] && [ -f "$HYDRA_STEAM/cloud/aside/1/1/5/remotecache.vdf" ] &&
    echo "ok: a record of saves that aren't here was set aside, and Steam quit by itself" || { echo "FAIL: Steam's records of saves"; find "$HYDRA_STEAM/cloud"; bad=1; }
  # one with a launcher, which somebody ends from outside
  limit 120 "$HERE/steam-play.sh" start "$WINEPREFIX" "$dir/launcher" & local player=$!
  for _ in {1..60}; do sleep 1; ! grep -qs 'd3d12' "$notes" || break; done; sleep 8
  "$HERE/steam-play.sh" start "$WINEPREFIX" "$dir/quits" >/dev/null 2>&1 && { echo "FAIL: a second game started"; bad=1; }
  limit 120 "$HERE/steam-play.sh" stop "$WINEPREFIX" || { echo "FAIL: stop returned $?"; bad=1; }; wait $player || { echo "FAIL: start returned $?"; bad=1; }
  cat "$notes"; has 'app 8, from launcher arguments, d3d11.dll DXMT'; has 'closed, Steam is there'; has 'exit sync'; has 'steam: ends'; clean
  rm "$notes"
  # With "kill" Steam never sees the end of a game that we end, or it uploads saves: `stop`, and `start` that is told to end
  for kind in stop stop stop start; do
    HYDRA_STEAM_END=kill "$HERE/steam-play.sh" start "$WINEPREFIX" "$dir/launcher" >/dev/null & player=$!
    for _ in {1..60}; do sleep 1; ! grep -qs 'd3d12' "$notes" || break; done; sleep 4
    if [ $kind = stop ]; then HYDRA_STEAM_END=kill limit 120 "$HERE/steam-play.sh" stop "$WINEPREFIX" >/dev/null || { echo "FAIL: stop returned $?"; bad=1; }; else kill $player; fi
    wait $player || [ $kind = start ] || { echo "FAIL: start returned $?"; bad=1; }
    has 'app 8'; ! grep -E 'exit sync|closed|steam: ends' "$notes" && echo "ok: $kind with kill, Steam did not see the game end" || { echo "FAIL: $kind with kill, Steam or the game had time"; bad=1; }
    ls "$HYDRA_STEAM/cloud/unfinished" | grep -q -- '-8$' && echo "ok: $kind with kill, marked as cut off" || { echo "FAIL: $kind with kill, no mark"; bad=1; }
    clean; rm -f "$notes"
  done
  # files that could be saves of tests: refused, unless the user agrees
  refused() { local said; ! said=$(limit 120 "$HERE/steam-play.sh" start "$WINEPREFIX" "$dir/quits" 2>&1) && [[ $said == *"$1"* ]] && [ ! -e "$notes" ] && echo "ok: refused, $1" || { echo "FAIL: not refused, $1: $said"; bad=1; }; }
  for f in "$user/AppData/LocalLow/test/slot 1.sav" "$user/Documents/save" "$dir/quits/save.dat" "$userdata/save"; do
    mkdir -p "$(dirname "$f")"; echo save > "$f"; touch -t 203001010000 "$f"; refused '1 places could hold saves'; rm "$f"
  done
  rm -rf "$user/Documents"; ln -s "$dir" "$user/Documents"; refused 'outside of the prefix'; clean
  HYDRA_STEAM_SAVES=sync limit 120 "$HERE/steam-play.sh" start "$WINEPREFIX" "$dir/quits" || { echo "FAIL: start with consent returned $?"; bad=1; }
  has 'app 5'; rm -f "$notes" "$user/Documents"; mkdir "$user/Documents"
  # Steam asks its user, or updates the game, for longer than it may take to start it. Lines of the last session don't count.
  local said
  printf '[2026-01-01 00:00:00] GameAction [AppID 5, ActionID 1] : LaunchApp waiting for user response to Old ""\r\n' > "$client/Steam/logs/console_log.txt"
  for f in 'asks:Steam waits for its user: ShowEula' 'updates:Steam updates the game'; do
    touch "$dir/quits/${f%%:*}" "$dir/quits/steamapps/appmanifest_5.acf"
    said=$(HYDRA_STEAM_WAIT=20 limit 120 "$HERE/steam-play.sh" start "$WINEPREFIX" "$dir/quits" 2>&1) && [[ $said == *"${f#*:}"$'\n''Steam goes on'*'The game runs'* ]] && [[ $said != *Old* ]] &&
      echo "ok: ${f#*:}" || { echo "FAIL: ${f#*:}: $said"; bad=1; }
    rm -f "$dir/quits/${f%%:*}" "$notes"; clean
  done
  # Steam forgets the game when its user has answered a licence. The list of windows is ours: this Steam has none.
  printf '#!/bin/bash\n[ -s "$0.now" ] && ps -Axww -o pid=,command= | awk -v on="$(cat "$0.now")" '\''$2 == "steam.exe" { print $1, 77, on }'\''\n' > "$dir/windows"; chmod +x "$dir/windows"
  forgets() { # <name> <what the file says: once or always> <seconds from the question until the window opens, is minimized, closes> <what start prints> <times asked again> <exit code>
    local name=$1 what=$2 rc=0; read -r -a times <<<"$3"; echo "$what" > "$dir/quits/forgets"; touch "$dir/quits/steamapps/appmanifest_5.acf"
    (until grep -q "asks about a licence" "$notes" 2>/dev/null; do sleep 0.2; done; sleep "${times[0]}"; [ "${times[1]}" = - ] || { echo 1 > "$dir/windows.now"; sleep "${times[1]}"; echo 0 > "$dir/windows.now"; sleep "${times[2]}"; ! grep -q "asked again" "$notes" || touch "$dir/early"; : > "$dir/windows.now"; }) & local user=$!
    said=$(HYDRA_STEAM_WINDOWS=$dir/windows HYDRA_STEAM_LICENCE=35 HYDRA_STEAM_WAIT=20 limit 120 "$HERE/steam-play.sh" start "$WINEPREFIX" "$dir/quits" one two 2>&1) || rc=$?
    kill $user 2>/dev/null; wait $user 2>/dev/null
    said=${said/$'Steam goes on\n'/} # only said when a look falls between the answer and the start
    [[ $said == *"$4"* ]] && [ ! -e "$dir/early" ] && [ $rc = "$6" ] && [ "$(grep -c 'asked again with the arguments' "$notes")" = "$5" ] && [ "$(grep -c 'asked again' "$notes")" = "$5" ] &&
      echo "ok: a forgotten start, $name" || { echo "FAIL: a forgotten start, $name: exit $rc, $said"; cat "$notes"; bad=1; }
    rm -f "$dir/quits/forgets" "$dir/windows.now" "$dir/early" "$notes"; clean
  }
  forgets 'asked once more, not while the window is minimized' once '5 5 25' 'asking once more'$'\n''The game runs' 1 0
  forgets 'and again' always '5 5 5' 'asking once more'$'\n''Accept the licence terms' 1 3
  forgets 'no window is found' once '1 -' 'Accept the licence terms' 0 3
  # the installer of a redistributable runs from the game's folder and ends before the game starts
  mkdir "$dir/quits/_CommonRedist"; cp "$dir/quits/game.exe" "$dir/quits/_CommonRedist/setup.exe"; touch "$dir/quits/steamapps/appmanifest_5.acf"
  said=$(HYDRA_STEAM_END=kill HYDRA_STEAM_WAIT=20 limit 120 "$HERE/steam-play.sh" start "$WINEPREFIX" "$dir/quits" 2>&1) &&
    [[ $said == *'Steam prepares the game'*'The game runs'*'The game has ended'* ]] && [ "$(sed 's/,.*//' "$notes" | grep -v '^steam' | sed 's/: C:.*//' | tr '\n' ';')" = 'setup: starts;setup: ends;game;game: quits;' ] &&
    echo "ok: an installer is not the game" || { echo "FAIL: an installer before the game: $said"; cat "$notes"; bad=1; }
  rm -f "$notes"; clean
  ! said=$(HYDRA_STEAM_PREPARE=3 limit 120 "$HERE/steam-play.sh" start "$WINEPREFIX" "$dir/quits" 2>&1) && [[ $said == *'Its last step: LaunchApp changed task to RunningInstallScript'* ]] &&
    echo "ok: a redistributable that never ends" || { echo "FAIL: a redistributable that never ends: $said"; bad=1; }
  rm -rf "$dir/quits/_CommonRedist" "$notes"; clean
  touch "$dir/quits/never" "$dir/quits/steamapps/appmanifest_5.acf"
  ! said=$(HYDRA_STEAM_WAIT=15 limit 120 "$HERE/steam-play.sh" start "$WINEPREFIX" "$dir/quits" 2>&1) && [[ $said == *'Its last step: LaunchApp changed task to Nothing'* ]] &&
    echo "ok: a Steam that does not start the game" || { echo "FAIL: a Steam that does not start the game: $said"; bad=1; }
  rm -f "$dir/quits/never" "$notes"; clean
  # `start` dies, Steam and the game go on: `stop` ends them
  "$HERE/steam-play.sh" start "$WINEPREFIX" "$dir/launcher" & player=$!
  for _ in {1..60}; do sleep 1; ! grep -qs 'd3d12' "$notes" || break; done; sleep 8; kill -9 $player; wait $player 2>/dev/null
  ! f=$("$HERE/steam-play.sh" tidy 2>&1) && [[ $f == *'Steam runs'* ]] && [ -L "$lib/common/The launcher game" ] && echo "ok: nothing is taken from a Steam that runs" || { echo "FAIL: tidied beside Steam"; bad=1; }
  limit 120 "$HERE/steam-play.sh" stop "$WINEPREFIX" || { echo "FAIL: stop returned $?"; bad=1; }
  has 'closed, Steam is there'; clean; rm -f "$notes"
  # everything dies, as in a power cut: the next one that comes tidies up, and Steam is not started for it
  for f in tidy stop start; do
    "$HERE/steam-play.sh" start "$WINEPREFIX" "$dir/launcher" >/dev/null & player=$!
    for _ in {1..60}; do sleep 1; ! grep -qs 'd3d12' "$notes" || break; done
    kill -9 $player; wait $player 2>/dev/null; "$OUT/bin/wineserver" -k9; "$OUT/bin/wineserver" -w; sleep 2
    [ -L "$lib/common/The launcher game" ] && [ -f "$HYDRA_STEAM/playing" ] || { echo "FAIL: the crash left nothing to tidy up"; bad=1; }
    [ $f != stop ] || mv "$HYDRA_STEAM/playing" "$HYDRA_STEAM/ending" # it hit `stop`
    rm -f "$notes"; case $f in tidy) set -- tidy ;; stop) set -- stop "$WINEPREFIX" ;; start) set -- start "$WINEPREFIX" "$dir/quits" ;; esac
    limit 120 "$HERE/steam-play.sh" "$@" || { echo "FAIL: $f after a crash returned $?"; bad=1; }
    [ $f = start ] && has 'app 5' || { [ ! -e "$notes" ] || { echo "FAIL: $f started Steam"; bad=1; }; }
    clean; [ ! -e "$HYDRA_STEAM/ending" ] || { echo "FAIL: ending is left"; bad=1; }; rm -f "$notes"
  done
  "$OUT/bin/wineserver" -k 2>/dev/null; rm -rf "$dir"; return $bad
}

# The tones are 0.4 percent of full loudness. The driver logs the level that reaches the device. More than two channels are
# folded down, so there it may be louder.
sound() {
  local log=$BIN/sound-$1.log rc=0
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -o "$BIN/sound-$1.exe" "$HERE/tests/sound.c" -lole32 -lwinmm -luuid || return 1
  WINEDEBUG=trace+coreaudio limit 120 "$WINE" "$BIN/sound-$1.exe" >"$log" 2>&1 || rc=$?
  if [ $rc = 77 ]; then echo "this Mac has no sound device"; return 0; fi
  tr -d '\r' <"$log" | awk '
    / expect /{ name = $1; want = $3; expected++ }
    /played peak/ && name != "" { got = $NF; seen[name] = 1; many = name ~ /[57]\.1/
      if (want == 0 ? got != 0 : got < want * 0.97 || got > want * (many ? 4 : 1.03)) { print name, "expected", want, "played", got; bad = 1 } }
    / failed|never| cannot /{ print; bad = 1 }
    END { for (n in seen) measured++; print measured + 0, "of", expected + 0, "streams measured"; exit bad || expected < 14 || measured != expected }' || rc=1
  return $rc
}
# Several threads that open, copy, play and free DirectSound buffers and move the listener. It plays the lowest bit only.
dsound() {
  local rc=0
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -o "$BIN/dsound-$1.exe" "$HERE/tests/dsound.c" -ldsound -lole32 -ldxguid || return 1
  limit 60 "$WINE" "$BIN/dsound-$1.exe" formats || rc=$?
  if [ $rc = 2 ]; then echo "this Mac has no sound device"; return 0; fi
  limit 60 "$WINE" "$BIN/dsound-$1.exe" far || rc=$?
  limit 60 "$WINE" "$BIN/dsound-$1.exe" threads 8 || rc=$?
  return $rc
}
# Data that is read into memory whose pages are protected meanwhile, bad pointers in system calls, a thread pool whose
# groups are closed, and atomics next to other stores.
races() {
  local t rc=0
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -o "$BIN/races-$1.exe" "$HERE/tests/races.c" -lws2_32 || return 1
  for t in reads pointers pool $([ $1 = aarch64 ] || echo split); do limit 60 "$WINE" "$BIN/races-$1.exe" $t || rc=1; done
  return $rc
}
# What WinVerifyTrust says about signed programs. The keys are made for every run, and no prefix ever trusts them.
signed() {
  local d=$BIN/signed o=/usr/bin/openssl rc=0 name want got; rm -rf "$d"; mkdir -p "$d"
  command -v osslsigncode >/dev/null || { echo "skipped, needs osslsigncode"; return 0; }
  "$LLVM_MINGW/bin/x86_64-w64-mingw32-clang" -O2 -w -municode -o "$d/plain.exe" "$HERE/tests/signed.c" -lwintrust || return 1
  printf '[req]\ndistinguished_name=n\n[n]\n[root]\nbasicConstraints=critical,CA:TRUE\n[code]\nextendedKeyUsage=codeSigning\n' > "$d/conf"
  {
    $o req -x509 -newkey rsa:2048 -nodes -days 30 -config "$d/conf" -extensions root -subj "/CN=Test issuer" -keyout "$d/ca.key" -out "$d/ca.crt" &&
      $o req -new -newkey rsa:2048 -nodes -config "$d/conf" -subj "/CN=Test maker" -keyout "$d/unknown.key" -out "$d/unknown.csr" &&
      $o x509 -req -in "$d/unknown.csr" -CA "$d/ca.crt" -CAkey "$d/ca.key" -CAcreateserial -days 20 -extfile "$d/conf" -extensions code -out "$d/unknown.crt" &&
      $o req -x509 -newkey rsa:2048 -nodes -days 30 -config "$d/conf" -extensions code -subj "/CN=Test self" -keyout "$d/self.key" -out "$d/self.crt" &&
      for name in unknown self; do osslsigncode sign -h sha256 -certs "$d/$name.crt" -key "$d/$name.key" -in "$d/plain.exe" -out "$d/$name.exe" || return 1; done
  } >"$BIN/signed.log" 2>&1 || { tail -5 "$BIN/signed.log"; return 1; }
  /usr/bin/python3 -I -c 'import sys; d = bytearray(open(sys.argv[1], "rb").read()); d[d.index(b"cannot be run in DOS")] ^= 1; open(sys.argv[2], "wb").write(d)' "$d/unknown.exe" "$d/changed.exe"
  for name in plain:800b0100 changed:80096010 self:800b0109 unknown:800b010a; do
    want=${name#*:} name=${name%:*} got=$(limit 60 "$WINE" "$d/plain.exe" "Z:$d/$name.exe" 2>/dev/null | tr -d '\r')
    if [ "$got" = "$want" ]; then echo "ok: $name $got"
    elif [ "$name $got" = "unknown 00000000" ] || [ "$name $got" = "self 00000000" ]; then echo "known failure: $name is accepted, see README.md"
    else echo "$name: $got instead of $want"; rc=1; fi
  done
  rm -rf "$d"; return $rc
}
# Keys and certificates for tls, new ones for every run. Only the test's prefix ever trusts one, and only while it runs.
certificates() {
  local d=$1 o=/usr/bin/openssl name; mkdir -p "$d"
  printf '[ca]\ndefault_ca=c\n[c]\ndatabase=%s/index\nserial=%s/serial\nnew_certs_dir=%s\ndefault_md=sha256\npolicy=p\nunique_subject=no\n[p]\ncommonName=supplied\n[req]\ndistinguished_name=n\n[n]\n[root]\nbasicConstraints=critical,CA:TRUE\nkeyUsage=critical,keyCertSign\n[here]\nsubjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\n[elsewhere]\nsubjectAltName=DNS:elsewhere.test\nextendedKeyUsage=serverAuth\n' "$d" "$d" "$d" > "$d/conf"
  : > "$d/index"; echo 01 > "$d/serial"
  for name in root other; do $o req -x509 -newkey rsa:2048 -nodes -days 30 -config "$d/conf" -extensions root -subj "/CN=Test $name" -keyout "$d/$name.key" -out "$d/$name.crt" || return 1; done
  issue() { # <name> <CA> <extensions> <first day> <last day>
    $o req -new -newkey rsa:2048 -nodes -config "$d/conf" -subj "/CN=$1" -keyout "$d/$1.key" -out "$d/$1.csr" &&
      $o ca -batch -notext -config "$d/conf" -cert "$d/$2.crt" -keyfile "$d/$2.key" -extensions "$3" -startdate "$4" -enddate "$5" -in "$d/$1.csr" -out "$d/$1.crt" && cat "$d/$1.crt" "$d/$1.key" > "$d/$1.pem"
  }
  local first last; first=$(date -u -v-2d +%y%m%d000000Z) last=$(date -u -v+20d +%y%m%d000000Z)
  issue good root here "$first" "$last" && issue expired root here 200101000000Z 210101000000Z && issue wrong root elsewhere "$first" "$last" && issue untrusted other here "$first" "$last" || return 1
  $o req -x509 -newkey rsa:2048 -nodes -days 30 -config "$d/conf" -extensions here -subj "/CN=localhost" -keyout "$d/self.key" -out "$d/self.crt" && cat "$d/self.crt" "$d/self.key" > "$d/self.pem"
  $o x509 -in "$d/root.crt" -outform der -out "$d/root.der"
}
tls() {
  local dir=$BIN/tls server rc=0; rm -rf "$dir"
  certificates "$dir" >"$BIN/tls.log" 2>&1 || { tail -5 "$BIN/tls.log"; return 1; }
  /usr/bin/python3 -I "$HERE/tests/tls-server.py" "$dir/ports" "$dir"/{good,expired,wrong,self,untrusted}.pem & server=$!
  for _ in {1..100}; do [ ! -f "$dir/ports" ] || break; sleep 0.1; done
  # shellcheck disable=SC2046
  limit 60 "$WINE" "$BIN/tls-x86_64.exe" "Z:$dir/root.der" $(cat "$dir/ports") || rc=$?
  kill $server; wait $server 2>/dev/null || true; rm -rf "$dir"; return $rc
}
# The certificates of real servers end at roots of the Mac. A server that doesn't answer the Mac's own curl says nothing about us.
tlsnet() {
  local host bad=0
  for host in example.com www.kernel.org; do
    limit 100 "$WINE" "$BIN/tls-x86_64.exe" $host && continue
    if curl -s -m 15 -o /dev/null "https://$host/"; then echo "FAIL: $host answers curl"; bad=1; else echo "NO ANSWER: $host does not answer curl either, nothing was tested"; fi
  done
  return $bad
}
links() {
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -o "$BIN/links-$1.exe" "$HERE/tests/links.c" -lpsapi || return 1
  limit 120 "$WINE" "$BIN/links-$1.exe"
}

heaplock() {
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -o "$BIN/heaplock-$1.exe" "$HERE/tests/heaplock.c" || return 1
  limit 200 "$WINE" "$BIN/heaplock-$1.exe" 60
}

codeentry() {
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -o "$BIN/codeentry-$1.exe" "$HERE/tests/codeentry.c" || return 1
  limit 120 "$WINE" "$BIN/codeentry-$1.exe"
}

generated() {
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -fms-extensions -D_WIN32_WINNT=0x0a00 -o "$BIN/generated-$1.exe" "$HERE/tests/generated.c" || return 1
  limit 120 "$WINE" "$BIN/generated-$1.exe"
}

# The launchers of Battle.net, EA and Ubisoft see which pages of their images are copied, other programs don't.
# A crash in native code during a unix call: one line in the log, none for a bad pointer in a system call
nativefault() {
  local what want got rc
  "$LLVM_MINGW/bin/aarch64-w64-mingw32-clang" -O2 -w -o "$BIN/nativefault.exe" "$HERE/tests/nativefault.c" || return 1
  for what in missing:1 read:1 quiet:0 many:32; do
    want=${what#*:}; what=${what%:*}; rc=0
    WINEDEBUG= limit 60 "$WINE" "$BIN/nativefault.exe" "$what" >"$BIN/nativefault.log" 2>&1 || rc=$?
    got=$(grep -c 'native code crashed' "$BIN/nativefault.log" || true)
    echo "$what: exit $rc, $got lines in the log, $want expected"
    [ "$rc" = 0 ] && [ "$got" = "$want" ] || { cat "$BIN/nativefault.log"; return 1; }
  done
}

# Unhandled exceptions are in the log before the program's own filter runs, those it handles are not. The line names
# modules, not folders. An x86-64 call of address 0 is left out, see Known failures.
unhandled() {
  local what want rc arch=$1 exe=$BIN/unhandled-$1.exe log=$BIN/unhandled-$1.log
  "$LLVM_MINGW/bin/$arch-w64-mingw32-clang" -O1 -w -o "$exe" "$HERE/tests/unhandled.c" || return 1
  for what in call lock read overflow handled; do
    [[ $arch-$what =~ ^x86_64-(call|lock)$ ]] && continue
    want=1; [ $what != handled ] || want=0; rc=0
    WINEDEBUG= limit 60 "$WINE" "$exe" $what >"$log" 2>&1 || rc=$?
    grep 'unhandled exception' "$log" || true
    [ "$rc" = 7 ] && [ "$(grep -c 'unhandled exception' "$log")" = $want ] || { echo "$what: exit $rc"; cat "$log"; return 1; }
    ! grep 'unhandled exception' "$log" | grep -q '[/\\]' || { echo "$what: a path in the line"; return 1; }
    case $what in call|lock) grep -q "called from.*unhandled-$arch.exe" "$log" || { echo "$what: no caller"; return 1; } ;; esac
  done
}

writecopy() {
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -o "$BIN/writecopy-$1.exe" "$HERE/tests/writecopy.c" || return 1
  mkdir -p "$BIN/EA Desktop"
  cp "$BIN/writecopy-$1.exe" "$BIN/Battle.net.exe"; cp "$BIN/writecopy-$1.exe" "$BIN/EA Desktop/game.exe"
  limit 60 "$WINE" "$BIN/writecopy-$1.exe" 0 && WINE_SIMULATE_WRITECOPY=1 limit 60 "$WINE" "$BIN/writecopy-$1.exe" 1 &&
    limit 60 "$WINE" "$BIN/Battle.net.exe" 1 && limit 60 "$WINE" "$BIN/EA Desktop/game.exe" 1
}

cycles() {
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -D_WIN32_WINNT=0x0a00 -o "$BIN/cycles-$1.exe" "$HERE/tests/cycles.c" || return 1
  limit 60 "$WINE" "$BIN/cycles-$1.exe"
}

# OpenGL contexts that are deleted while the main thread is still busy with them. Freed memory is overwritten.
glcontext() {
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -o "$BIN/glcontext-$1.exe" "$HERE/tests/glcontext.c" -lopengl32 -lgdi32 -luser32 || return 1
  MallocScribble=1 limit 120 "$WINE" "$BIN/glcontext-$1.exe" 300 4
}

# Scaling with STRETCH_HALFTONE gives the pixels of plain Wine 12.0-rc3.
halftone() {
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -o "$BIN/halftone-$1.exe" "$HERE/tests/halftone.c" -lgdi32 -luser32 || return 1
  limit 120 "$WINE" "$BIN/halftone-$1.exe"
}

timers() {
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -o "$BIN/timers-$1.exe" "$HERE/tests/timers.c" -luser32 || return 1
  limit 60 "$WINE" "$BIN/timers-$1.exe"
}

# A launcher that is told to quit, as from the Dock, takes its helper along; programs that don't belong together stay.
quit() {
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -O2 -w -o "$BIN/quit-$1.exe" "$HERE/tests/quit.c" -luser32 || return 1
  [ "$BIN/quit" -nt "$HERE/tests/quit.m" ] || clang -O2 -framework AppKit -o "$BIN/quit" "$HERE/tests/quit.m" || return 1
  local names pid out=$BIN/quit-$1.txt job
  for names in "EpicGamesLauncher EpicWebHelper" "EpicWebHelper EpicGamesLauncher" "hydra-one hydra-two"; do
    : > "$out"
    limit 90 "$WINE" "$BIN/quit-$1.exe" $names > "$out" & job=$!
    for _ in $(seq 150); do grep -q "ready\|no window" "$out" && break; sleep 0.2; done
    pid=$(pgrep -f "${names%% *}.exe\"? window" | head -1)
    "$BIN/quit" $pid
    wait $job || { cat "$out"; return 1; }
    cat "$out"
  done
}

# A build without the entitlement says so when it is given a 32-bit program.
refuse32() {
  ! runs32 || { echo "this build runs them"; return 0; }
  WINEDEBUG=err+all limit 60 "$WINE" "$BIN/console-i686.exe" 2>&1 | tee "$BIN/refuse32.log"
  grep -q 'is a 32-bit program' "$BIN/refuse32.log" && ! grep -q 'Assertion' "$BIN/refuse32.log"
}

# Passes if the program paints and reads back its pixels, and macOS itself lists
# the window. The size is less the 8 pixel borders that Windows counts and nobody sees.
window() {
  local arch=$1 pid rc=0 seen=no
  clang -o "$BIN/list-windows" "$HERE/tests/list-windows.c" -framework CoreGraphics -framework CoreFoundation
  limit 60 "$WINE" "$BIN/window-$arch.exe" 6 & pid=$!
  for _ in $(seq 20); do
    if "$BIN/list-windows" "Hydra runtime test" 464 232; then seen=yes; break; fi
    sleep 0.5
  done
  wait $pid || rc=$?
  echo "listed by macOS: $seen, exit code $rc"
  [ $seen = yes ] && [ $rc = 0 ]
}

# Every renderer draws to a window, without a file of its own in the prefix. The layer has to come
# back after GDI painted over it, and follow the window's size. vkd3d-proton runs without the
# workaround in its renderer.json, which our winevulkan makes unnecessary. A build signed with a
# profile has the hardened runtime, which does not load window-layers.dylib: there this only shows
# that the programs draw all their frames.
renderers() {
  local c name api log last rc bad=0 arch=${1:-x86_64}
  clang -arch arm64 -dynamiclib -fobjc-arc -o "$BIN/window-layers.dylib" "$HERE/tests/window-layers.m" \
    -framework AppKit -framework Metal -framework QuartzCore -framework IOSurface
  for c in mtld3d:d3d9 d9mt:d3d9 dxmt:d3d11 dxmt:d3d12 dxvk:d3d9 dxvk:d3d11 vkd3d-proton:d3d12; do
    name=${c%:*} api=${c#*:} log=$BIN/present-$name-$api-$arch.log rc=0
    [ $arch = x86_64 ] || [ -f "$RENDERERS/$name/lib/wine/i386-windows/$api.dll" ] || { echo "$c: has no 32-bit version"; continue; }
    [ -f "$RENDERERS/$name/renderer.json" ] || { echo "$c: not built"; bad=1; continue; }
    WINEDLLOVERRIDES="mshtml=${HYDRA_WINE_NO_WINDOWS:+;winemac.drv=d}" limit 60 "$HERE/with-renderer.sh" "$name" env -u VKD3D_DISABLE_EXTENSIONS \
      DYLD_INSERT_LIBRARIES="$BIN/window-layers.dylib" "$WINE" "$BIN/present-$arch.exe" "$api" >"$log" 2>&1 || rc=$?
    tr -d '\r' <"$log" >"$log.txt"
    last=$(sed '/^done/q' "$log.txt" | grep '^layer:' | tail -1 || true)
    if [ $rc != 0 ] || ! grep -q '^done' "$log.txt"; then echo "$c: FAIL, exit code $rc"; bad=1
    elif runs32; then echo "$c: ran to the end; what reaches the screen is not checked, see pictures for what it draws"
    elif [ -z "$last" ]; then echo "$c: ran, but took no drawable to look at (some take none while the window is covered)"
    elif [[ $last =~ (blue\ blue\ blue\ blue\ blue|unreadable).*640x400\ \|\ visible,\ view\ 640x400,\ client\ area\ 640x400 ]]; then echo "$c: ok, $last"
    else echo "$c: FAIL, $last"; bad=1; fi
  done
  return $bad
}

# Windows' name of the time zone, its distance from UTC in minutes, and the right time
zones() {
  local z name bias unix bad=0
  while IFS='|' read -r z name; do
    IFS='|' read -r bias unix <<<"$(TZ=$z limit 60 "$WINE" "$BIN/program-x86_64.exe" zone | tr -d '\r' | sed -E "s/^$name (-?[0-9]+) ([0-9]+)$/\1|\2/")"
    if [[ $unix =~ ^[0-9]+$ ]] && [ $((unix - $(date +%s))) -le 2 ] && [ $(($(date +%s) - unix)) -le 5 ]; then echo "$z: $name, $bias"; else echo "$z: FAIL: $bias $unix"; bad=1; fi
  done <<'E2'
Europe/Lisbon|GMT Standard Time
Europe/Berlin|W. Europe Standard Time
America/Sao_Paulo|E. South America Standard Time
America/New_York|Eastern Standard Time
Asia/Kolkata|India Standard Time
Asia/Tokyo|Tokyo Standard Time
UTC|UTC
E2
  return $bad
}

# HYDRA_EXIT_LOG: the code and the kind of each ending, also with a name that isn't ASCII
endings() {
  local how want got bad=0 dir=$BIN/endings-$1 exe; exe="$dir/Jeu été 游戏.exe"
  "$OUT/bin/wineserver" -k; "$OUT/bin/wineserver" -w; rm -rf "$dir"; mkdir -p "$dir/log"; cp "$BIN/program-$1.exe" "$exe"
  local -x HYDRA_EXIT_LOG=$dir/log
  # nobody could close the window about a crash
  "$WINE" reg add 'HKCU\Software\Wine\WineDbg' /v ShowCrashDialog /t REG_DWORD /d 0 /f >/dev/null 2>&1
  while read -r how want; do
    rm -f "$dir"/log/*
    limit 60 "$WINE" "$exe" end $how >/dev/null 2>&1; sleep 0.3
    got=$(cat "$dir"/log/exit-*.json | python3 -c 'import json,sys; d=json.JSONDecoder(); s=sys.stdin.read().strip(); r=[]
while s: o,n=d.raw_decode(s); s=s[n:].strip(); r+=[o]
print(" ".join(sorted("%x/%s" % (o["code"] & 0xffffffff, o["how"]) for o in r if "游戏" in json.dumps(o, ensure_ascii=False))))')
    [ "$got" = "$want" ] && echo "$how: $got" || { echo "$how: FAIL: $got, not $want"; bad=1; }
  done <<'E2'
0 0/exit
5 5/exit
-1 ffffffff/exit
thread 9/exit
self 4d/exit
kill 0/exit 4d2/terminated
crash c0000005/exception
raise e06d7363/exception
E2
  "$OUT/bin/wineserver" -k; "$OUT/bin/wineserver" -w
  return $bad
}

# WINEDLLPATH_PREPEND_APPS: a launcher and its game in one environment, started in the usual ways
choice() {
  local dir=$BIN/choice bad=0 got n; rm -rf "$dir"; mkdir -p "$dir/folder/below"
  for n in launcher game folder/below/any; do cp "$BIN/program-x86_64.exe" "$dir/$n.exe"; done
  for n in dxmt dxvk vkd3d-proton; do [ -d "$RENDERERS/$n/lib/wine" ] || { echo "no $n in $RENDERERS"; return 1; }; done
  local vk=$RENDERERS/vkd3d-proton/lib/wine:$RENDERERS/dxvk/lib/wine
  local -x WINEDLLPATH_PREPEND=$RENDERERS/dxmt/lib/wine WINEDLLPATH_PREPEND_APPS="GAME.exe=$vk;$dir/folder=$vk"
  expect() {
    local want=$1 got; shift; got=$(cd "$dir" && limit 60 "$WINE" "$@" 2>/dev/null | tr -d '\r')
    [ "$got" = "$want " ] && echo "${*: -2:1}: $got" || { echo "$*: FAIL: $got, not $want"; bad=1; }
  }
  expect "d3d11.dll=DXMT_ d3d12.dll=DXMT_" launcher.exe direct3d
  expect "d3d11.dll=DXVK_ d3d12.dll=VKD3D_" game.exe direct3d
  expect "d3d11.dll=DXVK_ d3d12.dll=VKD3D_" cmd /c game.exe direct3d
  expect "d3d11.dll=DXVK_ d3d12.dll=VKD3D_" cmd /c 'folder\below\any.exe' direct3d
  expect "d3d11.dll=DXMT_ d3d12.dll=DXMT_" cmd /c launcher.exe direct3d
  return $bad
}

# A large library with sections in odd places is the same with and without the shared copy.
bigdll() {
  local a b c dll=$BIN/big-$1.dll cache=$WINEPREFIX/image-cache
  rm -rf "$cache"
  for a in 0 1024 2048; do
    "$LLVM_MINGW/bin/$1-w64-mingw32-clang" -DBIG "-DPAD=\"$a\"" -O1 -w -shared -o "$dll" "$HERE/tests/program.c" || return 1
    a=$(WINE_IMAGE_CACHE=0 limit 60 "$WINE" "$BIN/program-$1.exe" library "$dll"); [[ $a != odd* ]] || break
  done
  [ ! -d "$cache" ] || { echo "a copy, although it is off"; return 1; }
  b=$(limit 60 "$WINE" "$BIN/program-$1.exe" library "$dll"); c=$(limit 60 "$WINE" "$BIN/program-$1.exe" library "$dll")
  echo "$a"; [ -n "$(ls "$cache")" ] || { echo "no shared copy"; return 1; }
  rm -f "$dll"
  [[ $a == odd* ]] && [ "$a" = "$b" ] && [ "$b" = "$c" ] || { echo "shared: $b"; echo "again: $c"; return 1; }
}

# Launchers read what a program writes through pipes, those on Node.js through sockets.
stdio() {
  limit 120 python3 - "$WINE" "$BIN/program-$1.exe" <<'E2'
import os, socket, subprocess, sys
bad = 0
for kind in 'pipes', 'sockets':
    pairs = [os.pipe()[::1 if i else -1] if kind == 'pipes' else [s.detach() for s in socket.socketpair()] for i in range(3)]
    ours, theirs = zip(*pairs)
    p = subprocess.Popen(sys.argv[1:] + ['stdio'], stdin=theirs[0], stdout=theirs[1], stderr=theirs[2])
    for fd in theirs: os.close(fd)
    os.write(ours[0], b'hello')
    out, err = (os.read(fd, 1000).decode() for fd in ours[1:])
    good = p.wait() == 0 and out == err == 'ok ok ok read hello\n'
    print(kind, 'ok' if good else 'FAILED: %r %r' % (out, err)); bad |= not good
sys.exit(bad)
E2
}

breadth() {
  "$LLVM_MINGW/bin/$1-w64-mingw32-clang++" -std=c++20 -O1 -static -w -o "$BIN/breadth-$1.exe" "$HERE/tests/breadth.cpp" -lws2_32 -lole32 -loleaut32 -luuid \
    -lwinhttp -liphlpapi -lbcrypt -lcrypt32 -lmsi -lsetupapi -lpsapi -lshell32 -lshlwapi -lcomctl32 -lgdi32 -lgdiplus -ld2d1 -ldwrite -ldxgi -ld3d9 -ld3d11 \
    -ldinput8 -ldxguid -lmfplat -lmf -lmfuuid -lwinmm -ldbghelp -ladvapi32 -luser32 -lwbemuuid -lstrmiids -lwindowscodecs || return 1
  local -x WINEDLLPATH_PREPEND=$RENDERERS/vkd3d-proton/lib/wine:$RENDERERS/dxmt/lib/wine:$RENDERERS/mtld3d/lib/wine
  limit 600 "$WINE" "$BIN/breadth-$1.exe" | grep -v ' ok' ; return ${PIPESTATUS[0]}
}

# Every renderer draws the picture that it should, read back by the program itself: to a texture without windows,
# else to a swapchain. The test has to notice one wrong texel too.
pictures() {
  local c name api log rc bad=0 arch=${1:-x86_64} where=; local -x VKD3D_SHADER_CACHE_PATH=0
  [ -z "${HYDRA_WINE_NO_WINDOWS:-}" ] || where=offscreen
  "$LLVM_MINGW/bin/$arch-w64-mingw32-clang" -O2 -w -fms-extensions -o "$BIN/picture-$arch.exe" "$HERE/tests/picture.c" \
    -ld3d9 -ld3d11 -ld3d12 -ldxgi -ld3dcompiler_47 -lgdi32 -luser32 || return 1
  for c in mtld3d:d3d9 d9mt:d3d9 dxvk:d3d9 dxmt:d3d11 dxvk:d3d11 dxmt:d3d12 vkd3d-proton:d3d12; do
    name=${c%:*} api=${c#*:} log=$BIN/picture-$name-$api-$arch.log
    [ $arch = x86_64 ] || [ -f "$RENDERERS/$name/lib/wine/i386-windows/$api.dll" ] || { echo "$c: has no 32-bit version"; continue; }
    [ -f "$RENDERERS/$name/renderer.json" ] || { echo "$c: not built"; bad=1; continue; }
    rc=0; limit 60 "$HERE/with-renderer.sh" "$name" "$WINE" "$BIN/picture-$arch.exe" "$api" $where >"$log" 2>&1 || rc=$?
    if [ $rc != 0 ] || [ "$(grep -c '^ok' "$log")" != 3 ]; then echo "$c: FAIL, exit code $rc"; grep -aE 'FAIL|wrong' "$log" | head -4; bad=1; continue; fi
    rc=0; PICTURE_WRONG=1 limit 60 "$HERE/with-renderer.sh" "$name" "$WINE" "$BIN/picture-$arch.exe" "$api" $where >"$log.wrong" 2>&1 || rc=$?
    if [ $rc = 0 ] || ! grep -q ' 784 of 65536 pixels wrong' "$log.wrong"; then echo "$c: FAIL, a wrong texel was not noticed"; bad=1; continue; fi
    echo "$c: ok, $(sed -n 's/.*dll, \([0-9]* bytes\).*/library of \1/p' "$log" | tr -d '\r'), ${where:-back buffer}"
  done
  return $bad
}

# Every Mach-O is arm64 only, and no process of the runtime is translated.
rosetta() {
  local bad=0 archs count
  clang -o "$BIN/list-processes" "$HERE/tests/list-processes.c"
  archs=$(find -L "$OUT" -type f -print0 | xargs -0 file --no-pad | sed -n 's/.*: \(Mach-O.*\)/\1/p' | sort | uniq -c)
  echo "$archs"
  count=$(awk '{ n += $1 } END { print n + 0 }' <<<"$archs")
  [ "$count" -gt 0 ] && ! grep -qv 'arm64$' <<<"$archs" || bad=1
  limit 60 "$WINE" "$BIN/window-x86_64.exe" 8 >/dev/null 2>&1 &
  sleep 5
  "$BIN/list-processes" "$OUT" || bad=1
  wait
  return $bad
}

run_step() {
  case $1 in
    prefix)  step "wineboot" make_prefix ;;
    aarch64|x86_64) step "$1 console" limit 120 "$WINE" "$BIN/console-$1.exe" ;;
    i386)    step "i386 console" limit 120 "$WINE" "$BIN/console-i686.exe" ;;
    boot)    step "start without errors" boot ;;
    refuse32) step "32-bit message" refuse32 ;;
    tls)     step "x86_64 TLS, good and bad certificates" tls; step "x86_64 TLS with real servers" tlsnet ;;
    vulkan)  step "x86_64 Vulkan" limit 60 "$WINE" "$BIN/vulkan-x86_64.exe" ;;
    x86)     step "what x86 guarantees" limit 60 "$WINE" "$BIN/x86-x86_64.exe" ;;
    fpstate) step "x86_64 floating point state" limit 60 "$WINE" "$BIN/fpstate-x86_64.exe"
             ! runs32 || step "i386 floating point state" limit 60 "$WINE" "$BIN/fpstate-i686.exe" ;;
    faults)  for arch in x86_64 $(! runs32 || echo i686); do step "$arch registers and flags after a fault" limit 60 "$WINE" "$BIN/faults-$arch.exe"; done ;;
    callret) for arch in x86_64 $(! runs32 || echo i686); do step "$arch returns to code that was translated on its own" callret $arch; done ;;
    critsec) for arch in x86_64 $(! runs32 || echo i686); do step "$arch critical sections" limit 60 "$WINE" "$BIN/critsec-$arch.exe"; done ;;
    regressions) for arch in x86_64 $(! runs32 || echo i686); do step "$arch bugs of Wine that Proton-GE fixes" limit 120 "$WINE" "$BIN/regressions-$arch.exe"; done ;;
    launchers) for arch in x86_64 $(! runs32 || echo i686); do step "$arch what launchers need" limit 120 "$WINE" "$BIN/launchers-$arch.exe"; done ;;
    memory4g) ! runs32 || step "i386 4 GB of address space" memory4g ;;
    nativefault) step "log line for a crash in native code" nativefault ;;
    unhandled) for arch in aarch64 arm64ec x86_64 $(! runs32 || echo i686); do step "$arch log line for an unhandled exception" unhandled $arch; done ;;
    writecopy) for arch in x86_64 $(! runs32 || echo i686); do step "$arch copied pages of an image" writecopy $arch; done ;;
    cycles) for arch in x86_64 aarch64 $(! runs32 || echo i686); do step "$arch processor time of threads and processes" cycles $arch; done ;;
    glcontext) for arch in x86_64 $(! runs32 || echo i686); do step "$arch OpenGL contexts that are deleted" glcontext $arch; done ;;
    halftone) for arch in aarch64 x86_64 $(! runs32 || echo i686); do step "$arch pictures that are scaled" halftone $arch; done ;;
    timers) for arch in x86_64 $(! runs32 || echo i686); do step "$arch timers of a window that always paints" timers $arch; done ;;
    quit) for arch in x86_64 $(! runs32 || echo i686); do step "$arch helper of a launcher that quits" quit $arch; done ;;
    crash) for arch in x86_64 aarch64 $(! runs32 || echo i686); do step "$arch exit code of a crash" crash $arch; done ;;
    steamcloud) rm -rf "$BIN/steamcloud"; mkdir -p "$BIN/steamcloud"; step "Steam's records of saves" "$HERE/tests/steam-cloud.sh" "$BIN/steamcloud" ;;
    steamscript) step "Which ends of Steam count as clean (stand-in)" steamscript ;;
    steamplay) step "Steam starts games from our folders (stand-in)" steamplay ;;
    links) for arch in x86_64 $(! runs32 || echo i686); do step "$arch code that is rewritten does not cost memory" links $arch; done ;;
    dsound) for arch in aarch64 x86_64 $(! runs32 || echo i686); do step "$arch DirectSound from several threads" dsound $arch; done ;;
    races) for arch in aarch64 x86_64 $(! runs32 || echo i686); do step "$arch data and locks while other threads interfere" races $arch; done ;;
    signed) step "x86_64 signatures of programs" signed ;;
    sound) for arch in aarch64 x86_64 $(! runs32 || echo i686); do step "$arch sound arrives as loud as the program asked" sound $arch; done ;;
    codeentry) for arch in x86_64 $(! runs32 || echo i686); do step "$arch code that is replaced while it runs" codeentry $arch; done ;; heaplock) for arch in x86_64 $(! runs32 || echo i686); do step "$arch DLLs loaded while the heap grows" heaplock $arch; done ;;
    generated) for arch in aarch64 arm64ec; do step "$arch exceptions below generated code" generated $arch; done ;;
    together) step "programs that start together with wineserver" together ;;
    watch)   for arch in x86_64 aarch64 $(! runs32 || echo i686); do step "$arch changes of directories" limit 120 "$WINE" "$BIN/watch-$arch.exe"; done ;;
    breadth) for arch in x86_64 aarch64 $(! runs32 || echo i686); do step "$arch many parts of Windows" breadth $arch; done ;;
    zones)   step "time zones by name" zones ;;
    stdio) for arch in x86_64 $(! runs32 || echo i686); do step "$arch standard handles are pipes" stdio $arch; done ;;
    endings) for arch in x86_64 $(! runs32 || echo i686); do step "$arch endings that are written down" endings $arch; done ;;
    choice)  step "renderers per program" choice ;;
    bigdll)  for arch in x86_64 aarch64 $(! runs32 || echo i686); do step "$arch large library, shared" bigdll $arch; done ;;
    serverexit) step "no process without wineserver" server_exit ;;
    monopatch) for arch in x86_64 $(! runs32 || echo i686); do step "$arch calls that Mono changes" monopatch $arch; done ;;
    smc)     step "x86_64 self-modifying code" smc x86_64; ! runs32 || step "i386 self-modifying code" smc i686 ;;
    stats)   step "200 x86_64 threads with FEX statistics" with_stats "$BIN/threads-x86_64.exe"
             ! runs32 || step "200 i386 threads with FEX statistics" with_stats "$BIN/threads-i686.exe" ;;
    sync)    for arch in x86_64 aarch64 $(! runs32 || echo i686); do step "$arch semaphores and events" limit 120 "$WINE" "$BIN/sync-$arch.exe"; done ;;
    suspend) for arch in x86_64 $(! runs32 || echo i686); do step "$arch suspended threads" limit 60 "$WINE" "$BIN/suspend-$arch.exe"; done ;;
    inline)  for arch in x86_64 aarch64 $(! runs32 || echo i686); do step "$arch functions within translated code" limit 60 "$WINE" "$BIN/inline-$arch.exe"; done ;;
    foreign) for arch in x86_64 aarch64 $(! runs32 || echo i686); do step "$arch drawing into another process's window" limit 60 "$WINE" "$BIN/foreign-$arch.exe"; done ;;
    datagram) for arch in x86_64 aarch64 $(! runs32 || echo i686); do step "$arch control messages of datagrams" limit 60 "$WINE" "$BIN/datagram-$arch.exe"; done ;;
    media)   step "x86_64 media without a decoder" limit 60 "$WINE" "$BIN/media-x86_64.exe"
             ! runs32 || step "i386 media without a decoder" limit 60 "$WINE" "$BIN/media-i686.exe" ;;
    menu)    step "an owner-drawn menu bar" limit 60 "$WINE" "$BIN/menu-x86_64.exe" ;;
    x87)     step "x86_64 x87 registers" limit 60 "$WINE" "$BIN/x87-x86_64.exe" ;;
    x87exact) for arch in x86_64 $(! runs32 || echo i686); do step "$arch x87 results bit for bit" x87exact $arch; done ;;
    x87fuzz)
      for mode in x86_64:plain x86_64:hard x86_64:threads $(! runs32 || echo i686:plain i686:hard i686:threads); do
        step "random x87 programs, ${mode/:/ }" x87fuzz ${mode/:/ }
      done ;;
    pictures) step "pictures of the renderers" pictures; ! runs32 || step "i386 pictures of the renderers" pictures i686 ;;
    renderers) step "Direct3D in a window" renderers; ! runs32 || step "i386 Direct3D in a window" renderers i686 ;;
    window)  step "x86_64 window" window x86_64; ! runs32 || step "i386 window" window i686 ;;
    rosetta) step "no Rosetta" rosetta ;;
    *) die "unknown step $1" ;;
  esac
}
for s in "${@:-prefix boot aarch64 x86_64 x86 x87 x87exact x87fuzz fpstate faults smc codeentry monopatch i386 refuse32 stats sync suspend inline callret critsec regressions launchers memory4g writecopy cycles halftone timers crash nativefault unhandled generated foreign datagram serverexit together watch breadth zones endings stdio choice steamcloud steamscript steamplay bigdll window glcontext quit menu media tls vulkan pictures renderers rosetta}"; do for t in $s; do run_step "$t"; done; done
echo; if ((${#failed[@]})); then echo "failed: ${failed[*]}"; exit 1; fi; echo "all passed"
