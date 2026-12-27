#!/usr/bin/env python3
"""Says what a game waited for in its slow frames.

    stalls.py <file> [--over 50] [--from <s>] [--to <s>]

The file is what DXMT wrote with DXMT_PROFILE=<file, an absolute Unix path>. Set
FEX_PROFILESTATS=1 for the game as well, or the time that FEX needs to translate
x86 code counts as the game's own. Second 0 is the first line of the file.

Each slow frame gets its times in ms, and those that make up a third of it or more
are named:

    shaders   the game's thread parsed shaders, or the encoding thread stood still for
              a pipeline, in this frame or in one of the three before it
    fex       the busiest thread's time in FEX's translator. It may be another thread
              than the one that presents, so it is a hint and not a proof
    gpu       Present, a full queue or a Map waited for the GPU or the encoding thread,
              or the presenting thread was idle while no drawable was free. The last is
              how a game appears that waits for DXMT's frame latency handle, as Unity does
    cpu       the presenting thread ran something else: the game, or DXMT itself
    others    the presenting thread was idle while other threads of the process ran, for
              at most this long: the game's main thread, as a rule. FEX's time is in it
    blocked   nothing explains the rest: a lock, a file, another process
"""
import argparse
import json


def causes(frames, i):
    f = frames[i]
    ms = f["ms"]
    cpu = max(f["thread_cpu_ms"], 0)
    # The encoding thread is up to three frames behind. What it stood still for
    # reaches the presenting thread as a wait for the GPU.
    late = sum(x["pipeline_wait_ms"] for x in frames[max(0, i - 3):i + 1])
    waited = f["gpu_wait_ms"] + f["commit_wait_ms"] + f["map_wait_ms"]
    pipelines = min(late, waited)
    fex = min(f["fex_worst_ms"], ms)
    idle = max(ms - cpu - waited, 0)
    drawable = min(idle, max(x["drawable_wait_ms"] for x in frames[max(0, i - 3):i + 1]))
    others = min(idle - drawable, max(f["process_cpu_ms"] - cpu, 0))
    return {
        "shaders": f["create_shader_ms"] + pipelines,
        "fex": fex,
        "gpu": waited - pipelines + drawable,
        "cpu": max(cpu - f["create_shader_ms"] - fex, 0),
        "others": others,
        "blocked": idle - drawable - others,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("file")
    parser.add_argument("--over", type=float, default=50, help="ms from which a frame is slow")
    parser.add_argument("--from", type=float, default=0, dest="start")
    parser.add_argument("--to", type=float, default=float("inf"), dest="end")
    args = parser.parse_args()

    lines = []
    with open(args.file) as file:
        for text in file:
            try:
                lines.append(json.loads(text))
            except ValueError:
                pass  # the last line of a game that was killed
    frames = [x for x in lines if x["e"] == "frame"]
    if not frames:
        raise SystemExit("no frames: the game presented nothing through DXMT's D3D11")
    zero = lines[0]["t"]
    inside = lambda x: args.start <= x["t"] - zero <= args.end

    shaders = [x for x in lines if x["e"] == "shader" and inside(x)]
    pipelines = [x for x in lines if x["e"] == "pipeline" and inside(x)]
    early = [x for x in pipelines if x.get("early")]
    # What was compiled in the background before a draw asked for it is no stall.
    shaders, pipelines = ([x for x in items if not x.get("early")] for items in (shaders, pipelines))
    translated = [x for x in shaders if x["translated"]]
    spent = lambda items, key: f"{sum(x[key] for x in items):.0f} ms, longest {max((x[key] for x in items), default=0):.0f}"
    print(f"shaders    {len(shaders)}, of which the cache had {len(shaders) - len(translated)}")
    print(f"           translating {spent(translated, 'translate_ms')}; Metal libraries {spent(shaders, 'library_ms')}")
    print(f"pipelines  {len(pipelines)}: {spent(pipelines, 'ms')}")
    if early:
        # Over the whole file, as what was compiled in the chosen time may be used later.
        states = [x["state"] for x in lines if x["e"] == "early_used"]
        made = sum(x["e"] == "pipeline" and x.get("early", 0) for x in lines)
        used = states.count("ready") + states.count("running")
        print(f"early      {len(early)} more in the background: {spent(early, 'ms')}")
        print(f"           of all {made}, {states.count('ready')} were ready for the draw that needed them, "
              f"{states.count('running')} not quite, and {made - used} were not needed; {states.count('queued')} came too late")

    slow = [i for i, f in enumerate(frames) if inside(f) and f["ms"] >= args.over]
    chosen = [f for f in frames if inside(f)]
    if not chosen:
        raise SystemExit("no frames in that time")
    times = sorted(f["ms"] for f in chosen)
    print(f"frames     {len(chosen)}: median {times[len(times) // 2]:.1f} ms, p99 {times[int(len(times) * .99)]:.1f}, "
          f"{len(slow)} of {args.over:g} ms or more")
    if "draws" in chosen[0]:
        middle = lambda key: sorted(f[key] for f in chosen)[len(chosen) // 2]
        print("calls      " + ", ".join(f"{middle(key)} {key.replace('_', ' ')}" for key in (
            "draws", "dispatches", "maps", "updates", "copies", "set_shaders", "set_bindings", "set_states", "set_targets"))
              + " in the median frame")
    if not any(f["fex_threads"] for f in chosen):
        print("fex        not counted: FEX_PROFILESTATS=1 was not set, or FEX could not share its counters")

    names = ("shaders", "fex", "gpu", "cpu", "others", "blocked")
    if slow:
        print(f"\n{'second':>7} {'ms':>6} " + " ".join(f"{n:>8}" for n in names) + f" {'disk MB':>8}  new shaders+pipelines, mostly")
    total = dict.fromkeys(names, 0)
    for i in slow:
        f, c = frames[i], causes(frames, i)
        for n in names:
            total[n] += c[n]
        most = " and ".join(n for n in names if c[n] >= f["ms"] / 3) or "mixed"
        print(f"{f['t'] - zero:7.1f} {f['ms']:6.0f} " + " ".join(f"{c[n]:8.1f}" for n in names)
              + f" {f['disk_kb'] / 1024:8.1f}  {f['shaders']}+{f['pipelines']}, {most}")
    if slow:
        print(f"{'all':>7} {sum(frames[i]['ms'] for i in slow):6.0f} " + " ".join(f"{total[n]:8.1f}" for n in names)
              + f" {sum(frames[i]['disk_kb'] for i in slow) / 1024:8.1f}")


if __name__ == "__main__":
    main()
