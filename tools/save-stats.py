#!/usr/bin/env python3
"""The save stats library: the parsers that read game saves, built in a private
repository and published to the builds bucket.

  save-stats.py fetch                     the version tools/save-stats.json pins
  save-stats.py fetch latest              the newest one, or a version like 1.2.0
  save-stats.py use <library>             a local build of the library
  save-stats.py pin [latest|<version>]    the version packages carry from now on

`fetch` and `use` put it in binaries/save-stats/, where debug builds of Hydra
look. A running debug build takes the new file the next time it reads saves, so
there is no need to restart it. The packaging scripts run `fetch --out <folder>`.
"""

import argparse
import hashlib
import json
import os
import re
import sys
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
PIN = Path(__file__).with_name("save-stats.json")
FOLDER = REPO / "binaries" / "save-stats"
URL = "https://builds.hydralauncher.gg/save-stats"
PUBLISHED = {"windows": "hydra-save-stats-windows-x64.dll", "linux": "hydra-save-stats-linux-x64.so"}
LIBRARY = {"windows": "hydra_save_stats.dll", "linux": "libhydra_save_stats.so"}
VERSION = re.compile(r"[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?")
TIMEOUT_SECONDS = 60
MAX_LIBRARY_BYTES = 128 * 1024 * 1024
MAX_RELEASE_BYTES = 64 * 1024


def fail(message):
    sys.exit(f"save-stats.py: {message}")


def host():
    if sys.platform.startswith("win"):
        return "windows"
    if sys.platform.startswith("linux"):
        return "linux"
    fail("there is no library for this system")


def download(path, most):
    request = urllib.request.Request(f"{URL}/{path}", headers={"User-Agent": "hydra-save-stats-fetch"})
    try:
        with urllib.request.urlopen(request, timeout=TIMEOUT_SECONDS) as response:
            data = response.read(most + 1)
    except urllib.error.URLError as error:
        fail(f"couldn't download {request.full_url}: {error}")
    if len(data) > most:
        fail(f"{request.full_url} is larger than expected")
    return data


def folder_of(version):
    if not VERSION.fullmatch(version):
        fail(f"{version!r} isn't a version")
    return urllib.parse.quote(version, safe="")


def release(version):
    path = "latest.json" if version == "latest" else f"{folder_of(version)}/release.json"
    return json.loads(download(path, MAX_RELEASE_BYTES))


def put(data, folder, system):
    """Replaces the file in one step, so Hydra never sees half of it."""
    folder.mkdir(parents=True, exist_ok=True)
    target = folder / LIBRARY[system]
    partial = target.with_name(f"{target.name}.{os.getpid()}.partial")
    partial.write_bytes(data)
    os.replace(partial, target)
    return target


def fetch(args):
    if args.version is None:
        described = json.loads(PIN.read_text(encoding="utf-8"))
    else:
        described = release(args.version)
    system = args.platform or host()
    name = PUBLISHED[system]
    file = next((file for file in described["files"] if file["name"] == name), None)
    if file is None:
        fail(f"version {described['version']} has no library for {system}")
    data = download(f"{folder_of(described['version'])}/{name}", MAX_LIBRARY_BYTES)
    if hashlib.sha256(data).hexdigest() != file["sha256"]:
        fail(f"{name} {described['version']} doesn't match its hash")
    target = put(data, args.out or FOLDER, system)
    print(f"save stats library {described['version']}: {target}")


def use(args):
    system = {".dll": "windows", ".so": "linux"}.get(args.library.suffix)
    if system is None or not args.library.is_file():
        fail(f"{args.library} isn't a built library")
    print(f"save stats library from {args.library}: {put(args.library.read_bytes(), FOLDER, system)}")


def pin(args):
    described = release(args.version)
    PIN.write_text(json.dumps(described, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"{PIN.name} pins {described['version']}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(required=True)
    command = commands.add_parser("fetch")
    command.add_argument("version", nargs="?")
    command.add_argument("--platform", choices=sorted(LIBRARY))
    command.add_argument("--out", type=Path)
    command.set_defaults(run=fetch)
    command = commands.add_parser("use")
    command.add_argument("library", type=Path)
    command.set_defaults(run=use)
    command = commands.add_parser("pin")
    command.add_argument("version", nargs="?", default="latest")
    command.set_defaults(run=pin)
    args = parser.parse_args()
    args.run(args)


main()
