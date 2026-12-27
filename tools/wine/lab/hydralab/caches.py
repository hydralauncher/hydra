"""Empty shader caches for a first start, without losing anybody's.

Three kinds of cache would make a first start warm:

- Our renderers' own: the app names a folder for them, and so does the lab, one
  for each program.
- CrossOver's DXMT and D3DMetal keep a folder for each program's name in the
  user's cache folder.
- Metal keeps one for each app that loads it, for every game together: CrossOver's
  wineloader, and our Wine.

The last two may hold what the user's own games compiled. So they are moved aside
once, before anything runs, and put back at the end. A journal says what is where:
after a crash, the next run or `lab put-caches-back` returns them first.

Out of reach: Rosetta's translations and the file cache, which only root can empty.
Neither favours our side: Rosetta only serves CrossOver."""

import json
import shutil
import subprocess
from pathlib import Path

from . import LabError, output_folder

APPS = {"crossover": ["com.codeweavers.CrossOver.wineloader"], "wine": ["gg.hydralauncher.hydra.wine", "org.winehq.wine"]}
BY_NAME = ("dxmt", "d3dm")


def user_caches():
    said = subprocess.run(["/usr/bin/getconf", "DARWIN_USER_CACHE_DIR"], capture_output=True, text=True).stdout.strip()
    if not said:
        raise LabError("macOS didn't say where the user's caches are")
    return Path(said)


class Caches:
    def __init__(self, programs, runners, base=None, store=None):
        self.base = base or user_caches()
        self.store = store or output_folder() / "caches"
        self.kept, self.journal = self.store / "kept", self.store / "journal.json"
        self.names = {program.key: program.executable.name for program in programs}
        self.kinds = {runner.id: runner.entry["kind"] for runner in runners}

    def shared(self, kind=None, name=None):
        """The places in the user's cache folder: of one kind of runner and one program, or all."""
        kinds = [kind] if kind else sorted(set(self.kinds.values()))
        names = [name] if name else sorted(set(self.names.values()))
        apps = [app for one in kinds for app in APPS[one]]
        # Our renderers get a folder of the lab's, so the folders by name are CrossOver's.
        return apps + ([f"{folder}/{one}" for folder in BY_NAME for one in names] if "crossover" in kinds else [])

    def __enter__(self):
        self.put_back()
        places = [place for place in self.shared() if (self.base / place).exists()]
        self.kept.mkdir(parents=True)
        self.journal.write_text(json.dumps({"base": str(self.base), "all": self.shared(), "kept": places}))
        for place in places:
            (self.kept / place).parent.mkdir(parents=True, exist_ok=True)
            (self.base / place).rename(self.kept / place)
        return self

    def __exit__(self, *_):
        self.put_back()

    def put_back(self):
        """Drops what the lab's runs left, and returns what was there before them."""
        if not self.journal.exists():
            return 0
        noted = json.loads(self.journal.read_text())
        base = Path(noted["base"])
        for place in noted["all"]:
            kept = self.kept / place
            # Named in the journal but not moved yet: it is still the user's.
            if place in noted["kept"] and not kept.exists():
                continue
            shutil.rmtree(base / place, ignore_errors=True)
            if kept.exists():
                (base / place).parent.mkdir(parents=True, exist_ok=True)
                kept.rename(base / place)
        shutil.rmtree(self.kept, ignore_errors=True)
        self.journal.unlink()
        return len(noted["kept"])

    def own(self, runner, program):
        return self.store / "own" / runner.id / f"{program.id}-{program.arch}"

    def empty(self, runner, program):
        """Before a first start. Only what this run of the lab made can be there."""
        for place in self.shared(self.kinds[runner.id], self.names[program.key]):
            shutil.rmtree(self.base / place, ignore_errors=True)
        shutil.rmtree(self.own(runner, program), ignore_errors=True)
        for pattern in program.entry.get("own_folders", []):
            for user in (runner.folder / "drive_c/users").glob("*"):
                shutil.rmtree(user / pattern, ignore_errors=True)

    def variables(self, runner, program):
        """As the app does: each renderer is told where its cache is."""
        if self.kinds[runner.id] != "wine":
            return {}
        folder, found = self.own(runner, program), {}
        folder.mkdir(parents=True, exist_ok=True)
        for _, manifest in runner.layers_for(program.api):
            found.update({name: f"{folder}/" if value == "." else f"{folder}/{value}" for name, value in manifest.get("cache", {}).items()})
        return found
