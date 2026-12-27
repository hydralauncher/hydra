#!/usr/bin/env python3
"""Shows once per second what FEX does in a running program, from its shared statistics.

Start the program with FEX_PROFILESTATS=1, then:  fex-stats.py <pid> [seconds] [--threads] [--reasons]
Columns, all per second: blocks compiled, ms spent compiling (sum of all threads), block lookups that missed the
thread's own cache, writes to translated code, invalidation requests, blocks that they dropped and their ms.
--reasons adds why code was invalidated.
"buffers" counts code buffers so far: each new one starts empty, so all code is translated again.
"""
import ctypes, mmap, os, struct, sys, time

HEADER = struct.Struct("<BBH48sIII16Q")  # ThreadStatsHeader, version 4
THREAD = struct.Struct("<II12Q")        # ThreadStats, up to the padding

REASONS = "other flush read protect free trap backpatch validation".split()

libc = ctypes.CDLL(None, use_errno=True)


def open_stats(pid):
    fd = libc.shm_open(f"fex-{pid}-stats".encode(), os.O_RDONLY, 0)
    if fd < 0:
        sys.exit(f"no statistics for {pid}: was it started with FEX_PROFILESTATS=1? ({os.strerror(ctypes.get_errno())})")
    return fd


def snapshot(fd):
    size = os.fstat(fd).st_size
    with mmap.mmap(fd, size, prot=mmap.PROT_READ) as m:
        data = m[:]
    head = HEADER.unpack_from(data)
    if head[0] != 4:
        sys.exit(f"statistics version {head[0]}, expected 4")
    threads, offset, step = {}, HEADER.size, head[2]
    while offset + step <= size:
        t = THREAD.unpack_from(data, offset)
        if t[1]:
            threads[t[1]] = t[2:]
        offset += step
    return head[7:], threads


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("-")]
    if not args:
        sys.exit(__doc__)
    pid, seconds, fd = int(args[0]), int(args[1]) if len(args) > 1 else 10**9, open_stats(int(args[0]))
    before, was, then = *snapshot(fd), time.monotonic()
    ms = 1000 / before[6]
    print(f"hardware TSO {'on' if before[5] else 'off'}")
    print("    time  compiled      ms    misses  writes  invalid  dropped     ms  buffers")
    for _ in range(seconds):
        time.sleep(1)
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            break
        now, threads, at = *snapshot(fd), time.monotonic()
        rate = lambda new, old, scale=1: (new - old) * scale / (at - then)
        delta = {t: [rate(a, b) for a, b in zip(v, was.get(t, (0,) * 12))] for t, v in threads.items()}
        total = [sum(d[i] for d in delta.values()) for i in range(12)]
        print(f"{time.strftime('%H:%M:%S')} {total[8]:9.0f} {total[0] * ms:7.1f} {total[5]:9.0f} {total[3]:7.0f} "
              f"{rate(now[0], before[0]):8.0f} {rate(now[1], before[1]):8.0f} {rate(now[2], before[2], ms):6.1f}  "
              f"{now[3]} ({now[4] >> 20} MB)", flush=True)
        if "--threads" in sys.argv:
            for t, d in sorted(delta.items(), key=lambda x: -x[1][0])[:4]:
                if d[0] > 0:
                    print(f"         thread {t:#x}: {d[8]:.0f} compiled, {d[0] * ms:.1f} ms")
        if "--reasons" in sys.argv:
            print("         " + ", ".join(f"{n} {rate(a, b):.0f}" for n, a, b in zip(REASONS, now[8:], before[8:]) if a > b))
        before, was, then = now, threads, at


main()
