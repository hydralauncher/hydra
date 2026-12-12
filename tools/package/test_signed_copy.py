"""Tests for signed-copy.py on small synthetic PE files, PE32 and PE32+.

release.yml's sign-windows job runs them before it signs anything:
python -I tools/package/test_signed_copy.py
"""

import importlib.util
import os
import struct
import unittest

_spec = importlib.util.spec_from_file_location(
    "signed_copy", os.path.join(os.path.dirname(os.path.abspath(__file__)), "signed-copy.py")
)
signed_copy = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(signed_copy)

PE_OFFSET = 0x80
COFF_TIMESTAMP = PE_OFFSET + 8  # TimeDateStamp, in the COFF header
DATA_DIRECTORY_ENTRIES = 16
FILE_SIZE = 0x400


def make_pe(plus):
    """An unsigned PE file: headers, an empty data directory and filler code."""
    data = bytearray(FILE_SIZE)
    data[:2] = b"MZ"
    struct.pack_into("<I", data, signed_copy.PE_HEADER_POINTER, PE_OFFSET)
    data[PE_OFFSET : PE_OFFSET + 4] = b"PE\0\0"
    optional = PE_OFFSET + signed_copy.OPTIONAL_HEADER_START
    magic = signed_copy.PE32_PLUS_MAGIC if plus else signed_copy.PE32_MAGIC
    struct.pack_into("<H", data, optional, magic)
    directories = optional + (
        signed_copy.PE32_PLUS_DATA_DIRECTORY if plus else signed_copy.PE32_DATA_DIRECTORY
    )
    struct.pack_into("<I", data, directories - 4, DATA_DIRECTORY_ENTRIES)
    code = directories + DATA_DIRECTORY_ENTRIES * signed_copy.DIRECTORY_ENTRY_SIZE
    for i in range(code, FILE_SIZE):
        data[i] = (i * 7 + 3) & 0xFF
    return data


def sign(unsigned, padding_byte=0, extra_padding=0):
    """What signing does: pad to 8 bytes, append a certificate table, point
    the Security entry at it and change the checksum."""
    checksum, security = signed_copy.header_fields(unsigned)
    signed = bytearray(unsigned)
    padding = -len(signed) % signed_copy.SIGNATURE_ALIGNMENT + extra_padding
    signed += bytes([padding_byte]) * padding
    certificate = b"\x30\x82" + bytes(range(64))
    struct.pack_into("<II", signed, security, len(signed), len(certificate))
    signed += certificate
    struct.pack_into("<I", signed, checksum, 0x1234ABCD)
    return signed


class SignedCopyTest(unittest.TestCase):
    def assert_copy(self, unsigned, signed):
        signed_copy.check(bytearray(unsigned), bytearray(signed))

    def assert_not_copy(self, unsigned, signed):
        with self.assertRaises(signed_copy.NotACopy):
            signed_copy.check(bytearray(unsigned), bytearray(signed))

    def test_accepts_a_signed_copy(self):
        for plus in (False, True):
            with self.subTest(plus=plus):
                unsigned = make_pe(plus)
                self.assert_copy(unsigned, sign(unsigned))

    def test_accepts_a_copy_padded_to_8_bytes(self):
        unsigned = make_pe(True)[:-3]
        self.assert_copy(unsigned, sign(unsigned))

    def test_rejects_changed_code(self):
        for plus in (False, True):
            with self.subTest(plus=plus):
                unsigned = make_pe(plus)
                signed = sign(unsigned)
                signed[FILE_SIZE - 16] ^= 0xFF
                self.assert_not_copy(unsigned, signed)

    def test_rejects_a_changed_header(self):
        unsigned = make_pe(True)
        signed = sign(unsigned)
        signed[COFF_TIMESTAMP] ^= 0xFF
        self.assert_not_copy(unsigned, signed)

    def test_rejects_a_signature_that_isnt_at_the_end(self):
        unsigned = make_pe(True)
        signed = sign(unsigned) + b"\0" * 8
        self.assert_not_copy(unsigned, signed)

    def test_rejects_a_bad_certificate_offset(self):
        unsigned = make_pe(True)
        signed = sign(unsigned)
        _, security = signed_copy.header_fields(unsigned)
        offset, size = struct.unpack_from("<II", signed, security)
        struct.pack_into("<II", signed, security, offset - 8, size + 8)
        self.assert_not_copy(unsigned, signed)

    def test_rejects_nonzero_padding(self):
        unsigned = make_pe(True)[:-3]
        self.assert_not_copy(unsigned, sign(unsigned, padding_byte=0xCC))

    def test_rejects_more_padding_than_alignment_needs(self):
        unsigned = make_pe(True)
        signed = sign(unsigned, extra_padding=signed_copy.SIGNATURE_ALIGNMENT)
        self.assert_not_copy(unsigned, signed)

    def test_rejects_an_unsigned_file_that_has_a_signature(self):
        unsigned = make_pe(True)
        _, security = signed_copy.header_fields(unsigned)
        struct.pack_into("<II", unsigned, security, 0x200, 0x10)
        # signing overwrites the entry, so only the check on the unsigned file catches it
        self.assert_not_copy(unsigned, sign(unsigned))

    def test_rejects_a_missing_signature(self):
        unsigned = make_pe(True)
        self.assert_not_copy(unsigned, unsigned)

    def test_rejects_a_different_format(self):
        self.assert_not_copy(make_pe(False), sign(make_pe(True)))

    def test_rejects_a_data_directory_without_a_security_entry(self):
        unsigned = make_pe(True)
        signed = sign(unsigned)
        # the same files, with a data directory that stops before the entry
        optional = PE_OFFSET + signed_copy.OPTIONAL_HEADER_START
        count = optional + signed_copy.PE32_PLUS_DATA_DIRECTORY - 4
        for data in (unsigned, signed):
            struct.pack_into("<I", data, count, signed_copy.SECURITY_ENTRY)
        self.assert_not_copy(unsigned, signed)

    def test_rejects_files_that_arent_pe(self):
        self.assert_not_copy(b"not a PE file" * 8, b"not a PE file" * 9)
        broken = make_pe(True)
        broken[PE_OFFSET : PE_OFFSET + 4] = b"XX\0\0"
        self.assert_not_copy(broken, sign(make_pe(True)))


if __name__ == "__main__":
    unittest.main()
