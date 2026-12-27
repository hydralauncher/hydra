#!/usr/bin/env python3
"""Tests FEX's disk cache: sharing, crashes, damage, updates, the size limit, and who may use it. No windows.

usage: disk-cache.py <runtime> <prefix> [--arch x86_64] [--other <runtime with a different FEX>] [test ...]"""
import argparse, concurrent.futures, os, random, shutil, signal, struct, subprocess, sys, tempfile, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
BUILD = Path(os.environ.get("HYDRA_WINE_BUILD", HERE.parents[2] / "build/runtime"))
BIN, WORK = BUILD / "tests", BUILD / f"cache-test/{os.getpid()}"
LLVM = Path(os.environ.get("LLVM_MINGW", HERE.parents[2] / "toolchain/llvm-mingw"))
MAGIC, RECORD = 16, 56  # the file's header; a record's key and header

ap = argparse.ArgumentParser(usage=__doc__)
ap.add_argument("runtime", type=Path)
ap.add_argument("prefix")
ap.add_argument("--arch", default="x86_64")
ap.add_argument("--other", type=Path)
ap.add_argument("--rounds", type=int, default=25)
ap.add_argument("tests", nargs="*")
args = ap.parse_intermixed_args()
rand = random.Random(1)
failed = []


def check(what, ok, detail=""):
    print(f"{'PASS' if ok else 'FAIL'}  {args.arch}  {what}{'  ' + detail if detail else ''}", flush=True)
    if not ok:
        failed.append(what)


def win(path):
    return "Z:" + str(path).replace("/", "\\") + "\\"


def environment(cache, **extra):
    env = {k: v for k, v in os.environ.items() if not k.startswith(("FEX_", "WINE")) or k == "FEX_DISKCACHEFILEMAPPING"}
    env.update(WINEPREFIX=args.prefix, WINEDEBUG="-all")
    if cache:
        env.update(FEX_DISKCACHE="1", FEX_DISKCACHEPATH=win(cache))
    return env | extra


def start(cache, exe=None, runtime=None, wait=0, before=0, **extra):
    # Wine's services would keep a pipe open
    out = tempfile.TemporaryFile()
    p = subprocess.Popen([(runtime or args.runtime) / "bin/wine", exe or EXE, str(wait), str(before)], env=environment(cache, **extra), cwd=BUILD,
                         stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT)
    p.out = out
    return p


def server(runtime, option):
    subprocess.run([runtime / "bin/wineserver", option], env=environment(None))


def finish(p):
    try:
        p.wait(timeout=60)
    except subprocess.TimeoutExpired:
        p.kill()
        return "timeout"
    p.out.seek(0)
    out = p.out.read().decode(errors="replace").strip()
    return out if p.returncode == 0 else f"exit {p.returncode}: {out[-200:]}"


def run(cache, **kw):
    return finish(start(cache, **kw))


def fill(cache):
    return run(cache, wait=1500)


def new(name):
    d = WORK / name
    shutil.rmtree(d, ignore_errors=True)
    d.mkdir(parents=True, mode=0o700)
    return d


def files(cache, index):
    return [f for f in cache.rglob("*.foz") if f.name.endswith("_idx.foz") == index]


def records(cache):
    """Number of records in the indexes, and of bytes that are not part of a whole one."""
    n = torn = 0
    for f in files(cache, True):
        data, at = f.read_bytes(), MAGIC
        while at + RECORD <= len(data) and at + RECORD + (size := struct.unpack_from("<I", data, at + 40)[0]) <= len(data):
            at += RECORD + size
            n += 1
        torn += max(len(data) - at, 0)
    return n, torn


def used(cache, what, limit=0.03, **kw):
    """The cache works again: a start stores what is missing, and the next one finds (nearly) all of it."""
    first = run(cache, wait=1500, **kw)
    before = records(cache)[0]
    second = run(cache, wait=1500, **kw)
    added = records(cache)[0] - before
    check(what, first == second == GOOD and before > 1000 and added <= before * limit, f"{before} blocks, {added} added"
          + ("" if first == second == GOOD else f", output {first!r} {second!r}"))


def test_warm():
    c = new("warm")
    used(c, "a second start finds the blocks of the first")


def test_shared():
    c = new("shared")
    with concurrent.futures.ThreadPoolExecutor(12) as pool:
        out = list(pool.map(lambda _: run(c), range(36)))
    n, torn = records(c)
    check("12 processes at a time fill one cache", all(o == GOOD for o in out) and not torn, f"36 runs, {n} records, {torn} torn bytes")
    used(c, "what they stored is usable")


def test_crash():
    c, wrong, torn = new("crash"), [], 0
    for i in range(args.rounds):
        # The disk cache is written while the program runs, so any moment will do
        p = start(c, wait=1500)
        time.sleep(rand.uniform(0.1, 1.0))
        p.send_signal(signal.SIGKILL)
        p.wait()
        torn += bool(records(c)[1])
        if (o := run(c)) != GOOD:
            wrong.append(o)
        if i % 5 == 4:
            for f in files(c, True) + files(c, False):
                if rand.random() < 0.5:
                    f.unlink()
    check("starts after a kill -9 are right", not wrong, f"{args.rounds} kills, {torn} torn, wrong {wrong[:2]}")
    used(c, "the cache works after the kills")


def test_torn():
    c = new("torn")
    fill(c)
    for keep in (0.5, 0.2):
        for f in files(c, True):
            os.truncate(f, int(f.stat().st_size * keep) + 7)  # a record that was not written whole
        used(c, f"an index cut to {keep:.0%} in the middle of a record")
    for f in files(c, False):
        os.truncate(f, f.stat().st_size // 2)
    used(c, "a cache file cut in half")
    for index in (True, False):
        for f in files(c, index):
            os.truncate(f, 9)
        used(c, f"{'an index' if index else 'a cache file'} cut within its header")


def test_live():
    c = new("live")
    fill(c)
    for index in (False, True):
        p = start(c, before=1500)
        time.sleep(0.8)
        for f in files(c, index):
            os.truncate(f, 4096)
        out = finish(p)
        check(f"{'the index' if index else 'the cache file'} is cut under a running program", out == GOOD, "" if out == GOOD else repr(out))
        used(c, "and the cache recovers")


def damage(f, how):
    size = f.stat().st_size
    with open(f, "r+b") as h:
        if how == "header":
            h.write(b"\xff" * MAGIC)
        elif how == "zeros":  # what a power failure can leave
            h.seek(size // 2)
            h.write(bytes(size - size // 2))
        else:
            for _ in range(size // 512):
                h.seek(rand.randrange(MAGIC, size))
                h.write(rand.randbytes(1))


def test_damage():
    for how in ("bytes", "zeros", "header"):
        for index in (False, True):
            c = new("damage")
            fill(c)
            for f in files(c, index):
                damage(f, how)
            used(c, f"damaged {'index' if index else 'cache file'}: {how}")


def test_update():
    c = new("update")
    game = new("game")
    exe = game / "game.exe"
    data = Path(EXE).read_bytes()
    mark, changed = struct.pack("<I", 0x11223344), struct.pack("<I", 0x55667788)
    assert data.count(mark) == 1
    exe.write_bytes(data)
    out = [run(c, exe=exe, wait=1500), run(c, exe=exe)]
    exe.write_bytes(data.replace(mark, changed))  # same name, size and time stamp, other code
    out += [run(c, exe=exe, wait=1500), run(c, exe=exe)]
    exe.write_bytes(data)
    out += [run(c, exe=exe)]
    new_out = GOOD.replace("11223344", "55667788")
    check("an updated game runs its new code", out == [GOOD, GOOD, new_out, new_out, GOOD], "" if out[2] == new_out else str(out))


def test_limit():
    c, limit = new("limit"), 700 << 10
    sizes, out = [], []
    for i in range(6):
        out.append(run(c, wait=700, FEX_DISKCACHEMAXFILESIZE=str(limit)))
        sizes.append(sum(f.stat().st_size for f in c.rglob("*") if f.is_file()))
    check("the size limit holds", all(o == GOOD for o in out) and max(sizes) <= limit, " ".join(f"{s >> 10}" for s in sizes) + " KB of 700")
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        out = list(pool.map(lambda _: run(c, FEX_DISKCACHEMAXFILESIZE=str(limit)), range(24)))
    size = sum(f.stat().st_size for f in c.rglob("*") if f.is_file())
    check("the size limit holds with 8 processes", all(o == GOOD for o in out) and size <= limit, f"{size >> 10} KB")
    used(c, "a full cache starts over")


def test_full():
    image, disk = WORK / "full.dmg", WORK / "disk"
    WORK.mkdir(parents=True, exist_ok=True)
    disk.mkdir()
    subprocess.run(["hdiutil", "create", "-quiet", "-size", "8m", "-fs", "HFS+", "-volname", "cache-test", image], check=True)
    subprocess.run(["hdiutil", "attach", "-quiet", "-nobrowse", "-mountpoint", disk, image], check=True)
    try:
        c = disk / "cache"
        c.mkdir(mode=0o700)
        with open(disk / "ballast", "wb") as f:
            f.write(bytes(max(shutil.disk_usage(disk).free - (400 << 10), 0)))
        out = [fill(c) for _ in range(3)]
        n, torn = records(c)
        check("a full disk does no harm", out == [GOOD] * 3 and not torn, f"{shutil.disk_usage(disk).free >> 10} KB free, {n} records, {torn} torn bytes")
        (disk / "ballast").unlink()
        used(c, "and with space again the cache works")
    finally:
        server(args.runtime, "-k")
        time.sleep(1)
        server(args.runtime, "-p")
        subprocess.run(["hdiutil", "detach", "-quiet", "-force", disk], check=True)


def buckets(cache):
    return {f.relative_to(cache) for f in files(cache, True)}


def test_features():
    c = new("features")
    fill(c)
    a = buckets(c)
    out = run(c, FEX_HOSTFEATURES="disableflagm")
    b = buckets(c)
    check("other CPU features use other files", out == GOOD and bool(b - a), f"{len(a)} then {len(b)}")
    used(c, "back to the first features")


def test_build():
    if not args.other:
        return
    c = new("build")
    fill(c)
    a = buckets(c)
    n = records(c)[0]
    server(args.runtime, "-k")
    out = run(c, runtime=args.other)
    server(args.other, "-k")
    server(args.runtime, "-p")
    b = buckets(c)
    check("another FEX build uses other files", out == GOOD and bool(b - a), f"{len(a)} then {len(b)}, {n} then {records(c)[0]} records")
    used(c, "back to the first build")


def test_private():
    c = new("private")
    keep = [c / "photos/2025", c / "0123456789abcdef/mine"]
    for k in keep:
        k.mkdir(parents=True)
        (k / "a.txt").write_text("keep")
    fill(c)
    modes = {oct(p.stat().st_mode & 0o777) for p in [c, *c.rglob("*")] if "photos" not in str(p) and "0123456789abcdef" not in str(p)}
    check("only the user can read the cache", modes <= {"0o700", "0o600"} and records(c)[0] > 1000, " ".join(sorted(modes)))
    check("folders of others in it are kept", all((k / "a.txt").exists() for k in keep))
    c = new("open")
    c.chmod(0o777)
    out = run(c)
    check("a folder that others can write to is refused", out == GOOD and not files(c, True))
    c = new("open-file")
    fill(c)
    for f in files(c, True) + files(c, False):
        f.chmod(0o666)
    old = {f: f.stat().st_size for f in files(c, True)}
    out = run(c)
    check("files that others can write to are not used", out == GOOD and all(not f.exists() for f in old))
    game = new("game")
    shutil.copy(EXE, game / "game.exe")
    (game / "cache").mkdir(mode=0o700)
    out = run(game / "cache", exe=game / "game.exe")
    check("a cache in the game's folder is refused", out == GOOD and not files(game / "cache", True))
    link = WORK / "link"
    link.unlink(missing_ok=True)
    link.symlink_to(game / "cache")
    out = run(link, exe=game / "game.exe")
    check("also through a link", out == GOOD and not files(game / "cache", True))
    link.unlink()
    env = environment(None, FEX_DISKCACHE="1")  # no FEX_DISKCACHEPATH
    with open(WORK / "out", "wb") as out:
        subprocess.run([args.runtime / "bin/wine", game / "game.exe"], env=env, cwd=game, stdin=subprocess.DEVNULL, stdout=out, stderr=out)
    local = [f for f in Path(args.prefix).rglob("RWCacheDB_*")] + [f for f in game.rglob("RWCacheDB_*")]
    check("without a folder there is no cache", (WORK / "out").read_text().strip() == GOOD and not local, f"{len(local)} files")


if __name__ == "__main__":
    args.prefix = str(Path(args.prefix).resolve())
    args.runtime = args.runtime.resolve()
    EXE = str(BIN / f"cache-{args.arch}.exe")
    src = HERE / "tests/cache.c"
    if not os.path.exists(EXE) or os.path.getmtime(EXE) < src.stat().st_mtime:
        subprocess.run([LLVM / f"bin/{args.arch}-w64-mingw32-clang", "-O2", "-w", "-o", EXE, src,
                        # Code with absolute addresses is only found again at the same address, which 32-bit programs with a
                        # random one don't have
                        *(["-Wl,--disable-dynamicbase"] if args.arch == "i686" else [])], check=True)
    server(args.runtime, "-k")
    server(args.runtime, "-p")
    GOOD = run(None)
    assert GOOD.startswith("sum ") and GOOD.endswith("mark 11223344"), GOOD
    try:
        for name in args.tests or [n[5:] for n in list(globals()) if n.startswith("test_")]:
            globals()["test_" + name]()
    finally:
        server(args.runtime, "-k")
        shutil.rmtree(WORK, ignore_errors=True)
    sys.exit(f"{len(failed)} failed" if failed else 0)
