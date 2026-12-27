"""Our runtime against CrossOver at its best, on games that need nobody.

For each program:

  1. CrossOver's renderers, tried once each: a first start and a second one. The
     one with the highest average in the second start is CrossOver's from then on.
     These runs count for nothing else, or luck in them would count twice. Ours
     stays at what the app gives a game, untuned.
  2. A first start of each side with empty caches (hydralab/caches.py).
  3. Warm runs in the order A B B A, so that a Mac that slowly gets warmer or
     busier costs both sides the same. Every other program goes B A A B.

Two settings of our own runtime can take the sides instead (`--sides`); then
there is no step 1.

Further passes repeat 3, over all programs in turn: stopped early, the lab has the
same number of runs of each. Each run has services of its own.

It stops by itself, and says why, when the screen locks or goes to sleep, when a
window of macOS asks for something, or when the disk is nearly full. A game that hangs is ended at its limit, and
only processes of the lab's own prefixes are ever ended."""

import json
import os
import re
import shutil
import subprocess
import time
from datetime import datetime, timezone
from pathlib import Path
from statistics import median

from . import LabError, build, frames, games, idle, output_folder, session
from .caches import Caches

# What to try on CrossOver for each API; "" leaves the choice to CrossOver.
CHOICES = {"Direct3D 9": ["", "dxvk"], "Direct3D 11": ["", "dxmt", "d3dmetal", "dxvk"]}
BROKEN = re.compile(r"\[mvk-error\]|Error compiling dynamic (?:pixel|vertex) executable|VK_ERROR_|failed to create (?:graphics|compute)? ?pipeline", re.I)
DIALOG = "UserNotificationCenter"
THIRD_FOR = "OpenGL"
GIVE_UP_AFTER = 3
LEAST_FREE_GIB = 15


class Stopped(LabError):
    pass


def other_wines(text):
    """Wine servers that run already: someone else's game or test."""
    return [line.strip() for line in text.splitlines() if re.search(r"wineserver(?:-preloader)?$|bin/wineserver ", line.strip())]


def in_the_way(state, open_before=0, dialogs=0):
    """`open_before`: how many windows CrossOver's app had when the run began. Its
    main window may well be open; only one more is a question. `dialogs`: how many
    questions of macOS someone has seen and lets stand; only one more is new."""
    if state["locked"]:
        return "the screen is locked"
    if not state["display_awake"]:
        return "the display is asleep"
    asking = [name for name in state.get("prompts", []) if name not in ("CrossOver", DIALOG)]
    if state.get("prompts", []).count(DIALOG) > dialogs:
        asking.append(DIALOG)
    if state.get("prompts", []).count("CrossOver") > open_before:
        asking.append("CrossOver")
    if asking:
        return f"a window of {', '.join(sorted(set(asking)))} is asking for something"
    return None


def driver_errors(path):
    return len(BROKEN.findall(path.read_text(errors="replace"))) if path.exists() else 0


def steps(index, pass_number, sides="AB"):
    """[(side, first start?)] for a program in one pass."""
    order = sides if index % 2 == 0 else sides[::-1]
    return ([(side, True) for side in order] if pass_number == 0 else []) + [(side, False) for side in order + order[::-1]]


def best(tried):
    """The choice with the highest average, among those whose second start passed
    without the driver reporting errors. CrossOver's own choice wins a tie."""
    good = [(choice, run) for choice, run in tried if run["passed"] and not run["driver_errors"]]
    return max(good, key=lambda entry: entry[1]["frames"]["average_fps"])[0] if good else ""


class Night:
    def __init__(self, agent, theirs, ours, programs, passes, until, say=print, third=None, beside_dialog=False):
        self.agent, self.theirs, self.ours, self.programs, self.passes, self.until, self.say = agent, theirs, ours, programs, passes, until, say
        self.third, self.all = third, [theirs, ours, *([third] if third else [])]
        self.bare = {runner.id: dict(runner.env) for runner in self.all}
        self.choice, self.places, self.failed, self.count = {}, {}, {}, 0
        started = datetime.now(timezone.utc)
        self.folder = output_folder() / "results" / f"{started:%Y%m%d-%H%M%S}-night"
        (self.folder / "logs").mkdir(parents=True)
        self.machine = session.host()
        prompts = agent.machine().get("prompts", [])
        self.open_before, self.dialogs = prompts.count("CrossOver"), prompts.count(DIALOG) if beside_dialog else 0
        self.result = {
            "lab": session.lab_version(), "started": started.isoformat(timespec="seconds"), "mode": "night", "scale": "full", "seed": 0, "rounds": 0,
            "host": self.machine, "machine_before": agent.machine(timers=True), "programs": json.loads((output_folder() / "programs" / "hashes.json").read_text()),
            "external": {program.key: build.file_hash(program.executable) for program in programs},
            "runners": {}, "sessions": [], "runs": [], "tried": [], "skipped": {}, "crossover_choice": self.choice, "dialogs": self.dialogs,
        }

    def save(self, complete=False, why=None):
        self.result.update({"complete": complete, "seconds": time.monotonic() - self.began})
        if why:
            self.result["stopped_by"] = why
        (self.folder / "results.new").write_text(json.dumps(self.result, indent=1) + "\n")
        (self.folder / "results.new").rename(self.folder / "results.json")

    def check(self):
        why = in_the_way(self.agent.machine(), self.open_before, self.dialogs)
        if why:
            raise Stopped(why)
        free = shutil.disk_usage(output_folder()).free / 2**30
        if free < LEAST_FREE_GIB:
            raise Stopped(f"only {free:.0f} GiB are free on the disk")
        if self.until and time.time() > self.until:
            raise Stopped("the time given is over")

    def settle(self, patience=300):
        """Up to five minutes for a quiet, cool Mac; then the run is marked busy or hot."""
        limit = time.monotonic() + patience
        while time.monotonic() < limit:
            self.check()
            if idle.busy_cores(2) <= idle.QUIET_CORES and self.agent.machine()["thermal"] == "nominal":
                return
            time.sleep(5)

    def step(self, runner, program, cold, label, extra=None, stacks=False):
        self.settle()
        self.count += 1
        if cold:
            self.caches.empty(runner, program)
            self.places[runner.id, program.key] = games.copy(program, runner)
        else:
            games.settle_files(program, games.root(program, self.places[runner.id, program.key]))
        runner.env = {**self.bare[runner.id], **self.caches.variables(runner, program), **(extra or {})}
        stem = f"{self.count:03d}-{label}-{runner.id}-{program.id}-{program.arch}"
        held = session.hold(self.agent, runner, self.folder / "logs" / f"{stem}-services.stderr.txt")
        try:
            if held["ok"]:
                run = session.measure(self.agent, runner, program, self.places[runner.id, program.key], "full", self.folder / "logs", stem, self.machine["on_mains"], stacks)
            else:
                run = {"passed": False, "reasons": [f"its services didn't start: {held.get('error')}"], "metrics": {}, "infos": {}, "doubts": [], "program": program.id,
                       "arch": program.arch, "translation": "unknown", "renderer": None, "images": [], "log": stem}
        finally:
            released = self.agent.ask({"do": "release"}, 60)
        # A first start isn't a warm run: the report keeps the two apart.
        run.update({"runner": runner.id, "warm_up": cold, "cold": cold, "label": label, "variables": dict(runner.env),
                    "driver_errors": driver_errors(self.folder / "logs" / f"{stem}.stderr.txt")})
        self.result["sessions"].append({"runner": runner.id, "warm_up": cold, "machine": self.result["machine_before"], **held, "released": released})
        seen = run.get("frames", {})
        said = f"{seen['average_fps']:.0f} fps, 1% low {seen['low_1_percent_fps']:.0f}" if "average_fps" in seen else "no frame times"
        self.say(f"{time.strftime('%H:%M:%S')} {label} {runner.id} {program.key}: {said}, {run.get('renderer')}" + ("" if run["passed"] else f"; FAILED: {'; '.join(run['reasons'])[:300]}"))
        after = in_the_way(run.get("machine_after") or self.agent.machine(), self.open_before, self.dialogs)
        if after:
            run["reasons"].append(after)
            run["passed"] = False
        return run, after

    def keep(self, where, run, after):
        self.result[where].append(run)
        self.save()
        if after:
            raise Stopped(after)

    def try_theirs(self, program):
        tried, drew = [], set()
        for choice in CHOICES.get(program.api, []):
            if choice and any(choice in (name or "").lower() for name in drew):
                continue  # it is what CrossOver took by itself
            for cold in (True, False):
                run, after = self.step(self.theirs, program, cold, "try", {"CX_GRAPHICS_BACKEND": choice} if choice else None)
                self.keep("tried", {**run, "choice": choice or "its own"}, after)
                if not run["passed"] and cold and "average_fps" not in run.get("frames", {}):
                    break  # it doesn't draw: no second start
            drew.add(run.get("renderer"))
            tried.append((choice, run))
        self.choice[program.key] = best(tried)

    def run(self):
        self.began = time.monotonic()
        try:
            with Caches(self.programs, self.all) as self.caches:
                for runner in self.all:
                    self.result["runners"][runner.id] = {"about": runner.about, "env": self.bare[runner.id], **runner.prepare(self.agent)}
                for number in range(self.passes):
                    for index, program in enumerate(self.programs):
                        self.one(index, number, program)
                    self.result["rounds"] = 2 * (number + 1)
                    self.save()
                self.result["machine_after"] = self.agent.machine()
                self.save(True)
        except BaseException as error:
            self.save(False, f"{type(error).__name__}: {error}")
            if not isinstance(error, Stopped):
                raise
            self.say(f"\nSTOPPED: {error}")
        return self.folder, self.result

    def one(self, index, number, program):
        sides = {"A": self.theirs, "B": self.ours, **({"C": self.third} if self.third and program.api == THIRD_FOR else {})}
        if number == 0 and self.theirs.entry["kind"] == "crossover":
            self.try_theirs(program)
        for side, cold in steps(index, number, "".join(sides)):
            runner = sides[side]
            key = (runner.id, program.key)
            if self.failed.get(key, 0) >= GIVE_UP_AFTER:
                continue
            choice = self.choice.get(program.key) if side == "A" else ""
            run, after = self.step(runner, program, cold, "first" if cold else "warm", {"CX_GRAPHICS_BACKEND": choice} if choice else None)
            # A void run is no failure, but a test that always ends too early is no test.
            self.failed[key] = 0 if run["passed"] else self.failed.get(key, 0) + 1
            self.keep("runs", {**run, "round": number}, after)


def rehearse(night):
    """Everything up to the point of starting a game, and nothing on the screen: the
    runners may start Wine's services, but whatever shows a window is ended. The
    caches are only looked at, because another Wine may be using them."""
    said, caches = [], Caches(night.programs, night.all)
    if caches.journal.exists():
        raise LabError("an earlier run ended without putting the caches back: lab put-caches-back")
    there = [place for place in caches.shared() if (caches.base / place).exists()]
    stuck = [place for place in there if not os.access((caches.base / place).parent, os.W_OK)]
    if stuck or caches.base.stat().st_dev != output_folder().stat().st_dev:
        raise LabError(f"the caches can't be moved aside: {', '.join(stuck) or 'they are on another disk'}")
    said.append(f"caches to move aside, left alone now: {', '.join(there)}")
    for runner in night.all:
        about = runner.prepare(night.agent)
        said.append(f"{runner.id}: {about['version']}, {about.get('licence') or ' '.join((about.get('buildinfo') or '').splitlines()[:2])}")
        for program in night.programs:
            if runner is night.third and program.api != THIRD_FOR:
                continue
            place = games.copy(program, runner)
            command = runner.command(place, program.arguments, program.without)
            variables = caches.variables(runner, program)
            runner.env = {**night.bare[runner.id], **variables}
            wrong = [path for path in (Path(command[len(runner.guard())]), place, *(output_folder() / "programs" / f"{name}-{program.arch}.{kind}" for name, kind in (("tapstart", "exe"), ("frametap", "dll"))))
                     if not path.is_file()]
            if wrong:
                raise LabError(f"{runner.id}, {program.key}: nothing at {wrong[0]}")
            runner.environment(program.env, program.without, program.api)
            given = runner.given(frames.PROOF[program.api][0], program.arch, program.api)
            said.append(f"  {program.key}: ready, ended after {program.timeout + (program.measure or [0, 0])[1]} s at the latest, renderer {' or '.join(sorted(given)) or 'its own choice'}, "
                        f"caches {', '.join(variables) or 'by folder'}")
        errors = night.folder / "logs" / f"rehearsal-{runner.id}.txt"
        held = session.hold(night.agent, runner, errors)
        released = night.agent.ask({"do": "release"}, 60)
        if not held["ok"]:
            raise LabError(f"{runner.id}: its services don't start: {held.get('error')}")
        said.append(f"  services: ready after {held['ready_ms']:.0f} ms, {len(released.get('stopped', []))} had to be ended; "
                    f"MSync {'on' if 'msync: up and running' in errors.read_text(errors='replace') else 'not reported'}")
    return said


def plan(programs, passes, tries=True, third=False):
    """How long it takes, roughly. A run needed 8 to 10 s beside the game itself
    on a quiet Mac; waiting for quiet comes on top."""
    total = 0
    for program in programs:
        each = 15 + (sum(program.clock["stop_s"].values()) / 2 if program.clock else program.measure[1] if program.measure else 60)
        sides = 3 if third and program.api == THIRD_FOR else 2
        total += each * (tries * 2 * len(CHOICES.get(program.api, [])) + sides + 2 * sides * passes)
    return total


def void(runs):
    count = sum(bool(run.get("void")) for run in runs)
    return f", {count} void" if count else ""


def table(result):
    """First starts and warm runs of both sides; the medians, and how many runs."""
    names = list(result["runners"])
    value = lambda run, name: run["metrics"].get(name, {}).get("value")
    frame = lambda run, name: run.get("frames", {}).get(name)
    columns = [("average fps", lambda run: frame(run, "average_fps"), 1), ("1% low", lambda run: frame(run, "low_1_percent_fps"), 1), ("freezes", lambda run: frame(run, "freezes"), 0),
               ("frozen ms", lambda run: frame(run, "frozen_ms"), 0), ("longest ms", lambda run: frame(run, "longest_ms"), 0), ("first frame s", lambda run: value(run, "first_frame_ms") and value(run, "first_frame_ms") / 1000, 1),
               ("memory MiB", lambda run: value(run, "peak_memory_mib"), 0), ("driver or shader errors", lambda run: run.get("driver_errors"), 0)]
    lines = ["## Both sides, first start and warm", "", f"A freeze is a frame of {frames.FREEZE_MS} ms or more. Medians of the runs that passed; \"busy\" counts runs beside other work. "
             "Nobody looked at the picture: a renderer that draws nonsense fast would look good here.", "",
             "| program | start | side | renderer | passed | busy | " + " | ".join(name for name, _, _ in columns) + " |", "|" + "---|" * (6 + len(columns))]
    keys = list(dict.fromkeys((run["program"], run["arch"]) for run in result["runs"]))
    for key in keys:
        for cold in (True, False):
            for name in names:
                runs = [run for run in result["runs"] if (run["program"], run["arch"]) == key and run["runner"] == name and run["cold"] == cold]
                if not runs:
                    continue
                good = [run for run in runs if run["passed"]]
                cells = []
                for _, pick, digits in columns:
                    values = [pick(run) for run in good if pick(run) is not None]
                    cells.append(f"{median(values):.{digits}f}" if values else "-")
                drew = ", ".join(sorted({run.get("renderer") or "not known" for run in runs}))
                lines.append(f"| {'/'.join(key)} | {'first' if cold else 'warm'} | {name} | {drew} | {len(good)}/{len(runs)}{void(runs)} | {sum('busy' in run['doubts'] for run in runs)} | " + " | ".join(cells) + " |")
    if not result["tried"]:
        return lines + [""]
    lines += ["", "## CrossOver's renderers, tried first", "", "| program | choice | drew | start | average fps | 1% low | driver errors | result |", "|---|---|---|---|---|---|---|---|"]
    for run in result["tried"]:
        shown = [f"{frame(run, name):.1f}" if frame(run, name) else "-" for name in ("average_fps", "low_1_percent_fps")]
        lines.append(f"| {run['program']}/{run['arch']} | {run['choice']} | {run.get('renderer') or 'not known'} | {'first' if run['cold'] else 'second'} | {' | '.join(shown)} | {run['driver_errors']} | {'passed' if run['passed'] else run['reasons'][0][:120].replace('|', '/')} |")
    chosen = ", ".join(f"{key}: {choice or 'its own'}" for key, choice in result["crossover_choice"].items())
    return lines + ["", f"Chosen for CrossOver: {chosen or 'nothing yet'}.", ""]


def running_wines():
    return other_wines(subprocess.run(["/bin/ps", "-axo", "pid=,comm="], capture_output=True, text=True).stdout)
