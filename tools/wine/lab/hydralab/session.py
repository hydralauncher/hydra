"""Takes the measurements. One program runs at a time, on one runner at a time.

A round starts one runner's services, runs every program once in a random order,
and lets the services end; then the next runner. The order of the runners is
random in every round. So a machine that warms up, or a build that starts next
door, falls on every runner alike, and no runner's idle services sit beside
another's programs."""

import json
import platform
import random
import re
import secrets
import subprocess
import time
from datetime import datetime, timezone

from . import HERE, LabError, build, frames, games, output_folder
from .idle import QUIET_CORES
from .judge import FROZEN_MS, judge

MODES = {
    "quick": {"rounds": 1, "warm_up": 0, "scale": "quick"},
    "full": {"rounds": 15, "warm_up": 1, "scale": "full"},
    "game": {"rounds": 3, "warm_up": 1, "scale": "full"},  # the warm-up fills the shader caches
}


def output_of(*command, cwd=None):
    result = subprocess.run(command, capture_output=True, text=True, cwd=cwd)
    return result.stdout.strip() if result.returncode == 0 else None


def host():
    battery = output_of("/usr/bin/pmset", "-g", "batt") or ""
    return {
        "chip": output_of("/usr/sbin/sysctl", "-n", "machdep.cpu.brand_string"), "model": output_of("/usr/sbin/sysctl", "-n", "hw.model"),
        "cores": [int(output_of("/usr/sbin/sysctl", "-n", f"hw.perflevel{level}.physicalcpu") or 0) for level in (0, 1)],
        "memory_gib": int(output_of("/usr/sbin/sysctl", "-n", "hw.memsize")) / 2**30,
        "macos": platform.mac_ver()[0], "build": output_of("/usr/bin/sw_vers", "-buildVersion"), "on_mains": "AC Power" in battery,
    }


def lab_version():
    commit = output_of("/usr/bin/git", "rev-parse", "HEAD", cwd=HERE)
    changed = output_of("/usr/bin/git", "status", "--porcelain", "--", ".", cwd=HERE)
    return {"commit": commit, "changed": bool(changed), "schema": 1}


def doubts(raw, on_mains):
    """Why this run's numbers are provisional. An empty list means they count."""
    found = []
    before, after = raw.get("machine_before", {}), raw.get("machine_after", {})
    if raw.get("foreign_cores", 0) > QUIET_CORES:
        found.append("busy")
    if any(state.get("thermal", "nominal") != "nominal" for state in (before, after)):
        found.append("hot")
    if any(state.get("low_power") for state in (before, after)) or not on_mains:
        found.append("power")
    if not all(state.get("display_awake") for state in (before, after)):
        found.append("display asleep")
    if any(state.get("locked") for state in (before, after)):
        found.append("locked")
    return found


def hold(agent, runner, errors):
    """Starts the runner's services and keeps them up until "release"."""
    program = output_folder() / "programs" / "hold-x86_64.exe"
    return agent.ask({"do": "hold", **runner.request(), "argv": runner.command(program, []), "env": runner.environment(),
                      "cwd": str(program.parent), "stderr": str(errors), "timeout_ms": 120000}, 140)


def measure(agent, runner, program, executable, scale, folder, stem, on_mains, stacks=False):
    nonce = secrets.token_hex(8)
    arguments = list(program.arguments)
    if program.protocol == "lab":
        arguments += ["--nonce", nonce, "--scale", scale]
    marker = nonce if program.protocol == "lab" else program.executable.name
    command = runner.command(executable, arguments, program.without)
    tap = folder / f"{stem}.tap"
    if program.hooked or program.enter_on:
        start, library = [output_folder() / "programs" / f"{name}-{program.arch}.{kind}" for name, kind in (("tapstart", "exe"), ("frametap", "dll"))]
        command = runner.command(start, [str(library) if program.hooked else "-", str(tap), str(executable), *arguments], program.without)
    request = {
        "do": "run", **runner.request(), "argv": command, "env": runner.environment(program.env, program.without, program.api),
        "cwd": str(games.root(program, executable) / program.start_in if program.start_in else executable.parent), "stderr": str(folder / f"{stem}.stderr.txt"), "marker": marker,
        "executable": program.executable.name, "timeout_ms": program.timeout * 1000, "images": program.window or program.images,
    }
    if stacks:
        request.update({"stacks": str(folder / stem), "hung_after_still_ms": FROZEN_MS})
    if program.window:
        request["picture"] = str(folder / f"{stem}.png")
    if program.frames and not program.hud:
        request["tap"] = str(tap)
    if program.stop_after:
        request["stop_after_ms"] = program.stop_after * 1000
    limit = program.timeout
    until = program.clock["stop_s"][runner.entry["kind"]] if program.clock else program.measure and program.measure[1]
    if program.measure:
        request["stop_after_first_window_ms" if program.hud else "stop_after_first_frame_ms"] = until * 1000
        limit += until  # the timeout is for getting to the first frame
        request["timeout_ms"] = limit * 1000
    raw = agent.ask(request, limit)
    lines = raw.pop("lines", [])
    (folder / f"{stem}.stdout.txt").write_text("".join(f"{at:10.3f} {line}\n" for at, line in lines))
    if program.logs:
        raw["game_logs"] = games.keep_logs(program, executable, runner, raw.get("started_unix", 0), folder, stem)
    crash = re.search(r"^wine: (Unhandled .+?)(?:, starting debugger.*)?$", (folder / f"{stem}.stderr.txt").read_text(errors="replace"), re.M)
    if crash:
        raw["crash"] = crash[1]
    if program.over:
        raw["game_over"] = bool(re.search(program.over, (folder / f"{stem}.stderr.txt").read_text(errors="replace")))
    if program.same:
        kept = "\n".join((folder / name).read_text(errors="replace") for name in raw.get("game_logs", []))
        raw["said"] = sorted(set(re.findall(program.same, kept)))
    outcome = judge(program, {**raw, "lines": lines}, nonce, scale)
    truth = outcome.pop("frames_truth_us")
    metrics = outcome["metrics"]
    if program.frames:
        outcome["frames"] = frames.collect_hud(folder / f"{stem}.stderr.txt", program.api, program.skip) if program.hud else frames.collect(tap, truth, program.skip, program.clock and {**program.clock, "began_ms": next((at for at, line in lines if re.search(program.clock["after"], line)), None), "first_ms": raw.get("first_frame_ms")})
        if program.measure and raw.get("stopped") and "last_line" in outcome["frames"]:
            end = time.localtime(raw["started_unix"] + raw["wall_ms"] / 1000)
            still = (end.tm_hour * 3600 + end.tm_min * 60 + end.tm_sec - outcome["frames"]["last_line"]) % 86400
            if FROZEN_MS / 1000 < still < 43200:
                outcome["frames"]["problem"] = f"it had stopped drawing {still:.0f} s before the end"
        if "problem" in outcome["frames"] and len(raw.get("windows_when_stopped", [])) > 1:
            sizes = ", ".join(f"{window['width']:.0f}x{window['height']:.0f}" for window in raw["windows_when_stopped"])
            outcome["frames"]["problem"] += f"; it had several windows open ({sizes}): was one a message that waits?"
        metrics.update(frames.metrics(outcome["frames"], bool(truth)))
        if "problem" in outcome["frames"]:
            outcome["reasons"].append(outcome["frames"]["problem"])
            outcome["passed"] = False
        tap.unlink(missing_ok=True)  # its times are in the results now
    if raw.get("target_seen"):  # else there is no telling its memory and time from its launcher's
        metrics["peak_memory_mib"] = {"value": raw["peak_memory_mib"], "unit": "MiB", "better": "lower"}
        # Only the program itself. What a runner spends on launching it is in the
        # `launch` program, and would otherwise be counted again in every other.
        metrics["cpu_ms"] = {"value": raw["target_cpu_ms"], "unit": "ms", "better": "lower"}
        metrics["cpu_with_runner_ms"] = {"value": raw["program_cpu_ms"] + raw["service_cpu_ms"], "unit": "ms", "better": "info"}
    if raw.get("launched") and program.launch_metric:
        metrics["launch_to_exit_ms"] = {"value": raw["wall_ms"], "unit": "ms", "better": "lower"}
    if "first_frame_ms" in raw:
        metrics["first_frame_ms"] = {"value": raw["first_frame_ms"], "unit": "ms", "better": "lower"}
    if "first_window_ms" in raw:
        metrics["first_window_ms"] = {"value": raw["first_window_ms"], "unit": "ms", "better": "lower"}
    api = outcome.get("frames", {}).get("api")
    drew = frames.renderer(api, raw.get("images", []))
    wrong = [reason for reason in (frames.wrong_renderer(drew, runner.given(api, program.arch, program.api)), frames.another_api(program.api, api, raw.get("images", []))) if reason]
    if wrong:
        outcome["reasons"] += wrong
        outcome["passed"] = False
    return {**raw, **outcome, "program": program.id, "arch": program.arch, "doubts": doubts(raw, on_mains), "log": stem,
            "renderer": drew, "loaded": frames.loaded(raw.get("images", [])), "translation": translation(raw, outcome)}


def translation(raw, outcome):
    """What ran the x86 code, from the kernel and the program, not from a label."""
    if not raw.get("target_seen"):
        return "unknown"
    seen = "Rosetta 2" if raw.get("translated") else "native process"
    brand = outcome["infos"].get("cpu_brand", "").strip()
    return f"{seen} ({brand})" if brand else seen


def run(agent, runners, programs, mode, rounds=None, seed=None, left_out=(), warm_up=True, say=print):
    settings = {**MODES[mode], **({} if warm_up else {"warm_up": 0})}
    rounds = rounds or settings["rounds"]
    seed = seed if seed is not None else secrets.randbelow(2**32)
    order = random.Random(seed)
    started = datetime.now(timezone.utc)
    folder = output_folder() / "results" / f"{started:%Y%m%d-%H%M%S}-{mode}"
    (folder / "logs").mkdir(parents=True)
    machine = host()
    result = {
        "lab": lab_version(), "started": started.isoformat(timespec="seconds"), "mode": mode, "scale": settings["scale"], "seed": seed, "rounds": rounds,
        "host": machine, "machine_before": agent.machine(timers=True), "programs": json.loads((output_folder() / "programs" / "hashes.json").read_text()),
        "external": {program.key: build.file_hash(program.executable) for program in programs if program.origin != "lab"},
        "runners": {}, "sessions": [], "runs": [],
    }
    state = result["machine_before"]
    awake = state["display_awake"] and not state["locked"]
    skipped = sorted({program.key for program in programs if program.needs_display}) if not awake else []
    if skipped:
        say(f"The screen is {'locked' if state['locked'] else 'asleep'}: nothing is shown, so these can't be measured: {', '.join(skipped)}")
        programs = [program for program in programs if not program.needs_display]
    result["skipped"] = {**{key: "windows were left out" for key in left_out}, **{key: "the screen was locked or asleep" for key in skipped}}
    for runner in runners:
        result["runners"][runner.id] = {"about": runner.about, "env": runner.env, **runner.prepare(agent)}
    places = {(runner.id, program.key): games.copy(program, runner) if program.game else program.executable for runner in runners for program in programs}
    began = time.monotonic()

    def save(complete):
        result["complete"], result["seconds"] = complete, time.monotonic() - began
        (folder / "results.new").write_text(json.dumps(result, indent=1) + "\n")
        (folder / "results.new").rename(folder / "results.json")

    save(False)
    try:
        for number in range(-settings["warm_up"], rounds):
            for runner in order.sample(runners, len(runners)):
                timers = agent.machine(timers=True)
                held = hold(agent, runner, folder / "logs" / f"r{number}-{runner.id}-services.stderr.txt")
                session = {"runner": runner.id, "round": number, "warm_up": number < 0, "machine": timers, **held}
                result["sessions"].append(session)
                if not held["ok"]:
                    say(f"{runner.id}: its services didn't start: {held.get('error')}")
                    continue
                for program in order.sample(programs, len(programs)):
                    stem = f"r{number}-{runner.id}-{program.id}-{program.arch}"
                    entry = measure(agent, runner, program, places[runner.id, program.key], settings["scale"], folder / "logs", stem, machine["on_mains"])
                    entry.update({"runner": runner.id, "round": number, "warm_up": number < 0})
                    result["runs"].append(entry)
                    if not entry["passed"]:
                        say(f"  FAILED {runner.id} {program.key}: {'; '.join(entry['reasons'])[:400]}")
                released = agent.ask({"do": "release"}, 60)
                session["released"] = released
                if released.get("stopped"):
                    say(f"  {runner.id}: had to stop {len(released['stopped'])} leftover processes")
                say(f"round {number + 1} of {rounds}: {runner.id}, {time.monotonic() - began:.0f} s in")
            done = number + settings["warm_up"] + 1
            left = (time.monotonic() - began) / done * (rounds + settings["warm_up"] - done)
            if left > 60:
                say(f"  about {left / 60:.0f} minutes to go")
            save(False)
        result["machine_after"] = agent.machine()
        save(True)
    except BaseException as error:
        result["stopped_by"] = f"{type(error).__name__}: {error}"
        save(False)
        raise
    return folder, result
