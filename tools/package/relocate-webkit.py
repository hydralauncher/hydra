import sys
from pathlib import Path

USAGE = "usage: python -I relocate-webkit.py [--check] <libwebkit2gtk-4.1.so.0> <helpers folder under /usr>"


def main() -> int:
    args = sys.argv[1:]
    check = args[:1] == ["--check"]
    if check:
        args = args[1:]
    if len(args) != 2 or not args[1].startswith("/usr/"):
        print(USAGE, file=sys.stderr)
        return 2
    library = Path(args[0])
    original = args[1].encode()
    relocated = b"././" + original[len(b"/usr"):]
    data = library.read_bytes()
    if check:
        if original in data or relocated not in data:
            print(f"{library} doesn't look for WebKit's helpers in {relocated.decode()}", file=sys.stderr)
            return 1
        return 0
    if original not in data:
        print(f"{original.decode()} isn't in {library}", file=sys.stderr)
        return 1
    library.write_bytes(data.replace(original, relocated))
    return 0


if __name__ == "__main__":
    sys.exit(main())
