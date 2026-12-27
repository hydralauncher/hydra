#!/usr/bin/env python3
"""crates.py <target> <folder>...: the licence texts of the crates that cargo links
from other places into the workspaces in these folders, as one text."""

import json
import subprocess
import sys
from pathlib import Path

target, folders = sys.argv[1], sys.argv[2:]
seen = {}
for folder in folders:
    data = json.loads(subprocess.run(
        ["cargo", "metadata", "--format-version=1", "--locked", "--offline", f"--filter-platform={target}"],
        cwd=folder, check=True, capture_output=True).stdout)
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    # What gets linked: not build scripts' or tests' dependencies.
    todo, linked = list(data["workspace_members"]), set()
    while todo:
        node = todo.pop()
        if node in linked:
            continue
        linked.add(node)
        todo += [d["pkg"] for d in nodes[node]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    for i in linked:
        if packages[i]["source"]:
            seen[packages[i]["name"], packages[i]["version"]] = packages[i]

for (name, version), package in sorted(seen.items()):
    print(f"{'=' * 78}\n{name} {version}: {package['license'] or 'see below'}\n")
    texts = [f for f in sorted(Path(package["manifest_path"]).parent.iterdir())
             if f.is_file() and f.name.upper().startswith(("LICEN", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT"))]
    for text in texts:
        print(text.read_text(errors="replace"))
    if not texts:
        print(f"(the crate has no licence file; authors: {', '.join(package['authors']) or 'not named'})\n")
