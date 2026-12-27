#!/usr/bin/env python3
"""Take the paths of the Mac that built it out of a staged renderer.

  neutral.py <stage folder> <folder>...

Compilers, linkers and assertions write down where a source or a symbol file was: C++
macros, Rust's messages, Metal's bitcode, the PDB name in a DLL. Each has a flag of its own
against that, or none. The text is replaced here instead, by one of the same length, so that
nothing in the file moves. It runs before the files are signed.
"""
import os
import sys

NEUTRAL = b"/build"


def main():
    stage, folders = sys.argv[1], {os.path.realpath(f) for f in sys.argv[2:]} | set(sys.argv[2:])
    # The longest first, so that a home folder does not spoil the paths inside it.
    paths = sorted((f.rstrip("/").encode() for f in folders), key=len, reverse=True)
    if any(len(path) < len(NEUTRAL) for path in paths):
        sys.exit("a folder with a path that short cannot be replaced: %s" % paths[-1].decode())
    for folder, _, names in os.walk(stage):
        for name in names:
            file = os.path.join(folder, name)
            if os.path.islink(file):
                continue
            with open(file, "rb") as handle:
                before = data = handle.read()
            for path in paths:
                plain = NEUTRAL.ljust(len(path), b"/")
                data = data.replace(path, plain)
                data = data.replace(path.decode().encode("utf-16-le"), plain.decode().encode("utf-16-le"))
            if data != before:
                with open(file, "r+b") as handle:
                    handle.write(data)


if __name__ == "__main__":
    main()
