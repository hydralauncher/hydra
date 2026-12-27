"""Games that a person plays, measured the same way on both sides.

The games in games/run play themselves. Most games can't: they need a sign-in, a
menu and a walk. For those, Metal's HUD writes down every frame that was shown,
under CrossOver and under our runtime alike, and nothing is loaded into the
game. So it is also the only way allowed for a game that has an anti-cheat in a
part that isn't played.

  the route     the same save, the same walk, at least 150 s, then quit. The last
                120 s before the final 15 s are measured: that leaves out menus,
                loading and the way out
  twice         the first run starts with empty shader caches, the second with
                what the first left. Each is shown on its own, never averaged
  three times   the second kind, for a claim about speed: one run is an
                impression, because nobody walks the same way twice
  taking turns  A B B A, so that a warmer Mac doesn't favour the same side
  the best      of CrossOver's own renderers, when its automatic choice is slow

What it reports: average fps; "1% low", the rate over the slowest hundredth of
the frames; freezes, which are frames of 100 ms or more, with their number and
total length; stutters, as for the other games; the start, from the game's
process to its first frame.

Metal's HUD sees nothing of a game that CrossOver draws with wined3d, through
OpenGL. Then Wine's own counter is read, CX_DEBUGMSG=-all,+timestamp,trace+fps: a
rate about every 1.5 s, so an average and the slowest such stretch, but neither
1% low nor freezes. The slowest 1.5 s is worked out for the HUD's logs as well, so
that those two figures can be compared.

`lab memory` runs beside it, because the Steam client takes memory from the game.

What it can't say:

- Errors in the picture or the sound: missing, crackling or late. A person looks
  and listens on both sides, writes down what and where, and answers a question.
- More than the display's refresh rate. A game at that limit gives a draw, even
  if one side has much more in reserve. Turn the game's own limit off.
- Input delay, and frames that were shown late but evenly.
- Whether two walks were the same. A difference under 10% is no win.
- How much of the start was a launcher or a server.
"""

import re
from collections import Counter
from datetime import datetime
from pathlib import Path

from . import LabError
from .frames import describe

LINE = re.compile(r"(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d\.\d+) [^\[]*\[(\d+)[^\]]*\].*?metal-HUD: (\d+),[\d.]+,[\d.]+,([\d.,]+)")
COUNTER = re.compile(r"^(?:(\d+\.\d+):)?[0-9a-f]+:trace:fps:wined3d_cs_exec_present (\S+) @ approx ([\d.]+)fps", re.M)
STRETCH_S = 1.5
FREEZE_MS = 100
MEASURED_S, LEFT_OUT_S, SLICE_S = 120, 15, 20


def read(path):
    """[(when it was shown, ms since the frame before)] of the process that drew
    the most: a launcher may draw through Metal as well."""
    lines, seen = [], set()
    for moment, process, number, values in LINE.findall(Path(path).read_text(errors="replace")):
        if (process, number) in seen:  # some builds write each line twice
            continue
        seen.add((process, number))
        times = [float(value) for value in values.strip(",").split(",")[0::2]]
        lines.append((process, datetime.strptime(moment, "%Y-%m-%d %H:%M:%S.%f").timestamp(), [time for time in times if time > 0]))
    if not lines:
        raise LabError(f"{path} has no frame times from Metal's HUD, so nobody knows how it ran")
    drew = Counter()
    for process, _, times in lines:
        drew[process] += len(times)
    busiest, shown = drew.most_common(1)[0][0], []
    for process, end, times in lines:
        if process == busiest:
            left = sum(times) / 1000
            for time in times:
                left -= time / 1000
                shown.append((end - left, time))
    return shown


def count(path):
    """[(when it ended, how long it was, fps)] of the stretches that wined3d
    counted for the swapchain that drew most; None without any."""
    chains = {}
    for moment, chain, rate in COUNTER.findall(Path(path).read_text(errors="replace")):
        if not moment:
            raise LabError(f"{path} has Wine's frame counter without times: add +timestamp to CX_DEBUGMSG")
        chains.setdefault(chain, []).append((float(moment), float(rate)))
    if not chains:
        return None
    lines = max(chains.values(), key=len)
    # The first line counts from the start of the machine.
    return [(now, now - before, rate) for (before, _), (now, rate) in zip(lines, lines[1:])]


def counted(path, stretches, measured, left_out):
    result = {"log": str(path), "seconds": sum(length for _, length, _ in stretches), "start_s": None, "problem": None, "slices": []}
    end = (stretches[-1][0] if stretches else 0) - left_out
    part = [one for one in stretches if end - measured <= one[0] - one[1] and one[0] <= end]
    if result["seconds"] < measured + left_out or not part:
        result["problem"] = f"it drew for {result['seconds']:.0f} s, and a measurement needs {measured + left_out:.0f}"
    else:
        result["counted"] = {"average_fps": sum(length * rate for _, length, rate in part) / sum(length for _, length, _ in part),
                             "slowest_stretch_fps": min(rate for _, _, rate in part), "longest_stretch_s": max(length for _, length, _ in part)}
    return result


def slowest_stretch(shown):
    """What wined3d's counter would have called the slowest."""
    slowest, since, frames = None, shown[0][0], 0
    for when, _ in shown[1:]:
        frames += 1
        if when - since > STRETCH_S:
            rate = frames / (when - since)
            slowest, since, frames = min(rate, slowest or rate), when, 0
    return slowest


def judge(times):
    frozen = [time for time in times if time >= FREEZE_MS]
    return {**describe(times), "freezes": len(frozen), "frozen_ms": sum(frozen)}


def summary(path, measured=MEASURED_S, left_out=LEFT_OUT_S, started=None):
    if not LINE.search(Path(path).read_text(errors="replace")):
        stretches = count(path)
        if stretches is not None:
            return counted(path, stretches, measured, left_out)
    shown = read(path)
    first, last = shown[0][0], shown[-1][0]
    begin, end = last - left_out - measured, last - left_out
    result = {"log": str(path), "seconds": last - first, "start_s": first - started if started else None, "problem": None, "slices": []}
    if begin < first:
        result["problem"] = f"it drew for {last - first:.0f} s, and a measurement needs {measured + left_out}"
    for index in range(int((last - first) // SLICE_S) + 1):
        part = [time for when, time in shown if index <= (when - first) / SLICE_S < index + 1]
        if len(part) > 1:
            result["slices"].append({"from_s": index * SLICE_S, **judge(part)})
    part = [one for one in shown if begin <= one[0] <= end]
    if not result["problem"] and len(part) > 1:
        result["measured"] = {**judge([time for _, time in part]), "slowest_stretch_fps": slowest_stretch(part)}
    return result


COLUMNS = "| {} | {:.1f} | {:.1f} | {:.1f} | {} | {:.2f} s | {} |"
HEAD = "| {} | average fps | 1% low fps | longest ms | freezes | frozen for | stutters |\n|---|---|---|---|---|---|---|"


def row(name, seen):
    return COLUMNS.format(name, seen["average_fps"], seen["low_1_percent_fps"], seen["longest_ms"], seen["freezes"], seen["frozen_ms"] / 1000, seen["stutters"])


def table(results):
    """One line for each run, and every run's course below it."""
    text = [HEAD.format("run")]
    for result in results:
        name = Path(result["log"]).name
        if "measured" in result:
            text.append(row(name, result["measured"]))
        elif "counted" in result:
            text.append(f"| {name} | {result['counted']['average_fps']:.1f} | not known: Wine's own counter | | | | |")
        else:
            text.append(f"| {name} | not measured: {result['problem']} | | | | | |")
    for result in results:
        seen = result.get("measured") or result.get("counted")
        if seen and seen["slowest_stretch_fps"]:
            longest = f"; no stretch was longer than {seen['longest_stretch_s']:.1f} s" if "longest_stretch_s" in seen else ""
            text += ["", f"{Path(result['log']).name}: slowest {STRETCH_S} s {seen['slowest_stretch_fps']:.1f} fps{longest}"]
    for result in results:
        start = f", first frame {result['start_s']:.0f} s after its start" if result["start_s"] is not None else ""
        text += ["", f"{result['log']}: {result['seconds']:.0f} s{start}"] + ([HEAD.format("from")] if result["slices"] else [])
        text += [row(f"{part['from_s']} s", part) for part in result["slices"]]
    return "\n".join(text)
