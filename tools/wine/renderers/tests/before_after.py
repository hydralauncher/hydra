#!/usr/bin/env python3
"""Compares two builds of a renderer, in turns, on a Mac that does nothing else.

    before_after.py <before> <after> [--rounds 5] [--windows] [--wine <folder>] [--json <file>]

<before> and <after> are folders like out/renderers. Both runs of a round get the same
work, and the order changes with each round. Compared are DXMT's speed scenes and the
cost of asking for the display. --windows adds what a player sees: a small window, for
some 15 seconds a run, with the uneven frames of a game (src/pace.cpp), as they reached
the display, with vertical sync alone and with DXMT held to 60 frames a second.

For the pictures shown:
    even      frames that stayed for as long as the one before them, to half a refresh
    change    how much the time of a picture differs from that of the one before it
Numbers are provisional when the Mac was busy, and a difference counts only when the
two ranges, lowest to highest, lie apart: with three rounds or more, those rows end
with *. A build compared with itself shows how large the noise is. Five rounds take
about 8 minutes, and with --windows 8 more, during which small windows come and go.
"""
import argparse
import json
import statistics
import sys
import time
from pathlib import Path

sys.dont_write_bytecode = True
import run

SCENES = ["draws", "fill", "streaming", "compute", "shaders", "shaders-warm"]
LIMITS = {"vsync": {}, "60 fps": {"DXMT_CONFIG": "d3d11.preferredMaxFrameRate=60;"}}


def shown(path):
    """What the display did, from the times Metal gives."""
    times = sorted(f["shown"] for f in run.read_glass(path) if f["shown"] > 0)[60:]
    gaps = [(b - a) * 1000 for a, b in zip(times, times[1:])]
    if len(gaps) < 100:
        return {}
    changes = [abs(b - a) for a, b in zip(gaps, gaps[1:])]
    return {"shown per second": 1000 / statistics.mean(gaps), "longest 1% ms": sorted(gaps)[int(len(gaps) * .99)],
            "even %": 100 * sum(c < 4.2 for c in changes) / len(changes), "change ms": statistics.mean(changes)}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--windows", action="store_true", help="also the test that opens a window")
    parser.add_argument("--wine", type=Path, default=run.ROOT / "out/wine-arm64")
    parser.add_argument("--json", type=Path)
    args = parser.parse_args()
    if args.windows and not run.DISPLAY:
        return run.in_graphics_session()
    if args.windows and run.display_state():
        print(f"The display is {' and '.join(run.display_state())}: nothing would be shown", file=sys.stderr)
        return 2

    values, failed, older, loads, builders, wines = {}, [], [], [], set(), {}

    def program(side, windowed, exe, *options, **env):
        run.OUT, wine = wines[side, windowed]
        code, output = wine.run(str(run.WORK / f"{exe}-x86_64.exe"), *options, **env)
        result = run.judge(wine, "scene-d3d11", "x86_64", code, output)
        # The older build may fail a check that came with the newer one.
        (failed if side == "after" else older).extend(f"{side}, {exe} {' '.join(options)}: {why}" for why in result["failed"])
        loads.append(run.load_average())
        builders.update(run.busy())
        return result

    def note(name, side, value):
        values.setdefault(name, {}).setdefault(side, []).append(value)

    try:
        for side in ("before", "after"):
            for windowed in (False, True) if args.windows else (False,):
                run.OUT = getattr(args, side).resolve()
                wine = run.Wine("dxmt", None, args.wine.resolve(), 120, f"{side}{'-window' if windowed else ''}")
                wines[side, windowed] = run.OUT, wine
                wine.start(windowed)
                print(f"{side}: DXMT {json.loads((run.OUT / 'dxmt/renderer.json').read_text())['build']}", flush=True)
        layers = program("after", False, "pace-d3d11", "--layers", "calibrate")["info"].get("layers")
        if not layers:
            raise SystemExit("\n".join(failed) or "no calibration")
        for number in range(args.rounds):
            for side in ("before", "after") if number % 2 == 0 else ("after", "before"):
                note("display lookup us", side, float(program(side, False, "d3d11")["info"]["output_description_us"].split()[0]))
                for scene in SCENES:
                    result = program(side, False, "scene-d3d11", "--scene", scene.split("-")[0], *run.SCENES[scene])
                    for metric, m in result["metrics"].items():
                        metric = metric.replace("shaders_", f"{scene}_")
                        if metric in run.HEADLINES:
                            note(metric, side, m["value"])
                note("game-like, no window, ms a frame", side, program(side, False, "pace-d3d11", "--layers", layers, "--window", "no", "--frames", "600")["metrics"]["frame_ms"]["value"])
                for limit, env in LIMITS.items() if args.windows else ():
                    glass = wines[side, True][1].home / "pace.glass"
                    glass.unlink(missing_ok=True)
                    result = program(side, True, "pace-d3d11", "--layers", layers, RENDERERS_GLASS=str(glass), **env)
                    found = shown(glass)
                    if not found:
                        failed.append(f"{side} {limit}: no pictures reached the display")
                    for metric, value in found.items():
                        note(f"{limit}: {metric}", side, value)
                    note(f"{limit}: display lookup us", side, result["metrics"]["lookup_us"]["value"])
            print(f"round {number + 1} of {args.rounds}, load average {loads[-1]}", flush=True)
    finally:
        for _, wine in wines.values():
            wine.stop()

    provisional = max(loads) > run.os.cpu_count() / 2 or bool(builders)
    print(f"\nmedian (lowest to highest) of {args.rounds}" + (f", PROVISIONAL: load average up to {max(loads)}, building: {', '.join(sorted(builders)) or 'nothing'}" if provisional else ""))
    print(f"{'':<34}{'before':>28}{'after':>28}   change")
    for name, row in values.items():
        a, b = row.get("before", []), row.get("after", [])
        if a and b:
            cells = [f"{statistics.median(v):.2f} ({min(v):.2f} to {max(v):.2f})" for v in (a, b)]
            change = 100 * (statistics.median(b) / statistics.median(a) - 1) if statistics.median(a) else 0
            print(f"{name:<34}{cells[0]:>28}{cells[1]:>28}  {change:+6.1f}%{' *' if args.rounds >= 3 and (max(a) < min(b) or max(b) < min(a)) else ''}")
    for word, lines in (("known  ", older), ("FAIL  ", failed)):
        for line in dict.fromkeys(lines):
            print(f"{word}{line}")
    if args.json:
        args.json.write_text(json.dumps({"at": time.strftime("%Y-%m-%dT%H:%M:%S"), "rounds": args.rounds, "provisional": provisional, "load_average": loads,
                                         "builders": sorted(builders), "layers": layers, "values": values, "failed": failed}, indent=2) + "\n")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
