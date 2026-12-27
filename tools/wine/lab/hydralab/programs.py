"""The programs to run: the lab's own, and any others from a manifest.

A manifest is JSON: {"programs": [entry, ...]}. An entry has

  id             its name, letters, digits, - and _
  exe            {"x86_64": "path.exe", "i386": "path32.exe"}, from the manifest's folder
  args           arguments
  protocol       "lab" (tests/src/lab.h: records on stdout; the default) or
                 "exit-code", which only looks at the exit code
  expect_exit    the exit code that means success (0)
  checks         how many checks it makes, or one number for each architecture.
                 "lab" programs need it: a check that vanishes is a failure
  window         it must show a window. Say false if it never does: --no-windows
                 leaves out programs of others that don't say so
  frames         record its frame times (see hydralab/frames.py for the limits).
                 "hud" takes them from Metal's HUD instead, to check the hook by
  api            what it must draw with: "Direct3D 8", 9, 11 or 12, "OpenGL" or
                 "Vulkan". Games fall back to another one without a word.
                 "Direct3D 12" also picks the renderers, as in the app
  enter_on       the titles of message boxes that the game waits on, in the order
                 they come: the starter presses Enter on each of these boxes, and
                 touches no other window
  without        system programs and libraries that this one can't load, as in
                 Wine's DLL overrides: ["winebrowser.exe"] opens no web pages
  images         note which renderers it loads, though it shows no window
  skip_s         leave the first seconds of frames out: loading and menus
  needs_display  its results mean nothing with the screen locked or asleep
  timeout_s      when to give up (60)
  stop_after_s   for a game: stop it then, and don't expect an exit code
  env            variables for it
  game           {"folder": …, "anti_cheat": {"value": "none", "source": …}}: an
                 installed game (see hydralab/games.py); `exe` is then in there.
                 "harmless": {"file": why} for files only named like an anti-cheat
  measure_s      [from, to], for a game that doesn't end by itself: count the frames between these seconds
                 after its first frame, then stop it. Or one for each architecture
  start_in       the folder it starts in, from the game's; else its program's own
  files          {"path in the game's copy": "file beside the manifest"}
  over           what the game's messages say when its match has ended: a run that
                 ends early with that is void, and no failure
  clock          for a game whose own time falls behind when frames are slow: count the frames
                 between from_s and to_s of the game's time, so that a slow and a fast runner
                 are measured in the same scene. That time starts at the line `after` of its
                 output, and no frame adds more than `step_ms` to it. stop_s says when to stop
                 it, for each kind of runner
  same           what the game's own logs say of its settings, as a pattern: if two runners
                 don't agree on the matches, they didn't do the same work
  own_folders    what the game keeps in the user's folder, such as compiled shaders:
                 `lab night` deletes it in the lab's prefixes before a first start
  title          its name for people, and play_args, the arguments, for `lab play`
  logs           files the game writes, to keep: "game/…" in its folder, "user/…"
                 in the user's folder of the prefix; * and ** work
  only           "full": leave it out of quick runs; "asked": out of all; unless
                 asked for by name
"""

import json
import re
from pathlib import Path

from . import HERE, LabError, build, frames, games

FIELDS = {"id", "exe", "exe_of", "source", "args", "protocol", "expect_exit", "checks", "window", "frames", "needs_display",
          "timeout_s", "stop_after_s", "skip_s", "env", "about", "launch_metric", "only", "game", "measure_s", "logs", "images", "api", "files", "play_args", "title", "enter_on", "without", "own_folders", "over", "start_in", "same", "clock"}


class Program:
    def __init__(self, entry, arch, executable, origin):
        self.entry, self.arch, self.executable, self.origin = entry, arch, Path(executable), origin
        self.id = entry["id"]
        self.key = f"{self.id}/{arch}"
        self.arguments = [str(value) for value in entry.get("args", [])]
        self.protocol = entry.get("protocol", "lab")
        self.expect_exit = entry.get("expect_exit", 0)
        checks = entry.get("checks")
        self.checks = checks.get(arch) if isinstance(checks, dict) else checks
        self.window = entry.get("window", False)
        self.frames = entry.get("frames", False)
        self.images = entry.get("images", False)
        self.hud = self.frames == "hud"
        self.without = entry.get("without", [])
        self.enter_on = entry.get("enter_on", [])
        self.api = entry.get("api")
        self.needs_display = entry.get("needs_display", False)
        self.timeout = entry.get("timeout_s", 60)
        self.stop_after = entry.get("stop_after_s")
        self.skip = entry.get("skip_s", 0)
        self.game = entry.get("game")
        self.logs = entry.get("logs", [])
        self.over = entry.get("over")
        self.clock = entry.get("clock")
        self.same = entry.get("same")
        self.start_in = entry.get("start_in")
        window = entry.get("measure_s")
        self.measure = window.get(arch) if isinstance(window, dict) else window
        if self.measure:
            self.skip, self.window, self.frames = self.measure[0], True, self.frames or True
        self.hooked = bool(self.frames and not self.hud)
        self.env = {**entry.get("env", {}), **(frames.HUD if self.hud else {}), **({"HYDRA_LAB_ENTER_ON": "|".join(self.enter_on)} if self.enter_on else {})}
        self.launch_metric = entry.get("launch_metric", False)


def check_entry(entry, origin):
    name = entry.get("id", "")
    if not re.fullmatch(r"[A-Za-z0-9_-]+", name):
        raise LabError(f"{origin}: a program needs an id of letters, digits, - and _, not {name!r}")
    unknown = set(entry) - FIELDS
    if unknown:
        raise LabError(f"{origin}: {name} has fields the lab doesn't know: {', '.join(sorted(unknown))}")
    if entry.get("protocol", "lab") not in ("lab", "exit-code"):
        raise LabError(f"{origin}: {name}: the protocol is \"lab\" or \"exit-code\"")
    if entry.get("api") not in (None, *frames.PROOF):
        raise LabError(f"{origin}: {name}: the api is one of {', '.join(frames.PROOF)}")
    if entry.get("game"):
        games.check(entry, origin)
    if entry.get("protocol", "lab") == "lab" and not entry.get("checks"):
        raise LabError(f"{origin}: {name} must say how many checks it makes")


def load(manifests=(), only=None, arches=None, mode="full"):
    """Builds the lab's programs and returns them with those of `manifests`."""
    built = build.build_programs()
    found = []
    own = json.loads((HERE / "programs.json").read_text())["programs"]
    sources = {entry["id"]: entry.get("source") for entry in own}
    for entry in own:
        check_entry(entry, "programs.json")
        for arch in build.ARCHES:
            source = entry.get("source") or sources[entry["exe_of"]]
            found.append(Program(entry, arch, built[source, arch], "lab"))
    for manifest in map(Path, manifests):
        try:
            entries = json.loads(manifest.read_text())["programs"]
        except (OSError, ValueError, KeyError) as error:
            raise LabError(f"{manifest}: can't read it: {error}")
        for entry in entries:
            check_entry(entry, manifest)
            for arch, name in entry.get("exe", {}).items():
                executable = games.source(entry) / name if entry.get("game") else (manifest.parent / name).resolve()
                if arch not in build.ARCHES or not executable.is_file():
                    raise LabError(f"{manifest}: {entry['id']}: no {arch} program at {executable}")
                if entry.get("game"):
                    games.refuse_anti_cheat(entry["id"], games.source(entry), entry["game"].get("harmless", {}))
                found.append(Program(entry, arch, executable, str(manifest)))
    keys = [program.key for program in found]
    if len(keys) != len(set(keys)):
        raise LabError("two programs share an id")
    chosen = [program for program in found if (program.entry.get("only", mode) == mode if not only else program.id in only or program.key in only) and (not arches or program.arch in arches)]
    if not chosen:
        raise LabError("no program matches")
    return chosen


def choose_by_window(chosen, windows):
    """With "none", only programs that surely open no window: the lab's own, and
    others whose manifest says "window": false. With "only", all the rest."""
    def silent(program):
        return not program.window and not program.frames and (program.origin == "lab" or program.entry.get("window") is False)
    kept = [program for program in chosen if windows == "all" or silent(program) == (windows == "none")]
    if not kept:
        raise LabError("that leaves no program to run")
    return kept, sorted(program.key for program in chosen if program not in kept)


def fault(mode):
    """A program that goes wrong on purpose, for the lab's own test."""
    executable = build.build_programs()["fault.c", "x86_64"]
    entry = {"id": f"fault-{mode}", "args": ["--mode", mode], "checks": 2, "timeout_s": 6}
    return Program(entry, "x86_64", executable, "lab")
