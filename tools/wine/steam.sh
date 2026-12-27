#!/bin/bash
# Valve's own Windows Steam client for games that need one: installed and signed in once, used by many prefixes.
#
#   steam.sh install             install Steam from Valve and let it update itself (no window)
#   steam.sh login               open Steam so that its user can sign in; quit Steam when done
#   steam.sh link <prefix>       make that Steam and its login available in a game's prefix
#   steam.sh start <prefix>      start Steam in the prefix, wait until it is signed in
#   steam.sh stop [<prefix>]     quit it, or the one that login opened
#
# Programs find Steam through objects of their own Wine session, so the client must run in the game's prefix.
# Its files are links to one shared copy. Only one prefix can run it at a time. See "Steam" in README.md.
. "$(dirname "$0")/lib.sh"
STEAM="${HYDRA_STEAM:-$BUILD/steam-client}"
HOME_PREFIX=$STEAM/prefix
URL=https://cdn.fastly.steamstatic.com/client/installer/SteamSetup.exe
SHA256=7d3654531c32d941b8cae81c4137fc542172bfa9635f169cb392f245a0a12bcb
SERVICE='Steam Client Service'
KEYS=('HKLM\Software\Wow6432Node\Valve' 'HKCU\Software\Valve' 'HKLM\System\CurrentControlSet\Services\'"$SERVICE")
GUID='HKLM\Software\Microsoft\Cryptography'
X86='drive_c/Program Files (x86)'
export WINEDEBUG="${WINEDEBUG:--all}" WINEDLLOVERRIDES="winemenubuilder.exe=d;mshtml=${WINEDLLOVERRIDES:+;$WINEDLLOVERRIDES}"

wine() { "$OUT/bin/wine" "$@" </dev/null; }
quiet() { wine "$@" >/dev/null 2>&1; }
end_session() { "$OUT/bin/wineserver" -k 2>/dev/null; "$OUT/bin/wineserver" -w; }
appdata() { echo "$WINEPREFIX/drive_c/users/$(id -un)/AppData/Local"; }
value() { wine reg query "$1" /v "$2" 2>/dev/null | tr -d '\r' | awk -v n="$2" '$1 == n { print $3 }'; }
running() { "$OUT/bin/wineserver" -k0 2>/dev/null; }
signed_in() { local id; id=$(value 'HKCU\Software\Valve\Steam\ActiveProcess' ActiveUser); [ -n "$id" ] && [ "$id" != 0x0 ]; }
held() { local rc=0; lockf -k -s -t 0 "$STEAM/lock" true || rc=$?; [ $rc = 75 ]; } # by a running Steam
# A Steam that was killed still looks signed in. Only these two values change, the others are Steam's own.
signed_out() {
  lockf -k -s -t 0 "$STEAM/lock" bash -c 'for name in pid ActiveUser; do
    "$0/bin/wine" reg add "HKCU\Software\Valve\Steam\ActiveProcess" /v $name /t REG_DWORD /d 0 /f </dev/null >/dev/null 2>&1 || exit 1; done' "$OUT"
}
in_use() { # <prefix>
  local stop="$0 stop"; [ "$1" = "$HOME_PREFIX" ] || stop="$stop \"$1\""
  die "Steam is already running, in $1. Only one can run at a time. Quit it with its menu (Steam > Exit) or with: $stop"
}
# Runs Steam until it and everything else in the prefix ended. The lock keeps a second prefix from using the files.
# Records of the cloud that aren't about this prefix leave Steam's folder first, or Steam deletes saves in the cloud.
run_steam() {
  cd "$WINEPREFIX/$X86/Steam" || die "no Steam in $WINEPREFIX"
  lockf -k -s -t 0 "$STEAM/lock" bash -c '"$1" arrange "$2" "$WINEPREFIX" || exit 74
    echo "$WINEPREFIX" > "$2/running"; out=$0; shift 2
    "$out/bin/wine" steam.exe "$@" </dev/null >/dev/null 2>&1; "$out/bin/wineserver" -w' "$OUT" "$HERE/steam-cloud.pl" "$STEAM" "$@" || rc=$?
  [ "${rc:-0}" != 75 ] || in_use "$(cat "$STEAM/running")"
  [ "${rc:-0}" != 74 ] || die "Steam was not started: its records of saves are not in order, see above"
}
save_registry() {
  local i
  for i in "${!KEYS[@]}"; do quiet reg export "${KEYS[i]}" "Z:$STEAM/reg$i.reg" /y || die "cannot save ${KEYS[i]}"; done
  value "$GUID" MachineGuid > "$STEAM/machine-guid"
}
link_dir() { # <shared> <in the prefix>
  [ "$(readlink "$2")" != "$1" ] || return 0
  [ ! -e "$2" ] && [ ! -L "$2" ] || die "$2 exists already, the prefix has its own Steam"
  mkdir -p "$(dirname "$2")"; ln -s "$1" "$2"
}
link_prefix() {
  local i
  [ -s "$STEAM/reg0.reg" ] || die "run steam.sh install first"
  [ "$WINEPREFIX" != "$HOME_PREFIX" ] || return 0
  # Without -i: a second service manager would start.
  [ -d "$WINEPREFIX/drive_c" ] || quiet wineboot || die "cannot create $WINEPREFIX"
  link_dir "$HOME_PREFIX/$X86/Steam" "$WINEPREFIX/$X86/Steam"
  link_dir "$HOME_PREFIX/$X86/Common Files/Steam" "$WINEPREFIX/$X86/Common Files/Steam"
  link_dir "$(WINEPREFIX=$HOME_PREFIX appdata)/Steam" "$(appdata)/Steam"
  # Wine reads its list of services when a session starts, so only the service manager can add one to a running
  # session. Valve's service is a 32-bit program, which it takes from who registers it.
  quiet sc query "$SERVICE" || quiet 'C:\windows\syswow64\sc.exe' create "$SERVICE" type= own start= demand displayname= "$SERVICE" \
    binpath= '"C:\Program Files (x86)\Common Files\Steam\steamservice.exe" /RunAsService' || die "cannot register Steam's service"
  for i in "${!KEYS[@]}"; do quiet reg import "Z:$STEAM/reg$i.reg" || die "cannot import ${KEYS[i]}"; done
  # Steam ties a saved login to the computer, and all these prefixes are one.
  quiet reg add "$GUID" /v MachineGuid /d "$(cat "$STEAM/machine-guid")" /f
}

command=${1:-}; [ $# -lt 2 ] || { mkdir -p "$2" && WINEPREFIX=$(cd "$2" && pwd -P); export WINEPREFIX; }
case "$command:$#" in
  install:1|login:1|stop:1) export WINEPREFIX=$HOME_PREFIX ;;
  link:2|start:2|stop:2) ;;
  *) sed -n '2,13s/^# \{0,1\}//p' "$0"; exit 2 ;;
esac
grep -q '^signing=profile' "$OUT/BUILDINFO" || die "Steam's installer and service are 32-bit programs and need a signed runtime"

case $command in
  install)
    # Whoever can read this folder can use the login: Wine's protection of saved secrets is no protection.
    mkdir -p "$STEAM"; chmod 700 "$STEAM"
    [ ! -e "$HOME_PREFIX/$X86/Steam/steam.exe" ] || die "already installed in $STEAM"
    curl -fsSL -o "$STEAM/SteamSetup.exe" "$URL"
    [ "$(sha256 "$STEAM/SteamSetup.exe")" = $SHA256 ] || die "SteamSetup.exe changed: check that Valve signed it, then update SHA256"
    quiet wineboot -i || die "cannot create the prefix"
    # Wine links these to the Mac's folders; Steam would put its icon on the user's desktop.
    find "$WINEPREFIX/drive_c/users" -maxdepth 2 -type l | while read -r link; do rm "$link"; mkdir "$link"; done
    quiet reg add 'HKCU\Software\Wine\Drivers' /v Graphics /d null /f
    end_session # the driver is chosen when a session starts
    say "installing"; quiet "Z:$STEAM/SteamSetup.exe" /S; end_session
    say "updating (about 260 MB)"
    log="$WINEPREFIX/$X86/Steam/logs/console_log.txt"
    run_steam & steam=$!
    for ((i = 0; i < 600; i++)); do ! grep -qs 'login window painted' "$log" && kill -0 $steam 2>/dev/null || break; sleep 1; done
    grep -qs 'login window painted' "$log" || { end_session; die "Steam did not get to its login window, see $(dirname "$log")"; }
    quiet reg delete 'HKCU\Software\Wine\Drivers' /v Graphics /f
    save_registry; end_session; wait
    echo "Steam is installed in $STEAM. Sign in with: $0 login" ;;
  login)
    [ -s "$STEAM/reg0.reg" ] || die "run steam.sh install first"
    # The rest of an earlier session, too: its window may be hidden, or gone.
    ! running || in_use "$HOME_PREFIX"
    lockf -k -t 0 "$STEAM/lock" true 2>/dev/null || in_use "$(cat "$STEAM/running")"
    echo "Sign in, tick \"Remember me\", then quit Steam with its menu: Steam > Exit."
    run_steam
    save_registry; end_session
    [ -n "$(value 'HKCU\Software\Valve\Steam' AutoLoginUser)" ] && echo "The login is saved." || echo "No saved login."
    end_session ;;
  link) link_prefix ;;
  start)
    link_prefix
    if held; then
      [ "$(cat "$STEAM/running")" = "$WINEPREFIX" ] || in_use "$(cat "$STEAM/running")"
      ! signed_in || exit 0
    else
      signed_out || die "Steam was not started: cannot reset what an earlier one left in the registry"
    fi
    (run_steam -silent) & steam=$!
    for ((i = 0; i < ${HYDRA_STEAM_WAIT:-90}; i++)); do
      kill -0 $steam 2>/dev/null || die "Steam did not start"
      ! signed_in || { echo "Steam is ready in $WINEPREFIX"; exit 0; }
      sleep 1
    done
    die "Steam is running but nobody is signed in: run $0 stop \"$WINEPREFIX\", then $0 login" ;;
  stop)
    running || { echo "Steam is not running in $WINEPREFIX"; exit 0; }
    # Without a running Steam -shutdown could start one, and the mark of an earlier session has to stay
    if held; then
      quiet 'C:\Program Files (x86)\Steam\steam.exe' -shutdown
      for ((i = 0; i < 20; i++)); do [ -n "$(value 'HKCU\Software\Valve\Steam\ActiveProcess' pid | grep -v '^0x0$')" ] || break; sleep 1; done
      # Only a Steam that let go of its files by itself has finished its sync. Otherwise the mark stays, the safe side
      lockf -k -s -t 20 "$STEAM/lock" "$HERE/steam-cloud.pl" finished "$STEAM" "$WINEPREFIX" || true
    fi
    [ "$WINEPREFIX" = "$HOME_PREFIX" ] || exit 0
    # Nothing but Steam runs here.
    end_session; echo "Steam has ended" ;;
esac
