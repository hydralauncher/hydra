#!/usr/bin/env python3
"""Writes latest.yml, which moves the Electron app (Hydra 4) to this one.

Its updater, electron-updater, reads latest.yml from the repository's latest
GitHub release and runs the .exe it lists: hydra-installer, which installs the
newest Hydra. Only installs whose stable random share falls below
stagingPercentage see the update.

  electron_update.py --version 5.0.5 --installer hydra-installer.exe \
      [--percentage 25] [--previous latest.yml] --out latest.yml

Without --percentage, the share of --previous stays (5 when there is none).
"""

import argparse
import base64
import datetime
import hashlib
import pathlib
import re
import sys

FIRST_PERCENTAGE = 5
# hydra-installer needs Windows 10. electron-updater compares it with
# os.release(), which is 6.x on older versions
MINIMUM_WINDOWS = "10.0.0"
PERCENTAGE = re.compile(r"^stagingPercentage: (\d+)$", re.MULTILINE)


def percentage(text):
    if not text.isdigit() or int(text) > 100:
        raise argparse.ArgumentTypeError(f"{text!r} is not a whole number from 0 to 100")
    return int(text)


def previous_percentage(path):
    if path is None or not path.is_file():
        return FIRST_PERCENTAGE
    match = PERCENTAGE.search(path.read_text(encoding="utf-8"))
    if match is None:
        sys.exit(f"electron_update.py: no stagingPercentage in {path}")
    return percentage(match[1])


def latest_yml(version, name, data, share, moment):
    sha512 = base64.b64encode(hashlib.sha512(data).digest()).decode()
    return f"""version: {version}
files:
  - url: {name}
    sha512: {sha512}
    size: {len(data)}
path: {name}
sha512: {sha512}
stagingPercentage: {share}
minimumSystemVersion: {MINIMUM_WINDOWS}
releaseDate: '{moment.strftime("%Y-%m-%dT%H:%M:%S.000Z")}'
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", required=True)
    parser.add_argument("--installer", required=True, type=pathlib.Path)
    parser.add_argument("--percentage", type=percentage)
    parser.add_argument("--previous", type=pathlib.Path)
    parser.add_argument("--out", required=True, type=pathlib.Path)
    args = parser.parse_args()
    share = args.percentage
    if share is None:
        share = previous_percentage(args.previous)
    text = latest_yml(
        args.version,
        args.installer.name,
        args.installer.read_bytes(),
        share,
        datetime.datetime.now(datetime.timezone.utc),
    )
    args.out.write_text(text, encoding="utf-8", newline="\n")
    print(f"{args.out}: {args.version} for {share}% of the Electron installs")


if __name__ == "__main__":
    main()
