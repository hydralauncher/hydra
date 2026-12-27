#!/usr/bin/env bash
# What has to wait until nobody works at the Mac, in one go: the windowed tests of
# every renderer, about three minutes, and then the speed comparison, which shows
# nothing but wants the Mac to itself, about ten. Results go to build/renderers/tests.
#
#   screen.sh [--fullscreen]    full screen too, which run.py only does while the screen is locked
set -euo pipefail
. "$(cd "$(dirname "$0")/.." && pwd)/lib/common.sh"
run="$HERE/tests/run.py"
code=0
"$run" --windows --only present- --json "$BUILD/tests/windows.json" "$@" | tee "$BUILD/tests/windows.log" || code=1
"$run" --speed --rounds 5 --json "$BUILD/tests/speed.json" | tee "$BUILD/tests/speed.log" || code=1
exit $code
