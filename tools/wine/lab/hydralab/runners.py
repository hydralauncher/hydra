"""What can run a Windows program. A runner says how to start one, where its
processes live, and exactly which build it is; the lab treats them all alike."""

import hashlib
import json
import os
import plistlib
import pwd
import re
import shutil
import subprocess
from pathlib import Path

from . import HERE, LabError, output_folder, renderers


def clean_environment():
    """The same for every runner, whoever starts the lab and from wherever."""
    user = pwd.getpwuid(os.getuid())
    temp = subprocess.run(["/usr/bin/getconf", "DARWIN_USER_TEMP_DIR"], capture_output=True, text=True).stdout.strip()
    return {"HOME": user.pw_dir, "USER": user.pw_name, "LOGNAME": user.pw_name, "TMPDIR": temp or "/tmp",
            "PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "LANG": "en_US.UTF-8", "SHELL": "/bin/zsh"}


class Runner:
    def __init__(self, entry):
        self.entry = entry
        self.id = entry["id"]
        self.env = entry.get("env", {})
        self.about = entry.get("about", "")

    def environment(self, extra=None, without=(), api=None):
        return {**clean_environment(), **self.env, **(extra or {})}

    def missing(self):
        """Why it can't run, or None."""

    def given(self, api, arch, wanted=None):
        """The renderers the lab gave a program that wants the API `wanted` for what
        it presents with, `api`; empty if the runner chooses by itself."""
        return set()

    def guard(self):
        """What its commands begin with, before the runner's own program."""
        return []

    no_windows = False  # someone is using the Mac: the agent ends what shows a window

    def request(self, **more):
        """What the agent needs to know to tell this runner's processes."""
        return {"root": self.root, "prefix": str(self.folder), "no_windows": self.no_windows, **more}

    def settle(self, agent, within=15):
        """Waits for its processes to end, and stops what doesn't."""
        return agent.ask({"do": "clear", **self.request(within_s=within)}, within)["stopped"]

    def prepare(self, agent):
        """Makes its prefix if there is none, and returns what the results should
        say about it. Called once before a session."""


def installed(name):
    """An app by its path, or by its name from the places where people put apps.
    The user's own folder comes first, as it does for macOS."""
    places = [Path(name)] if name.startswith("/") else [Path.home() / "Applications" / name, Path("/Applications") / name]
    return next((path for path in places if path.exists()), places[0])


# CrossOver tries to change things inside its own app, such as hard links to its loader.
# macOS refuses that to whatever isn't CrossOver itself, holds the lab's agent responsible
# and tells the user (it seems once for each build of the agent) that "labagent" was kept
# from modifying apps. This rule refuses first, so macOS is never asked. CrossOver is
# refused either way, and nobody has to allow the lab anything. macOS still notes a
# check when CrossOver's scripts start; that one shows the user nothing.
LEAVE_THE_APP_ALONE = '(version 1)(allow default)(deny file-write* file-link (subpath (param "APP")))'


class CrossOver(Runner):
    """CrossOver through its own command-line tools, in a bottle of the lab's.

    Its trial seems to be counted for each bottle, so the lab never makes a
    bottle again once it had one: that would renew the trial. It asks CrossOver
    for the licence state before every session and stops when it isn't valid."""

    def __init__(self, entry):
        super().__init__(entry)
        self.app = installed(entry["app"])
        self.root = str(self.app) + "/"
        self.tools = self.app / "Contents/SharedSupport/CrossOver/bin"
        self.bottle = entry["bottle"]
        if not self.bottle.startswith("hydra-lab-"):
            raise LabError(f"{self.id}: the lab only uses bottles named hydra-lab-…")

    def missing(self):
        return None if self.app.exists() else f"{self.app.name} isn't in ~/Applications or /Applications"

    @property
    def folder(self):
        return Path.home() / "Library/Application Support/CrossOver/Bottles" / self.bottle

    @property
    def made_marker(self):
        return output_folder() / "bottles" / f"{self.bottle}.json"

    def tool(self, *arguments, timeout=300):
        return subprocess.run([*self.guard(), *(str(part) for part in arguments)], capture_output=True, text=True, timeout=timeout, env=self.environment())

    def guard(self):
        return ["/usr/bin/sandbox-exec", "-D", f"APP={self.app.resolve()}", "-p", LEAVE_THE_APP_ALONE]

    def prepare(self, agent):
        if not self.folder.exists():
            if self.made_marker.exists():
                raise LabError(f"the bottle {self.bottle} is gone. The lab won't make another: that could renew CrossOver's trial. "
                               f"Decide what to do, then delete {self.made_marker}")
            made = self.tool(self.tools / "cxbottle", "--bottle", self.bottle, "--create", "--template", "win10_64", "--description", "Hydra lab")
            if made.returncode:
                raise LabError(f"cxbottle: {made.stderr.strip() or made.stdout.strip()}")
        if not self.made_marker.exists():
            self.made_marker.parent.mkdir(parents=True, exist_ok=True)
            self.made_marker.write_text(json.dumps({"bottle": self.bottle, "app": str(self.app)}) + "\n")
        self.settle(agent)
        # Without --verbose a failure says nothing, so keep its whole answer.
        state = self.tool(self.tools / "wine", "--bottle", self.bottle, "--demo-status", timeout=60)
        said = (state.stdout.strip() or state.stderr.strip()).splitlines()
        licence = said[-1] if said else "no answer"
        days = re.search(r"\((\d+) days? remaining\)", licence)
        if re.search("expired", licence, re.I) or (days and int(days.group(1)) <= 0):
            raise LabError(f"CrossOver says its licence isn't valid ({licence}). The lab stops here and doesn't work around it")
        if state.returncode or not said:
            raise LabError(f"CrossOver didn't say whether its licence is valid ({licence}, exit code {state.returncode}), so the lab doesn't use it")
        self.quiet_crashes(agent)
        info = plistlib.loads((self.app / "Contents/Info.plist").read_bytes())
        version = self.tool(self.tools / "wine", "--version", timeout=60).stdout
        fields = dict(line.split(": ", 1) for line in version.splitlines() if ": " in line)
        settings = (self.folder / "cxbottle.conf").read_text(errors="replace")
        section = settings.split("[EnvironmentVariables]", 1)
        variables = [line.strip() for line in section[1].splitlines() if line.strip().startswith('"')] if len(section) == 2 else []
        return {"version": fields.get("Product Version", info.get("CFBundleShortVersionString")), "build": fields.get("Build Tag"),
                "licence": licence, "app": str(self.app), "bottle": self.bottle, "template": "win10_64", "bottle_variables": variables, "translation_declared": "Rosetta 2"}

    def quiet_crashes(self, agent):
        """Wine shows a crash in a window and waits for someone to close it. Turned
        off in the lab's own prefixes, so that a crash ends the program."""
        self.tool(self.tools / "wine", "--bottle", self.bottle, "--no-gui", "reg", "add", r"HKCU\Software\Wine\WineDbg", "/v", "ShowCrashDialog", "/t", "REG_DWORD",
                  "/d", "0", "/f", timeout=120)
        self.settle(agent)

    def command(self, executable, arguments, without=()):
        overrides = ["--dll", ";".join(f"{name}=d" for name in without)] if without else []  # its wine drops the variable
        return [*self.guard(), str(self.tools / "wine"), "--bottle", self.bottle, "--no-gui", "--no-update", *overrides, "--wait", str(executable), *arguments]


DRIVERS = r"HKCU\Software\Wine\Drivers"


class Wine(Runner):
    """A Wine built into one folder: ours, or any other."""

    def __init__(self, entry):
        super().__init__(entry)
        folder = os.environ.get("HYDRA_LAB_RUNTIME") if self.id.startswith("hydra") else None
        self.build = (Path(folder) if folder else HERE / entry["root"]).resolve()
        self.root = str(self.build) + "/"
        self.folder = output_folder() / "prefixes" / f"hydra-lab-{self.id}"
        self.renderers = entry.get("renderers", [])
        self.for_12 = entry.get("d3d12", [])
        self.layers, self.layers_12 = [], []

    def layers_for(self, api):
        """As the app does: a Direct3D 12 game gets its own renderers, because
        those of the others can't share a process with them."""
        return self.layers_12 if api == "Direct3D 12" and self.layers_12 else self.layers

    def given(self, api, arch, wanted=None):
        return renderers.given(self.layers_for(wanted), api, arch, wanted)

    def missing(self):
        if not self.build.exists():
            return f"nothing at {self.build} yet"
        if not self.loader():
            return f"no bin/wine in {self.build}"
        try:
            self.layers = renderers.layers(self.renderers, renderers.installed())
            self.layers_12 = renderers.layers(self.for_12, renderers.installed())
        except LabError as error:
            return str(error)
        return None

    def loader(self):
        return next((path for path in (self.build / "bin/wine", self.build / "bin/wine64") if path.exists()), None)

    def environment(self, extra=None, without=(), api=None):
        layers = self.layers_for(api)
        return {**self.bare_environment(extra, without), **(renderers.environment(layers) if layers else {})}

    def bare_environment(self, extra=None, without=()):
        """Without the renderers. The app makes a prefix like this, because it
        outlives the choice."""
        return {**super().environment(extra), "WINEPREFIX": str(self.folder), "WINEDEBUG": self.env.get("WINEDEBUG", "-all,err+all"),
                "WINEDLLOVERRIDES": ";".join([self.env.get("WINEDLLOVERRIDES", "winemenubuilder.exe=d"), *(f"{name}=d" for name in without)])}

    def prepare(self, agent):
        # A new build updates the prefix at its first start, with a box on the
        # screen. Do it here, on Wine's null display driver, so that it shows
        # nothing and isn't measured.
        made_by, new = self.folder / "hydra-lab-build.txt", not (self.folder / "system.reg").exists()
        if new or not made_by.exists() or made_by.read_text() != self.edition():
            self.folder.mkdir(parents=True, exist_ok=True)
            self.settle(agent)
            self.use_null_display()
            errors = output_folder() / "prefixes" / f"{self.folder.name}.log"
            made = agent.ask({"do": "run", **self.request(), "argv": [str(self.loader()), "wineboot", "--init" if new else "-u"],
                              "env": self.bare_environment(None, ["mscoree", "mshtml"]),  # else it asks to download Mono and Gecko
                              "stderr": str(errors), "marker": "wineboot", "executable": "wineboot.exe", "timeout_ms": 240000}, 240)
            if made.get("exit_code") != 0:
                how = f"was killed by signal {made['signal']}" if "signal" in made else "was still running after 240 s" if made.get("timed_out") else "opened a window" if made.get("opened_a_window") else made.get("error") or f"ended with exit code {made.get('exit_code')}"
                if new:
                    shutil.rmtree(self.folder)  # a half-made prefix would look finished next time
                raise LabError(f"{self.id}: it can't {'make' if new else 'update'} a prefix: wineboot {how}. Its messages: {errors}")
            waited = subprocess.run([str(self.build / "bin/wineserver"), "-w"], env=self.bare_environment(), capture_output=True, timeout=120)
            if waited.returncode:
                raise LabError(f"{self.id}: wineserver -w failed after making the prefix")
            subprocess.run([str(self.loader()), "reg", "add", r"HKCU\Software\Wine\WineDbg", "/v", "ShowCrashDialog", "/t", "REG_DWORD", "/d", "0", "/f"],
                           env=self.bare_environment(), capture_output=True, timeout=120)
            shown = subprocess.run([str(self.loader()), "reg", "delete", DRIVERS, "/v", "Graphics", "/f"], env=self.bare_environment(), capture_output=True, timeout=120)
            if shown.returncode:
                raise LabError(f"{self.id}: the prefix would stay without a display: reg delete failed")
            made_by.write_text(self.edition())
        self.settle(agent)
        note = self.build / "BUILDINFO"
        info = note.read_text(errors="replace") if note.exists() else None
        version = subprocess.run([str(self.loader()), "--version"], env=self.bare_environment(), capture_output=True, text=True, timeout=60)
        described = subprocess.run(["/usr/bin/file", "-b", str(self.loader())], capture_output=True, text=True).stdout.strip()
        return {"version": version.stdout.strip(), "buildinfo": info, "loader": described, "prefix": str(self.folder),
                "sha256": self.fingerprint(),
                "renderers": [{"name": manifest["name"], "build": manifest.get("build")} for _, manifest in self.layers],
                "renderers_for_direct3d_12": [{"name": manifest["name"], "build": manifest.get("build")} for _, manifest in self.layers_12], "translation_declared": translation_in(info)}

    def edition(self):
        """Changes when Wine would update the prefix: it goes by the time of
        wine.inf, which also tells a build that replaced another in its place."""
        return f"{self.build} {(self.build / 'share/wine/wine.inf').stat().st_mtime_ns}"

    def use_null_display(self):
        """Written into the registry's file, because any Wine program that could
        write it would start the update first. Wine merges repeated keys."""
        registry = self.folder / "user.reg"
        if not registry.exists():
            registry.write_text("WINE REGISTRY Version 2\n;; All keys relative to \\\\User\\\\S-1-5-21-0-0-0-1000\n")
        with registry.open("a") as file:
            file.write('\n[Software\\\\Wine\\\\Drivers]\n"Graphics"="null"\n')

    def fingerprint(self):
        """One hash for the files that make this build what it is."""
        total = hashlib.sha256()
        for pattern in ("bin/*", "lib/wine/*-unix/*.so", "lib/wine/*-windows/ntdll.dll", "lib/wine/*-windows/*fex*", "lib/wine/*-windows/*cpu*"):
            for path in sorted(self.build.glob(pattern)):
                if path.is_file():
                    total.update(str(path.relative_to(self.build)).encode() + b"\0" + hashlib.sha256(path.read_bytes()).digest())
        return total.hexdigest()

    def command(self, executable, arguments, without=()):
        return [str(self.loader()), str(executable), *arguments]


def translation_in(info):
    if not info:
        return "not declared"
    line = next((line.strip() for line in info.splitlines() if re.search(r"fex|box64|translat|emulat", line, re.I)), None)
    return line or "not declared"


KINDS = {"crossover": CrossOver, "wine": Wine}


def load(path=None):
    entries = json.loads(Path(path or HERE / "runners.json").read_text())["runners"]
    return {entry["id"]: KINDS[entry["kind"]](entry) for entry in entries}


def pick(names, path=None):
    """The runners asked for, or every one that is there. `name@2` is the same
    runner under a second name: comparing it with itself shows the noise."""
    known = load(path)
    if not names:
        return [runner for runner in known.values() if not runner.entry.get("only_asked") and not runner.missing()]
    chosen = []
    for name in names:
        base = name.split("@", 1)[0]
        if base not in known:
            raise LabError(f"no runner called {base}; there are {', '.join(known)}")
        runner = load(path)[base]
        if runner.missing():
            raise LabError(f"{base}: {runner.missing()}")
        runner.id = name
        chosen.append(runner)
    return chosen
