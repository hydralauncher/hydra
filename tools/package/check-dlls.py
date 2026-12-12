"""Fails the Windows package when one of its programs needs a DLL that
neither the package nor Windows has. Windows names that DLL and refuses to
start the program ("MSVCP140.dll was not found"), so the program never gets
to log anything.

Reads the imports and delay-load imports of every .exe, .dll and .pyd in
the folder. A DLL counts as present when it is beside the program, is an
API set (api-ms-win-*, ext-ms-win-*), or is in the build machine's system
folder. Windows looks in the folder of the process's executable, never in
the folders above it, so a nested .exe needs its own copies. A .dll in a
folder without an .exe also finds what sits beside the nearest .exe above
it, the program that loads it. A Python module (.pyd) runs inside the
package's own Python, so it also finds what sits beside that Python's DLL
(Legendary's Python folder brings its own vcruntime140.dll). The Visual C++
runtime and the old DirectX redistributables are in the system folder only
when something installed them, so the system folder never counts for
those. Run it on Windows. Exits 1 when a DLL is missing.

Usage: python -I check-dlls.py <package folder>
"""

import collections
import os
import re
import struct
import sys

PROGRAMS = (".exe", ".dll", ".pyd")
PYTHON_DLL = re.compile(r"^python3\d*\.dll$", re.IGNORECASE)

REDISTRIBUTABLE = re.compile(
    r"^(?:msvcp|vcruntime|concrt|vccorlib|vcomp|vcamp|mfcm?|msvcr)\d"
    r"|^ucrtbased\.dll$"
    r"|^d3dx(?:9|10|11)_"
    r"|^d3dcompiler_(?!47\.dll$)\d"
    r"|^xinput1_[123]\.dll$"
    r"|^x3daudio"
    r"|^xactengine"
    r"|^xaudio2_[0-7]\.dll$",
    re.IGNORECASE,
)

MACHINE_I386 = 0x14C
MACHINE_AMD64 = 0x8664
MACHINE_ARM64 = 0xAA64

# PE/COFF layout (Microsoft's "PE Format" specification), offsets in bytes
DOS_HEADER_SIZE = 0x40
DOS_SIGNATURE = b"MZ"
DOS_PE_HEADER_OFFSET = 0x3C
PE_SIGNATURE = b"PE\0\0"
# from the PE signature
COFF_MACHINE = 4
COFF_SECTION_COUNT = 6
COFF_OPTIONAL_HEADER_SIZE = 20
OPTIONAL_HEADER = 24

OptionalLayout = collections.namedtuple(
    "OptionalLayout", "image_base image_base_format directory_count directories"
)
# by the optional header's magic, from the optional header
OPTIONAL_LAYOUTS = {
    0x10B: OptionalLayout(image_base=28, image_base_format="<I", directory_count=92, directories=96),  # PE32
    0x20B: OptionalLayout(image_base=24, image_base_format="<Q", directory_count=108, directories=112),  # PE32+
}
DATA_DIRECTORY_SIZE = 8
IMPORT_DIRECTORY = 1
DELAY_IMPORT_DIRECTORY = 13

SECTION_HEADER_SIZE = 40
# VirtualSize, VirtualAddress, SizeOfRawData, PointerToRawData, after the 8-byte name
SECTION_SPAN = 8
SECTION_SPAN_FORMAT = "<IIII"

IMPORT_DESCRIPTOR_SIZE = 20
IMPORT_DESCRIPTOR_NAME = 12
DELAY_DESCRIPTOR_SIZE = 32
# Attributes, DllNameRVA
DELAY_DESCRIPTOR_NAME_FORMAT = "<II"
# before Visual C++ 7, delay-load descriptors held addresses instead
DELAY_ATTRIBUTE_RVA = 1


class NotAProgram(Exception):
    pass


def u16(data, at):
    return struct.unpack_from("<H", data, at)[0]


def u32(data, at):
    return struct.unpack_from("<I", data, at)[0]


def c_string(data, at):
    end = data.index(b"\0", at)
    return data[at:end].decode("ascii", "replace")


def imports(data):
    """(machine, [(dll, delay-loaded)]) of a PE image."""
    if len(data) < DOS_HEADER_SIZE or data[: len(DOS_SIGNATURE)] != DOS_SIGNATURE:
        raise NotAProgram()
    pe = u32(data, DOS_PE_HEADER_OFFSET)
    if data[pe : pe + len(PE_SIGNATURE)] != PE_SIGNATURE:
        raise NotAProgram()
    machine = u16(data, pe + COFF_MACHINE)
    sections = u16(data, pe + COFF_SECTION_COUNT)
    optional_size = u16(data, pe + COFF_OPTIONAL_HEADER_SIZE)
    optional = pe + OPTIONAL_HEADER
    layout = OPTIONAL_LAYOUTS.get(u16(data, optional))
    if layout is None:
        raise NotAProgram()
    image_base = struct.unpack_from(layout.image_base_format, data, optional + layout.image_base)[0]
    directory_count = u32(data, optional + layout.directory_count)
    directories = optional + layout.directories

    table = optional + optional_size
    spans = []
    for i in range(sections):
        at = table + i * SECTION_HEADER_SIZE + SECTION_SPAN
        virtual_size, virtual_address, raw_size, raw_at = struct.unpack_from(SECTION_SPAN_FORMAT, data, at)
        spans.append((virtual_address, max(virtual_size, raw_size), raw_at))

    def offset(rva):
        for start, size, raw_at in spans:
            if start <= rva < start + size:
                return rva - start + raw_at
        raise ValueError(f"RVA {rva:#x} is in no section")

    def directory(index):
        if index >= directory_count:
            return 0
        return u32(data, directories + index * DATA_DIRECTORY_SIZE)

    found = []
    rva = directory(IMPORT_DIRECTORY)
    if rva:
        at = offset(rva)
        while True:
            name = u32(data, at + IMPORT_DESCRIPTOR_NAME)
            if not name:
                break
            found.append((c_string(data, offset(name)), False))
            at += IMPORT_DESCRIPTOR_SIZE
    rva = directory(DELAY_IMPORT_DIRECTORY)
    if rva:
        at = offset(rva)
        while True:
            attributes, name = struct.unpack_from(DELAY_DESCRIPTOR_NAME_FORMAT, data, at)
            if not name:
                break
            if not attributes & DELAY_ATTRIBUTE_RVA:
                name -= image_base
            found.append((c_string(data, offset(name)), True))
            at += DELAY_DESCRIPTOR_SIZE
    return machine, found


def system_folder(machine):
    root = os.environ.get("SystemRoot", r"C:\Windows")
    if machine == MACHINE_I386:
        return os.path.join(root, "SysWOW64")
    # a 32-bit Python sees SysWOW64 under System32's name
    native = os.path.join(root, "Sysnative")
    return native if os.path.isdir(native) else os.path.join(root, "System32")


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    root = os.path.abspath(sys.argv[1])
    names_in = {}
    programs = []
    for dirpath, _, files in os.walk(root):
        names_in[dirpath] = {f.lower() for f in files}
        programs.extend(os.path.join(dirpath, f) for f in files if f.lower().endswith(PROGRAMS))
    pythons = [folder for folder, names in names_in.items() if any(PYTHON_DLL.match(n) for n in names)]
    system_names = {}

    def has_executable(folder):
        return any(n.endswith(".exe") for n in names_in.get(folder, ()))

    def search_folders(path):
        folder = os.path.dirname(path)
        folders = [folder]
        if path.lower().endswith(".pyd"):
            folders += pythons
        elif not path.lower().endswith(".exe"):
            while not has_executable(folder) and folder != root:
                folder = os.path.dirname(folder)
                if has_executable(folder):
                    folders.append(folder)
        return folders

    def present(dll, folders, machine):
        name = dll.lower()
        if name.startswith(("api-ms-win-", "ext-ms-win-")):
            return True
        if any(name in names_in.get(f, ()) for f in folders):
            return True
        if REDISTRIBUTABLE.search(name):
            return False
        system = system_folder(machine)
        if system not in system_names:
            system_names[system] = {f.lower() for f in os.listdir(system)}
        return name in system_names[system]

    checked = 0
    missing = []
    for path in sorted(programs):
        with open(path, "rb") as f:
            data = f.read()
        try:
            machine, needed = imports(data)
        except NotAProgram:
            continue
        if machine not in (MACHINE_I386, MACHINE_AMD64, MACHINE_ARM64):
            continue
        checked += 1
        folders = search_folders(path)
        for dll, delayed in needed:
            if not present(dll, folders, machine):
                missing.append((os.path.relpath(path, root), dll, delayed))
    print(f"checked the imports of {checked} programs")
    for program, dll, delayed in missing:
        print(f"  {program} needs {dll}{' (delay-loaded)' if delayed else ''}, which is not in the package")
    return 1 if missing else 0


if __name__ == "__main__":
    sys.exit(main())
