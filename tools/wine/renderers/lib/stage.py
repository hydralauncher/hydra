#!/usr/bin/env python3
"""Check a staged renderer's binaries and write its renderer.json.

  stage.py <manifest.json> <renderer> <stage folder>

Fails when a binary has another architecture than its folder promises, needs a
newer macOS than the floor, or links a library that is neither macOS's nor ours.
"""
import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile

MACHINES = {0x014C: "i386", 0x8664: "x86_64", 0xAA64: "aarch64"}
# What a Wine architecture folder may hold. An arm64 Wine looks in
# aarch64-windows for x86_64 processes too, which can only use the ARM64EC half.
ALLOWED = {"i386-windows": {"i386"}, "aarch64-windows": {"arm64x", "arm64ec"}}


def pe_info(path):
    """The architecture, builtin mark and imported DLLs of a PE file."""
    with open(path, "rb") as handle:
        data = handle.read()
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe:pe + 4] != b"PE\0\0":
        sys.exit("%s is not a PE file" % path)
    machine, sections, _, _, _, opt_size, _ = struct.unpack_from("<HHIIIHH", data, pe + 4)
    opt = pe + 24
    wide = struct.unpack_from("<H", data, opt)[0] == 0x20B
    dirs = opt + (112 if wide else 96)
    table = [struct.unpack_from("<IIII", data, opt + opt_size + 40 * i + 8) for i in range(sections)]

    def offset(rva):
        for size, start, raw_size, raw in table:
            if start <= rva < start + max(size, raw_size):
                return raw + rva - start
        return None

    def text(rva):
        at = offset(rva)
        return data[at:data.index(b"\0", at)].decode()

    arch = MACHINES.get(machine, hex(machine))
    # IMAGE_LOAD_CONFIG_DIRECTORY64.CHPEMetadataPointer is set in hybrid images:
    # ARM64EC under x86_64's machine number, ARM64X under aarch64's.
    config_rva, _ = struct.unpack_from("<II", data, dirs + 8 * 10)
    if wide and config_rva:
        at = offset(config_rva)
        if struct.unpack_from("<I", data, at)[0] >= 0xD0 and struct.unpack_from("<Q", data, at + 0xC8)[0]:
            arch = {"aarch64": "arm64x", "x86_64": "arm64ec"}[arch]
    imports = []
    import_rva, _ = struct.unpack_from("<II", data, dirs + 8)
    at = offset(import_rva) if import_rva else None
    while at is not None and struct.unpack_from("<5I", data, at) != (0,) * 5:
        imports.append(text(struct.unpack_from("<I", data, at + 12)[0]).lower())
        at += 20
    return {
        "arch": arch,
        "builtin": data[0x40:0x50] == b"Wine builtin DLL",
        "imports": sorted(set(i for i in imports if not i.startswith("api-ms-"))),
    }


def output(*command):
    return subprocess.run(command, check=True, stdout=subprocess.PIPE, universal_newlines=True).stdout


def macho_info(path, floor):
    arch = output("lipo", "-archs", path).strip()
    if arch != "arm64":
        sys.exit("%s is %s, not arm64" % (path, arch))
    minos = re.search(r"minos (\S+)", output("vtool", "-show-build", path)).group(1)
    if [int(n) for n in minos.split(".")] > [int(n) for n in floor.split(".")]:
        sys.exit("%s needs macOS %s, the floor is %s" % (path, minos, floor))
    for line in output("otool", "-L", path).splitlines()[1:]:
        library = line.split(" (")[0].strip()
        if not library.startswith(("/usr/lib/", "/System/", "@rpath/", "@loader_path/")):
            sys.exit("%s links %s" % (path, library))
    subprocess.run(["codesign", "--verify", path], check=True)
    # Symbols no linked library has: Wine's, bound when Wine loads the file.
    wine = re.findall(r"external (\S+) \(dynamically looked up\)", output("nm", "-m", "-u", path))
    return {"arch": arch, "minos": minos, "wine_symbols": sorted(s[1:] for s in wine)}


def code_digest(path, info):
    """The digest of a file without its signature, which has the time in it."""
    if "minos" not in info:
        return info["sha256"]
    with tempfile.TemporaryDirectory() as folder:
        bare = os.path.join(folder, "bare")
        shutil.copyfile(path, bare)
        subprocess.run(["codesign", "--remove-signature", bare], check=True)
        with open(bare, "rb") as handle:
            data = bytearray(handle.read())
    # codesign leaves the segment that held the signature at its size in memory.
    if data[:4] == b"\xcf\xfa\xed\xfe":
        at = 32
        for _ in range(struct.unpack_from("<I", data, 16)[0]):
            command, size = struct.unpack_from("<II", data, at)
            if command == 0x19 and data[at + 8:at + 24].rstrip(b"\0") == b"__LINKEDIT":
                struct.pack_into("<Q", data, at + 32, 0)
            at += size
    return hashlib.sha256(data).hexdigest()


def main():
    manifest_path, name, stage = sys.argv[1:]
    with open(manifest_path) as handle:
        manifest = json.load(handle)
    spec = manifest["renderers"][name]
    files = {}
    for folder, _, names in sorted(os.walk(stage)):
        for file in sorted(names):
            path = os.path.join(folder, file)
            relative = os.path.relpath(path, stage)
            if os.path.islink(path) or relative.startswith("share/licenses/"):
                continue
            info = {}
            if file.endswith(".dll"):
                info = pe_info(path)
                wanted = ALLOWED[os.path.basename(folder)]
                if info["arch"] not in wanted:
                    sys.exit("%s is %s, not %s" % (relative, info["arch"], "/".join(wanted)))
                if not info["builtin"]:
                    sys.exit("%s has no Wine builtin mark" % relative)
            elif file.endswith((".so", ".dylib")):
                info = macho_info(path, os.environ["MACOSX_DEPLOYMENT_TARGET"])
            with open(path, "rb") as handle:
                data = handle.read()
            # What people get must not tell who built it, or where.
            for private in (os.path.expanduser("~"), os.path.dirname(manifest_path)):
                if private.encode() in data or private.encode("utf-16-le") in data:
                    sys.exit("%s holds the path %s" % (relative, private))
            info["sha256"] = hashlib.sha256(data).hexdigest()
            files[relative] = info
    if not os.listdir(os.path.join(stage, "share/licenses")):
        sys.exit("%s ships no licence text" % name)
    for api, dlls in spec["apis"].items():
        for dll in dlls:
            if not any(path.endswith("/" + dll) for path in files):
                sys.exit("%s has no %s for %s" % (name, dll, api))
    # Names the folder that holds this build's shader caches, so that an update
    # never reads what another build wrote. Signing again is not an update.
    code = ("%s %s\n" % (p, code_digest(os.path.join(stage, p), files[p])) for p in sorted(files))
    build = hashlib.sha256("".join(code).encode()).hexdigest()[:12]
    result = {"name": name, "build": build, **spec, "files": files}
    result["sources"] = {s: manifest["sources"][s] for s in spec["sources"]}
    with open(os.path.join(stage, "renderer.json"), "w") as handle:
        json.dump(result, handle, indent=2)
        handle.write("\n")
    for path, info in files.items():
        print("  %-52s %s" % (path, info.get("arch", "")))


if __name__ == "__main__":
    main()
