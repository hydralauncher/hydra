#!/usr/bin/env python3
"""Looks for drawing faults in pictures of a game's window: black boxes, black frames, flicker.

    faults.py <folder | video | picture>... [--hud] [--crop l,t,r,b] [--ignore x,y,w,h]...
              [--fps <n>] [--keep <folder>] [--all]
    faults.py --test

A folder's pictures are taken in the order of their names, with numbers as numbers.
Counted as faults:
  box      a black rectangle with straight sides and lit surroundings
  black    a wholly black picture, or two or three, between lit ones of the same scene
  flicker  a part that gets darker for one or two pictures and is then as before
Listed with --all, but not counted, as games do the same on purpose:
  cut      a black picture between two different scenes, or after a fade
  flash    a part that gets brighter for one or two pictures, as with a shot or lightning
  gap      a box with much more black round it, as between the letters of a logo or in a menu
  edge     a box at the edge of the picture that is hardly higher than the smallest, mostly dark ground
Bars along the edges and other changes of scene are neither. black and flicker need pictures
that follow each other closely, 10 per second or more; of others only box says something, and
a warning tells so. A box that is in most pictures at the same place counts once, as fixed.

--hud leaves out Metal's HUD in the upper right corner, --crop cuts pixels off the sides, such
as a title bar, and --ignore leaves out a rectangle, given in shares of the width and height
after the cut. --keep writes the pictures with a fault, and those beside them, to a folder.

Needs ffmpeg. Exit code: 0 no fault, 1 faults, 2 nothing could be read.
"""
import argparse
import re
import statistics
import subprocess
import sys
from pathlib import Path

BLACK = 3          # the highest value of any channel that counts as black
BOX_W, BOX_H = 24, 16
STRAIGHT = 0.7     # the share of the rows in which a side is at the very same place
LIT = 5            # how much brighter the surroundings of a box are at least, on average
TW, TH = 48, 27    # the small picture for black and flicker
STEP, SAME = 14, 5 # a part has changed; a part is as before
PARTS = 4          # parts side by side that make a flicker
NEAR = 0.15        # seconds between pictures that follow each other closely
PICTURES = {".png", ".jpg", ".jpeg", ".tiff", ".bmp"}
MASK = bytes(1 if v <= BLACK else 0 for v in range(256))
RUN = re.compile(rb"\x01{%d,}" % BOX_W)


class Picture:
    """The planes red, green and blue of one picture."""

    def __init__(self, name, w, h, data, time):
        self.name, self.w, self.h, self.time, self.data = name, w, h, time, data

    def cut(self, crop):
        l, t, r, b = crop
        if any(crop):
            w, h, n = self.w - l - r, self.h - t - b, self.w * self.h
            self.data = b"".join(self.data[p * n + y * self.w + l:p * n + y * self.w + l + w] for p in range(3) for y in range(t, t + h))
            self.w, self.h = w, h
        return self

    def look(self, ignore):
        """What the checks need, so that the picture itself can go."""
        w, h, n = self.w, self.h, self.w * self.h
        planes = [self.data[p * n:(p + 1) * n] for p in range(3)]
        masks = [int.from_bytes(p.translate(MASK), "big") for p in planes]
        mask = bytearray((masks[0] & masks[1] & masks[2]).to_bytes(n, "big"))
        self.hidden = [(int(x * w), int(y * h), int((x + a) * w), int((y + b) * h)) for x, y, a, b in ignore]
        for x0, y0, x1, y1 in self.hidden:
            for y in range(y0, min(y1, h)):
                mask[y * w + x0:y * w + min(x1, w)] = bytes(min(x1, w) - x0)
        seen = n - sum(max(0, min(x1, w) - x0) * max(0, min(y1, h) - y0) for x0, y0, x1, y1 in self.hidden)
        self.black = mask.count(1) / max(seen, 1) > 0.998
        self.boxes = [] if self.black else self.find(mask, planes)
        self.kinds = {b: "gap" if self.black_round(b, mask) > 0.25 else "edge" if self.at_edge(b) else "box" for b in self.boxes}
        # The mean of nine points for each part, all channels
        self.small = []
        for ty in range(TH):
            for tx in range(TW):
                x, y = (tx + 0.5) * w / TW, (ty + 0.5) * h / TH
                if any(x0 <= x < x1 and y0 <= y < y1 for x0, y0, x1, y1 in self.hidden):
                    self.small.append(None)
                    continue
                total = 0
                for dy in (-0.33, 0, 0.33):
                    for dx in (-0.33, 0, 0.33):
                        i = int(y + dy * h / TH) * w + int(x + dx * w / TW)
                        total += planes[0][i] + planes[1][i] + planes[2][i]
                self.small.append(total / 27)
        lit = [v for v in self.small if v is not None]
        self.mean = sum(lit) / max(len(lit), 1)
        self.data = None
        return self

    def find(self, mask, planes):
        """Runs of black that start and end alike in many rows below each other."""
        w, h, open_, found = self.w, self.h, [], []
        for y in range(h + 1):
            runs = [m.span() for m in RUN.finditer(mask, y * w, (y + 1) * w)] if y < h else []
            runs = [(a - y * w, b - y * w) for a, b in runs]
            still = []
            for box in open_:
                # Two rows may be off by more, as something thin can cross a box
                same = next((r for r in runs if abs(r[0] - box[0]) <= 1 and abs(r[1] - box[2]) <= 1), None)
                if same:
                    runs.remove(same)
                    box[3], box[4] = y + 1, 0
                    box[5].append(same)
                    still.append(box)
                elif y < h and box[4] < 2:
                    box[4] += 1
                    still.append(box)
                elif box[3] - box[1] >= BOX_H and self.straight(box[5]):
                    found.append(tuple(box[:4]))
            open_ = still + [[a, y, b, y + 1, 0, [(a, b)]] for a, b in runs]
        return [b for b in found if self.stands_out(b, planes)]

    @staticmethod
    def straight(runs):
        """What is drawn as a box has its sides at one place, a dark spot or a letter seldom."""
        return all(max(map(side.count, set(side))) >= STRAIGHT * len(side) for side in zip(*runs))

    def at_edge(self, box):
        x0, y0, x1, y1 = box
        return y1 - y0 < 1.5 * BOX_H and (x0 <= 1 or y0 <= 1 or x1 >= self.w - 1 or y1 >= self.h - 1)

    def black_round(self, box, mask):
        """How much is black in the neighbourhood of the box, without the bars."""
        x0, y0, x1, y1 = box
        far = max(x1 - x0, y1 - y0, self.w // 10)
        a, b = max(0, x0 - far), min(self.w, x1 + far)
        black = seen = 0
        for y in range(max(0, y0 - far), min(self.h, y1 + far)):
            row = y * self.w
            if mask.count(1, row, row + self.w) > 0.98 * self.w:
                continue
            spans = [(a, x0), (x1, b)] if y0 <= y < y1 else [(a, b)]
            black += sum(mask.count(1, row + l, row + r) for l, r in spans)
            seen += sum(r - l for l, r in spans)
        return black / max(seen, 1)

    def stands_out(self, box, planes):
        x0, y0, x1, y1 = box
        w, h = self.w, self.h
        if x1 - x0 >= 0.98 * w or y1 - y0 >= 0.98 * h:
            return False  # a bar

        def side(points):
            values = [max(p[y * w + x] for p in planes) for x, y in points if 0 <= x < w and 0 <= y < h
                      and not any(a <= x < c and b <= y < d for a, b, c, d in self.hidden)]
            return statistics.median(values) if len(values) * 2 >= len(points) else None

        xs, ys = range(x0, x1, 3), range(y0, y1, 2)
        sides = [side([(x, y0 - 4) for x in xs]), side([(x, y1 + 3) for x in xs]),
                 side([(x0 - 4, y) for y in ys]), side([(x1 + 3, y) for y in ys])]
        known = [s for s in sides if s is not None]
        # A box in a corner of the picture still has two sides
        return len(known) >= 2 and sum(s >= LIT for s in known) >= max(2, len(known) - 1)


def number(path):
    return [int(p) if p.isdigit() else p for p in re.split(r"(\d+)", path.name)]


def decode(path, fps=None):
    size = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,avg_frame_rate",
                           "-of", "csv=p=0", str(path)], capture_output=True, text=True).stdout.strip().split(",")
    if len(size) < 3:
        return
    w, h = int(size[0]), int(size[1])
    up, down = (int(v) for v in size[2].split("/"))
    rate = fps or (up / down if up and down else 0)
    # Planar, and in the order green, blue, red, which matters to nothing here
    command = ["ffmpeg", "-v", "error", "-i", str(path), "-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "gbrp", "-"]
    with subprocess.Popen(command, stdout=subprocess.PIPE) as run:
        i = 0
        while len(data := run.stdout.read(w * h * 3)) == w * h * 3:
            yield w, h, data, i / rate if rate else None, i
            i += 1


def pictures(sources, fps):
    for source in map(Path, sources):
        if source.is_dir():
            files = sorted((p for p in source.iterdir() if p.suffix.lower() in PICTURES), key=number)
        else:
            files = [source]
        first = files[0].stat().st_mtime if files else 0
        for k, file in enumerate(files):
            still = file.suffix.lower() in PICTURES
            for w, h, data, time, i in decode(file, fps):
                if still:
                    time = k / fps if fps else file.stat().st_mtime - first
                yield Picture(file.name if still else f"{file.name}#{i}", w, h, data, time)


def differ(a, b):
    pairs = [abs(x - y) for x, y in zip(a.small, b.small) if x is not None and y is not None]
    return sum(pairs) / max(len(pairs), 1)


def alike(a, b):
    return differ(a, b) <= max(2.5, 0.12 * max(a.mean, b.mean))


def flicker(before, now, after):
    """The largest group of parts that change and come back: size, -1 darker or 1 brighter, place."""
    best = (0, 0, None)
    for sign in (-1, 1):
        # In a dark scene a part that is gone is gone by less than STEP
        changed = {i for i, (a, b, c) in enumerate(zip(before.small, now.small, after.small)) if None not in (a, b, c)
                   and abs(a - c) <= SAME and min((b - a) * sign, (b - c) * sign) >= min(STEP, max(6, 0.6 * min(a, c)) if sign < 0 else STEP)}
        while changed:
            group, todo = set(), [changed.pop()]
            while todo:
                i = todo.pop()
                group.add(i)
                for j in (i - TW, i + TW, i - 1 if i % TW else -1, i + 1 if (i + 1) % TW else -1):
                    if j in changed:
                        changed.discard(j)
                        todo.append(j)
            if len(group) > best[0]:
                xs, ys = [i % TW for i in group], [i // TW for i in group]
                best = (len(group), sign, (min(xs) / TW, min(ys) / TH, (max(xs) + 1) / TW, (max(ys) + 1) / TH))
    return best


def check(looked):
    """[(kind, number of the picture, text)] in the order of the pictures."""
    out, n = [], len(looked)
    boxes = [(i, b) for i, p in enumerate(looked) for b in p.boxes]
    fixed = []
    for i, b in boxes:
        for f in fixed:
            if all(abs(x - y) <= 3 for x, y in zip(f[1], b)):
                f[2].append(i)
                break
        else:
            fixed.append((i, b, [i]))
    for i, b, where in fixed:
        text = f"{b[2] - b[0]}x{b[3] - b[1]} at {b[0]},{b[1]}"
        if len(where) >= 5 and len(where) > n / 2:
            out.append((looked[i].kinds[b], i, f"{text}, fixed: in {len(where)} of {n} pictures"))
        else:
            out += [(looked[i].kinds[b], k, text) for k in where]
    i = 0
    while i < n:
        if looked[i].black:
            j = i
            while j < n and looked[j].black:
                j += 1
            if 0 < i and j < n and j - i <= 3:
                a, b = looked[i - 1], looked[j]
                fade = i > 1 and a.mean < 0.6 * looked[i - 2].mean
                out.append(("black" if alike(a, b) and not fade else "cut", i, f"{j - i} black, brightness {a.mean:.0f} before and {b.mean:.0f} after"))
            i = j
        else:
            i += 1
    i = 1
    while i < n - 1:
        step = 1
        for long in (1, 2):
            if i + long >= n or any(looked[k].black for k in range(i - 1, i + long + 1)):
                break
            if not alike(looked[i - 1], looked[i + long]):
                continue
            size, sign, at = min((flicker(looked[i - 1], looked[k], looked[i + long]) for k in range(i, i + long)), key=lambda f: f[0])
            if size >= PARTS:
                out.append(("flicker" if sign < 0 else "flash", i, f"{long} long, {100 * size / TW / TH:.1f}% of the picture, "
                            f"from {at[0]:.2f},{at[1]:.2f} to {at[2]:.2f},{at[3]:.2f}"))
                step = long
                break
        i += step
    return sorted(out, key=lambda o: o[1])


COUNTED = ("box", "black", "flicker")
HUD = (0.79, 0.0, 0.21, 0.27)


def report(looked, everything):
    found = check(looked)
    gaps = [b.time - a.time for a, b in zip(looked, looked[1:]) if a.time is not None and b.time is not None]
    gap = statistics.median(gaps) if gaps else None
    for kind, i, text in found:
        if kind in COUNTED or everything:
            at = f"{looked[i].time:8.2f} s" if looked[i].time is not None else ""
            print(f"{'FAULT' if kind in COUNTED else 'note '} {kind:8} {at} {looked[i].name}: {text}")
    counts = {k: sum(f[0] == k for f in found) for k in (*COUNTED, "cut", "flash", "gap", "edge")}
    print(f"{len(looked)} pictures, " + ", ".join(f"{v} {k}" for k, v in counts.items()))
    if gap is None or gap > NEAR:
        print(f"WARNING: the pictures are {f'{gap:.1f} s' if gap else 'an unknown time'} apart. black and flicker would mostly be missed; only box says something.")
    return found


def test():
    """Made-up scenes, without and with faults."""
    import math
    W, H = 480, 270

    def scene(t, light=1.0, seed=0, bars=0, box=None, dark=None, bright=None, black=False):
        rows = []
        for y in range(H):
            if black or y < bars or y >= H - bars:
                rows.append(bytes(W))
                continue
            row = bytearray(W)
            for x in range(W):
                v = 60 + 30 * math.sin((x + t * 2) / (17 + seed)) + 25 * math.sin(y / (11 + seed) + seed) + ((x * 7919 + y * 104729 + t) % 13)
                row[x] = max(4, min(255, int(v * light)))
            for area, value in ((box, 0), (bright, 250)):
                if area and area[1] <= y < area[3]:
                    row[area[0]:area[2]] = bytes([value]) * (area[2] - area[0])
            if dark and dark[1] <= y < dark[3]:
                row[dark[0]:dark[2]] = bytes(v // 4 + 4 for v in row[dark[0]:dark[2]])
            rows.append(bytes(row))
        return b"".join(rows) * 3

    def series(*steps):
        return [Picture(str(i), W, H, scene(i, **s), i / 60).look([]) for i, s in enumerate(steps)]
    plain, box = {}, (200, 100, 260, 140)
    cases = {
        "nothing": ([plain] * 6, []),
        "bars": ([dict(bars=33)] * 6, []),
        "bars come": ([plain] * 3 + [dict(bars=33)] * 3, []),
        "change of scene": ([plain] * 3 + [dict(seed=9)] * 3, []),
        "fade": ([dict(light=1 - i / 5) for i in range(5)] + [dict(black=True)] * 2 + [dict(light=i / 5) for i in range(1, 6)], []),
        "cut with black": ([plain] * 3 + [dict(black=True)] + [dict(seed=9)] * 3, []),
        "long black": ([plain] * 3 + [dict(black=True)] * 8 + [plain] * 3, []),
        "a shot": ([plain] * 3 + [dict(bright=(100, 60, 220, 160))] + [plain] * 3, []),
        "one box": ([plain] * 3 + [dict(box=box)] + [plain] * 3, ["box", "flicker"]),
        "a small box": ([plain] * 3 + [dict(box=(300, 90, 330, 106))] + [plain] * 3, ["box"]),
        "box in the dark": ([dict(light=0.15)] * 3 + [dict(light=0.15, box=box)] + [dict(light=0.15)] * 3, ["box", "flicker"]),
        "box beside bars": ([dict(bars=33)] * 3 + [dict(bars=33, box=(0, 33, 80, 73))] + [dict(bars=33)] * 3, ["box", "flicker"]),
        "dark ground at the edge": ([dict(box=(1, 252, 156, 270))] * 8, []),
        "box at the edge": ([plain] * 3 + [dict(box=(0, 200, 60, 240))] + [plain] * 3, ["box", "flicker"]),
        "a box that stays": ([dict(box=box)] * 8, ["box"]),
        "a black frame": ([plain] * 3 + [dict(black=True)] + [plain] * 3, ["black"]),
        "two in the dark": ([dict(light=0.12)] * 3 + [dict(black=True)] * 2 + [dict(light=0.12)] * 3, ["black"]),
        "flicker": ([plain] * 3 + [dict(dark=(60, 60, 300, 200))] + [plain] * 3, ["flicker"]),
        "flicker, two long": ([plain] * 3 + [dict(dark=(60, 60, 300, 200))] * 2 + [plain] * 3, ["flicker"]),
        "flicker everywhere": ([plain] * 3 + [dict(light=0.4)] + [plain] * 3, ["flicker"]),
    }
    bad = 0
    for name, (steps, want) in cases.items():
        got = [f[0] for f in check(series(*steps)) if f[0] in COUNTED]
        right = sorted(set(got)) == sorted(want) and len(got) == len(want)
        bad += not right
        print("pass" if right else "FAIL", name, "" if right else f"found {got}, not {want}")
    print(f"{len(cases) - bad} of {len(cases)} right")
    return bool(bad)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("source", nargs="*")
    parser.add_argument("--hud", action="store_true")
    parser.add_argument("--crop", default="0,0,0,0")
    parser.add_argument("--ignore", action="append", default=[])
    parser.add_argument("--fps", type=float)
    parser.add_argument("--keep", type=Path)
    parser.add_argument("--all", action="store_true")
    parser.add_argument("--test", action="store_true")
    args = parser.parse_args()
    if args.test:
        return test()
    crop = [int(v) for v in args.crop.split(",")]
    ignore = [tuple(float(v) for v in i.split(",")) for i in args.ignore] + ([HUD] if args.hud else [])
    looked = [p.cut(crop).look(ignore) for p in pictures(args.source, args.fps)]
    if not looked:
        print("no pictures")
        return 2
    found = [f for f in report(looked, args.all) if f[0] in COUNTED]
    if args.keep and found:
        args.keep.mkdir(parents=True, exist_ok=True)
        wanted = {looked[k].name for _, i, _ in found for k in range(max(0, i - 1), min(len(looked), i + 3))}
        for p in pictures(args.source, args.fps):
            if p.name in wanted:
                subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "gbrp", "-s", f"{p.w}x{p.h}", "-i", "-",
                                "-frames:v", "1", str(args.keep / (re.sub(r"[^\w.-]", "-", p.name) + ".png"))], input=p.data, check=True)
        print(f"{len(wanted)} pictures in {args.keep}")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
