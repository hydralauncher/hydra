"""Same-length rewrite of the build machine's user name inside a package's
third-party libraries (vcpkg and other prebuilt DLLs keep their build
folders, e.g. C:\\Users\\<name>\\vcpkg\\buildtrees\\...).

The name is replaced by as many `x` characters, in ASCII and UTF-16LE, only
where it is a path component under `Users` or `home` (either slash), so the
files keep their size and layout. Every executable and library in the
package goes through it (picked by their PE, ELF or Mach-O header); Hydra
Hydra's own executable is already built with --remap-path-prefix, so there
this only catches what the remapping missed.

Usage: python -I scrub-paths.py <package folder> <home folder>
(nothing to do when the home isn't `.../Users/<name>` or `/home/<name>`)
"""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from functools import partial
import os
import re
import sys

# PE (MZ), ELF, Mach-O (both byte orders) and fat Mach-O headers
MAGICS = (
    b"MZ",
    b"\x7fELF",
    b"\xfe\xed\xfa",
    b"\xcf\xfa\xed\xfe",
    b"\xce\xfa\xed\xfe",
    b"\xca\xfe\xba\xbe",
)
MAGIC_READ_SIZE = max(len(magic) for magic in MAGICS)
MAX_WORKER_THREADS = 8
MAX_WORKERS = min(MAX_WORKER_THREADS, os.cpu_count() or 1)


def has_binary_magic(head: bytes) -> bool:
    return any(head.startswith(magic) for magic in MAGICS)


def is_binary(path: str) -> bool:
    try:
        with open(path, "rb") as f:
            head = f.read(MAGIC_READ_SIZE)
    except OSError:
        return False
    return has_binary_magic(head)


def wide(text: str) -> bytes:
    return b"".join(re.escape(bytes([c, 0])) for c in text.encode())


def patterns(name: str):
    ascii_rx = re.compile(
        rb"((?:Users|home)[\\/]+)" + re.escape(name.encode()) + rb"(?=[\\/])",
        re.IGNORECASE,
    )
    slash = rb"(?:\\\x00|/\x00)"
    wide_rx = re.compile(
        rb"((?:" + wide("Users") + rb"|" + wide("home") + rb")(?:" + slash + rb")+)"
        + wide(name)
        + rb"(?=" + slash + rb")",
        re.IGNORECASE,
    )
    return [
        (ascii_rx, b"x" * len(name.encode())),
        (wide_rx, "x".encode("utf-16-le") * len(name)),
    ]


def scrub_file(
    path: str,
    root: str,
    rules: list[tuple[re.Pattern[bytes], bytes]],
) -> tuple[str, int] | None:
    if os.path.islink(path):
        return None
    try:
        with open(path, "rb") as f:
            head = f.read(MAGIC_READ_SIZE)
            if not has_binary_magic(head):
                return None
            data = head + f.read()
    except OSError:
        return None
    new = data
    count = 0
    for rx, replacement in rules:
        new, n = rx.subn(lambda m: m.group(1) + replacement, new)
        count += n
    if not count:
        return None
    assert len(new) == len(data)
    with open(path, "wb") as f:
        f.write(new)
    return os.path.relpath(path, root), count


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    root, home = sys.argv[1], sys.argv[2]
    parts = [p for p in re.split(r"[\\/]+", home) if p]
    if len(parts) < 2 or parts[-2].lower() not in ("users", "home"):
        print("the home folder isn't a user folder: nothing to scrub")
        return 0
    rules = patterns(parts[-1])
    paths = []
    for dirpath, _, names in os.walk(root):
        paths.extend(os.path.join(dirpath, file_name) for file_name in names)
    paths.sort()
    total = 0
    if paths:
        scrub = partial(scrub_file, root=root, rules=rules)
        if len(paths) == 1:
            results = [scrub(paths[0])]
        else:
            worker_count = min(MAX_WORKERS, len(paths))
            with ThreadPoolExecutor(max_workers=worker_count) as pool:
                results = list(pool.map(scrub, paths))
        for hit in results:
            if hit is not None:
                rel_path, count = hit
                total += count
                print(f"{rel_path}: {count}")
    print(f"scrubbed {total} paths")
    return 0


if __name__ == "__main__":
    sys.exit(main())
