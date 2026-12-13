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

from concurrent.futures import ProcessPoolExecutor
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
MAX_WORKER_PROCESSES = 8
MAX_WORKERS = min(MAX_WORKER_PROCESSES, os.cpu_count() or 1)
MIN_PARALLEL_FILES = 2

_WORKER_ROOT = ""
_WORKER_RULES: list[tuple[re.Pattern[bytes], bytes]] = []


def is_binary(path: str) -> bool:
    if os.path.islink(path):
        return False
    try:
        with open(path, "rb") as f:
            head = f.read(MAGIC_READ_SIZE)
    except OSError:
        return False
    return any(head.startswith(magic) for magic in MAGICS)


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
    try:
        with open(path, "rb") as f:
            data = f.read()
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


def _init_worker(root: str, user_name: str) -> None:
    global _WORKER_ROOT, _WORKER_RULES
    _WORKER_ROOT = root
    _WORKER_RULES = patterns(user_name)


def _scrub_worker(path: str) -> tuple[str, int] | None:
    return scrub_file(path, _WORKER_ROOT, _WORKER_RULES)


def _file_size(path: str) -> int:
    try:
        return os.path.getsize(path)
    except OSError:
        return 0


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    root, home = sys.argv[1], sys.argv[2]
    parts = [p for p in re.split(r"[\\/]+", home) if p]
    if len(parts) < 2 or parts[-2].lower() not in ("users", "home"):
        print("the home folder isn't a user folder: nothing to scrub")
        return 0
    user_name = parts[-1]
    rules = patterns(user_name)
    binary_paths = []
    for dirpath, _, names in os.walk(root):
        for file_name in names:
            path = os.path.join(dirpath, file_name)
            if is_binary(path):
                binary_paths.append(path)
    binary_paths.sort(key=_file_size, reverse=True)
    total = 0
    if binary_paths:
        if len(binary_paths) < MIN_PARALLEL_FILES or MAX_WORKERS == 1:
            results = [scrub_file(path, root, rules) for path in binary_paths]
        else:
            worker_count = min(MAX_WORKERS, len(binary_paths))
            with ProcessPoolExecutor(
                max_workers=worker_count,
                initializer=_init_worker,
                initargs=(root, user_name),
            ) as pool:
                results = list(pool.map(_scrub_worker, binary_paths, chunksize=1))
        hits = [hit for hit in results if hit is not None]
        hits.sort(key=lambda item: item[0])
        for rel_path, count in hits:
            total += count
            print(f"{rel_path}: {count}")
    print(f"scrubbed {total} paths")
    return 0


if __name__ == "__main__":
    sys.exit(main())
