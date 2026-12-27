"""The conversation with labagent, which launchd runs in the user's graphical
session for as long as a lab run lasts."""

import json
import os
import plistlib
import re
import shutil
import socket
import subprocess
import tempfile
import time
from pathlib import Path

from . import LabError, output_folder

LABEL = "gg.hydralauncher.lab.agent"


class Agent:
    def __init__(self, executable):
        self.executable = executable
        self.domain = f"gui/{os.getuid()}"
        self.loaded = False

    def __enter__(self):
        # A socket's path must be short, so it can't live in the output folder.
        self.folder = Path(tempfile.mkdtemp(prefix="hydra-lab-", dir="/tmp"))
        path = self.folder / "s"
        self.listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.listener.bind(str(path))
        self.listener.listen(1)
        self.listener.settimeout(20)
        log = output_folder() / "agent.log"
        plist = self.folder / "agent.plist"
        plist.write_bytes(plistlib.dumps({
            "Label": LABEL, "ProgramArguments": [str(self.executable), str(path)], "RunAtLoad": True,
            "ProcessType": "Interactive", "StandardOutPath": str(log), "StandardErrorPath": str(log),
        }))
        try:
            self._make_room()
            loaded = subprocess.run(["/bin/launchctl", "bootstrap", self.domain, str(plist)], capture_output=True, text=True)
            if loaded.returncode:
                raise LabError(f"nobody is logged in to the Mac's own screen, or launchd refused: {loaded.stderr.strip()}")
            self.loaded = True
            try:
                self.connection, _ = self.listener.accept()
            except socket.timeout:
                raise LabError(f"the agent didn't start; see {log}")
        except BaseException:
            self._clean()
            raise
        self.reader = self.connection.makefile("r", encoding="utf-8")
        return self

    def __exit__(self, *_):
        self.reader.close()
        self.connection.close()
        time.sleep(0.2)  # it ends by itself, stopping what it started
        self._clean()

    def _make_room(self, within=20):
        """The lock keeps other labs out, but not one from before there was a lock
        for each user. So never end an agent that is still at work."""
        limit = time.monotonic() + within
        while True:
            known = subprocess.run(["/bin/launchctl", "print", f"{self.domain}/{LABEL}"], capture_output=True, text=True)
            running = re.search(r"^\s*pid = (\d+)", known.stdout, re.M)
            if known.returncode or not running:
                return self._remove()
            if time.monotonic() > limit:
                raise LabError(f"another lab's agent is at work (process {running.group(1)}), so this one didn't start")
            time.sleep(0.5)

    def _remove(self):
        subprocess.run(["/bin/launchctl", "bootout", f"{self.domain}/{LABEL}"], capture_output=True)

    def _clean(self):
        if self.loaded:
            self._remove()
        self.listener.close()
        shutil.rmtree(self.folder, ignore_errors=True)

    def ask(self, request, timeout=60):
        self.connection.settimeout(timeout + 30)
        self.connection.sendall((json.dumps(request) + "\n").encode())
        answer = self.reader.readline()
        if not answer:
            raise LabError(f"the agent stopped; see {output_folder() / 'agent.log'}")
        return json.loads(answer)

    def machine(self, timers=False):
        return self.ask({"do": "machine", "timers": timers})
