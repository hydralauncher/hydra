"""Is the Mac quiet enough to measure on, and may a run be called final?"""

import os
import re
import subprocess
import time

from . import LabError

QUIET_CORES = 1.0  # what the rest of the system may use in a run that counts
FINAL_ROUNDS = 15
BUSY_SHARE = 0.05  # medians bear a few runs beside a passing backup, not more


def busy_cores(seconds=5):
    said = subprocess.run(["/usr/bin/top", "-l", "2", "-n", "0", "-s", str(seconds)], capture_output=True, text=True).stdout
    idle = re.findall(r"([\d.]+)% idle", said)
    if len(idle) < 2:
        raise LabError("top didn't say how busy the Mac is")
    return (100 - float(idle[-1])) / 100 * os.cpu_count()  # the first is since the Mac started


def in_the_way(state, on_mains, busy):
    """What keeps numbers taken now from being final."""
    found = []
    if busy > QUIET_CORES:
        found.append(f"other programs use {busy:.1f} cores")
    if state["locked"]:
        found.append("the screen is locked")
    if not state["display_awake"]:
        found.append("the display is asleep")
    if state["thermal"] != "nominal":
        found.append("the Mac is hot")
    if state["low_power"]:
        found.append("low power mode is on")
    if not on_mains:
        found.append("it runs on its battery")
    return found


def wait(agent, host, say=print, quiet_for=60):
    """Returns once nothing has been in the way for a minute."""
    since, told = None, None
    while True:
        problems = in_the_way(agent.machine(), host()["on_mains"], busy_cores())
        if problems:
            since = None
            if [word.split()[0] for word in problems] != told:
                told = [word.split()[0] for word in problems]
                say(f"{time.strftime('%H:%M')} Waiting: {', '.join(problems)}")
        elif since is None:
            since = time.monotonic()
        elif time.monotonic() - since >= quiet_for:
            say(f"{time.strftime('%H:%M')} The Mac is quiet. Starting.")
            return


def not_final(result):
    """Why these results aren't final. Only an empty list lets the report say so."""
    runs = [run for run in result["runs"] if not run["warm_up"]]
    reasons = []
    if not result.get("complete", True):
        reasons.append("the run didn't finish" + (f" ({result['stopped_by']})" if result.get("stopped_by") else ""))
    if result["scale"] != "full" or result["rounds"] < FINAL_ROUNDS:
        reasons.append(f"it had {result['rounds']} rounds of the {result['scale']} size, not {FINAL_ROUNDS} of the full one")
    if result["lab"]["changed"]:
        reasons.append("the lab had changes that weren't committed")
    if result.get("dialogs"):
        reasons.append("a system dialog was open")
    if result["skipped"]:
        reasons.append(f"{len(result['skipped'])} programs weren't measured")
    if any(not session["ok"] for session in result["sessions"]):
        reasons.append("a runner's services didn't start at least once")
    counts = {}
    for run in runs:
        for doubt in run["doubts"]:
            counts[doubt] = counts.get(doubt, 0) + 1
    for doubt, count in sorted(counts.items()):
        if doubt != "busy" or count > BUSY_SHARE * len(runs):
            reasons.append(f"{count} of {len(runs)} runs: {doubt}")
    unseen = [run for run in runs if "average_ms" in run.get("frames", {}) and not run.get("renderer")]
    if unseen:
        reasons.append(f"nobody knows which renderer drew {len(unseen)} runs")
    if not runs:
        reasons.append("nothing was measured")
    return reasons
