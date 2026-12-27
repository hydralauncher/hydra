"""The macOS compatibility lab. Start with `./lab --help`."""

from pathlib import Path
import os

HERE = Path(__file__).resolve().parents[1]
WORKSPACE = HERE.parents[3]  # the folder that holds the worktrees, the toolchain and the builds


def output_folder():
    """Everything bulky goes outside the repository."""
    return Path(os.environ.get("HYDRA_LAB_OUTPUT", WORKSPACE / "build" / "lab"))


def toolchain():
    return Path(os.environ.get("HYDRA_LLVM_MINGW", WORKSPACE / "toolchain" / "llvm-mingw")) / "bin"


class LabError(Exception):
    """Something the person running the lab has to know, in a sentence."""
