#!/usr/bin/env python3
"""Shows which code of a running Windows program takes the time: x86 modules, Mono methods, our own DLLs and macOS.

hot-code.py <wine> <prefix> <Program.exe> [seconds, default 5] [--rounds N] [--threads N, default 4] [--top N, default 25]
            [--read-only] [--precision SECONDS]
--rounds takes that many samples one after the other and reports on each, with the time of day.
Samples with /usr/bin/sample, then asks the program what the translated code was made from. Start it as the program runs,
from the same user. The names of Mono methods come from Mono itself, in a short-lived thread of the program. With --read-only nothing is
loaded into the program, and such methods stay without names.
--precision also shows with what x87 precision each thread computes; it stops no thread for that.
"""
import argparse, collections, os, pathlib, re, shutil, subprocess, sys, tempfile, time

HERE = pathlib.Path(__file__).resolve().parent
LLVM = pathlib.Path(os.environ.get("LLVM_MINGW", HERE.parents[3] / "toolchain/llvm-mingw")) / "bin"


def build(work):
    exe, dll = work / "guest-names.exe", work / "mono-names.dll"
    subprocess.run([LLVM / "x86_64-w64-mingw32-clang", "-O2", "-w", "-municode", "-o", exe, HERE / "guest-names.c"], check=True)
    subprocess.run([LLVM / "x86_64-w64-mingw32-clang", "-O2", "-w", "-shared", "-o", dll, HERE / "mono-names.c"], check=True)


def find_pid(program):
    lines = subprocess.run(["ps", "-Axo", "pid=,time=,command="], capture_output=True, text=True).stdout.splitlines()
    found = []
    for line in lines:
        pid, time, command = line.split(None, 2)
        if program.lower() in command.lower() and not re.search(r"hot-code|guest-names|wineserver|/bash|/zsh", command):
            minutes, seconds = time.rsplit(":", 1)
            found.append((sum(float(m) * 60 ** (i + 1) for i, m in enumerate(reversed(minutes.split(":")))) + float(seconds), int(pid)))
    if not found:
        sys.exit(f"{program} does not run")
    return max(found)[1]


def self_counts(text):
    """{thread: {(name, address): samples}} from the call graph, without the samples of callees. Names the threads that present."""
    threads, stack, current, presenting = {}, [], None, set()
    graph = text.split("Call graph:\n", 1)[1].split("\nTotal number", 1)[0]
    for line in graph.splitlines():
        m = re.match(r"^([ +!:|]*)(\d+) (.*)$", line)
        if not m:
            continue
        depth, count, rest = len(m[1]), int(m[2]), m[3]
        while stack and stack[-1][0] >= depth:
            stack.pop()
        if rest.startswith("Thread_"):
            thread = rest.split("  ")[0]
            current = threads.setdefault(thread, collections.Counter())
            stack = [(depth, None)]
            continue
        address = re.search(r"\[(0x[0-9a-f]+)", rest)
        name = re.sub(r"  \(in (.*?)\).*", r" (\1)", rest)
        if re.search(r"present|nextDrawable", name, re.I):
            presenting.add(thread)
        key = (name, int(address[1], 16) if address else 0)
        current[key] += count
        if stack and stack[-1][1]:
            current[stack[-1][1]] -= count
        stack.append((depth, key))
    return {k + (", presents" if k in presenting else ""): v for k, v in threads.items()}


IDLE = re.compile(r"^(read|mach_msg2_trap|__psynch|__semwait|__ulock|kevent|__select|poll|__workq|semaphore_|__recvmsg)")


def busy(thread):
    return sum(n for (name, _), n in thread.items() if n > 0 and not IDLE.match(name))


def look_up(a, work, addresses, names):
    """Adds what lies behind the addresses to names."""
    listing = work / "addresses.txt"
    listing.write_text("".join(f"{x:x}\n" for x in sorted(addresses - names.keys())))
    env = dict(os.environ, WINEPREFIX=os.path.abspath(a.prefix), WINEDEBUG="-all")
    dll = [] if a.read_only else ["Z:" + str(work / "mono-names.dll")]
    r = subprocess.run([a.wine, work / "guest-names.exe", a.program, "Z:" + str(listing), *dll],
                       env=env, stdout=subprocess.PIPE, text=True, timeout=120)
    if r.returncode:
        return False
    for line in listing.read_text(errors="replace").splitlines():
        host, guest, name = line.split("\t", 2)
        names[int(host, 16)] = name if name != "?" else ("unnamed x86 code" if int(guest, 16) else "FEX itself or unknown")
    return True


def show(a, threads, names):
    for thread, t in sorted(threads.items(), key=lambda x: -busy(x[1]))[:a.threads]:
        total, groups, code = busy(t), collections.Counter(), collections.Counter()
        if not total:
            continue
        for (name, address), n in t.items():
            if n <= 0 or IDLE.match(name):
                continue
            if not name.startswith("???"):
                groups["macOS and Wine: " + name.rsplit(" (", 1)[-1].rstrip(")")] += n
                code[name] += n
                continue
            name = names.get(address, "?")
            method = re.match(r"^\s*(.*?) (?:\(.*?\) )?(?:\+ 0x|\{|\[)", name)
            module = re.match(r"^([^+]+)\+([0-9a-f]+)( \(native\))?$", name)
            if module:
                groups[module[1] + (module[3] or " (x86)")] += n
                code[f"{module[1]}+{int(module[2], 16) & ~0xff:x}{module[3] or ''}"] += n
            else:
                groups[name if name.startswith(("FEX", "unnamed", "?")) else "Mono methods"] += n
                code[method[1] if method else name] += n
        print(f"\n{thread}: busy in {total} samples of {sum(n for n in t.values() if n > 0)}")
        for title, counter, top in ("where", groups, 12), ("what", code, a.top):
            print(f"  {title}")
            for name, n in counter.most_common(top):
                print(f"    {100 * n / total:5.1f} %  {name[:150]}")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("wine"); p.add_argument("prefix"); p.add_argument("program")
    p.add_argument("seconds", nargs="?", type=int, default=5)
    p.add_argument("--rounds", type=int, default=1)
    p.add_argument("--read-only", action="store_true")
    p.add_argument("--precision", type=int, default=0)
    p.add_argument("--threads", type=int, default=4); p.add_argument("--top", type=int, default=25)
    a = p.parse_args()
    work = pathlib.Path(tempfile.mkdtemp(prefix="hot-code-"))
    names, addresses, rounds = {}, set(), []
    try:
        build(work)
        pid = find_pid(a.program)
        report = work / "sample.txt"
        if a.precision:
            print(f"x87 precision, read {a.precision * 20} times:", flush=True)
            subprocess.run([a.wine, work / "guest-names.exe", a.program, "precision", str(a.precision)],
                           env=dict(os.environ, WINEPREFIX=os.path.abspath(a.prefix), WINEDEBUG="-all"), timeout=a.precision * 5 + 60)
        for i in range(a.rounds):
            start = time.strftime("%H:%M:%S")
            r = subprocess.run(["/usr/bin/sample", str(pid), str(a.seconds), "1", "-file", report], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            if r.returncode or not report.exists():
                print(f"no sample at {start}: has the program ended?")
                break
            threads = self_counts(report.read_text(errors="replace"))
            report.unlink()
            rounds.append((start, threads))
            addresses |= {k[1] for t in threads.values() for k, n in t.items() if n > 0 and k[0].startswith("???")}
            # Now and then, as the names are gone when the program ends.
            if (i % 6 == 5 or i == a.rounds - 1) and not look_up(a, work, addresses, names):
                print("the program has ended, so the names of its last samples are missing")
                break
    finally:
        shutil.rmtree(work)
    for start, threads in rounds:
        print(f"\n===== {start}, {a.seconds} s")
        show(a, threads, names)


main()
