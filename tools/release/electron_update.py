#!/usr/bin/env python3
"""Writes latest.yml, which moves the Electron app (Hydra 4) to this one.

Its updater, electron-updater, reads latest.yml from the repository's latest
GitHub release and runs the .exe it lists: hydra-installer, which installs the
newest Hydra. Only installs whose stable random share falls below
stagingPercentage see the update.

  electron_update.py --version 5.0.5 --percentage 25 \
      < hydra-installer.exe > latest.yml
"""

import argparse
import base64
import datetime
import hashlib
import sys

# The release has the installer under this name.
INSTALLER = "hydra-installer.exe"
# hydra-installer needs Windows 10. electron-updater compares it with
# os.release(), which is 6.x on older versions
MINIMUM_WINDOWS = "10.0.0"


def percentage(text):
    if not text.isdigit() or int(text) > 100:
        raise argparse.ArgumentTypeError(f"{text!r} is not a whole number from 0 to 100")
    return int(text)


def latest_yml(version, share, installer, moment):
    sha512 = base64.b64encode(hashlib.sha512(installer).digest()).decode()
    return f"""version: {version}
files:
  - url: {INSTALLER}
    sha512: {sha512}
    size: {len(installer)}
path: {INSTALLER}
sha512: {sha512}
stagingPercentage: {share}
minimumSystemVersion: {MINIMUM_WINDOWS}
releaseDate: '{moment.strftime("%Y-%m-%dT%H:%M:%S.000Z")}'
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", required=True)
    parser.add_argument("--percentage", required=True, type=percentage)
    args = parser.parse_args()
    installer = sys.stdin.buffer.read()
    if not installer.startswith(b"MZ"):
        sys.exit("electron_update.py: stdin is not a Windows executable")
    now = datetime.datetime.now(datetime.timezone.utc)
    sys.stdout.write(latest_yml(args.version, args.percentage, installer, now))


if __name__ == "__main__":
    main()
