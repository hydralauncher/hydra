#!/usr/bin/env python3
"""Compares the frames of two runs that native/glass.m kept.

    pictures.py <a> <b> [--window <n>] [--sheet <file.png>]

A game shows other moments in every run unless its clock is held. So each frame of a is
compared with the frames of b beside it, `window` to each side, and the nearest counts.
For each: the mean difference of the pixels, from 0 to 255, and the share of pixels that
differ by more than 24. Two runs of one build tell how much of that is only the moment.
On a busy Mac a frame may hold the picture of a later one, as macOS uses its drawables again.
The sheet shows a above, b in the middle and the difference, four times as strong, below.
Needs numpy, and Pillow for the sheet.
"""
import argparse
import struct

import numpy as np


def frames(path):
    found, data, at = [], open(path, "rb").read(), 0
    while at + 20 <= len(data):
        number, w, h, _ = struct.unpack_from("<IIId", data, at)
        at += 20
        if at + w * h * 3 > len(data):
            break
        found.append((number, np.frombuffer(data, np.uint8, w * h * 3, at).reshape(h, w, 3).astype(np.int16)))
        at += w * h * 3
    return found


def nearest(frame, others):
    """The mean difference, the share of pixels far off, and which it was."""
    best = min(others, key=lambda o: np.abs(frame[1] - o[1]).mean() if o[1].shape == frame[1].shape else 999)
    d = np.abs(frame[1] - best[1])
    return d.mean(), (d.max(axis=2) > 24).mean(), best


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("a")
    parser.add_argument("b")
    parser.add_argument("--window", type=int, default=20)
    parser.add_argument("--sheet")
    args = parser.parse_args()
    a, b = frames(args.a), frames(args.b)
    rows = []
    for i, f in enumerate(a):
        beside = b[max(0, i - args.window):i + args.window + 1]
        if not beside:
            break
        rows.append((f, *nearest(f, beside)))
    if not rows:
        raise SystemExit("no frames to compare")
    mean, far = np.array([r[1] for r in rows]), np.array([r[2] for r in rows])
    print(f"{len(a)} and {len(b)} frames, {len(rows)} compared, {sum(m == 0 for m in mean)} equal in every pixel")
    print(f"mean difference: median {np.median(mean):.2f}, worst {mean.max():.2f} (frame {rows[int(mean.argmax())][0][0]})")
    print(f"pixels far off:  median {100 * np.median(far):.2f} %, worst {100 * far.max():.2f} %")
    if args.sheet:
        from PIL import Image
        columns = [rows[i] for i in np.linspace(0, len(rows) - 1, min(6, len(rows))).astype(int)]
        sheet = np.concatenate([np.concatenate([r[0][1], r[3][1], np.clip(4 * np.abs(r[0][1] - r[3][1]), 0, 255)]) for r in columns], axis=1)
        Image.fromarray(sheet.astype(np.uint8)).save(args.sheet)


if __name__ == "__main__":
    main()
