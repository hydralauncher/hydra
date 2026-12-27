"""One program started again and again, to see whether it ever hangs.

Each start goes the way a run of `lab night` goes: services of its own, the lab's
starter and frame hook, the game's settings put back before it. Only the time after the first
frame is short, and nothing is measured. It ends at the first start that fails. If that one
hangs, what all threads of the prefix's processes are doing is written down before
anything is ended, the game, its explorer and the wineserver alike."""

import json
import time

from .night import Night, Stopped

FIRST_FRAME_S = 40  # a good start needs 2


def most_likely_missed(passed):
    """The highest share of hanging starts that would still let `passed` starts in
    a row go well one time in twenty."""
    return 1 - 0.05 ** (1 / passed) if passed else 1.0


def is_hang(run):
    return bool(run.get("timed_out") or run.get("stacks"))


class Starts(Night):
    def __init__(self, agent, runner, program, count, seconds, until, say=print, beside_dialog=False):
        program.measure, program.skip, program.timeout = [0, seconds], 0, FIRST_FRAME_S
        super().__init__(agent, runner, runner, [program], 1, until, say, beside_dialog=beside_dialog)
        self.all, self.wanted = [runner], count
        self.result["mode"] = "starts"

    def settle(self, patience=0):
        self.check()  # a hang doesn't wait for a quiet Mac, so neither does this

    def one(self, index, number, program):
        for turn in range(self.wanted):
            run, after = self.step(self.ours, program, turn == 0, f"start{turn + 1}", stacks=True)
            self.keep("runs", {**run, "round": turn, "hung": is_hang(run)}, after)
            if not run["passed"]:
                raise Stopped(f"start {turn + 1} {'hung' if is_hang(run) else 'failed'}: {'; '.join(run['reasons'])[:300]}")


def summary(folder, result):
    runs = result["runs"]
    good, hung = sum(run["passed"] for run in runs), [run for run in runs if run["hung"]]
    name = next(iter(result["runners"]), "?")
    lines = [f"# {runs[0]['program'] + '/' + runs[0]['arch'] if runs else 'nothing'} on {name}: {good} of {len(runs)} starts went well, {len(hung)} hung", "",
             f"Variables: {json.dumps(result['runners'].get(name, {}).get('env', {}))}. Build: {' '.join((result['runners'].get(name, {}).get('buildinfo') or '?').split()[:2])}."]
    if result.get("stopped_by"):
        lines.append(f"Ended early: {result['stopped_by']}")
    if good and good == len(runs):
        lines.append(f"With {good} good starts in a row, a hang in up to {most_likely_missed(good):.1%} of all starts can't be ruled out (95%).")
    drew = sorted({run.get("renderer") or "not known" for run in runs})
    shown = sorted(run["first_frame_ms"] / 1000 for run in runs if "first_frame_ms" in run)
    lines.append(f"Drawn with: {', '.join(drew)}." + (f" First frame after {shown[0]:.1f} to {shown[-1]:.1f} s." if shown else ""))
    for run in hung:
        lines += ["", f"Stacks of {run['log']}, taken before anything was ended:"]
        lines += [f"- logs/{one['file']}: {one['threads']} threads, {one['command'][:110]}" + ("" if one["threads"] else ": NOTHING CAME") for one in run.get("stacks", [])]
    text = "\n".join(lines) + "\n"
    (folder / "report.md").write_text(text)
    return text
