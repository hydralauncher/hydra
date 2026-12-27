"""One lab at a time for each user, whatever folder each writes to: they share
the Mac they measure, launchd's name for the agent and the CrossOver bottle."""

import fcntl
import json
import os
import subprocess
import time
from pathlib import Path

from . import LabError, output_folder


def lock_file():
    # From the system and not from $TMPDIR, which differs between shells.
    folder = subprocess.run(["/usr/bin/getconf", "DARWIN_USER_TEMP_DIR"], capture_output=True, text=True).stdout.strip()
    return Path(folder or "/tmp") / f"gg.hydralauncher.lab-{os.getuid()}.lock"


class only_one:
    """Holds the lock, or says who does. With `wait`, waits for as long as it takes."""

    def __init__(self, wait=False, say=print, path=None, beside=None):
        # `beside` is the one process that may keep the lock: a script that has
        # finished measuring and waits for a person to answer its questions.
        self.wait, self.say, self.path, self.beside = wait, say, path or lock_file(), beside

    def __enter__(self):
        told = False
        while not self._take():
            if self.beside and self.beside in self._holders():
                self.say(f"The lock stays with process {self.beside}, as asked.")
                return self
            holder = self._holder()
            if not self.wait:
                raise LabError(f"another lab run is measuring ({holder}). Two at once would spoil both. Wait for it, or use --wait")
            if not told:
                self.say(f"Waiting for another lab run to end ({holder}).")
                told = True
            time.sleep(1)
        return self

    def _take(self):
        self.file = open(self.path, "a+")
        try:
            fcntl.flock(self.file, fcntl.LOCK_EX | fcntl.LOCK_NB)
            # The system may have swept the file away meanwhile; then this is a lock on nothing.
            if os.stat(self.path).st_ino == os.fstat(self.file.fileno()).st_ino:
                self.file.seek(0)
                self.file.truncate()
                self.file.write(json.dumps({"pid": os.getpid(), "output": str(output_folder()), "since": time.strftime("%H:%M:%S")}))
                self.file.flush()
                return True
        except OSError:
            pass
        self.file.close()
        return False

    def _holders(self):
        """The processes that have the lock's file open, from the system."""
        said = subprocess.run(["/usr/sbin/lsof", "-t", "--", str(self.path)], capture_output=True, text=True).stdout
        return {int(line) for line in said.split()} - {os.getpid()}

    def _holder(self):
        try:
            about = json.loads(self.path.read_text())
            return f"process {about['pid']}, since {about['since']}, writing to {about['output']}"
        except (OSError, ValueError, KeyError):
            return "it didn't say who it is"

    def __exit__(self, *_):
        self.file.close()
