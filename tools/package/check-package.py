"""Looks through a package for the build machine's personal paths before it
is shared: the home folder (either slash, any case) and, when the home is a
user folder (`.../Users/<name>` or `/home/<name>`), the user name as a path
component; in ASCII and UTF-16LE. Prints only counts and file names. Exits 1
when something is left.

Usage: python -I check-package.py <package folder or file> <home folder>
"""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from functools import partial
import os
import re
import sys

SEP = rb"[\\/]+"
WIDE_SEP = rb"(?:\\\x00|/\x00)+"
MAX_WORKER_THREADS = 8
MAX_WORKERS = min(MAX_WORKER_THREADS, os.cpu_count() or 1)
MAX_HITS_SHOWN = 6


def wide(text: str) -> bytes:
    return b"".join(re.escape(bytes([c, 0])) for c in text.encode())


def checks_for(home: str):
    parts = [p for p in re.split(r"[\\/]+", home) if p]
    checks = {}
    # a one-part home (/root) is too generic to look for
    if len(parts) >= 2:
        lead, wide_lead = (b"", b"") if re.match(r"^[A-Za-z]:$", parts[0]) else (SEP, WIDE_SEP)
        checks["home folder"] = re.compile(
            lead + SEP.join(re.escape(p.encode()) for p in parts), re.IGNORECASE
        )
        checks["home folder (UTF-16)"] = re.compile(
            wide_lead + WIDE_SEP.join(wide(p) for p in parts), re.IGNORECASE
        )
    if len(parts) >= 2 and parts[-2].lower() in ("users", "home"):
        name = parts[-1]
        checks["user name in a path"] = re.compile(
            SEP + re.escape(name.encode()) + SEP, re.IGNORECASE
        )
        checks["user name in a path (UTF-16)"] = re.compile(
            WIDE_SEP + wide(name) + WIDE_SEP, re.IGNORECASE
        )
    return checks


def scan_file(
    path: str, root: str, checks: dict[str, re.Pattern[bytes]]
) -> list[tuple[str, str, int]]:
    if os.path.islink(path):
        return []
    try:
        with open(path, "rb") as f:
            data = f.read()
    except OSError:
        return []
    hits = []
    where = None
    for label, rx in checks.items():
        n = len(rx.findall(data))
        if n:
            if where is None:
                where = os.path.relpath(path, root) if path != root else path
            hits.append((label, where, n))
    return hits


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    root, home = sys.argv[1], sys.argv[2]
    checks = checks_for(home)
    paths = []
    if os.path.isfile(root):
        paths.append(root)
    else:
        for dirpath, _, names in os.walk(root):
            paths.extend(os.path.join(dirpath, n) for n in names)
    paths.sort()
    found = {label: [] for label in checks}
    if checks and paths:
        scan = partial(scan_file, root=root, checks=checks)
        if len(paths) == 1:
            all_hits = [scan(paths[0])]
        else:
            worker_count = min(MAX_WORKERS, len(paths))
            with ThreadPoolExecutor(max_workers=worker_count) as pool:
                all_hits = list(pool.map(scan, paths))
        for file_hits in all_hits:
            for label, where, n in file_hits:
                found[label].append((where, n))
    print(f"checked {len(paths)} files for {len(checks)} patterns")
    bad = False
    for label, hits in found.items():
        total = sum(n for _, n in hits)
        print(
            f"  {label:30} {total:5}  "
            + ", ".join(f"{p} x{n}" for p, n in hits[:MAX_HITS_SHOWN])
        )
        bad = bad or total > 0
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
