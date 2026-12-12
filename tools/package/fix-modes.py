"""Gives a staged package folder the file modes it ships with: folders 755,
files 644, and 755 for the executables named on the command line and for
the files Legendary's Linux runtime receipt (`legendary/.runtime-files.json`)
records as executable. Sources on a Windows drive (WSL shows every file as
777) and Legendary's private 700/600 preparation folders would otherwise
reach the package as they are, world-writable or unreadable for anyone but
the build user.

Usage: python -I fix-modes.py <package folder> [<executable, relative> ...]
"""

import json
import os
import sys


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    root = sys.argv[1]
    for dirpath, dirnames, filenames in os.walk(root):
        for name in dirnames:
            path = os.path.join(dirpath, name)
            if not os.path.islink(path):
                os.chmod(path, 0o755)
        for name in filenames:
            path = os.path.join(dirpath, name)
            if not os.path.islink(path):
                os.chmod(path, 0o644)
    os.chmod(root, 0o755)
    executables = list(sys.argv[2:])
    receipt = os.path.join(root, "legendary", ".runtime-files.json")
    if os.path.isfile(receipt):
        with open(receipt, encoding="utf-8") as f:
            for entry in json.load(f).get("files", []):
                # links carry a target instead of a hash and keep their mode
                if entry.get("sha256") and entry.get("executable"):
                    executables.append(os.path.join("legendary", entry["name"]))
    missing = 0
    for relative in executables:
        path = os.path.join(root, relative)
        if os.path.isfile(path) and not os.path.islink(path):
            os.chmod(path, 0o755)
        elif not os.path.lexists(path):
            missing += 1
            print(f"fix-modes: no {relative}")
    return 1 if missing else 0


if __name__ == "__main__":
    sys.exit(main())
