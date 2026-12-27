"""Checks that a macOS app bundle is self-contained. For every Mach-O in it:

- arm64 only, and built for no newer macOS than the bundle's minimum;
- every library it links is the system's or resolves inside the bundle, and
  no search path (LC_RPATH) leaves it;
- its string table is 8-byte aligned (dyld refuses a library whose isn't,
  and rustc's own strip step breaks that: see package-macos.sh);
- it names no Homebrew, MacPorts or other given build folder.

No file may be a link (the updater refuses links in the zip), except in Hydra's
Wine, whose links have to stay inside it, and the Info.plist needs its keys. Prints what is wrong; exits 1 then.

Usage: python3 -I check-macos-bundle.py <Hydra.app> [<build folder> ...]
"""

from __future__ import annotations

import os
import plistlib
import re
import subprocess
import sys

MAGICS = (b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe", b"\xca\xfe\xba\xbf", b"\xce\xfa\xed\xfe")
SYSTEM = ("/usr/lib/", "/System/Library/")
PACKAGE_FOLDERS = ("/opt/homebrew", "/usr/local/Cellar", "/usr/local/opt", "/opt/local")
REQUIRED_KEYS = (
    "CFBundleIdentifier",
    "CFBundleExecutable",
    "CFBundleIconFile",
    "CFBundleShortVersionString",
    "CFBundleVersion",
    "CFBundleURLTypes",
    "LSMinimumSystemVersion",
)


def is_macho(path: str) -> bool:
    with open(path, "rb") as f:
        return f.read(4) in MAGICS


def tool(*command: str) -> str:
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout


def number(version: str) -> tuple[int, ...]:
    parts = [int(part) for part in version.split(".")]
    return tuple(parts + [0] * (3 - len(parts)))


def load_commands(path: str) -> list[dict[str, str]]:
    commands: list[dict[str, str]] = []
    for line in tool("otool", "-l", path).splitlines():
        if line.startswith("Load command"):
            commands.append({})
        elif commands:
            key, _, value = line.strip().partition(" ")
            commands[-1].setdefault(key, value.strip())
    return commands


def named(value: str) -> str:
    """`@rpath/x.dylib (offset 24)` without the offset."""
    return re.sub(r" \(offset \d+\)$", "", value)


def check_macho(path: str, app: str, executable: str, minimum: str, folders: list[str]):
    archs = tool("lipo", "-archs", path).split()
    if archs != ["arm64"]:
        yield f"architectures {archs}"
        return
    commands = load_commands(path)
    kinds = {}
    for command in commands:
        kinds.setdefault(command.get("cmd"), []).append(command)
    here = os.path.dirname(path)
    # a tool in the bundle is its own process, with itself as the executable
    main = path if "LC_ID_DYLIB" not in kinds else executable

    def expand(value: str) -> str:
        value = value.replace("@executable_path", os.path.dirname(main))
        return os.path.normpath(value.replace("@loader_path", here))

    def inside(value: str) -> bool:
        return value.startswith(app + os.sep)

    rpaths = [named(c["path"]) for c in kinds.get("LC_RPATH", [])]
    for rpath in rpaths:
        if not rpath.startswith("@") or not inside(expand(rpath) + os.sep):
            yield f"search path {rpath}"
    if main == executable and path != executable:
        # a library also searches the executable's paths
        for command in load_commands(executable):
            if command.get("cmd") == "LC_RPATH":
                rpaths.append(named(command["path"]))
    for kind in ("LC_LOAD_DYLIB", "LC_LOAD_WEAK_DYLIB", "LC_REEXPORT_DYLIB", "LC_LAZY_LOAD_DYLIB"):
        for command in kinds.get(kind, []):
            library = named(command["name"])
            if library.startswith(SYSTEM):
                continue
            if library.startswith("@rpath/"):
                found = [expand(rpath + library[len("@rpath") :]) for rpath in rpaths]
            else:
                found = [expand(library)]
            if not any(inside(f) and os.path.isfile(f) for f in found):
                yield f"links {library}, which isn't in the bundle"
    for command in kinds.get("LC_ID_DYLIB", []):
        if not named(command["name"]).startswith("@"):
            yield f"install name {named(command['name'])}"
    versions = [c["minos"] for c in kinds.get("LC_BUILD_VERSION", [])]
    versions += [c["version"] for c in kinds.get("LC_VERSION_MIN_MACOSX", [])]
    if not versions:
        yield "no minimum macOS version"
    for version in versions:
        if number(version) > number(minimum):
            yield f"needs macOS {version}, the app {minimum}"
    for command in kinds.get("LC_SYMTAB", []):
        if int(command["stroff"]) % 8:
            yield "misaligned string table (dyld refuses it)"
    with open(path, "rb") as f:
        data = f.read()
    for folder in folders:
        if count := data.count(folder.encode()):
            yield f"names {folder} {count} times"


def check_link(path: str, app: str):
    engine = os.path.join(app, "Contents", "Resources", "wine")
    if not path.startswith(engine + os.sep):
        yield "is a link"
        return
    target = os.readlink(path)
    if os.path.isabs(target) or not os.path.realpath(path).startswith(engine + os.sep):
        yield "is a link that leaves the engine"
    elif not os.path.exists(path):
        yield "is a link to nothing"


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    app = os.path.realpath(sys.argv[1])
    folders = [*PACKAGE_FOLDERS, *sys.argv[2:]]
    problems = []
    with open(os.path.join(app, "Contents", "Info.plist"), "rb") as f:
        info = plistlib.load(f)
    problems += [f"Info.plist: no {key}" for key in REQUIRED_KEYS if not info.get(key)]
    if any("@" in value for value in info.values() if isinstance(value, str)):
        problems.append("Info.plist: a value wasn't filled in")
    executable = os.path.join(app, "Contents", "MacOS", info["CFBundleExecutable"])
    icon = os.path.join(app, "Contents", "Resources", info["CFBundleIconFile"] + ".icns")
    problems += [f"missing {path}" for path in (executable, icon) if not os.path.isfile(path)]
    checked = []
    for folder, names, files in os.walk(app):
        for name in names + files:
            path = os.path.join(folder, name)
            relative = os.path.relpath(path, app)
            if os.path.islink(path):
                problems += [f"{relative}: {problem}" for problem in check_link(path, app)]
            elif os.path.isfile(path) and is_macho(path):
                checked.append(relative)
                found = check_macho(path, app, executable, info["LSMinimumSystemVersion"], folders)
                problems += [f"{relative}: {problem}" for problem in found]
    print(f"checked {len(checked)} Mach-O files: {', '.join(sorted(checked))}")
    for problem in problems:
        print(f"  {problem}")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
