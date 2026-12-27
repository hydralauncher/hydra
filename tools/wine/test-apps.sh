#!/bin/bash
# Runs real x86_64 Windows programs, downloaded from their projects and checked
# against tests/apps.tsv.
#
# HYDRA_WINE_NO_WINDOWS=1 makes a prefix that never shows a window; notepad++, godot and love need one and are left out then.
# Usage: test-apps.sh [7zip] [zstd] [notepad++] [powershell] [dotnet6] [godot] [node] [node32] [python] [python32] [git] [java] [java32]
#          [chromium] [chromium32] [electron] [love] [love32] [hugo] [ripgrep32] [nsis] [nuget]   (default: all)
. "$(dirname "$0")/lib.sh"
in_gui_session "$@"

export WINEPREFIX="${HYDRA_WINE_TEST_PREFIX:-$BUILD/prefix/apps}" WINEDEBUG="${WINEDEBUG:--all}" WINEDLLOVERRIDES="mshtml="
no_windows
WINE=$OUT/bin/wine BIN=$BUILD/tests APPS=$BUILD/apps WORK=$BUILD/apps/work
failed=()
trap '"$OUT/bin/wineserver" -k 2>/dev/null || true' EXIT
mkdir -p "$APPS/dl" "$BIN"; rm -rf "$WORK"; mkdir -p "$WORK"

# get <name>: downloads and verifies, then unpacks a zip to $APPS/run/<name>
get() {
  local url want file
  url=$(awk -F'\t' -v n="$1" '$1 == n { print $4 }' "$HERE/tests/apps.tsv"); want=$(awk -F'\t' -v n="$1" '$1 == n { print $5 }' "$HERE/tests/apps.tsv")
  file=$APPS/dl/${url##*/}
  [ -f "$file" ] || { curl -fsSL -o "$file.part" "$url"; mv "$file.part" "$file"; }
  [ "$(sha256 "$file")" = "$want" ] || die "$file: SHA-256 mismatch"
  dir=$APPS/run/$1; [[ $file != *.zip ]] || { rm -rf "$dir"; mkdir -p "$dir"; ditto -xk "$file" "$dir"; }
  download=$file
}
run() { limit "$1" "$WINE" "${@:2}"; }
now() { perl -MTime::HiRes=time -e 'printf "%.1f", time'; }

# A 64-bit MSI installs 7-Zip; it packs Wine's ntdll and dlls sources on seven threads, and macOS compares the result.
app_7zip() {
  get 7zip
  local z="$WINEPREFIX/drive_c/Program Files/7-Zip/7z.exe"
  rm -rf "${z%/*}"
  run 120 msiexec /i "$(run 20 winepath -w "$download" | tr -d '\r')" /qn || return 1
  [ -f "$z" ] || { echo "not installed"; return 1; }
  file -b "$z"
  cp -R "$SRC/wine/dlls" "$WORK/in"
  (cd "$WORK" && run 200 "$z" a -mmt=7 -mx=5 -bso0 -bsp0 test.7z in && run 100 "$z" t -bsp0 test.7z | tr -d '\r' | grep -E 'Everything|Files|Size' \
    && run 100 "$z" x -bso0 -bsp0 -oout test.7z) || return 1
  diff -r "$WORK/in" "$WORK/out/in" && echo "$(find "$WORK/in" -type f | wc -l | tr -d ' ') files are the same after packing and unpacking"
}

app_zstd() {
  get zstd
  local z t; z=$(find "$dir" -name zstd.exe)
  find "$OUT/lib/wine/" -type f -name '*.dll' | sort | while read -r f; do cat "$f"; done | head -c 600000000 > "$WORK/data"
  t=$(now); (cd "$WORK" && run 100 "$z" -q -9 -T7 data -o data.zst && run 60 "$z" -q -d data.zst -o data.out) || return 1
  echo "$(stat -f %z "$WORK/data") bytes to $(stat -f %z "$WORK/data.zst") and back in $(echo "$(now) - $t" | bc) s"
  [ "$(sha256 "$WORK/data")" = "$(sha256 "$WORK/data.out")" ] && echo "same SHA-256"
}

app_notepad() {
  get notepad++
  "$LLVM_MINGW/bin/x86_64-w64-mingw32-clang" -O2 -o "$BIN/app-window.exe" "$HERE/tests/app-window.c" -luser32
  clang -o "$BIN/list-windows" "$HERE/tests/list-windows.c" -framework CoreGraphics -framework CoreFoundation
  echo 'Hello from Hydra' > "$WORK/note.txt"
  run 60 "$dir/notepad++.exe" -multiInst -nosession -noPlugin "$(run 20 winepath -w "$WORK/note.txt" | tr -d '\r')" & local pid=$!
  for _ in {1..40}; do sleep 0.5; "$BIN/list-windows" "" 400 300 > "$WORK/seen" && break; done
  cat "$WORK/seen"; grep -q . "$WORK/seen" || { echo "macOS shows no window"; return 1; }
  run 50 "$BIN/app-window.exe" 'Notepad++' Scintilla | tee "$WORK/window" || return 1
  wait $pid; echo "exit code $?"
  grep -q 'note.txt.*says "Hello from Hydra' "$WORK/window"
}

app_powershell() {
  get powershell
  export HYDRA_FILE HYDRA_HASH; HYDRA_FILE=$(run 20 winepath -w "$download" | tr -d '\r'); HYDRA_HASH=$(sha256 "$download")
  # it needs a console, which Wine gives to a program started from a terminal
  limit 200 script -q /dev/null "$WINE" "$dir/pwsh.exe" -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$(run 20 winepath -w "$HERE/tests/apps.ps1" | tr -d '\r')" </dev/null 2>&1 \
    | tr -d '\r' | tee "$WORK/powershell.log"
  grep -q PASSED "$WORK/powershell.log"
}

# .NET 6 still replaces code to change what a call runs, later versions change data. Many games bring .NET 6.
app_dotnet6() {
  get dotnet6; local e
  for e in DOTNET_TieredCompilation=1 DOTNET_TieredCompilation=0; do
    env $e perl -e 'alarm shift; exec @ARGV' 200 script -q /dev/null "$WINE" "$dir/pwsh.exe" -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$(win "$HERE/tests/tiers.ps1")" 20 </dev/null 2>&1 \
      | tr -d '\r' | tail -4 | tee "$WORK/dotnet6.log"
    grep -q 'result: PASSED' "$WORK/dotnet6.log" || { echo "FAIL with $e"; return 1; }
  done
}

app_godot() {
  get godot
  cp -R "$HERE/tests/godot" "$WORK/project"
  run 120 "$dir"/Godot_*_win64.exe --path "$(run 20 winepath -w "$WORK/project" | tr -d '\r')" 2>&1 | tr -d '\r' | tee "$WORK/godot.log"
  grep -q 'result: PASSED' "$WORK/godot.log"
}

win() { run 20 winepath -w "$1" | tr -d '\r'; }
# passes <seconds> <program...>: prints what it says, which must have "result: PASSED"
passes() { run "$@" 2>&1 </dev/null | tr -d '\r' | tee "$WORK/passes" | cut -c1-300 | tail -40; grep -q 'result: PASSED' "$WORK/passes"; }

app_node() { get "${1:-node}"; cp "$HERE/tests/programs/node.js" "$WORK/"; passes 200 "$dir"/node-*/node.exe "$(win "$WORK/node.js")"; }
app_node32() { app_node node32; }

# A WiX bundle of several MSI packages, for one user, without questions
app_python() {
  local to=$WINEPREFIX/drive_c/${1:-python}; get "${1:-python}"
  run 400 "$download" /quiet InstallAllUsers=0 "TargetDir=C:\\${1:-python}" Include_launcher=0 Include_test=0 Shortcuts=0 || echo "installer: exit code $?"
  [ -f "$to/python.exe" ] || { echo "not installed"; return 1; }
  cp "$HERE/tests/programs/python.py" "$WORK/"; passes 200 "$to/python.exe" "$(win "$WORK/python.py")" || return 1
  run 60 "$to/python.exe" -m pip --version; run 300 "$download" /uninstall /quiet; [ ! -e "$to/python.exe" ] && echo "removed" || { echo "not removed"; return 1; }
}
app_python32() { app_python python32; }

# Inno Setup; its shell has a fork() of its own that copies the memory of a process
app_git() {
  local g=$WINEPREFIX/drive_c/git; get git
  run 400 "$download" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOICONS '/DIR=C:\git' '/COMPONENTS=' || echo "installer: exit code $?"
  [ -f "$g/bin/bash.exe" ] || { echo "not installed"; return 1; }
  cat > "$WORK/git.sh" <<'E2'
set -e
export HOME=$PWD GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@localhost GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@localhost
git --version; uname -a
for i in $(seq 60); do echo $i; done | sort -n | tail -1 | grep -qx 60; echo "ok: pipes and forks"
rm -rf repo; git init -q repo; cd repo; for i in $(seq 200); do echo "line $i" > "file $i"; done; git add .; git commit -qm first
git checkout -qb other; echo x >> "file 1"; git commit -qam second; git checkout -q -; git merge -q other; git gc -q; git fsck; cd ..; rm -rf copy; git clone -q repo copy; [ "$(git -C copy log --oneline | wc -l)" = 2 ]; echo "ok: commits, merge, clone"
perl -e 'print "ok: perl $]\n"'; echo "result: PASSED"
E2
  (cd "$WORK" && passes 300 "$g/bin/bash.exe" git.sh)
}

# javac runs in the virtual machine too; the 32-bit one runs what it made
app_java() {
  get java; mkdir -p "$APPS/java"; cp "$HERE/tests/programs/Test.java" "$APPS/java/"
  (cd "$APPS/java" && run 100 "$dir"/jdk-*/bin/javac.exe --release 17 Test.java && passes 200 "$dir"/jdk-*/bin/java.exe Test)
}
app_java32() { [ -f "$APPS/java/Test.class" ] || app_java || return 1; get java32; (cd "$APPS/java" && passes 200 "$dir"/jdk-*/bin/java.exe -Xmx512m Test); }

app_chromium() {
  get "${1:-chromium}"
  echo '<body><p id=p>no</p><script>let s=0;for(let i=0;i<3e7;i++)s+=i;const g=document.createElement("canvas").getContext("webgl");document.getElementById("p").textContent="result: "+(s===449999985000000?"PASSED":s)+", WebGL "+(g?g.getParameter(g.VERSION):"no")+", "+navigator.userAgent</script>' > "$WORK/page.html"
  passes 120 "$dir"/chrome-*/chrome-headless-shell.exe --dump-dom "--screenshot=$(win "$WORK")\\page.png" "$(win "$WORK/page.html")"
}
app_chromium32() { app_chromium chromium32; }
app_electron() { get electron; cp -R "$HERE/tests/programs/electron" "$WORK/electron"; passes 150 "$dir/electron.exe" "$(win "$WORK/electron")"; }
app_love() { get "${1:-love}"; cp -R "$HERE/tests/programs/love" "$WORK/love"; passes 120 "$dir"/love-*/lovec.exe "$(win "$WORK/love")"; }
app_love32() { app_love love32; }

app_hugo() {
  get hugo; mkdir -p "$WORK/site/content" "$WORK/site/layouts"; echo 'title = "x"' > "$WORK/site/hugo.toml"; echo '{{ .Content }}' | tee "$WORK/site/layouts/single.html" > "$WORK/site/layouts/list.html"
  local i; for i in {1..2000}; do printf -- '---\ntitle: %s\n---\n**text** %s\n' $i $i > "$WORK/site/content/$i.md"; done
  (cd "$WORK/site" && run 100 "$dir/hugo.exe" | tr -d '\r' | grep -E 'Pages|Total') && [ "$(find "$WORK/site/public" -name index.html | xargs grep -l '<strong>text</strong>' | wc -l)" -ge 2000 ]
}
app_ripgrep32() {
  get ripgrep32; local a b; a=$(cd "$SRC/wine/dlls" && run 60 "$dir"/ripgrep-*/rg.exe --no-ignore -c --no-filename -g '*.c' WINE_DEFAULT_DEBUG_CHANNEL . | tr -d '\r' | awk '{ n += $1 } END { print n }')
  b=$(grep -r --include='*.c' WINE_DEFAULT_DEBUG_CHANNEL "$SRC/wine/dlls" | wc -l | tr -d ' '); echo "found $a, macOS $b"; [ "$a" = "$b" ]
}
app_nsis() {
  local to=$WINEPREFIX/drive_c/npp; get nsis; run 120 "$download" /S '/D=C:\npp' || return 1
  [ -f "$to/notepad++.exe" ] && echo "installed" || return 1
  run 60 "$to/uninstall.exe" /S; for _ in {1..40}; do [ -e "$to/notepad++.exe" ] || break; sleep 0.5; done; [ ! -e "$to/notepad++.exe" ] && echo "removed"
}
# A program for .NET Framework, on Wine Mono, which the project offers as an MSI package
app_nuget() {
  "$HERE/fetch.sh" wine-mono; run 200 msiexec /i "$(win "$DL/$(basename "$(source_field wine-mono 4)")")" /qn || return 1
  get nuget; run 100 "$download" help | tr -d '\r' | head -3 | tee "$WORK/nuget"; grep -q 'NuGet Version' "$WORK/nuget" || return 1
  (cd "$WORK" && run 100 "$download" spec test) | tr -d '\r'; run 100 "$download" locals all -list | tr -d '\r'
}

# mscoree is off only here, where it would ask to install Mono. .NET needs it: ntdll
# refuses a DLL of IL code alone when mscoree is not there.
[ -f "$WINEPREFIX/system.reg" ] || WINEDLLOVERRIDES="mscoree=;$WINEDLLOVERRIDES" run 120 wineboot -i
if [ "${HYDRA_WINE_NO_WINDOWS:-}" ]; then
  run 20 reg add 'HKCU\Software\Wine\Drivers' /v Graphics /d null /f >/dev/null 2>&1; "$OUT/bin/wineserver" -k; "$OUT/bin/wineserver" -w; windows=
else windows='notepad++ godot love love32'; fi
for app in "${@:-7zip zstd $windows powershell dotnet6 node node32 python python32 git java java32 chromium chromium32 electron hugo ripgrep32 nsis nuget}"; do for a in $app; do
  printf '\n=== %s\n' "$a"
  if "app_${a%++}"; then echo "=== $a: PASS"; else echo "=== $a: FAIL"; failed+=("$a"); fi
done; done
echo; if ((${#failed[@]})); then echo "failed: ${failed[*]}"; exit 1; fi; echo "all passed"
rm -rf "$WORK" "$APPS/run" # 2 GB; what failed stays
