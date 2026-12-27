#!/bin/bash
# freeze-sample.sh <pid> <seconds> <out dir> [interval ms]
# Takes one-second profiles of a running game, back to back, each in its own file named by the time it began
# (s-<epoch ms>.txt), so that the profile of a freeze can be picked afterwards by the time of the slow frame.
# Uses only sample(1) and vmmap(1): no debugger. vmmap stops the program for about a second, so it runs once, at
# the start; sample stops it at every tick, which took almost half the speed of a test program at 2 ms: never time
# a run that is sampled. About four fifths of the time is covered; the rest falls between two profiles.
# Read the result with sample-profile.py.
pid=$1; secs=${2:-60}; out=$3; tick=${4:-2}
[ -n "$out" ] && kill -0 "$pid" 2>/dev/null || { echo "usage: $0 <pid> <seconds> <out dir> [interval ms]"; exit 2; }
mkdir -p "$out" && vmmap "$pid" > "$out/vmmap.txt" 2>/dev/null
end=$(( $(date +%s) + secs ))
while [ "$(date +%s)" -lt "$end" ] && kill -0 "$pid" 2>/dev/null; do
  t=$(perl -MTime::HiRes=time -e 'printf "%d", time * 1000')
  sample "$pid" 1 "$tick" -file "$out/s-$t.txt" > /dev/null 2>&1 || break
done
ls "$out" | grep -c '^s-' | sed 's/$/ profiles/'
