"""Frame times, and which renderer drew them.

The method: `capture/frametap`, a small DLL that notes the program's own present
calls. It was chosen because it is the same for every runner and renderer, needs
no permission and no change to the game's files, and can be checked: `framepace`
presents on a known schedule, and the lab fails its run when the capture doesn't
agree with it frame for frame.

What it can't do:

- It times present calls, like PresentMon, not frames reaching the screen. A
  frame the compositor drops still counts.
- With the screen asleep or locked nothing paces the presents, so a game's
  numbers from then mean nothing. The run is marked.
- No DirectDraw programs. `framepace` has no route for Direct3D 10, Direct3D 12
  and Vulkan yet, so only games have tried those.
- It changes the game's import table in memory. Never use it with a game that has
  an anti-cheat.

The others:

- Metal's HUD (MTL_HUD_ENABLED, MTL_HUD_LOG_ENABLED) loads into every CrossOver
  renderer, needs no hook, and counts frames that were shown. It logs nothing
  with the display asleep or the screen locked, rounds to the display's refresh,
  and draws over the game. "frames": "hud" uses it, to check the hook by.
- ScreenCaptureKit needs screen recording permission, sees no more frames than
  the display shows, and costs GPU time itself. Not tried: no permission.
"""

import re
import struct
from pathlib import Path
from statistics import mean, median

HEADER = struct.Struct("<Iiq")
FRAME = struct.Struct("<qII")
MAGIC = 0x70615464
MOST = 1 << 18
FREEZE_MS = 100
APIS = {1: "DXGI", 2: "Direct3D 9", 3: "Direct3D 8", 4: "OpenGL", 5: "Vulkan"}


def read_tap(path):
    """[(seconds, api, chain)] and how many frames there were, kept or not."""
    data = path.read_bytes() if path.exists() else b""
    if len(data) < HEADER.size:
        return [], 0
    magic, count, frequency = HEADER.unpack_from(data)
    if magic != MAGIC or frequency <= 0:
        return [], 0
    kept = min(count, MOST, (len(data) - HEADER.size) // FRAME.size)
    frames = [FRAME.unpack_from(data, HEADER.size + FRAME.size * index) for index in range(kept)]
    return [(time / frequency, api, chain) for time, api, chain in frames], count


def stutters(times):
    """The frames that took more than twice the median of the 30 around them, and
    at least 8 ms more: a hitch that someone would see."""
    found = []
    for index, time in enumerate(times):
        around = median(times[max(0, index - 15):index] + times[index + 1:index + 16] or [time])
        if time > 2 * around and time > around + 8:
            found.append(index)
    return found


def describe(times):
    """Statistics of frame times in ms. "1% low" is the frame rate over the
    slowest hundredth of the frames, not a percentile."""
    slowest = sorted(times, reverse=True)[:max(1, round(len(times) / 100))]
    return {"frames": len(times) + 1, "average_ms": mean(times), "average_fps": 1000 / mean(times), "low_1_percent_fps": 1000 / mean(slowest),
            "median_ms": median(times), "stutters": len(stutters(times)), "longest_ms": max(times),
            "freezes": sum(time >= FREEZE_MS for time in times), "frozen_ms": sum(time for time in times if time >= FREEZE_MS)}


def in_game_time(moments, clock, first):
    """The frames between two moments of the game's own time. The Mac's clock says
    when its output reported the scene; the first frame ties that to the frames."""
    if clock["began_ms"] is None or clock["first_ms"] is None:
        return [], f"its output never said \"{clock['after']}\""
    begun = first + (clock["began_ms"] - clock["first_ms"]) / 1000
    time, kept, step = 0, [], clock["step_ms"] / 1000
    for before, after in zip(moments, moments[1:]):
        if after <= begun:
            continue
        time += min(after - max(before, begun), step)
        if clock["from_s"] <= time <= clock["to_s"]:
            kept.append(after)
    return kept, None if time >= clock["to_s"] else f"its own time only reached {time:.1f} of {clock['to_s']} s"


def collect(path, truth_us, skip_seconds=0, clock=None):
    """What the capture saw, and whether it agrees with the program's own record
    when it has one. The times are left out of games' first `skip_seconds`."""
    frames, count = read_tap(path)
    if len(frames) < 3:
        return {"problem": f"the capture saw {count} frames"}
    chains = {}
    for time, api, chain in frames:
        chains.setdefault((api, chain), []).append(time)
    (api, _), moments = max(chains.items(), key=lambda entry: len(entry[1]))
    if clock:
        moments, problem = in_game_time(moments, clock, frames[0][0])
        if problem:
            return {"problem": problem}
    else:
        moments = [moment for moment in moments if moment - moments[0] >= skip_seconds]
    times = [(after - before) * 1000 for before, after in zip(moments, moments[1:])]
    if len(times) < 2:
        return {"problem": f"no frames after the first {skip_seconds} s"}
    result = {"api": APIS.get(api, str(api)), **describe(times), "swap_chains": len(chains), "lost": count - len(frames), "times_ms": [round(time, 3) for time in times]}
    if truth_us:
        true = [(after - before) / 1000 for before, after in zip(truth_us, truth_us[1:])]
        if len(true) != len(times):
            result["problem"] = f"the capture saw {len(times) + 1} frames and the program made {len(true) + 1}"
        else:
            errors = sorted(abs(seen - made) for seen, made in zip(times, true))
            result["error_us"] = {"median": errors[len(errors) // 2] * 1000, "p99": errors[int(len(errors) * 0.99)] * 1000, "max": errors[-1] * 1000}
            if errors[len(errors) // 2] > 0.1 or stutters(times) != stutters(true):
                result["problem"] = f"the capture disagrees with the program: {errors[len(errors) // 2] * 1000:.0f} us off in the median, stutters {stutters(times)} and not {stutters(true)}"
    return result


HUD = {"MTL_HUD_ENABLED": "1", "MTL_HUD_LOG_ENABLED": "1"}
HUD_LINE = re.compile(r"(\d\d):(\d\d):([\d.]+) .*metal-HUD: (\d+),[\d.]+,[\d.]+,([\d.,]+)")


def collect_hud(path, api, skip_seconds=0):
    """The same from the lines that Metal's HUD writes about once a second: when
    each frame was shown, and the time its GPU work took. It sees Vulkan, through
    either driver. It rounds to the display's refresh, so don't compare it with
    numbers from the hook."""
    try:
        text = Path(path).read_text(errors="replace")
    except OSError:
        text = ""
    seen, begun, last, times = set(), None, None, []
    for hour, minute, second, number, values in HUD_LINE.findall(text):
        if number in seen:  # some builds write each line twice
            continue
        seen.add(number)
        last = int(hour) * 3600 + int(minute) * 60 + float(second)
        begun = last if begun is None else begun
        if (last - begun) % 86400 >= skip_seconds:
            times += [float(value) for value in values.strip(",").split(",")[0::2]]
    if not seen:
        return {"problem": "Metal's HUD wrote no frame times, so nobody knows whether it drew"}
    times = [time for time in times if time > 0]
    if len(times) < 2:
        return {"problem": f"no frames after the first {skip_seconds} s"}
    return {"api": api, "source": "Metal HUD", **describe(times), "times_ms": times, "last_line": last}


def metrics(result, known_schedule):
    """A program with a schedule of its own can't win or lose on frame times."""
    if "average_ms" not in result:
        return {}
    better = (lambda direction: "info") if known_schedule else (lambda direction: direction)
    return {
        "frame_average_ms": {"value": result["average_ms"], "unit": "ms", "better": better("lower")},
        "frame_low_1_percent_fps": {"value": result["low_1_percent_fps"], "unit": "fps", "better": better("higher")},
        "frame_stutters": {"value": result["stutters"], "unit": "", "better": "info"},  # a count, often 0: no ratio to compare
    }


# What must be there when a program draws with an API: the capture's name for it, and a file.
PROOF = {"Direct3D 8": ("Direct3D 8", None), "Direct3D 9": ("Direct3D 9", None), "Direct3D 11": ("DXGI", "d3d11.dll"), "Direct3D 12": ("DXGI", "d3d12.dll"),
         "OpenGL": ("OpenGL", None), "Vulkan": ("Vulkan", "vulkan")}


def another_api(wanted, seen, images):
    """What to say when a program drew with another API than the one asked for, or None."""
    if not wanted or not seen:
        return None
    name, file = PROOF[wanted]
    if seen != name:
        return f"it drew with {seen}, and not {wanted}"
    if images and file and not any(file in path.lower().rpartition("/")[2] for path in images):
        return f"it never loaded {wanted}"
    return None


# The libraries behind each API, and whose they are, by the folder or the files
# they come from. A program may load several renderers and draw with one.
SERVES = {"DXGI": ("d3d12.dll", "d3d11.dll", "d3d10.dll", "dxgi.dll"), "Direct3D 9": ("d3d9.dll",), "Direct3D 8": ("d3d8.dll", "d3d9.dll"), "OpenGL": ("opengl32.dll",)}
MAKERS = [("D3DMetal", "gptk"), ("D3DMetal", "d3dmetal"), ("DXMT", "dxmt"), ("D9MT", "d9mt"), ("mtld3d", "mtld3d"), ("DXVK", "dxvk"), ("VKD3D-Proton", "vkd3d-proton")]
DRIVERS = ("MoltenVK", "KosmicKrisp")  # Vulkan's, on macOS


def loaded(images):
    """Every renderer and Vulkan driver that a process loaded, whichever drew."""
    paths = [path.lower() for path in images]
    found = {maker for maker, sign in MAKERS if any(sign in path for path in paths)}
    found |= {driver for driver in DRIVERS if any(driver.lower() in path.rpartition("/")[2] for path in paths)}
    return sorted(found | ({"wined3d"} if any(path.endswith("/wined3d.dll") for path in paths) else set()))


def wrong_renderer(seen, given):
    """What to say when another renderer drew than those the lab gave, or None."""
    if seen and given and seen.split(" on ")[0].lower() not in given:
        return f"{seen} drew it, and not {' or '.join(sorted(given))}"
    return None


def renderer(api, images):
    """Which renderer drew the frames: whose library served the API that they
    were presented with. None when the files don't say."""
    if api == "OpenGL":
        return "OpenGL"
    if api == "Vulkan":
        return next((name for name in DRIVERS if any(name.lower() in path.lower() for path in images)), None)
    folders = {}
    for path in images:
        folder, _, name = path.lower().rpartition("/")
        folders.setdefault(name, folder)
    serving = next((folders[name] for name in SERVES.get(api, ()) if name in folders), None)
    if serving is None:
        return None
    made = next((maker for maker, sign in MAKERS if sign in serving), None)
    if not made and "/windows/s" in serving:  # copied into the prefix: the path doesn't tell whose it is
        made = "DXMT" if any("winemetal" in name for name in folders) else None
        if not made:
            return None
    vulkan = next((name for name in DRIVERS if any(name.lower() in library for library in folders)), None)
    if made in (None, "DXVK", "VKD3D-Proton"):
        return f"{made or 'wined3d'} on {vulkan or 'OpenGL'}"
    return made
