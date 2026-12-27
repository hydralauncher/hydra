"""The report of a run: what passed, how the runners compare, and how far to
trust it. Says "not shown" whenever the runs don't settle something."""

from collections import defaultdict

from . import stats
from .idle import not_final

WORDS = {"faster": "**faster**", "slower": "**slower**", "same": "same", "unclear": "unclear", "too few": "too few runs"}


def number(value):
    size = abs(value)
    return f"{value:,.0f}" if size >= 1000 else f"{value:.1f}" if size >= 100 else f"{value:.2f}" if size >= 1 else f"{value:.3g}"


def table(header, rows):
    if not rows:
        return ["None.", ""]
    lines = ["| " + " | ".join(header) + " |", "|" + "|".join("---" for _ in header) + "|"]
    return lines + ["| " + " | ".join(str(cell).replace("|", "\\|") for cell in row) + " |" for row in rows] + [""]


def collect(result):
    """{(program, arch, metric): {"unit", "better", runner: [values]}} over the runs that passed."""
    metrics = {}
    for run in result["runs"]:
        if run["warm_up"] or not run["passed"]:
            continue
        for name, metric in run["metrics"].items():
            slot = metrics.setdefault((run["program"], run["arch"], name), {"unit": metric["unit"], "better": metric["better"], "values": defaultdict(list)})
            slot["values"][run["runner"]].append(metric["value"])
    cold = metrics.setdefault(("services", "-", "cold_start_ms"), {"unit": "ms", "better": "lower", "values": defaultdict(list)})
    for session in result["sessions"]:
        if session["ok"] and not session["warm_up"]:
            cold["values"][session["runner"]].append(session["ready_ms"])
    return metrics


def passes(result):
    """{(program, arch): {runner: (passed, total, reasons)}}, warm-up rounds included: a crash there is still a crash."""
    found = defaultdict(dict)
    for run in result["runs"]:
        if run.get("void"):
            continue
        good, total, reasons = found[run["program"], run["arch"]].get(run["runner"], (0, 0, []))
        found[run["program"], run["arch"]][run["runner"]] = (good + run["passed"], total + 1, reasons + run["reasons"])
    return found


def trust(result):
    runs = [run for run in result["runs"] if not run["warm_up"]]
    counts = defaultdict(int)
    for run in runs:
        for doubt in run["doubts"]:
            counts[doubt] += 1
    return runs, counts


def judge_parity(baseline, other, outcomes, verdicts, provisional, skipped):
    """What stands between `other` and a claim that it matches `baseline`."""
    against = []
    for (program, arch), by_runner in sorted(outcomes.items()):
        good, total, _ = by_runner.get(other, (0, 0, []))
        base_good, base_total, _ = by_runner.get(baseline, (0, 0, []))
        if good < total or not total:
            against.append(f"{program}/{arch} passed {good} of {total} times" + (f" ({baseline}: {base_good} of {base_total})" if base_good < base_total else ""))
    for word, text in (("slower", "slower on"), ("unclear", "not settled:"), ("too few", "too few runs for")):
        names = [verdict["name"] for verdict in verdicts if verdict["verdict"] == word]
        if names:
            against.append(f"{text} {len(names)} of {len(verdicts)} numbers" + (f" ({', '.join(names[:6])}{', …' if len(names) > 6 else ''})" if word == "slower" else ""))
    if skipped:
        against.append(f"not measured: {', '.join(sorted(skipped))}")
    if provisional:
        against.append("the numbers are provisional")
    return against


def unequal(result):
    """What a game said of its own settings, where the runners don't agree."""
    said = defaultdict(lambda: defaultdict(set))
    for run in result["runs"]:
        if "said" in run and run["passed"]:
            said[run["program"], run["arch"]][run["runner"]].update(run["said"] or ["nothing"])
    lines = []
    for (program, arch), by in sorted(said.items()):
        shared = set.intersection(*by.values())
        if any(words != shared for words in by.values()):
            lines.append(f"{program}/{arch}: " + "; ".join(f"{name} \"{', '.join(sorted(words - shared)) or 'nothing more'}\"" for name, words in by.items()))
    return lines


def loaded_table(result, runners):
    """Which renderer drew, by the files mapped into each process. Failed and
    warm-up runs count too: a wrong renderer there is still wrong."""
    seen = defaultdict(lambda: defaultdict(int))
    for run in result["runs"]:
        if run.get("images"):
            also = ", ".join(run.get("loaded", []))
            drew = run.get("renderer") or ("not known" + (f", loaded {also}" if also else "") if run.get("frames") else f"loaded {also}" if also else None)
            if drew:
                seen[run["program"], run["arch"], run["runner"]][drew] += 1
    keys = sorted({key[:2] for key in seen})
    if not keys:
        return []
    cell = lambda counts: ", ".join(f"{name} (×{count})" for name, count in sorted(counts.items(), key=lambda entry: -entry[1])) or "nothing seen"
    return ["## Renderers really loaded", "", "From the files mapped into the running process, not from what was asked for.", ""] + \
        table(["program", *runners], [[f"{program}/{arch}"] + [cell(seen.get((program, arch, runner), {})) for runner in runners] for program, arch in keys])


def write(folder, result):
    host, state = result["host"], result["machine_before"]
    runners = list(result["runners"])
    runs, doubts = trust(result)
    reasons = not_final(result)
    provisional = bool(reasons)
    metrics, outcomes = collect(result), passes(result)
    lines = ["# Compatibility lab", ""]
    lines.append(f"{result['started']}, `{result['mode']}`: {result['rounds']} rounds, seed {result['seed']}, {result['seconds']:.0f} s. "
                 f"{host['chip']}, {host['memory_gib']:.0f} GiB, macOS {host['macos']} ({host['build']}). "
                 f"Lab at {(result['lab']['commit'] or 'no commit')[:12]}{', with changes not committed' if result['lab']['changed'] else ''}.")
    lines.append("")
    if not provisional:
        lines += ["> **Final.** Enough full rounds, on a quiet Mac with its display on.", ""]
    else:
        foreign = sorted(run.get("foreign_cores", 0) for run in runs)
        busy = f" Other programs used {foreign[len(foreign) // 2]:.1f} cores in the median run ({foreign[0]:.1f} to {foreign[-1]:.1f})." if foreign else ""
        lines.append(f"> **Provisional, not final:** {'; '.join(reasons)}.{busy} The load average was {state['load'][0]:.0f} at the start. "
                     "For final numbers, run `lab full --when-idle`.")
        lines.append("")

    different = unequal(result)
    if different:
        lines += ["> **Don't compare these numbers.** By the game's own log, the runners didn't do the same work:", ""] + [f"- {line}" for line in different] + [""]

    lines += ["## Runners", ""]
    rows = []
    for name in runners:
        info = result["runners"][name]
        seen = sorted({run["translation"] for run in result["runs"] if run["runner"] == name and "(" in run["translation"]}) or \
            sorted({run["translation"] for run in result["runs"] if run["runner"] == name and run["translation"] != "unknown"})
        built = next((line for line in (info.get("buildinfo") or "").splitlines() if line.startswith("built=")), "")
        rows.append([name, info.get("version"), info.get("build") or built, ", ".join(seen) or "not seen", info.get("translation_declared"),
                     " ".join(f"{key}={value}" for key, value in info["env"].items()) or "none",
                     ", ".join(f"{layer['name']} {layer['build']}" for layer in info.get("renderers", [])) + (" (Direct3D 12: " + ", ".join(f"{layer['name']} {layer['build']}" for layer in info["renderers_for_direct3d_12"]) + ")" if info.get("renderers_for_direct3d_12") else "") or "its own choice", info.get("licence", "")])
    lines += table(["runner", "version", "build", "CPU translation seen", "declared", "variables", "renderers given", "licence"], rows)

    lines += ["## Does it work", "", "Times passed, of times run.", ""]
    rows = [[f"{program}/{arch}"] + [f"{by[name][0]}/{by[name][1]}" + ("" if by[name][0] == by[name][1] else " **fails**") if name in by else "not run" for name in runners]
            for (program, arch), by in sorted(outcomes.items())]
    lines += table(["program", *runners], rows)
    failures = [(f"{program}/{arch}", name, reason, by[name][2].count(reason)) for (program, arch), by in sorted(outcomes.items()) for name in runners if name in by
                for reason in dict.fromkeys(by[name][2])]
    if failures:
        lines += ["Failures:", ""] + [f"- {name}, {program}: {reason} (×{count})" for program, name, reason, count in failures] + [""]
    if result["skipped"]:
        for why in sorted(set(result["skipped"].values())):
            lines += [f"Not measured, because {why}: {', '.join(key for key, reason in result['skipped'].items() if reason == why)}.", ""]

    lines += loaded_table(result, runners)

    raced = {}
    for run in result["runs"]:
        if "stream_raced" in run["infos"]:
            raced.setdefault(f"{run['runner']} {run['arch']}", []).append([int(word) for word in run["infos"]["stream_raced"].split() if word.isdigit()])
    if raced:
        lines += ["Reordering can only show where two threads race. In the stream test of `atomics` the reader caught this share of its values as they arrived: " +
                  ", ".join(f"{name} {100 * sum(seen for seen, _ in counts) / sum(reads for _, reads in counts):.0f}%" for name, counts in sorted(raced.items())) + ".", ""]

    drawn = [run for run in result["runs"] if run.get("frames") and "average_ms" in run["frames"]]
    if drawn:
        rows = []
        for key in sorted({(run["program"], run["arch"], run["runner"]) for run in drawn}):
            own = [run for run in drawn if (run["program"], run["arch"], run["runner"]) == key and not run["warm_up"]]
            if not own:
                continue
            middle = lambda pick: sorted(pick(run) for run in own)[len(own) // 2]
            error = middle(lambda run: run["frames"].get("error_us", {}).get("median", -1))
            rows.append([f"{key[0]}/{key[1]}", key[2], ", ".join(sorted({run["renderer"] or "unknown" for run in own})), number(middle(lambda run: run["frames"]["average_fps"])),
                         number(middle(lambda run: run["frames"]["low_1_percent_fps"])), middle(lambda run: run["frames"]["stutters"]), f"{error:.1f} µs" if error >= 0 else "-", own[0]["frames"].get("source", "hook")])
        lines += ["## Frames", "", "Medians over the rounds, warm-up left out. Where there is a capture error, it is against the schedule that `framepace` keeps itself: "
                  "those programs judge the capture, not the runner. Games have none.", ""]
        lines += table(["program", "runner", "renderer seen", "average fps", "1% low fps", "stutters", "capture error", "measured by"], rows)

    if result["mode"] == "night":
        from . import night
        lines += night.table(result)

    baseline = runners[0]
    for other in runners[1:]:
        named = [(f"{program}/{arch} {name}", metric["better"], metric["values"].get(other, []), metric["values"].get(baseline, []))
                 for (program, arch, name), metric in sorted(metrics.items()) if metric["better"] != "info"]
        named = [entry for entry in named if entry[2] or entry[3]]
        verdicts = stats.compare(named)
        counts = defaultdict(int)
        for verdict in verdicts:
            counts[verdict["verdict"]] += 1
        against = judge_parity(baseline, other, outcomes, verdicts, provisional, result["skipped"]) + [f"not the same work: {line}" for line in different]
        lines += [f"## {other} against {baseline}", ""]
        lines.append(f"Of {len(verdicts)} numbers: " + ", ".join(f"{counts[word]} {word}" for word in WORDS if counts[word]) + ".")
        lines.append("")
        if against:
            lines += ["**Parity isn't shown:**", ""] + [f"- {reason}" for reason in against] + [""]
        else:
            lines += ["**Parity shown on these programs:** everything passed, and every number is the same or better.", ""]
        rows = []
        for verdict in verdicts:
            if verdict["verdict"] == "too few":
                continue
            low, high = verdict.get("interval99", (None, None))
            rows.append([verdict["name"], f"{verdict['ratio']:.2f}" if "ratio" in verdict else "-", f"{low:.2f} to {high:.2f}" if low else "-", WORDS[verdict["verdict"]]])
        if rows:
            lines += [f"Ratio of the medians, turned so that under 1 is better for {other}, with its 99% interval.", ""]
            lines += table(["number", "ratio", "99% interval", "verdict"], rows)

    lines += ["## Numbers", "", "Median over the rounds, and the variation between them (standard deviation over mean).", ""]
    rows = []
    for (program, arch, name), metric in sorted(metrics.items()):
        cells = []
        for runner in runners:
            values = metric["values"].get(runner)
            if not values:
                cells.append("-")
                continue
            told = stats.summary(values)
            cells.append(f"{number(told['median'])} ±{told['cv'] * 100:.0f}%")
        rows.append([f"{program}/{arch}", name, metric["unit"], {"lower": "lower", "higher": "higher"}.get(metric["better"], ""), *cells])
    lines += table(["program", "number", "unit", "better", *runners], rows)

    controls = [session["machine"]["timer_control"] for session in result["sessions"]]
    if controls:
        middle = lambda key: number(sorted(control[key] for control in controls)[len(controls) // 2])
        lines += [f"Timer control: in this run a native Mac thread woke {middle('sleep_1ms_late_us')} µs late from 1 ms and {middle('sleep_16ms_late_us')} µs late from 16 ms; "
                  f"a realtime thread {middle('realtime_1ms_late_us')} µs. Compare the `timer` program with that before blaming a runner.", ""]
    text = "\n".join(lines)
    (folder / "report.md").write_text(text)
    return text
