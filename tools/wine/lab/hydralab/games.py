"""Installed games. The lab never downloads, signs in to or changes one: each
runner plays a copy of the folder (an APFS clone, which takes no space), so that
neither finds what the other left behind. Settings and saved games stay in the
runner's prefix.

A game with an anti-cheat is never started here. Capturing frames means a DLL in
the game's process, which such software is made to punish."""

import os
import re
import shutil
import subprocess
from pathlib import Path

from . import HERE, LabError, WORKSPACE, output_folder

LEAST_FREE = 15 * 2**30

# Files and folders that anti-cheats install with a game.
ANTI_CHEATS = {
    "Easy Anti-Cheat": r"easyanticheat|eos_ac|^eac_|start_protected_game", "BattlEye": r"battleye|^be(client|service|server|daisy)(_x64)?\.", "EA AntiCheat": r"eaanticheat",
    "PunkBuster": r"punkbuster|^pb(cl|sv|ag)\.|^pbsvc|^pnkbstr", "nProtect GameGuard": r"gameguard|^gamemon|npggnt", "XIGNCODE3": r"xigncode|^x3\.xem|xhunter",
    "Denuvo Anti-Cheat": r"denuvo.*anti.?cheat", "Vanguard": r"^vgk\.|^vgc\.", "Ricochet": r"ricochet|^randgrid", "HackShield": r"hackshield|^ehsvc",
    "Anti-Cheat Expert": r"anticheatexpert|^ace-|^sguard", "NetEase": r"neac(client|safe)", "mhyprot": r"mhyprot", "FACEIT": r"faceit", "Hyperion": r"^hyperion.*\.dll",
    "an anti-cheat": r"anti.?cheat",
}


def anti_cheats(folder, harmless=()):
    """{name: file} for what is in the folder, but for the files in `harmless`."""
    found = {}
    for place, folders, files in os.walk(folder):
        for name in folders + files:
            if str(Path(place, name).relative_to(folder)) in harmless:
                continue
            for maker, pattern in ANTI_CHEATS.items():
                if re.search(pattern, name, re.I):
                    found.setdefault(maker, str(Path(place, name).relative_to(folder)))
                    break
    return found


def refuse_anti_cheat(name, folder, harmless=()):
    found = anti_cheats(folder, harmless)
    if found:
        raise LabError(f"{name} has " + " and ".join(f"{maker} ({file})" for maker, file in found.items()) + ". The lab doesn't start games with an anti-cheat")


def check(entry, origin):
    stated = entry["game"].get("anti_cheat", {})
    if stated.get("value") != "none" or not stated.get("source"):
        raise LabError(f"{origin}: {entry['id']}: say in \"game\" that its anti_cheat is \"none\", and the source. The lab starts no other games")
    if not entry["game"].get("folder"):
        raise LabError(f"{origin}: {entry['id']}: \"game\" needs the folder it is installed in")
    window = entry.get("measure_s", [0, 1])
    windows = [window.get(arch) for arch in entry.get("exe", {})] if isinstance(window, dict) else [window]
    if not all(isinstance(one, list) and len(one) == 2 and 0 <= one[0] < one[1] for one in windows):
        raise LabError(f"{origin}: {entry['id']}: measure_s is [from, to] in seconds after its first frame, or one for each architecture")


def source(entry):
    """Where it is installed: build/lab/games or build/games, unless the path is whole."""
    name = entry["game"]["folder"]
    places = [Path(name)] if name.startswith("/") else [output_folder() / "games" / name, WORKSPACE / "build/games" / name]
    for place in places:
        if place.is_dir():
            return place
    raise LabError(f"{entry['id']} isn't installed: no folder {' or '.join(map(str, places))}")


def manifest(name):
    path = HERE / "games" / "run" / f"{name}.json"
    if not path.exists():
        known = sorted(entry.stem for entry in path.parent.glob("*.json") if "." not in entry.stem)
        raise LabError(f"no game called {name}; there are {', '.join(known)}")
    return path


def settle_files(program, place):
    """The settings that the lab gives a game, in its copy. Before every start, because
    games write into them: after a hang Warzone notes "OpenGL crashed" and takes Vulkan
    from then on, so one failure would look like all the later ones as well."""
    for name, own in program.entry.get("files", {}).items():
        (place / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(Path(program.origin).parent / own, place / name)


def duplicate(installed, place):
    """Copies the folder, also when it is a link to another disk (-H): a copy of the link
    would be the installed game itself, and the lab writes into its copies. Between two
    disks nothing can be cloned, so there the copy needs real space."""
    if installed.stat().st_dev != place.parent.stat().st_dev:
        size = sum(Path(folder, name).lstat().st_size for folder, _, files in os.walk(installed) for name in files)
        if shutil.disk_usage(place.parent).free - size < LEAST_FREE:
            raise LabError(f"a copy of {installed} takes {size / 2**30:.0f} GiB, and that would leave too little space on this disk")
    made = subprocess.run(["/bin/cp", "-cRHp", str(installed), str(place)], capture_output=True, text=True)
    if made.returncode:
        raise LabError(f"copying {installed}: {made.stderr.strip()[-300:]}")
    if place.is_symlink():
        raise LabError(f"{place} is a link and no copy")


def copy(program, runner):
    """A fresh copy for this runner. Returns the program's path in it."""
    installed = source(program.entry)
    place = output_folder() / "games" / "played" / runner.id / program.id
    if place.exists():
        shutil.rmtree(place)
    place.parent.mkdir(parents=True, exist_ok=True)
    duplicate(installed, place)
    settle_files(program, place)
    return place / program.executable.relative_to(installed)


def to_play(program, runner):
    """A copy that stays, with what the player changes in it. Returns the program's path."""
    installed = source(program.entry)
    place = output_folder() / "games" / "play" / runner.id / program.entry["game"]["folder"]
    if not place.exists():
        place.parent.mkdir(parents=True, exist_ok=True)
        half = place.with_name(place.name + ".new")
        shutil.rmtree(half, ignore_errors=True)
        duplicate(installed, half)
        half.rename(place)
    return place / program.executable.relative_to(installed)


def root(program, executable):
    """The folder of a runner's copy, from its program's path in there."""
    return Path(str(executable)[:-len(str(program.executable.relative_to(source(program.entry))))])


def keep_logs(program, executable, runner, since, folder, stem):
    """Copies what the game wrote about this run. Returns the copies' names."""
    here = root(program, executable)
    kept = []
    for pattern in program.logs:
        place, _, rest = pattern.partition("/")
        bases = [here] if place == "game" else sorted((runner.folder / "drive_c/users").glob("*"))
        for base in bases:
            for path in sorted(base.glob(rest)):
                if path.is_file() and path.stat().st_mtime >= since - 1 and path.stat().st_size < 50_000_000 and len(kept) < 20:
                    name = f"{stem}.{path.name}"
                    shutil.copyfile(path, folder / name)
                    kept.append(name)
    return kept
