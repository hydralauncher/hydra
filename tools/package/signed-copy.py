"""Checks that a signed PE file is an unsigned one with an Authenticode
signature added, and nothing else changed. sign-windows.ps1 runs it on what
CodeSignTool returns and on every copy it takes from the signing cache, so a
release only ever carries signed copies of the files it built.

Signing a PE file appends the signature (the certificate table) after the
file's end, padded to 8 bytes, points the Security entry of the data
directory at it and updates the header checksum. Those are the only
differences allowed here. Whether the signature is valid, and whose it is,
sign-windows.ps1 checks separately (Get-AuthenticodeSignature).

Usage: python -I signed-copy.py <unsigned file> <signed file>
Exit 0 when the signed file is a signed copy of the unsigned one, 1 when not.
"""

import struct
import sys

# PE layout (the Microsoft PE format specification)
DOS_HEADER_SIZE = 0x40
PE_HEADER_POINTER = 0x3C  # e_lfanew: where the PE signature starts
OPTIONAL_HEADER_START = 24  # after "PE\0\0" (4 bytes) and the COFF header (20)
PE32_MAGIC = 0x10B
PE32_PLUS_MAGIC = 0x20B
# where the data directory starts in the optional header
PE32_DATA_DIRECTORY = 96
PE32_PLUS_DATA_DIRECTORY = 112
CHECKSUM_FIELD = 64  # CheckSum, in the optional header of both formats
DIRECTORY_ENTRY_SIZE = 8  # an address and a size, 4 bytes each
SECURITY_ENTRY = 4  # the certificate table's index in the data directory
SIGNATURE_ALIGNMENT = 8  # the certificate table starts on an 8-byte boundary


class NotACopy(Exception):
    pass


def header_fields(data):
    """Offsets of the header checksum and of the data directory's Security entry."""
    if data[:2] != b"MZ" or len(data) < DOS_HEADER_SIZE:
        raise NotACopy("not a PE file")
    pe = struct.unpack_from("<I", data, PE_HEADER_POINTER)[0]
    if data[pe : pe + 4] != b"PE\0\0":
        raise NotACopy("not a PE file")
    optional = pe + OPTIONAL_HEADER_START
    magic = struct.unpack_from("<H", data, optional)[0]
    if magic == PE32_MAGIC:
        directories = optional + PE32_DATA_DIRECTORY
    elif magic == PE32_PLUS_MAGIC:
        directories = optional + PE32_PLUS_DATA_DIRECTORY
    else:
        raise NotACopy(f"unknown optional header magic {magic:#x}")
    # NumberOfRvaAndSizes, the field just before the data directory
    if struct.unpack_from("<I", data, directories - 4)[0] <= SECURITY_ENTRY:
        raise NotACopy("the data directory has no Security entry")
    return optional + CHECKSUM_FIELD, directories + SECURITY_ENTRY * DIRECTORY_ENTRY_SIZE


def check(unsigned, signed):
    checksum, security = header_fields(unsigned)
    if header_fields(signed) != (checksum, security):
        raise NotACopy("the headers are laid out differently")
    if any(unsigned[security : security + DIRECTORY_ENTRY_SIZE]):
        raise NotACopy("the unsigned file already has a signature")
    offset, size = struct.unpack_from("<II", signed, security)
    if not offset or offset + size != len(signed):
        raise NotACopy("the signature isn't at the end of the signed file")
    padding = offset - len(unsigned)
    if not 0 <= padding < SIGNATURE_ALIGNMENT or any(signed[len(unsigned) : offset]):
        raise NotACopy("the signed file doesn't start with the unsigned one")
    for data in (unsigned, signed):
        data[checksum : checksum + 4] = bytes(4)
        data[security : security + DIRECTORY_ENTRY_SIZE] = bytes(DIRECTORY_ENTRY_SIZE)
    if signed[: len(unsigned)] != unsigned:
        raise NotACopy("the code differs")


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    with open(sys.argv[1], "rb") as f:
        unsigned = bytearray(f.read())
    with open(sys.argv[2], "rb") as f:
        signed = bytearray(f.read())
    try:
        check(unsigned, signed)
    except NotACopy as e:
        print(f"{sys.argv[2]} is not a signed copy of {sys.argv[1]}: {e}", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
