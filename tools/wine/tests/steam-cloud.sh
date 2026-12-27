#!/bin/bash
# The rule about Steam's records of saves, on folders of our own: steam-cloud.sh <empty folder>
tool="$(cd "$(dirname "$0")/.." && pwd)/steam-cloud.pl"; dir=$1; steam=$dir/steam; bad=0
data="$steam/prefix/drive_c/Program Files (x86)/Steam/userdata/7"; mkdir -p "$data" "$dir/game"
prefix() { mkdir -p "$dir/$1/drive_c/users/$(id -un)/AppData/Roaming/saves"; }
save() { echo "$dir/$1/drive_c/users/$(id -un)/AppData/Roaming/saves/$2"; }
record() { # <app> <root> <name>...
  local app=$1 root=$2; shift 2; mkdir -p "$data/$app"
  { printf '"%s"\n{\n\t"ChangeNumber"\t\t"3"\n' "$app"; printf '\t"%s"\n\t{\n\t\t"root"\t\t"'"$root"'"\n\t\t"size"\t\t"5"\n\t\t"persiststate"\t\t"0"\n\t}\n' "$@"; echo '}'; } > "$data/$app/remotecache.vdf"
}
start() { "$tool" arrange "$steam" "$dir/$1" ${2:+"$2" "$dir/game"} 2>"$dir/said" || { echo "FAIL: $* ended with $?: $(cat "$dir/said")"; bad=1; return; }; echo "$dir/$1" > "$steam/running"; }
quit() { "$tool" finished "$steam" "$dir/$1"; }
is() { # <what> <command...>
  local what=$1; shift; "$@" && echo "ok: $what" || { echo "FAIL: $what"; find "$steam" -type f | sed "s|$steam/||"; bad=1; }
}
there() { [ -f "$data/$1/remotecache.vdf" ]; }; gone() { ! there "$1"; }
aside() { [ "$(find "$steam/cloud/aside" -name remotecache.vdf 2>/dev/null | wc -l)" -eq "$1" ]; }

prefix a; prefix b
record 5 4 saves/1 saves/2; touch "$(save a 1)" "$(save a 2)"
start a 5; is "a record that nobody knows goes aside" gone 5; is "and is not deleted" aside 1
record 5 4 saves/1 saves/2; quit a
start b 5; is "another prefix doesn't get the record" gone 5; is "it is kept, not aside" aside 1
quit b; start a 5; is "its own prefix gets it back" there 5
quit a; rm "$(save a 2)"; start a 5; is "a save deleted in the game is handed over after a clean end" there 5
start a 5; is "but not after a run that was cut off" gone 5; is "and goes aside" aside 2
record 5 4 saves/1; quit a; rm "$(save a 1)"; start a 5; is "no file there at all goes aside, even after a clean end" gone 5
aside 3 || { echo "FAIL: not three aside"; bad=1; }
touch "$(save a 1)"; record 5 4 '%WinAppDataRoaming%saves\\1'; quit a; start a 5; is "a name with a folder in front" there 5
# a copy of the prefix is another prefix
quit a; cp -R "$dir/a" "$dir/copy"; start copy 5; is "a copy of a prefix doesn't get the record" gone 5
start a 5; is "and the first one does" there 5
quit a; start a; is "Steam without a game doesn't see it" gone 5; start a 5; is "and the game then does" there 5
# a start without a game that is cut off counts for the records it left, once
quit a; touch "$(save a 2)"; start a; record 5 4 saves/1 saves/2; quit a; rm "$(save a 2)"; start a 5; is "a clean end without a game hands over a deleted save" there 5
quit a; touch "$(save a 2)"; start a; record 5 4 saves/1 saves/2; rm "$(save a 2)"; start a 5; is "a cut off one doesn't" gone 5
record 5 4 saves/1 saves/2; quit a; start a 5; is "and it doesn't count for ever" there 5
record 5 4 saves/1; quit a; start a 5
# files beside the record are there for everybody
mkdir -p "$data/6/remote"; echo save > "$data/6/remote/x"; record 6 0 x
quit a; start b 6; is "a record of files beside it stays" there 6
rm "$data/6/remote/x"; quit b; start a 5; is "unless they are missing" gone 6
record 5 4 saves/1; echo '"5" { "half' > "$data/5/remotecache.vdf"; start a 5; is "one that can't be read goes" gone 5
# something else started Steam in between
record 5 4 saves/1; echo "$dir/elsewhere" > "$steam/running"; n=$(find "$steam/cloud/aside" -name remotecache.vdf | wc -l); start a 5; is "after another starter nobody knows whose it is" aside $((n + 1))
record 5 4 saves/1; chmod a-w "$data/5"; ! "$tool" arrange "$steam" "$dir/b" 5 "$dir/game" 2>/dev/null && echo "ok: a move that fails is an error" || { echo "FAIL: a failed move went unnoticed"; bad=1; }
chmod u+w "$data/5"
exit $bad
