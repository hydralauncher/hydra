#!/usr/bin/env python3
"""Read a set of renderers, for set.sh.

  set.py <set.json>            print each commit with the renderers built from it
  set.py <set.json> <folder>   check that a folder holds the set, and nothing else

The check compares the builds, and every file with the digest in its renderer.json.
"""
import hashlib
import json
import sys
from pathlib import Path


def problems(wanted, folder):
    for name in sorted({p.name for p in folder.iterdir() if p.is_dir()} - set(wanted)):
        yield "%s is not in the set" % name
    for name, spec in wanted.items():
        path = folder / name / "renderer.json"
        if not path.is_file():
            yield "%s is missing" % name
            continue
        found = json.loads(path.read_text())
        if found["build"] != spec["build"]:
            yield "%s is build %s, not %s" % (name, found["build"], spec["build"])
        for file, about in found["files"].items():
            data = folder / name / file
            if not data.is_file() or hashlib.sha256(data.read_bytes()).hexdigest() != about["sha256"]:
                yield "%s/%s is not the file that renderer.json describes" % (name, file)


def main():
    wanted = json.loads(Path(sys.argv[1]).read_text())["renderers"]
    if len(sys.argv) == 2:
        commits = {}
        for name, spec in wanted.items():
            commits.setdefault(spec["commit"], []).append(name)
        for commit, names in commits.items():
            print(commit, *names)
        return
    found = list(problems(wanted, Path(sys.argv[2])))
    print("\n".join(found) or "all %d renderers are the set's" % len(wanted))
    sys.exit(bool(found))


if __name__ == "__main__":
    main()
