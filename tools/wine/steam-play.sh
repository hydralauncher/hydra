#!/bin/bash
# Has Steam itself start a game that lies in a folder of ours, as if it were installed in Steam's library.
#
#   steam-play.sh start <prefix> <folder of the game> [arguments]   returns when the game has ended, then ends Steam
#   steam-play.sh stop <prefix>                                     closes the game first, then Steam; see "kill"
#   steam-play.sh saves <app id>                                    what Steam's log says about this game's cloud
#   steam-play.sh tidy                                              after a crash: takes the game out of Steam's library
#
# Games in Valve's wrapper want this: started on their own, they end with "Application load error".
# The folder holds steamapps/appmanifest_<app id>.acf, which steamcmd writes. While the game runs, Steam's library has a
# link to the folder and a copy of that file, nothing else in Steam changes. Steam owns the game then: it can update the
# files in the folder, install what the game asks for, and bring its saves from and to the cloud. Whether it does the
# last is up to its user: Steam > Settings > Cloud, or the properties of the game. So `start` refuses if it finds files
# that could be saves, or if the prefix uses the Documents of the Mac.
#
#   HYDRA_STEAM_SAVES=sync  the user agrees that Steam syncs what is there
#   HYDRA_STEAM_END=kill    end the game and Steam in the same moment, without asking them, so that Steam can't upload
#                           saves when it sees the game end. If the game quits by itself Steam sees it before us and can
#                           begin: only turning off its cloud for the game is sure to prevent that
#   HYDRA_STEAM_WAIT=600    seconds that Steam gets until the game runs. Time in which Steam asks its user something, such
#                           as to accept a licence, or updates or prepares the game does not count
#   HYDRA_STEAM_PREPARE=1800  seconds that Steam gets for preparing: redistributables, the cloud
#   HYDRA_STEAM_LICENCE=300   seconds to wait for an answer to a licence whose window we can't find
# While `start` waits it prints a line for every change: "Steam waits for its user: <what>", "Steam updates the game",
# "Steam prepares the game", "Steam goes on" unless the game runs at once, and then "The game runs".
# After its user accepted a licence Steam can forget the start. When the window of the licence is gone and Steam says
# nothing, `start` asks Steam for the game once more. If that doesn't help either, or if it can't tell, it prints
# "Accept the licence terms in Steam, then press Play again", ends Steam and returns 3. It never answers for the user.
# The renderers of the game come from WINEDLLPATH_PREPEND, Steam itself keeps Wine's own; see with-renderer.sh.
. "$(dirname "$0")/lib.sh"
STEAM="${HYDRA_STEAM:-$BUILD/steam-client}"
CLIENT="$STEAM/prefix/drive_c/Program Files (x86)/Steam"
LIBRARY=$CLIENT/steamapps
export WINEDEBUG="${WINEDEBUG:--all}"

usage() { awk 'NR > 1 { if (!/^#/) exit; sub(/^# ?/, ""); print }' "$0"; exit 2; }
# Without our locks: a wineserver that one of these starts would keep them
quiet() { WINEDEBUG=-all "$OUT/bin/wine" "$@" </dev/null >/dev/null 2>&1 8>&- 9>&-; }
running() { "$OUT/bin/wineserver" -k0 2>/dev/null; }
field() { tr -d '\r' < "$1" | awk -F'"' -v k="$2" '$2 == k { print $4; exit }'; }
# Three locks tell a session that lives from one that crashed: "lock" for Steam, "playing.lock" for `start`,
# "ending.lock" for `stop`. The system lets go of them when their program ends, however it ends.
held() { local rc=0; lockf -k -s -t 0 "$1" true || rc=$?; [ $rc = 75 ]; }

# Steam runs in one prefix at a time, so the folder in its library names the programs of this game. But a program that
# another one started may have no path in its command line, so ask Steam before a game counts as ended.
game() { D="\\steamapps\\common\\$1\\" perl -ne 'BEGIN { open STDIN, "-|", "ps", "-Axww", "-o", "pid=,command=" } print "$1\n" if index(lc $_, lc $ENV{D}) >= 0 && index(lc $_, lc "$ENV{D}_CommonRedist\\") < 0 && /^\s*(\d+)/ && $1 != $$' </dev/null; }
alive() {
  held "$STEAM/lock" || return 1 # ends when nothing runs in the prefix any more
  [ -z "$(game "$dir")" ] || return 0
  local value; value=$(WINEDEBUG=-all "$OUT/bin/wine" reg query 'HKCU\Software\Valve\Steam' /v RunningAppID </dev/null 2>/dev/null 8>&- 9>&- | tr -d '\r' | awk '$1 == "RunningAppID" { print $3 }')
  [ -n "$value" ] && [ "$((value))" = "$id" ]
}
close_game() { # some games fail when Steam goes first
  local force name i
  for force in '' /F; do
    alive || return 0
    while read -r name; do quiet taskkill $force /IM "$name" || true; done < <(find "$folder" -iname '*.exe' -not -path '*/_CommonRedist/*' -exec basename {} \; | sort -fu)
    for ((i = 0; i < 10; i++)); do alive || return 0; sleep 1; done
  done
}
end_steam() {
  local i
  held "$STEAM/lock" || return 0 # without a running Steam, -shutdown could start one
  if [ "${HYDRA_STEAM_END:-}" != kill ]; then
    quiet 'C:\Program Files (x86)\Steam\steam.exe' -shutdown || true
    # Only a Steam that quit by itself has finished its sync
    for ((i = 0; i < 60; i++)); do held "$STEAM/lock" || { "$HERE/steam-cloud.pl" finished "$STEAM" "$WINEPREFIX" || true; return 0; }; sleep 1; done
  fi
  "$OUT/bin/wineserver" -k 2>/dev/null || true; "$OUT/bin/wineserver" -w || true
}

end_session() {
  local i
  if [ "${HYDRA_STEAM_END:-}" = kill ]; then # both at once, whatever is left comes after
    "$OUT/bin/wineserver" -k 2>/dev/null || true; "$OUT/bin/wineserver" -w || true
    for ((i = 0; i < 50; i++)); do held "$STEAM/lock" || return 0; sleep 0.2; done
  fi
  close_game; end_steam
}

# The note says what is in the library. It comes before the link and goes after it, so that a crash at any moment
# leaves either nothing or a note.
read_note() { { read -r prefix; read -r id; read -r dir; read -r folder; } 2>/dev/null < "$1"; }
leave_library() {
  local link=$LIBRARY/common/$dir
  if [ "$(readlink "$link")" = "$folder" ]; then rm "$link"; elif [ -e "$link" ] || [ -L "$link" ]; then echo "$link is not our link, it stays" >&2; fi
  rm -f "$LIBRARY/appmanifest_$id.acf"; sync; rm -f "$STEAM/playing" "$STEAM/ending"
}
# Steam's log, without the lines of earlier sessions
session_log() {
  local log=$CLIENT/logs/console_log.txt size; size=$(stat -f %z "$log" 2>/dev/null) || return 0
  [ "$size" -ge "$log_start" ] || log_start=0 # Steam began a new one
  tail -c "+$((log_start + 1))" "$log" | tr -d '\r'
}
# What Steam did last to start the game
last_step() { session_log | { grep -aF "GameAction [AppID $id," || true; } | tail -1 | sed 's/^.*\] : //'; }
# Has Steam started the game itself? Before that it runs the installers of redistributables, from the game's folder too.
launched() {
  [ "$(session_log | { grep -acE "Game process added *: AppID $id( |\$)|GameAction \[AppID $id,.* LaunchApp changed task to Completed" || true; })" -gt 0 ]
}
# Why the time doesn't count at the moment
excuse() {
  local step flags; step=$(last_step)
  case $step in *'waiting for user response to '*) step=${step##*response to }; echo "Steam waits for its user: ${step%% *}"; return ;; esac
  flags=$(field "$LIBRARY/appmanifest_$id.acf" StateFlags 2>/dev/null) || return 0
  [ -z "$flags" ] || [ "$flags" = 4 ] || { echo "Steam updates the game"; return; }
  case $step in *'changed task to '*) step=${step##*changed task to }; case ${step%% *} in
    UpdatingAppTicket | CheckShaderDepotManifest | DownloadingDepots | ProcessingShaderCache | RunningInstallScript | Synchronizing*) echo "Steam prepares the game" ;;
  esac ;; esac
}

# Steam's own windows: number, 1 if on screen
windows() {
  local pids; pids=" $(perl -ne 'BEGIN { open STDIN, "-|", "ps", "-Axww", "-o", "pid=,command=" } print "$1 " if /^\s*(\d+) (steam\.exe( |$)|"?C:\\Program Files \(x86\)\\Steam\\(?!steamapps\\common))/i' </dev/null)"
  ${HYDRA_STEAM_WINDOWS:-osascript -l JavaScript "$HERE/steam-windows.js"} 2>/dev/null | awk -v pids="$pids" 'index(pids, " " $1 " ") { print $2, $3 }'
}
# Once a second while Steam waits for the answer to a licence. Its windows that are on screen then are the licence, since
# we start Steam without its main window. Only when none of them exists any more has the user answered.
licence_seen='' licence_lines='' licence_gone=0 licence_blind=0 licence_asked=''
licence() {
  local lines list number
  lines=$(session_log | grep -acF "GameAction [AppID $id," || true)
  [ "$lines" = "$licence_lines" ] || { licence_lines=$lines licence_seen='' licence_gone=0 licence_blind=0; } # a new question
  list=$(windows) || true
  licence_seen=$(printf '%s\n' $licence_seen $(awk '$2 == 1 { print $1 }' <<<"$list") | sort -u)
  if [ -z "$licence_seen" ]; then
    licence_blind=$((licence_blind + 1)); [ $licence_blind -lt "${HYDRA_STEAM_LICENCE:-300}" ] || give_up; return 0
  fi
  for number in $licence_seen; do ! grep -q "^$number " <<<"$list" || { licence_gone=0; return 0; }; done
  licence_gone=$((licence_gone + 1)); [ $licence_gone -ge 15 ] || return 0
  [ -z "$licence_asked" ] || give_up
  ! launched && [ "$(excuse)" = "$why" ] && held "$STEAM/lock" || return 0
  licence_asked=1 licence_gone=0; echo "Steam forgot the game after the licence, asking once more"
  "$OUT/bin/wine" steam.exe -silent -applaunch "$id" "$@" </dev/null >/dev/null 2>&1 9>&- &
}
give_up() { echo "Accept the licence terms in Steam, then press Play again"; exit 3; }

# For the one who holds playing.lock, when Steam doesn't run. Starts no program of Windows.
tidy() {
  local note prefix id dir folder
  for note in "$STEAM/playing" "$STEAM/ending"; do
    [ -f "$note" ] || continue
    read_note "$note" || { rm "$note"; continue; } # half a note: there is no link yet
    leave_library; echo "Took $id out of Steam's library: an earlier session did not end properly"
  done
}

# Where Steam Cloud can look for saves: the files of the user, what the game wrote next to itself, and what it gave to
# Steam. It is a guess, only the maker of a game knows its places.
saves() {
  local user documents
  for user in "$WINEPREFIX"/drive_c/users/*; do
    [ -d "$user" ] || continue
    [ "$(basename "$user")" != Default ] || continue
    for documents in "$user/Documents" "$user/Saved Games"; do
      [ ! -L "$documents" ] || [[ $(cd "$documents" 2>/dev/null && pwd -P) == "$WINEPREFIX"/* ]] || echo "$documents (a link to a folder outside of the prefix)"
    done
    find "$user" -type f -not -path '*/AppData/Local/Temp/*' -not -path '*/AppData/*/Microsoft/*' -not -name desktop.ini -not -name hydra-steam-cloud.txt
  done
  find "$folder" -type f -newer "$manifest" -not -path '*/steamapps/*'
  find "$CLIENT/userdata" -type f -path "$CLIENT/userdata/*/$id/remote/*" 2>/dev/null | sed "s|.*/$id/remote/|in Steam's own folder: |" || true
}

command=${1:-}
case "$command:$#" in
  saves:2) [[ $2 =~ ^[0-9]+$ ]] || die "no app id"
    grep -aF "[AppID $2]" "$CLIENT/logs/cloud_log.txt" | sed -E 's/7656[0-9]{13}/<id>/g; s/\[U:[0-9]:[0-9]+\]/<id>/g; s/(user|owner|userdata.) ?[0-9]+/\1 <id>/g' | tail -40
    exit 0 ;;
  tidy:1 | stop:2) ;;
  start:[012]) usage ;;
  start:*) ;;
  *) usage ;;
esac
[ -d "$STEAM" ] || die "no Steam in $STEAM"

if [ "$command" != start ]; then
  [ "$command" = tidy ] || { exec 8>"$STEAM/ending.lock"; lockf -s -t 0 8 || die "Steam is being ended"; }
  if ! held "$STEAM/lock"; then
    exec 9>"$STEAM/playing.lock"; lockf -s -t 0 9 || die "a game is just starting"
    tidy; echo "No game runs"; exit 0
  fi
  [ "$command" = stop ] || die "Steam runs, in $(cat "$STEAM/running")"
  WINEPREFIX=$(cd "$2" && pwd -P) || die "no prefix $2"; export WINEPREFIX
  read_note "$STEAM/playing" || read_note "$STEAM/ending" || die "Steam runs, but not for a game of $0"
  [ "$prefix" = "$WINEPREFIX" ] || die "the game runs in $prefix"
  [ ! -f "$STEAM/playing" ] || mv "$STEAM/playing" "$STEAM/ending" # `start` leaves the rest to us
  end_session
  # `start` may just have asked whether the game lives, which starts Wine again: wait for it, and end that too
  for ((i = 0; i < 50; i++)); do held "$STEAM/playing.lock" || break; sleep 0.2; done
  "$OUT/bin/wineserver" -k 2>/dev/null || true; "$OUT/bin/wineserver" -w || true
  leave_library
  echo "The game and Steam have ended"; exit 0
fi

WINEPREFIX=$(cd "$2" && pwd -P) || die "no prefix $2"; export WINEPREFIX
folder=$(cd "$3" && pwd -P) || die "no folder $3"; shift 3
manifest=$(find "$folder/steamapps" -maxdepth 1 -name 'appmanifest_*.acf' ! -name appmanifest_228980.acf 2>/dev/null) # Steam's redistributables, which steamcmd adds
[ -n "$manifest" ] && [ "$(wc -l <<<"$manifest")" -eq 1 ] || die "$folder/steamapps does not hold one appmanifest"
id=$(field "$manifest" appid); dir=$(field "$manifest" installdir)
[[ $id =~ ^[0-9]+$ ]] || die "no app id in $manifest"
[[ -n $dir && $dir != .* && $dir != */* && $dir != *\\* ]] || die "not a folder name in $manifest: $dir"
[ "$(field "$manifest" StateFlags)" = 4 ] || die "Steam does not see $id as completely installed"
[ -f "$CLIENT/steam.exe" ] || die "no Steam: run steam.sh install and steam.sh login first"
exec 9>"$STEAM/playing.lock"; lockf -s -t 0 9 || die "a game runs already, end it with: $0 stop <its prefix>"
! held "$STEAM/lock" || die "Steam runs already, in $(cat "$STEAM/running")"
tidy
[ ! -e "$LIBRARY/appmanifest_$id.acf" ] || die "Steam's library already has $id"
[ ! -e "$LIBRARY/common/$dir" ] && [ ! -L "$LIBRARY/common/$dir" ] || die "Steam's library already has a folder $dir"
if [ "${HYDRA_STEAM_SAVES:-}" != sync ]; then
  found=$(saves)
  [ -z "$found" ] || { head -5 <<<"$found" >&2; die "$(wc -l <<<"$found" | tr -d ' ') places could hold saves, which Steam may put into its user's cloud. Set them aside, or set HYDRA_STEAM_SAVES=sync if the user agrees"; }
fi

! running || die "programs run in $WINEPREFIX already: end them first"
"$HERE/steam.sh" link "$WINEPREFIX" || die "cannot link Steam"
"$OUT/bin/wineserver" -k 2>/dev/null || true; "$OUT/bin/wineserver" -w || true

finish() {
  local rc=$?; trap - EXIT; trap '' INT TERM HUP; set +e
  if [ -f "$STEAM/playing" ]; then end_session; leave_library; fi # otherwise `stop` does it
  exit $rc
}
trap finish EXIT; trap 'exit 1' INT TERM HUP
printf '%s\n' "$WINEPREFIX" "$id" "$dir" "$folder" > "$STEAM/playing"; sync
mkdir -p "$LIBRARY/common"; ln -s "$folder" "$LIBRARY/common/$dir"; cp "$manifest" "$LIBRARY/appmanifest_$id.acf"

# The game inherits Steam's environment. Only what lies below its folder gets its renderers.
[ -z "${WINEDLLPATH_PREPEND:-}" ] || WINEDLLPATH_PREPEND_APPS="$folder=$WINEDLLPATH_PREPEND${WINEDLLPATH_PREPEND_APPS:+;$WINEDLLPATH_PREPEND_APPS}"
export WINEDLLPATH_PREPEND_APPS="${WINEDLLPATH_PREPEND_APPS:-}"; unset WINEDLLPATH_PREPEND
export WINEDLLOVERRIDES="winemenubuilder.exe=d;mshtml=${WINEDLLOVERRIDES:+;$WINEDLLOVERRIDES}"

cd "$WINEPREFIX/drive_c/Program Files (x86)/Steam" || die "no Steam in the prefix"
log_start=$(stat -f %z "$CLIENT/logs/console_log.txt" 2>/dev/null || echo 0)
# Records of the cloud that aren't about this prefix leave Steam's folder first, or Steam deletes saves in the cloud.
lockf -k -t 0 "$STEAM/lock" bash -c '"$1" arrange "$2" "$WINEPREFIX" "$3" "$4" || { echo "Steam was not started: its records of saves are not in order" >&2; exit 74; }
  echo "$WINEPREFIX" > "$2/running"; out=$0; id=$3; shift 4
  "$out/bin/wine" steam.exe -silent -applaunch "$id" "$@" </dev/null; "$out/bin/wineserver" -w' "$OUT" "$HERE/steam-cloud.pl" "$STEAM" "$id" "$folder" "$@" 9>&- &
steam=$!

why=''
for ((i = 0, prepares = 0, asks = 0; i < ${HYDRA_STEAM_WAIT:-600} && prepares < ${HYDRA_STEAM_PREPARE:-1800};)); do
  ! launched || { started=1; break; }
  kill -0 $steam 2>/dev/null || die "Steam ended before the game started"
  now=$(excuse)
  [ "$now" = "$why" ] || echo "${now:-Steam goes on}"
  why=$now
  case $why in '') i=$((i + 1)) ;; 'Steam prepares the game') prepares=$((prepares + 1)) ;; *': ShowEula') asks=$((asks + 1)); [ $asks -lt 1800 ] || give_up; licence "$@" ;; esac
  sleep 1
done
[ "${started:-}" ] || { step=$(last_step); die "Steam did not start the game. Its last step: ${step:-none in its log}"; }
echo "The game runs"
for ((i = 0; i < 10; i++)); do ! alive || break; sleep 1; done # its process may show up a little later than the line in the log
# A launcher may end before the game it starts.
for ((gone = 0; gone < 5;)); do
  [ -f "$STEAM/playing" ] || exit 0
  if alive; then gone=0; else gone=$((gone + 1)); [ "${HYDRA_STEAM_END:-}" != kill ] || break; fi
  if [ "${HYDRA_STEAM_END:-}" = kill ]; then sleep 0.2; else sleep 1; fi # Steam acts on the end of the game at once
done
[ ! -f "$STEAM/playing" ] || echo "The game has ended"
