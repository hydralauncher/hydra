"""How much memory a game and the launchers beside it take, under either side.

Windows Steam runs next to most games, and on a Mac with 8 GB what it takes
decides whether the game stutters. This sorts every Windows program by its name
and adds up what macOS charges each process for (the footprint of Activity
Monitor), so Rosetta's and FEX's translated code counts for whom it was made.
What the graphics driver holds for the game counts too. Only one side may run at
a time: names don't tell whose Wine a process belongs to.
"""

import ctypes
import json
import re
import subprocess
import time
from statistics import median

GROUPS = [("steam", r"steam(webhelper|service|errorreporter\d*)?\.exe|gameoverlayui\d*\.exe"),
          ("ubisoft", r"(upc|uplaywebcore|ubisoft\w*|uplay\w*|fc3updatersteam)\.exe"),
          ("wine", r"(wineserver|wineloader|wine\w*|services\.exe|explorer\.exe|svchost\.exe|plugplay\.exe|rpcss\.exe|winedevice\.exe|conhost\.exe|tabtip\.exe|lsass\.exe|start\.exe)")]
FOOTPRINT = 2 + 7  # rusage_info_v0 in 64-bit words: 16 bytes of UUID, then the eighth number

libc = ctypes.CDLL(None, use_errno=True)


def footprint(pid):
    """In bytes, or 0 for a process that has gone."""
    numbers = (ctypes.c_uint64 * 64)()
    return numbers[FOOTPRINT] if libc.proc_pid_rusage(pid, 0, ctypes.byref(numbers)) == 0 else 0


def group(command):
    """Which group a process belongs to: "game" is any other Windows program."""
    name = re.split(r"[/\\]", command.strip())[-1].lower()
    for title, names in GROUPS:
        if re.fullmatch(names, name):
            return title
    return "game" if name.endswith(".exe") else None


def sample(listing=None, measure=footprint):
    listing = listing if listing is not None else subprocess.run(["/bin/ps", "-Ao", "pid=,comm="], capture_output=True, text=True).stdout
    total = {}
    for line in listing.splitlines():
        pid, _, command = line.strip().partition(" ")
        found = group(command)
        if found:
            total[found] = total.get(found, 0) + measure(int(pid)) / (1 << 20)
    return total


def watch(path, every):
    """Writes a line for each sample, until it is stopped."""
    with open(path, "a") as file:
        while True:
            file.write(json.dumps({"t": round(time.time(), 1), "mib": {name: round(value, 1) for name, value in sample().items()}}) + "\n")
            file.flush()
            time.sleep(every)


def summary(path):
    """The median and the highest of each group, while a game was running."""
    with open(path) as file:
        samples = [json.loads(line)["mib"] for line in file if line.endswith("}\n")]
    samples = [one for one in samples if one.get("game")]
    if not samples:
        return "no game was seen, so there is no memory to report"
    lines = ["| memory in MiB | median | highest |", "|---|---|---|"]
    for name in ("game", "steam", "ubisoft", "wine"):
        values = [one.get(name, 0) for one in samples]
        lines.append(f"| {name} | {median(values):.0f} | {max(values):.0f} |")
    totals = [sum(one.values()) for one in samples]
    return "\n".join([*lines, f"| together | {median(totals):.0f} | {max(totals):.0f} |"])
