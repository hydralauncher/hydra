"""Decides whether a run passed. Nothing passes by default: the exit code, the
records, the nonce, the number of checks and the two clocks must all agree."""

import json

# The guest's clock against the host's, over a phase long enough to compare. The
# host stamps a line when it reads it, so a busy machine adds a few milliseconds.
CLOCK_SLACK_MS = 20
CLOCK_SLACK_SHARE = 0.05
PHASE_MIN_MS = 100
FROZEN_MS = 5000  # a game that draws nothing for so long has hung


def records(lines):
    """The @lab records among a run's lines, as (host ms, kind, value)."""
    found, broken = [], 0
    for at, line in lines:
        line = line.strip()
        if not line.startswith("@lab "):
            continue
        kind, _, rest = line[5:].partition(" ")
        try:
            found.append((at, kind, json.loads(rest) if rest else {}))
        except ValueError:
            broken += 1
    return found, broken


def clock_faults(found):
    faults, begun = [], {}
    for at, kind, value in found:
        if kind != "phase":
            continue
        if value["at"] == "begin":
            begun[value["name"]] = (at, value["qpc_us"])
        elif value["name"] in begun:
            host_from, guest_from = begun.pop(value["name"])
            host, guest = at - host_from, (value["qpc_us"] - guest_from) / 1000
            if max(host, guest) >= PHASE_MIN_MS and abs(host - guest) > max(CLOCK_SLACK_MS, host * CLOCK_SLACK_SHARE):
                faults.append(f"{value['name']} took {host:.0f} ms by the Mac's clock and {guest:.0f} ms by the program's")
    return faults


CRASHES = {0xC0000005: "access violation", 0xC000001D: "illegal instruction", 0xC0000094: "division by zero", 0xC00000FD: "stack overflow", 0xC0000135: "a DLL is missing",
           0xC0000139: "a DLL lacks a function", 0xC0000142: "a DLL didn't load", 0xC0000374: "heap corruption", 0xC0000409: "it ended itself after an error",
           0xE06D7363: "C++ exception", 0x80000003: "breakpoint", 0x40000015: "abort"}


def ending(raw):
    """How a program ended, with the whole Windows exit code where there is one."""
    said = [line.split()[-1] for _, line in raw.get("lines", []) if line.startswith("@tap exit ")]
    if not said:
        return f"signal {raw['signal']}" if "signal" in raw else f"exit code {raw.get('exit_code')}"
    code = int(said[-1], 16)
    return f"a crash: {CRASHES[code]} ({code:08x})" if code in CRASHES else f"exit code {code:#x}" if code > 0xFFFF else f"exit code {code}"


def before_the_end(program, raw):
    began, what = ("first_window_ms", "window") if program.hud else ("first_frame_ms", "frame")
    if began not in raw:
        return "before it showed a window" if program.hud else "before it drew anything"
    return f"{(raw['wall_ms'] - raw[began]) / 1000:.0f} s after its first {what}, not {program.measure[1]}"


def judge(program, raw, nonce, scale):
    """Returns {"passed", "reasons", "metrics", "infos", "checks", "frames"}."""
    reasons, metrics, infos, checks, frames = [], {}, {}, {}, []
    result = {"passed": False, "reasons": reasons, "metrics": metrics, "infos": infos, "checks": checks, "frames_truth_us": frames}
    if not raw.get("launched"):
        reasons.append(f"it didn't start: {raw.get('error', 'no reason given')}")
        return result
    if raw.get("opened_a_window"):
        reasons.append("it opened a window in a run without windows, so it was ended")
    if raw.get("timed_out"):
        reasons.append(f"it was still running after {program.timeout} s")
    if "signal" in raw:
        reasons.append(f"its launcher was killed by signal {raw['signal']}")
    if not raw.get("target_seen") and (program.stop_after or program.measure):
        reasons.append("the program itself never appeared")
    if raw.get("left_running"):
        reasons.append("its launcher ended and left it running")
    if raw.get("crash") and not raw.get("stopped"):
        # The exit code alone isn't enough: with a debugger attached, Hydra's
        # builds up to next5 ended a crashed program with a random one, 0 included.
        reasons.append(f"it crashed: {raw['crash']}")
    if program.measure:
        if raw.get("timed_out"):
            pass
        elif raw.get("game_over") and not raw.get("crash") and raw.get("exit_code") == program.expect_exit:
            result["void"] = True  # says nothing about the runner
            reasons.append(f"the match was over {before_the_end(program, raw)}: the test is too short, and this is no crash")
        elif not raw.get("stopped"):
            reasons.append(f"it ended by itself, {ending(raw)}, {before_the_end(program, raw)}")
        elif raw.get("still_for_ms", 0) > FROZEN_MS:
            reasons.append(f"it had stopped drawing {raw['still_for_ms'] / 1000:.0f} s before the end")
    elif program.stop_after:
        if not raw.get("stopped"):
            reasons.append(f"it ended by itself before {program.stop_after} s, with exit code {raw.get('exit_code')}")
    elif "exit_code" in raw and raw["exit_code"] != program.expect_exit:
        reasons.append(f"exit code {raw['exit_code']}, not {program.expect_exit}")
    if program.window and "first_window_ms" not in raw:
        reasons.append("no window appeared")
    if program.protocol == "lab":
        judge_records(program, raw, nonce, scale, result)
    result["passed"] = not reasons
    return result


def judge_records(program, raw, nonce, scale, result):
    reasons, metrics, checks = result["reasons"], result["metrics"], result["checks"]
    found, broken = records(raw["lines"])
    if broken:
        reasons.append(f"{broken} unreadable records")
    begins = [value for _, kind, value in found if kind == "begin"]
    ends = [value for _, kind, value in found if kind == "end"]
    if not found:
        reasons.append("it reported nothing")
        return
    if len(begins) != 1:
        reasons.append(f"{len(begins)} begin records, not 1")
    elif (begins[0].get("nonce"), begins[0].get("scale"), begins[0].get("arch")) != (nonce, scale, program.arch):
        reasons.append("the begin record is from another run, size or architecture")
    if len(ends) != 1:
        reasons.append(f"{len(ends)} end records, not 1")
    count = 0
    for _, kind, value in found:
        if kind == "check":
            count += 1
            checks[value["name"]] = {"ok": value["ok"], "got": value["got"], "want": value["want"]}
            if not value["ok"]:
                reasons.append(f"{value['name']}: {value['got']}, not {value['want']}")
            elif value["got"] != value["want"]:
                reasons.append(f"{value['name']} says it is right, and isn't: {value['got']}, not {value['want']}")
        elif kind == "metric":
            metrics[value["name"]] = {"value": value["value"], "unit": value["unit"], "better": value["better"]}
        elif kind == "info":
            result["infos"][value["name"]] = value["value"]
        elif kind == "frames":
            result["frames_truth_us"].extend(value["us"])
    if count != program.checks:
        reasons.append(f"{count} checks, not {program.checks}")
    if ends:
        if ends[0].get("nonce") != nonce:
            reasons.append("the end record is from another run")
        if ends[0].get("checks") != count or ends[0].get("failed") != sum(not check["ok"] for check in checks.values()):
            reasons.append("the end record's totals don't match the checks")
    reasons.extend(clock_faults(found))
