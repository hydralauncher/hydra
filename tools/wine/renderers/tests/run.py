#!/usr/bin/env python3
"""Runs the D3D test programs on an arm64 Wine, once per renderer.

  tests/run.py [--wine <folder>] [--only <text>] [--baseline] [--json <file>]
               [--windows [--fullscreen]]
  tests/run.py --caches [--only <text>]
  tests/run.py --lab
  tests/run.py --speed [--rounds <n>] [--full] [--only <text>] [--baseline] [--json <file>]

The Wine is never changed. A renderer is chosen as a launcher does it, from its
renderer.json with WINEDLLPATH_PREPEND (README.md, One renderer for each game).
A Wine that does not know that variable is cloned, on APFS without taking space,
and gets the renderer's DLLs put over its own. Prefixes and clones are under
build/renderers/tests.

A case passes when every check of its program passed and the renderer under test
was what answered: the headers of the D3D modules in the process have to be
those of the renderer's own files.

--windows adds the present-* programs. Without it nothing shows on the screen, so
only give it when nobody is working at the Mac. They keep a small window in front
for some seconds, without taking the focus; for them the frames that
reached macOS have to hold the program's pictures too (native/glass.m). If the Wine
brings libhydraframes.dylib, the frame record has to say the same.

--fullscreen adds the switch to full screen and back, which covers the screen for
a moment. It is refused unless the screen is locked, as someone may be using it, or
RENDERERS_SCREEN_FREE=1 says that nobody is.

From a shell without a graphics session, such as SSH or an agent's, --windows
has LaunchServices start this script again in the session of the logged-in user.

--speed runs the scenes of src/scene.cpp instead, renderer after renderer in each
round, and compares the medians. Their pictures are checked too. Numbers taken on
a busy Mac are marked as provisional.

--caches draws with new shaders, and checks that every renderer keeps its caches
in the folder that its renderer.json asks for, and a later build in another.

--lab writes programs.json and runners.json for the lab in hydra-mac/lab, which
measures from outside and compares with other Wines, and prints how to call it.

Exit code: 0 all cases passed, 1 some did
not, 2 nothing could be run.
"""

import argparse
import ctypes
import hashlib
import json
import os
import plistlib
import re
import shlex
import shutil
import signal
import statistics
import struct
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
ROOT = Path(os.environ.get("HYDRA_MAC", HERE.parents[3])).resolve()
BUILD = Path(os.environ.get("RENDERERS_BUILD", ROOT / "build/renderers"))
OUT = Path(os.environ.get("RENDERERS_OUT", ROOT / "out/renderers"))
# KosmicKrisp's switches, the only renderer setting of the caller that reaches the tests
KK_DEBUG = "MESA_KK_DEBUG"
WORK = BUILD / "tests"
SYSTEM = {"x86_64": ("aarch64-windows", "system32"), "i686": ("i386-windows", "syswow64")}

# renderer, Vulkan driver instead of the one in `needs`, tests
CASES = [
    ("mtld3d", None, [("d3d9", "x86_64"), ("d3d9", "i686"), ("fixed-d3d9", "x86_64"), ("fixed-d3d9", "i686"),
                      ("x87-d3d9", "i686"), ("x87-fixed-d3d9", "i686"),
                      ("swapchain-d3d9", "x86_64"), ("swapchain-d3d9", "i686"),
                      ("selfread-d3d9", "x86_64"), ("selfread-d3d9", "i686"), ("aliased-d3d9", "x86_64"), ("aliased-d3d9", "i686"),
                      ("asks-d3d9", "x86_64"), ("asks-d3d9", "i686")]),
    ("d9mt", None, [("d3d9", "x86_64"), ("fixed-d3d9", "x86_64"), ("swapchain-d3d9", "x86_64"), ("asks-d3d9", "x86_64")]),
    ("dxmt", None, [("d3d11", "x86_64"), ("d3d11", "i686"), ("x87-d3d11", "i686"), ("d3d12", "x86_64"),
                    ("swapchain-d3d11", "x86_64"), ("swapchain-d3d11", "i686"), ("swapchain-d3d12", "x86_64"),
                    ("siblings-d3d11", "x86_64"), ("siblings-d3d11", "i686"),
                    ("calls-d3d11", "x86_64"), ("calls-d3d11", "i686"),
                    ("burst-d3d11", "x86_64"), ("burst-d3d11", "i686"),
                    ("polls-d3d11", "x86_64"), ("polls-d3d11", "i686"), ("modern-d3d12", "x86_64"),
                    ("asks-d3d11", "x86_64"), ("asks-d3d11", "i686"),
                    ("video-d3d11", "x86_64"), ("video-d3d11", "i686"), ("movie-d3d11", "x86_64"), ("movie-d3d11", "i686"), ("shared-d3d11", "x86_64"), ("shared-d3d11", "i686"),
                    ("revoked-d3d11", "x86_64"), ("revoked-d3d11", "i686"), ("asks-d3d12", "x86_64")]),
    ("vkd3d-proton", None, [("d3d12", "x86_64"), ("modern-d3d12", "x86_64"), ("features-vulkan", "x86_64"), ("asks-d3d12", "x86_64"),
                            ("removed-d3d12", "x86_64"), ("shared-d3d12", "x86_64")]),
    ("dxvk", None, [("d3d9", "x86_64"), ("d3d9", "i686"), ("fixed-d3d9", "x86_64"), ("fixed-d3d9", "i686"),
                    ("x87-d3d9", "i686"), ("x87-fixed-d3d9", "i686"),
                    ("d3d11", "x86_64"), ("d3d11", "i686"), ("x87-d3d11", "i686"),
                    ("asks-d3d9", "x86_64"), ("asks-d3d9", "i686"), ("asks-d3d11", "x86_64"), ("asks-d3d11", "i686"),
                    ("video-d3d11", "x86_64"), ("video-d3d11", "i686"), ("movie-d3d11", "x86_64"), ("movie-d3d11", "i686")]),
]
# To compare with: Wine's own D3D, and the Vulkan renderers on MoltenVK. Neither
# counts for the exit code.
BASELINE = [
    ("wine", None, [("d3d9", "x86_64"), ("d3d9", "i686"), ("d3d11", "x86_64"), ("d3d11", "i686"), ("d3d12", "x86_64")]),
    ("vkd3d-proton", "moltenvk", [("d3d12", "x86_64")]),
    ("dxvk", "moltenvk", [("d3d9", "x86_64"), ("d3d11", "x86_64")]),
]
# What a test sets as a game's profile does.
SETTINGS = {"selfread-d3d9": {"MTLD3D_CONFIG_COLOR_COPYSELFREAD": "true"},
            "aliased-d3d9": {"MTLD3D_CONFIG_DEPTH_ALIASSAMESIZE": "true"}}
# Renderers take no drawable for a window that nobody can see, as behind a locked
# screen. This has them do it all the same, so that their frames can be looked at.
UNSEEN = {"mtld3d": {"MTLD3D_CONFIG_DEBUG_PRESENTOCCLUDED": "true"}}
# Checks that fail for a reason in README.md, Known failures. They do not fail a
# case, but passing does, so that this list stays true.
KNOWN = {"dxmt/d3d12-x86_64": {"feature_level_12_0"},
         # A stub in vkd3d-proton.
         "vkd3d-proton/d3d12-x86_64": {"atomic_copy"},
         # DXVK shares through Vulkan's external memory, which KosmicKrisp has not.
         "dxvk/movie-d3d11-x86_64": {"shared_handle"}, "dxvk/movie-d3d11-i686": {"shared_handle"}}
# The scenes for --speed: the first shader run meets shaders that no cache holds,
# the second those that another process has just drawn with.
SCENES = {"draws": [], "fill": [], "streaming": [], "compute": [], "shaders": [], "shaders-warm": ["--warm", "1"]}
HEADLINES = ["draws_frame_ms", "draws_record_ms", "fill_frame_ms", "streaming_frame_ms", "streaming_p99_ms", "compute_frame_ms",
             "shaders_total_ms", "shaders_longest_ms", "shaders_left_out", "shaders-warm_total_ms", "shaders-warm_longest_ms"]
# The DLL that has to come from the renderer, by test.
ANSWERS = {"d3d9": ["d3d9"], "d3d11": ["d3d11", "dxgi"], "d3d12": ["d3d12"],
           "vulkan": []}  # judge() looks at the driver

# winemac.drv starts only in the session of a logged-in user. The offscreen tests
# use Wine's null driver, which keeps windows in memory and shows none.
DISPLAY = subprocess.run(["/bin/launchctl", "managername"], capture_output=True, text=True).stdout.strip() == "Aqua"


def display_state():
    """What makes frame times mean nothing: "asleep", "locked", both or neither."""
    graphics = ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")
    found = ["asleep"] if graphics.CGDisplayIsAsleep(graphics.CGMainDisplayID()) else []
    root = subprocess.run(["/usr/sbin/ioreg", "-n", "Root", "-d1", "-a"], capture_output=True).stdout
    sessions = plistlib.loads(root).get("IOConsoleUsers", [])
    return found + (["locked"] if any(s.get("CGSSessionScreenIsLocked") for s in sessions) else [])


def in_graphics_session():
    """Runs this script again through LaunchServices and returns its exit code."""
    app, log, code = WORK / "Renderers.app", WORK / "run.log", WORK / "run.exit"
    shutil.rmtree(app, ignore_errors=True)
    code.unlink(missing_ok=True)
    log.write_text("")
    (app / "Contents/MacOS").mkdir(parents=True)
    (app / "Contents/Info.plist").write_bytes(plistlib.dumps({
        "CFBundleExecutable": "run", "CFBundleIdentifier": "gg.hydra.renderers-test", "CFBundlePackageType": "APPL", "LSUIElement": True}))
    names = [n for n in os.environ if n == KK_DEBUG or n.startswith(("RENDERERS_", "HYDRA_MAC"))]
    start = app / "Contents/MacOS/run"
    start.write_text("#!/bin/bash\n" + "".join(f"export {n}={shlex.quote(os.environ[n])}\n" for n in names)
                     + f"cd {shlex.quote(os.getcwd())}\n{shlex.join([sys.executable, '-u', *sys.argv])} > {shlex.quote(str(log))} 2>&1\n"
                     + f"echo $? > {shlex.quote(str(code))}\n")
    start.chmod(0o755)
    tail = subprocess.Popen(["/usr/bin/tail", "-f", str(log)])
    try:
        subprocess.run(["/usr/bin/open", "-g", "-n", "-W", str(app)], check=True)
        time.sleep(0.5)
    finally:
        tail.kill()
    return int(code.read_text()) if code.exists() else 2


def headers(path):
    """Timestamp and image size of a PE file, which its mapped image repeats."""
    data = path.read_bytes()[:4096]
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    return struct.unpack_from("<I", data, pe + 8)[0], struct.unpack_from("<I", data, pe + 24 + 56)[0]


def chosen(name, driver=None, caches=None):
    """A renderer's folders, driver and variables, with those of its `needs`.
    `caches` is the folder for one game's shader caches; each build of a renderer
    gets its own in there, which only has to exist."""
    order, found = [name] if name != "wine" else [], {}
    for one in order:
        found[one] = json.loads((OUT / one / "renderer.json").read_text())
        order += [need for need in found[one].get("needs", []) if need not in order]
    if driver:
        order = [one for one in order if "vulkan" not in found[one]] + [driver]
        found[driver] = json.loads((OUT / driver / "renderer.json").read_text())
    env = {}
    for one in order:
        env |= found[one].get("env", {})
        if "vulkan" in found[one]:
            env["VK_DRIVER_FILES"] = str(OUT / one / found[one]["vulkan"])
        if caches and "cache" in found[one]:
            folder = caches / f"{one}-{found[one]['build']}"
            folder.mkdir(parents=True, exist_ok=True)
            env |= {variable: os.path.normpath(folder / path) for variable, path in found[one]["cache"].items()}
    return order, env


class Wine:
    def __init__(self, name, driver, source, timeout, home=None):
        self.name = f"{name}+{driver}" if driver else name
        self.home, self.timeout = WORK / (home or self.name), timeout
        self.tree, self.prefix = source, self.home / "prefix"
        self.caches = self.home / "caches"
        shutil.rmtree(self.caches, ignore_errors=True)
        self.layers, extra = chosen(name, driver, self.caches)
        self.driver = next((one for one in self.layers if "VK_DRIVER_FILES" in extra and str(OUT / one) + "/" in extra["VK_DRIVER_FILES"]), None)
        folders = [OUT / one / "lib/wine" for one in self.layers if (OUT / one / "lib/wine").is_dir()]
        folders.append(WORK / "glass/lib/wine")
        self.dlls = {(f.parent.name, f.stem): f for folder in reversed(folders) for f in folder.glob("*/*.dll")}
        self.home.mkdir(parents=True, exist_ok=True)
        self.env = {k: v for k, v in os.environ.items() if k == KK_DEBUG or not re.match(r"WINE|DXMT|D9MT|MTLD3D|DXVK|VKD3D|MESA|MTL|VK_|DYLD", k)}
        self.env |= {
            "WINEPREFIX": str(self.prefix),
            "WINEDEBUG": "-all",
            # No Mono or Gecko prompt, and no entries for Finder.
            "WINEDLLOVERRIDES": "mscoree,mshtml,winemenubuilder.exe=",
            "VK_LOADER_DEBUG": "driver",
        } | extra
        ntdll = next(self.tree.rglob("aarch64-unix/ntdll.so"))
        self.cloned = b"WINEDLLPATH_PREPEND" not in ntdll.read_bytes()
        if self.cloned:
            self.clone(folders)
        elif folders:
            self.env["WINEDLLPATH_PREPEND"] = ":".join(map(str, folders))
        # The loader itself where there is one: bin/wine only starts it.
        self.loader = next(self.tree.rglob("aarch64-unix/wine.app/Contents/MacOS/wine"), self.tree / "bin/wine")

    def clone(self, folders):
        tree = self.home / "wine"
        shutil.rmtree(tree, ignore_errors=True)
        subprocess.run(["/bin/cp", "-cRp", str(self.tree), str(tree)], check=True)
        self.tree = tree
        # Mach9's switch between renderers, which would go past the DLLs laid here.
        for path in tree.rglob("compatdb.so"):
            path.unlink()
        libs = next(p for p in tree.rglob("aarch64-windows") if (p / "ntdll.dll").exists()).parent
        for folder in reversed(folders):
            for file in folder.glob("*/*"):
                target = libs / file.parent.name / file.name
                target.unlink(missing_ok=True)
                shutil.copy2(file, target)
        # Whatever this Wine was linked to, the loader or MoltenVK itself, becomes our
        # loader, which then takes the driver that VK_DRIVER_FILES names.
        if self.driver:
            for path in [*tree.rglob("libvulkan.1.dylib"), *tree.rglob("libMoltenVK.dylib")]:
                path.unlink()
                shutil.copy2(OUT / "kosmickrisp/lib/libvulkan.1.dylib", path)

    def run(self, *command, timeout=None, **env):
        process = subprocess.Popen(
            [self.loader, *command], env=self.env | env, cwd=self.prefix.parent, start_new_session=True,
            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        try:
            output, _ = process.communicate(timeout=timeout or self.timeout)
            return process.returncode, output.decode(errors="replace")
        except subprocess.TimeoutExpired:
            os.killpg(process.pid, signal.SIGKILL)
            self.stop()
            output, _ = process.communicate()
            return None, output.decode(errors="replace")

    def start(self, windowed):
        """Makes the prefix. Without WINEDLLPATH_PREPEND it needs the DLLs too that Wine has no placeholder for."""
        shutil.rmtree(self.prefix, ignore_errors=True)
        self.prefix.mkdir(parents=True)
        # wineboot has a window of its own, "The Wine configuration is being updated".
        hide = {} if windowed else {"WINEDLLOVERRIDES": self.env["WINEDLLOVERRIDES"].removesuffix("=") + ",winemac.drv="}
        code, output = self.run("wineboot", "-u", timeout=180, **hide)
        if code != 0:
            raise RuntimeError(f"wineboot gave {code}\n{output[-3000:]}")
        if not windowed:
            self.run("reg", "add", r"HKCU\Software\Wine\Drivers", "/v", "Graphics", "/d", "null", "/f")
        for (arch, _), file in self.dlls.items() if self.cloned else ():
            for pe_arch, folder in SYSTEM.values():
                target = self.prefix / "drive_c/windows" / folder / file.name
                if arch == pe_arch and file.suffix == ".dll" and target.parent.is_dir():
                    shutil.copy2(file, target)

    def stop(self):
        subprocess.run([self.tree / "bin/wineserver", "-k"], env=self.env, stdin=subprocess.DEVNULL,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)

    def end(self):
        """The logs stay. The prefix takes 1 GB, and every run makes a new one."""
        self.stop()
        subprocess.run([self.tree / "bin/wineserver", "-w"], env=self.env, stdin=subprocess.DEVNULL, timeout=30)
        shutil.rmtree(self.prefix, ignore_errors=True)


def read_glass(path):
    """The frames native/glass.m saw go to macOS, in order."""
    frames = []
    for line in path.read_text().splitlines() if path.exists() else []:
        if line.startswith("frame "):
            f = dict(part.split("=", 1) for part in line.split()[2:])
            frames.append({"n": int(line.split()[1]), "shown": float(f["shown"]), "size": f["size"], "sync": f["sync"], "space": f["space"], "window": f["window"] == "1",
                           "colors": [] if "?" in f["colors"] or f["colors"] == "-" else [bytes.fromhex(c) for c in f["colors"].split(",")]})
    return sorted(frames, key=lambda f: f["n"])


def judge_window(result, frames, asleep, unseen=False):
    """Were the program's pictures in what macOS was given, and shown?"""
    seen = {}
    for key, value in result["info"].items():
        if not key.startswith("shown."):
            continue
        size, colors = value.split()
        want = [bytes.fromhex(c) for c in colors.split(",")]
        same = [f for f in frames if f["colors"] and size in ("any", f["size"])
                and all(abs(a - b) <= 2 for x, y in zip(f["colors"], want) for a, b in zip(x, y))]
        name = key.split(".", 1)[1]
        seen[name] = {"frames": len(same), "in_window": sum(f["window"] for f in same), "on_display": sum(f["shown"] > 0 for f in same)}
        if not same:
            near = next((f for f in reversed(frames) if f["colors"]), None)
            result["failed"].append(f"glass_{name}: no {size} frame with its picture reached macOS" + (
                f"; the last one was {near['size']} {','.join(c.hex() for c in near['colors'])}" if near else ""))
        elif unseen:
            pass
        elif not seen[name]["in_window"]:
            result["failed"].append(f"glass_{name}: its frames were in no visible window")
        elif not asleep and not seen[name]["on_display"]:
            result["failed"].append(f"glass_{name}: none of its frames reached the display")
    result["glass"] = {"frames": len(frames), "on_display": sum(f["shown"] > 0 for f in frames), "steps": seen,
                       "spaces": sorted({f["space"] for f in frames})}
    if not seen:
        result["failed"].append("no picture was announced")


def judge_record(result, folder, program, renderer, glass, asleep):
    """Does the frame record (README.md) say what native/glass.m saw?"""
    files = sorted(folder.glob("*.jsonl"))
    lines = [json.loads(line) for file in files for line in file.read_text().splitlines()]
    kinds = [line["type"] for line in lines]
    if len(files) != 1 or kinds[:1] != ["start"] or kinds[-1:] != ["end"]:
        result["failed"].append(f"record: {len(files)} files, with {kinds[:1]} to {kinds[-1:]}")
        return
    start, end, seconds = lines[0], lines[-1], [line for line in lines if line["type"] == "second"]
    result["record"] = {"program": start.get("program"), "renderer": start["renderer"], "frames": end["frames"], "shown": end["shown"],
                        "hitches": end["hitches"], "gpu_ms": [line["gpu_ms"] for line in seconds], "sizes": sorted({f"{line['w']}x{line['h']}" for line in seconds})}
    for what, got, want in (("program", start.get("program"), program), ("renderer", start["renderer"], renderer),
                            ("sum of the seconds", sum(line["frames"] for line in seconds), end["frames"])):
        if got != want:
            result["failed"].append(f"record: the {what} is {got}, not {want}")
    # Glass looks at a frame a little later, and may miss the last ones of a program.
    if abs(end["frames"] - len(glass)) > 5 or (not asleep and not end["shown"]):
        result["failed"].append(f"record: {end['frames']} frames, {end['shown']} shown, but {len(glass)} were seen")


def judge(wine, test, arch, code, output, asleep=()):
    records = {"info": {}, "check": [], "metric": {}, "end": None}
    for kind, text in re.findall(r"^@lab (\w+) (\{.*\})\r?$", output, re.M):
        value = json.loads(text)
        if kind == "check":
            records[kind].append(value)
        elif kind == "info":
            records[kind][value["name"]] = value["value"]
        elif kind == "metric":
            records[kind][value["name"]] = value
        elif kind == "end":
            records[kind] = value
    known = KNOWN.get(f"{wine.name}/{test}-{arch}", set())
    failed = {c["name"]: c["got"] for c in records["check"] if not c["ok"]}
    result = {"exit": code, "info": records["info"], "metrics": records["metric"],
              "passed": [c["name"] for c in records["check"] if c["ok"]],
              "skipped": [f"{k[5:]}: {v}" for k, v in records["info"].items() if k.startswith("skip.")],
              "known": [f"{n}: {why}" for n, why in failed.items() if n in known],
              # Nothing paces the frames of a display that is off or locked.
              "unjudged": [f"{n}: {why}" for n, why in failed.items() if asleep and n.startswith("pacing_")]}
    result["failed"] = [f"{n}: {why}" for n, why in failed.items() if n not in known and not (asleep and n.startswith("pacing_"))]
    result["failed"] += [f"{c} passes now; take it out of KNOWN" for c in known if c in result["passed"]]
    if code is None:
        result["failed"].append("no answer in time")
    elif not records["end"] or records["end"]["checks"] != len(records["check"]):
        result["failed"].append(f"ended early, with exit code {code}")
    elif code and not failed:
        result["failed"].append(f"exit code {code}")
    proof = {}
    for key, value in records["info"].items():
        if not key.startswith("module."):
            continue
        module, (machine, stamp, size) = key[7:], re.findall(r"=(\w+)", value)
        file = wine.dlls.get((SYSTEM[arch][0], module))
        own = bool(file) and file.is_relative_to(OUT) and headers(file) == (int(stamp, 16), int(size, 16))
        proof[module] = {"machine": machine, "from": file.relative_to(OUT).parts[0] if own else "wine"}
    result["modules"] = proof
    if wine.layers:
        for module in ANSWERS[re.search(r"d3d\d+|vulkan", test)[0]]:
            if proof.get(module, {}).get("from") not in wine.layers:
                result["failed"].append(f"{module}.dll was not the renderer's")
    if wine.driver:
        drivers = set(re.findall(r"(\S*(?:kosmickrisp|MoltenVK)\.dylib)", output))
        result["vulkan"] = sorted(drivers)
        if not any(str(OUT / wine.driver) in d for d in drivers):
            result["failed"].append(f"the Vulkan driver was not {wine.driver}")
    return result


def crash_reports():
    return set((Path.home() / "Library/Logs/DiagnosticReports").glob("wine*.ips"))


def crashes(before):
    """Those of `crash_reports` that are new and name a library of the renderers or of
    the tests. Others may be of another Wine on this Mac."""
    time.sleep(5)  # macOS writes them a little later
    ours = {p.name for p in OUT.glob("*/lib/wine/aarch64-unix/*.so")} | {p.name for p in WORK.glob("glass/lib/wine/*/*.so")}
    for report in sorted(crash_reports() - before):
        names = set(re.findall(r'"name"\s*:\s*"([^"]+\.so)"', report.read_text(errors="replace")))
        yield report, sorted(names & ours)


def beside():
    """What lies in the programs' folder, a game's folder to the renderer, by name and content."""
    return {f.name for f in WORK.iterdir()} - {"run.log", "run.exit", "Renderers.app"}


def early_logs(wine):
    """Where does mtld3d report a crash that comes before Direct3DCreate9?"""
    failed, home = [], wine.home / "logs"
    shutil.rmtree(home, ignore_errors=True)
    (home / "there").mkdir(parents=True)
    before = beside()
    for arch in SYSTEM:
        for name in ("there", "not yet", None):
            folder = name and home / name
            # Without Wine's debugger, whose window nobody would answer.
            more = {"WINEDLLOVERRIDES": wine.env["WINEDLLOVERRIDES"] + ";winedbg.exe=d"}
            more |= {"MTLD3D_CONFIG_LOG_DIR": f"Z:{folder}"} if folder else {}
            code, output = wine.run(str(WORK / f"early-d3d9-{arch}.exe"), **more)
            found = [f for f in home.rglob("*") if f.is_file()]
            text = "".join(f.read_text(errors="replace") for f in found)
            what = f"early crash of {arch}, {f'logs in {name!r}' if name else 'no folder for logs'}"
            if code in (None, 0, 3, 4):
                failed.append(f"{what}: the program did not crash, exit code {code}")
            if [f.parent for f in found] != ([folder] if folder else []):
                failed.append(f"{what}: the files are {[str(f.relative_to(home)) for f in found]}")
            if "FATAL: code=0x00000000c0000374" not in (text if folder else output):
                failed.append(f"{what}: no report")
            for file in found:
                file.unlink()
    if beside() != before:
        failed.append(f"beside the program: {', '.join(sorted(beside() - before))}")
    return failed


def caches(args):
    """Do the shader caches land where renderer.json puts them, for each build apart?"""
    def held(folder):
        # By content: the time of a file that was mapped, as Mesa's index, changes later.
        return {str(f.relative_to(folder)): (f.stat().st_size, hashlib.sha256(f.read_bytes()).digest()) for f in folder.rglob("*") if f.is_file()}

    count = broken = 0
    for name, driver, tests in CASES:
        test, arch = next((t for t in tests if t[1] == "x86_64" and args.only in f"{name}/caches-{t[0]}-{t[1]}"), (None, None))
        if not test:
            continue
        wine, failed = Wine(name, driver, args.wine.resolve(), args.timeout), []
        count += 1
        try:
            wine.start(False)

            def draw(*more):
                code, output = wine.run(str(WORK / f"scene-{test}-{arch}.exe"), "--scene", "shaders", *more)
                r = judge(wine, f"scene-{test}", arch, code, output)
                failed.extend(r["failed"])
                return r["metrics"]["shaders_total_ms"]["value"] if "shaders_total_ms" in r["metrics"] else 0

            before = beside()
            times = [draw(), draw("--warm", "1")]
            first = {f: held(f) for f in wine.caches.iterdir()}
            # An update: the same variables, with other folders.
            for folder in first:
                later = folder.with_name(folder.name + "-next")
                later.mkdir()
                wine.env |= {k: v.replace(str(folder), str(later)) for k, v in wine.env.items() if v.startswith(str(folder))}
            times.append(draw("--warm", "1"))
            for folder, kept in first.items():
                now = held(folder)
                changed = [f for f in now | kept if now.get(f) != kept.get(f)]
                # vkd3d-proton takes only dxgi.dll from DXVK, which compiles nothing.
                if name == "vkd3d-proton" and folder.name.startswith("dxvk-"):
                    continue
                if not kept:
                    failed.append(f"{folder.name} is empty")
                if changed:
                    failed.append(f"{folder.name} was written to by another build: {', '.join(changed[:3])}")
                if not held(folder.with_name(folder.name + "-next")):
                    failed.append(f"{folder.name}-next is empty")
            if beside() != before:
                failed.append(f"written beside the program: {', '.join(sorted(beside() - before))}")
            if name == "mtld3d":
                failed += early_logs(wine)
        finally:
            wine.end()
        broken += bool(failed)
        print(f"{'FAIL' if failed else 'pass'}  {name}/caches-{test}-{arch}  new shaders {times[0]:.0f} ms, again {times[1]:.0f} ms, after an update {times[2]:.0f} ms")
        for folder, files in first.items():
            print(f"        {folder.name}: {len(files)} files, {sum(size for size, _ in files.values()) / 1024:.0f} KB")
        for line in failed:
            print(f"        FAIL {line}", flush=True)
    return 1 if broken else 0 if count else 2


def for_lab(folder, wine):
    """The scenes and the renderers, as hydra-mac/lab/tools/wine/lab takes them."""
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    programs, runners = [], []
    for api in ("d3d9", "d3d11", "d3d12"):
        exe = {lab: os.path.relpath(WORK / f"scene-{api}-{arch}.exe", folder) for lab, arch in (("x86_64", "x86_64"), ("i386", "i686"))
               if any((api, arch) in tests for _, _, tests in CASES)}
        for scene, more in SCENES.items():
            if scene != "compute" or api != "d3d9":
                programs.append({"id": f"{api}-{scene}", "exe": exe, "args": ["--scene", scene.split("-")[0], *more], "timeout_s": 120,
                                 "checks": {"shaders": 3, "shaders-warm": 4}.get(scene, 2), "about": f"{api}, offscreen: {scene}"})
    for name, _, tests in CASES:
        layers, env = chosen(name, caches=folder / "caches" / name)
        env["WINEDLLPATH_PREPEND"] = ":".join(str(OUT / one / "lib/wine") for one in layers if (OUT / one / "lib/wine").is_dir())
        runners.append({"id": name, "kind": "wine", "root": str(wine.resolve()), "env": env, "about": "for " + ", ".join(sorted({t for t, _ in tests}))})
    (folder / "programs.json").write_text(json.dumps({"programs": programs}, indent=2) + "\n")
    (folder / "runners.json").write_text(json.dumps({"runners": runners}, indent=2) + "\n")
    print("A renderer only answers for the APIs in its `about`; Wine's own D3D serves the others. So, for each API:")
    for api in ("d3d9", "d3d11", "d3d12"):
        print(f"  lab full --manifest {folder}/programs.json --runners {folder}/runners.json --arch x86_64"
              + "".join(f" --runner {n}" for n, _, tests in CASES if (api, "x86_64") in tests)
              + "".join(f" --program {p['id']}" for p in programs if p["id"].startswith(api + "-")))
    return 0


def load_average():
    return round(os.getloadavg()[0], 1)


def busy():
    """What else takes the Mac's time: compilers and other Wines."""
    names = subprocess.run(["/bin/ps", "-Ao", "comm="], capture_output=True, text=True).stdout.splitlines()
    return sorted({n for n in (Path(line).name for line in names) if re.match(r"(clang|cc1|ld|ninja|make|cargo|rustc|swift-frontend)\b", n)})


def speed(args, cases):
    """The scenes, `rounds` times over, each renderer once a round, so that a
    change in the Mac's load meets all of them."""
    started, wines, values, results, broken = time.strftime("%Y-%m-%dT%H:%M:%S"), {}, {}, {}, False
    print(f"Load average {load_average()} on {os.cpu_count()} cores; building: {', '.join(busy()) or 'nothing'}")
    loads, builders = [load_average()], set(busy())
    try:
        for name, driver, tests in cases:
            scenes = [(t, a, s) for t, a in tests if t in ANSWERS for s in SCENES if (s != "compute" or t != "d3d9") and args.only in f"{name}/scene-{t}-{s}-{a}"]
            if scenes:
                wine = Wine(name, driver, args.wine.resolve(), args.timeout)
                wines[wine.name] = wine, scenes
                wine.start(False)
        for number in range(args.rounds):
            for name, (wine, scenes) in wines.items():
                for test, arch, scene in scenes:
                    key = f"{name}/scene-{test}-{scene}-{arch}"
                    if results.get(key, {}).get("failed"):
                        continue
                    more = ["--scale", "full"] if args.full else []
                    code, output = wine.run(str(WORK / f"scene-{test}-{arch}.exe"), "--scene", scene.split("-")[0], *SCENES[scene], *more)
                    (wine.home / f"scene-{test}-{scene}-{arch}.log").write_text(output)
                    results[key] = r = judge(wine, f"scene-{test}", arch, code, output)
                    for metric, m in r["metrics"].items():
                        metric = metric.replace("shaders_", f"{scene}_")
                        values.setdefault((test, arch, metric), {}).setdefault(name, []).append(m["value"])
                    if r["failed"]:
                        broken = True
                        print(f"FAIL  {key}")
                        for line in r["failed"]:
                            print(f"        {line}")
                    builders |= set(busy())
                    loads.append(load_average())
            print(f"round {number + 1} of {args.rounds}, load average {loads[-1]}", flush=True)
    finally:
        for wine, _ in wines.values():
            wine.end()
    provisional = max(loads) > os.cpu_count() / 2 or bool(builders)
    for test, arch in sorted({k[:2] for k in values}):
        names = [n for n in wines if any((test, arch, m) in values and n in values[test, arch, m] for m in HEADLINES)]
        print(f"\n{test} {arch}, median (lowest to highest) of {args.rounds}" + (", PROVISIONAL" if provisional else ""))
        print(f"  {'':<24}" + "".join(f"{n:>28}" for n in names))
        for metric in HEADLINES:
            row = values.get((test, arch, metric), {})
            if row:
                cells = [f"{statistics.median(row[n]):.2f} ({min(row[n]):.2f} to {max(row[n]):.2f})" if n in row else "-" for n in names]
                print(f"  {metric:<24}" + "".join(f"{c:>28}" for c in cells))
    if args.json:
        build = args.wine / "BUILDINFO"
        args.json.write_text(json.dumps({
            "started": started, "wine": build.read_text().splitlines() if build.exists() else str(args.wine), "rounds": args.rounds,
            "scale": "full" if args.full else "quick", "load_average": loads, "builders": sorted(builders), "provisional": provisional,
            "metrics": [{"test": t, "arch": a, "metric": m, "values": v} for (t, a, m), v in values.items()], "results": results}, indent=2) + "\n")
    return 1 if broken else 0 if values else 2


def report(name, r):
    # A case that only found out that it cannot run has shown nothing.
    word = "FAIL" if r["failed"] else "pass" if r["passed"] or r["known"] or r["unjudged"] else "skipped"
    print(f"\n{word}  {name}  {len(r['passed'])} checks passed, {len(r['failed'])} failed, {r['seconds']} s")
    for key in ("adapter", "feature_level", "shader_model", "tiers", "wave_size", "output", "output_description_us"):
        if key in r["info"]:
            print(f"        {key}: {r['info'][key]}")
    print("        modules: " + ", ".join(f"{m} {v['machine']} from {v['from']}" for m, v in r["modules"].items()))
    for key, m in r["metrics"].items():
        print(f"        {key}: {m['value']:.2f} {m['unit']}")
    if "record" in r:
        print(f"        record: {json.dumps(r['record'])}")
    if "glass" in r:
        print(f"        glass: {r['glass']['frames']} frames, {r['glass']['on_display']} on the display; "
              + ", ".join(f"{k} {v['frames']}/{v['on_display']}" for k, v in r["glass"]["steps"].items()))
    for kind, word in (("failed", "FAIL"), ("known", "known failure"), ("unjudged", "not judged"), ("skipped", "SKIP")):
        for line in r[kind]:
            print(f"        {word} {line}")
    sys.stdout.flush()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--wine", type=Path, default=ROOT / "out/wine-arm64")
    parser.add_argument("--only", default="", help="cases whose name, such as dxmt/d3d11-i686, holds this text")
    parser.add_argument("--baseline", action="store_true", help="also run what the renderers are compared with")
    parser.add_argument("--json", type=Path, help="write the results there")
    parser.add_argument("--timeout", type=int, default=90, help="seconds for one program")
    parser.add_argument("--windows", action="store_true", help="also the tests that open windows on the screen")
    parser.add_argument("--fullscreen", action="store_true", help="also switch to full screen, if the screen is locked or free")
    parser.add_argument("--speed", action="store_true", help="compare the renderers' speed instead")
    parser.add_argument("--caches", action="store_true", help="check where the shader caches and mtld3d's crash reports go instead")
    parser.add_argument("--lab", action="store_true", help="write the scenes and renderers for hydra-mac/lab instead")
    parser.add_argument("--rounds", type=int, default=3, help="how often, with --speed")
    parser.add_argument("--full", action="store_true", help="longer scenes, for numbers to rely on")
    args = parser.parse_args()
    if args.speed:
        return speed(args, CASES + (BASELINE if args.baseline else []))
    if args.lab:
        return for_lab(WORK / "lab", args.wine)
    if args.caches:
        return caches(args)
    windowed = args.windows
    if windowed and not DISPLAY:
        return in_graphics_session()
    if not (args.wine / "bin/wine").exists():
        print(f"no Wine at {args.wine}", file=sys.stderr)
        return 2
    info = args.wine / "BUILDINFO"
    print(f"Wine: {args.wine}\nDisplay driver: {'winemac' if windowed else 'null'}")
    if os.environ.get(KK_DEBUG):
        print(f"{KK_DEBUG}: {os.environ[KK_DEBUG]}")
    asleep = display_state() if windowed else []
    if asleep:
        print(f"The display is {' and '.join(asleep)}: pacing cannot be judged")
    if info.exists():
        print("".join(f"  {line}\n" for line in info.read_text().splitlines()[:8]), end="")

    results, broken, crashed = {}, 0, crash_reports()
    recorded = any(args.wine.rglob("aarch64-unix/libhydraframes.dylib"))
    for case in CASES + (BASELINE if args.baseline else []):
        name, driver, tests = case
        label = f"{name}+{driver}" if driver else name
        if windowed:
            tests = tests + [(f"present-{t}", arch) for t, arch in tests if t in ANSWERS]
            # The last one, since it changes the DPI of the prefix.
            tests += [("remade-vulkan", "x86_64")] if name == "vkd3d-proton" else []
            # Those that bring a surface of their own must not meet winemac.drv's.
            tests = [t for t in tests if not t[0].startswith("swapchain-")]
        tests = [t for t in tests if args.only in f"{label}/{t[0]}-{t[1]}"]
        if not tests:
            continue
        counts = case in CASES
        try:
            wine = Wine(name, driver, args.wine.resolve(), args.timeout)
        except FileNotFoundError as error:
            print(f"\n{label}: not built: {error.filename}")
            broken += counts
            continue
        try:
            wine.start(windowed)
            for test, arch in tests:
                presents, unseen, more, options = test.startswith("present-"), test.startswith("swapchain-"), dict(SETTINGS.get(test, {})), []
                glass = wine.home / f"{test}-{arch}.glass"
                glass.unlink(missing_ok=True)
                asleep = display_state() if presents else []
                if presents or unseen:
                    more |= {"RENDERERS_GLASS": str(glass), "RENDERERS_GLASS_COLORS": "1"}
                    more |= UNSEEN.get(name, {}) if asleep or unseen else {}
                    options = ["--fullscreen", "yes"] if args.fullscreen and ("locked" in asleep or os.environ.get("RENDERERS_SCREEN_FREE") == "1") else []
                record = wine.home / "frames"
                if presents and recorded:
                    shutil.rmtree(record, ignore_errors=True)
                    record.mkdir()
                    more["HYDRA_FRAME_LOG"] = str(record)
                if test == "remade-vulkan":
                    wine.run("reg", "add", r"HKCU\Control Panel\Desktop", "/v", "LogPixels", "/t", "REG_DWORD", "/d", "192", "/f")
                    wine.stop()
                started, before = time.monotonic(), beside()
                code, output = wine.run(str(WORK / f"{test}-{arch}.exe"), *options, **more)
                (wine.home / f"{test}-{arch}.log").write_text(output)
                asleep = asleep or (display_state() if presents else [])
                r = judge(wine, test, arch, code, output, asleep)
                if presents:
                    r["display"] = asleep or ["on"]
                    judge_window(r, read_glass(glass), asleep)
                    if recorded:
                        judge_record(r, record, f"{test}-{arch}.exe", wine.driver or name, read_glass(glass), asleep)
                if unseen:
                    judge_window(r, read_glass(glass), [], True)
                if beside() != before:
                    r["failed"].append(f"written beside the program: {', '.join(sorted(beside() - before))}")
                r["seconds"] = round(time.monotonic() - started, 1)
                results[f"{label}/{test}-{arch}"] = r
                broken += counts and bool(r["failed"])
                report(f"{label}/{test}-{arch}", r)
        except (RuntimeError, subprocess.SubprocessError) as error:
            print(f"\nFAIL  {label}: {error}")
            broken += counts
        finally:
            wine.end()
    # Without Wine, on the driver itself.
    for native, tests in (("allocators", "given_back"), ("pipelines", "shared_and_right")):
        label = f"kosmickrisp/{native}-arm64"
        if args.only not in label or windowed:
            continue
        started = time.monotonic()
        done = subprocess.run([WORK / native, OUT / "kosmickrisp/lib/libvulkan_kosmickrisp.dylib"],
                              capture_output=True, text=True, timeout=args.timeout)
        said = (done.stdout + done.stderr).strip().splitlines()
        results[label] = r = {
            "exit": done.returncode, "info": {}, "metrics": {}, "modules": {}, "known": [], "unjudged": [], "skipped": [],
            "passed": [] if done.returncode else [tests], "failed": said if done.returncode else [],
            "seconds": round(time.monotonic() - started, 1)}
        broken += bool(r["failed"])
        report(label, r)
    for report_file, names in crashes(crashed):
        print(f"\n{'FAIL  ' if names else 'note  '}crash report {report_file}, {', '.join(names) or 'no library of the renderers'}")
        broken += bool(names)
    if args.json:
        args.json.write_text(json.dumps({"wine": str(args.wine), "programs": {
            p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(WORK.glob("*.exe"))}, "results": results}, indent=2) + "\n")
    print(f"\n{'some cases failed' if broken else 'all cases passed' if results else 'no such case'}")
    return 1 if broken else 0 if results else 2


if __name__ == "__main__":
    sys.exit(main())
