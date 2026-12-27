"""Builds the agent and the test programs. Each output carries the hash of what
it was made from, so nothing stale is ever measured."""

import hashlib
import json
import subprocess
from concurrent.futures import ThreadPoolExecutor

from . import HERE, LabError, output_folder, toolchain

SOURCES = HERE / "tests" / "src"
ARCHES = {"x86_64": "x86_64-w64-mingw32", "i386": "i686-w64-mingw32"}
FLAGS = ["-O2", "-g0", "-ffp-contract=off", "-Wall", "-Wextra", "-Werror", "-static", "-s"]
ARCH_FLAGS = {"x86_64": [], "i386": ["-msse2", "-mfpmath=sse"]}
LIBRARIES = ["-lwinmm", "-lgdi32", "-luser32", "-ld3d11", "-ldxgi", "-ld3d9", "-lopengl32", "-ldxguid"]
PARTS = {"framepace.cpp": ["framepace_d3d9.cpp", "framepace_d3d8.cpp"]}  # programs of more than one file
CAPTURE = HERE / "capture"
JOBS = 2  # other builds share this machine


def digest(*parts):
    total = hashlib.sha256()
    for part in parts:
        total.update(part if isinstance(part, bytes) else str(part).encode())
        total.update(b"\0")
    return total.hexdigest()


def file_hash(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def make(output, key, command):
    """Runs `command` unless `output` was already made from `key`."""
    stamp = output.with_name(output.name + ".made-from")
    if output.exists() and stamp.exists() and stamp.read_text() == key:
        return False
    output.parent.mkdir(parents=True, exist_ok=True)
    stamp.unlink(missing_ok=True)
    result = subprocess.run([str(part) for part in command], capture_output=True, text=True)
    if result.returncode:
        raise LabError(f"building {output.name} failed:\n{result.stderr.strip()}")
    stamp.write_text(key)
    return True


def build_agent():
    source, output = HERE / "agent" / "labagent.swift", output_folder() / "bin" / "labagent"
    command = ["/usr/bin/swiftc", "-O", "-swift-version", "5", source, "-o", output]
    make(output, digest(source.read_bytes(), *command), command)
    return output


def compiler_version():
    clang = toolchain() / "clang"
    if not clang.exists():
        raise LabError(f"no llvm-mingw at {toolchain()} (set HYDRA_LLVM_MINGW to its folder)")
    return subprocess.run([str(clang), "--version"], capture_output=True, text=True).stdout.splitlines()[0]


def build_program(source, arch, version):
    path = SOURCES / source
    parts = [SOURCES / part for part in PARTS.get(source, [])]
    output = output_folder() / "programs" / f"{path.stem}-{arch}.exe"
    compiler = toolchain() / f"{ARCHES[arch]}-{'clang++' if path.suffix == '.cpp' else 'clang'}"
    extra = ["-fms-extensions"] if path.suffix == ".cpp" else []
    command = [compiler, *FLAGS, *ARCH_FLAGS[arch], *extra, path, *parts, "-o", output, *LIBRARIES]
    headers = [header.read_bytes() for header in sorted(SOURCES.glob("*.h")) + parts]
    make(output, digest(version, path.read_bytes(), *headers, *command), command)
    return output


def build_capture(arch, version):
    """The hook that notes frame times, and the program that loads it."""
    made = []
    for name, flags in (("frametap.dll", ["-shared", "-Wno-unused-parameter"]), ("tapstart.exe", ["-lshell32"])):
        stem, suffix = name.split(".")
        source, output = CAPTURE / f"{stem}.c", output_folder() / "programs" / f"{stem}-{arch}.{suffix}"
        command = [toolchain() / f"{ARCHES[arch]}-clang", *FLAGS, *ARCH_FLAGS[arch], source, "-o", output, *flags]
        make(output, digest(version, source.read_bytes(), (CAPTURE / "frametap.h").read_bytes(), *command), command)
        made.append(output)
    return made


def build_programs():
    version = compiler_version()
    parts = [part for names in PARTS.values() for part in names]
    names = sorted(path.name for path in SOURCES.iterdir() if path.suffix in (".c", ".cpp") and path.name not in parts)
    with ThreadPoolExecutor(JOBS) as pool:
        jobs = {(name, arch): pool.submit(build_program, name, arch, version) for name in names for arch in ARCHES}
        capture = [pool.submit(build_capture, arch, version) for arch in ARCHES]
        built = {key: job.result() for key, job in jobs.items()}
        extras = [output for job in capture for output in job.result()]
    hashes = {output.name: file_hash(output) for output in [*built.values(), *extras]}
    (output_folder() / "programs" / "hashes.json").write_text(json.dumps({"compiler": version, "sha256": hashes}, indent=2) + "\n")
    return built


def build_native(name, arch, flags):
    """A native macOS build of a control program in tests/native."""
    source, output = HERE / "tests" / "native" / f"{name}.c", output_folder() / "native" / f"{name}-{arch}{'-'.join([''] + flags)}"
    command = ["/usr/bin/clang", "-arch", arch, "-ffp-contract=off", *flags, source, "-o", output]
    headers = [header.read_bytes() for header in sorted(SOURCES.glob("*.h"))]
    make(output, digest(source.read_bytes(), *headers, *command), command)
    return output
