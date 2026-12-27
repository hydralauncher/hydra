#!/usr/bin/env python3
"""Tests scan.py with made-up secrets, at least one for each kind, in a repository
made for the test. The secrets are put together when it runs, so that neither the
check itself nor GitHub's takes this file for one that has secrets."""

import contextlib
import gzip
import hashlib
import io
import json
import os
import pathlib
import random
import shutil
import string
import subprocess
import tempfile
import unittest
import zipfile

import scan

PUBLIC = "Known Author", "known" + "@public.test"
DICE = random.Random(7)


def noise(length, letters=string.ascii_letters + string.digits):
    while True:
        made = "".join(DICE.choice(letters) for _ in range(length))
        if letters != string.ascii_letters + string.digits or length < 24 or scan.looks_random(made):
            return made


UP = string.ascii_uppercase + string.digits
WORD = "s3" + "cr3t" + "Pa55"
# kind: lines that must be found, each on its own
TEXTS = {
    "private key": ["-----BEGIN " + "PRIVATE KEY-----", "-----BEGIN RSA " + "PRIVATE KEY-----", "-----BEGIN OPENSSH " + "PRIVATE KEY-----", "AGE-SECRET-" + "KEY-1" + "Q" * 30],
    "certificate": ["-----BEGIN " + "CERTIFICATE-----", "-----BEGIN " + "CERTIFICATE REQUEST-----"],
    "token": ["AK" + "IA" + noise(16, UP), "gh" + "p_" + noise(36), "github" + "_pat_" + noise(50), "gl" + "pat-" + noise(20), "xo" + "xb-" + noise(30),
              "sk-" + "ant-" + noise(40), "sk" + "_live_" + noise(24), "AI" + "za" + noise(35), "np" + "m_" + noise(36), "h" + "f_" + noise(34),
              "ey" + "J" + noise(20) + ".ey" + "J" + noise(20) + "." + noise(20), "https://discord.com/api/" + "webhooks/123456/" + noise(30)],
    "password": [f'pass{"word"} = "{WORD}"', f"TO{'KEN'}={WORD}{WORD}", f"notary {'pass'}word " + "-".join(["abcd", "efgh", "ijkl", "mnop"])],
    "random text": ["value " + noise(40), "auth_blob 0123456789abcdef" + "fedcba9876543210"],
    "URL with sign-in": [f"https://someone:{WORD}@example.test/x", f"https://example.test/get?to{'ken'}={WORD}{WORD}"],
    "e-mail address": ["write to some.one" + "@mail.test", "Signed-off-by: A Person <person" + "@localhost>"],
    "home folder": ["/Us" + "ers/somebody/x", "message/Us" + "ers/somebody/x", "at(Us" + "ers/somebody)", "/ho" + "me/somebody/x", "C:\\Us" + "ers\\Somebody\\x", '"C:\\\\us' + 'ers\\\\Somebody\\\\x"', "x-Us" + "ers-somebody-projects"],
    "volume": ["/Vol" + "umes/Backup Disk/x"],
    "temporary folder": ["/var/fol" + "ders/ab/cdefgh0000gn/T/x", "/private/tmp/clau" + "de-501/x"],
    "host name": ["ping Somebodys-Mac" + "Book-Pro" + ".local", "ssh nas.fritz" + ".box"],
    "local address": ["server 192.168" + ".178.20", "at 10." + "0.0.17", "fe80" + "::1c2a:3bff:fe4d:5e6f"],
    "hardware address": ["a4:83" + ":e7:12:34:56"],
    "Steam id": ["7656119" + "8012345678", "[U:1" + ":12345678]", "userdata" + "/12345678/config"],
    "Steam account": ['"Account' + 'Name"  "some_player"', "steam.exe -log" + "in some_player x"],
    "Apple id of a team or key": ["Developer ID Application: Some One (" + "A1B2" + "C3D4E5)", "TeamIdentifier=" + "A1B2" + "C3D4E5", "A1B2" + "C3D4E5." + "com.example.app", "AuthKey" + "_A1B2" + "C3D4E5"],
    "licence to check": ["GNU " + "Affero General Public License", "SPDX-License-Identifier: " + "GPL-3.0-only"],
    "copyright of others": ["Copy" + "right (c) 2020 Some Company"],
    "project to check": ["taken from Not" + "Proton"],
    "Apple or CrossOver binary": ["D3DMetal" + ".framework/D3DMetal"],
}
FINE = [
    "sha256 e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855", "/Users/$USER/x /Users/<name>/x C:\\users\\%USERNAME%\\x",
    "Windows version 10.0.0.1", "ID3D12GraphicsCommandList_ResourceBarrier", 'password = "$PASSWORD"', "https://example.test:8080/a@b", "127.0.0.1 localhost",
    "patches/wine/0001-loader-Exec-with-4K-pages.patch", "std::chrono::seconds", "Copyright 2024 Los Broxas",
    "https://github.com/a/b/commit/89de358992ff7d14a789010f320d067866d9697d", "steam.exe -login %USER%",
]


class Repository:
    def __init__(self, folder):
        self.path = pathlib.Path(folder)
        self.git("init", "-q", "-b", "base")
        self.write("old.txt", "public /Us" + "ers/publicperson/x\n")
        self.commit("start")
        self.git("checkout", "-q", "-b", "work")

    def git(self, *arguments, who=PUBLIC):
        environment = {**os.environ, "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_SYSTEM": "/dev/null",
                       "GIT_AUTHOR_NAME": who[0], "GIT_AUTHOR_EMAIL": who[1], "GIT_COMMITTER_NAME": who[0], "GIT_COMMITTER_EMAIL": who[1]}
        return subprocess.run(["git", "-C", str(self.path), *arguments], check=True, env=environment, capture_output=True, text=True).stdout

    def write(self, name, data):
        file = self.path / name
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_bytes(data if isinstance(data, bytes) else data.encode())

    def commit(self, message, who=PUBLIC):
        self.git("add", "-A", "-f")
        self.git("commit", "-q", "--allow-empty", "-m", message, who=who)


class ScanTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = pathlib.Path(folder.name)
        (self.folder / "repo").mkdir()
        self.repo = Repository(self.folder / "repo")

    def results(self, private=None, allow=(), branch="work"):
        path = self.folder / "allow.json"
        path.write_text(json.dumps({"allow": list(allow)}))
        one = scan.Scan(self.repo.path, private or {}, scan.Allowed(path))
        self.addCleanup(one.blobs.close)
        return [each for each in one.branch(branch, "base")[1] if not each["allowed"]]

    def kinds(self, **more):
        return {one["kind"] for one in self.results(**more)}

    def test_each_kind_in_text(self):
        for kind, lines in TEXTS.items():
            for line in lines:
                with self.subTest(kind=kind, line=line[:6]):
                    self.assertIn(kind, {found[0] for found in scan.look_in(f"a\n{line}\nb\n", [])})

    def test_ordinary_text_is_fine(self):
        for line in FINE:
            with self.subTest(line=line):
                self.assertEqual([], scan.look_in(line, []))

    def test_found_in_an_old_version_and_masked(self):
        secret = TEXTS["token"][1]
        self.repo.write("a.txt", f"one\ntwo {secret}\n")
        self.repo.commit("add")
        self.repo.write("a.txt", "one\n")
        self.repo.commit("take it out")
        found = [one for one in self.results() if one["kind"] == "token"]
        self.assertEqual([("a.txt", "line 2", False)], [(one["file"], one["where"], one["last"]) for one in found])
        self.assertNotIn(secret[4:], found[0]["value"])

    def test_lines_of_the_base_are_public(self):
        self.repo.write("old.txt", "public /Us" + "ers/publicperson/x\nnew /Us" + "ers/newperson/x\n")
        self.repo.commit("change")
        found = self.results()
        self.assertEqual([("home folder", "newperson", "line 2", True)], [(one["kind"], one["raw"], one["where"], one["last"]) for one in found])

    def test_messages_people_and_names(self):
        self.repo.write("notes-Us" + "ers-somebody-x.txt", "x")
        for name in ("a.p12", "b.pem", "c.key", "d.cer", "e.csr", "f.mobileprovision", "g/.env", "h/id_ed25519", "loginusers.vdf"):
            self.repo.write(name, "x")
        self.repo.commit("see 192.168" + ".1.7", who=("Someone Else", "else" + "@private.test"))
        found = self.results()
        self.assertEqual({"author", "committer"} & {one["where"] for one in found if one["kind"] == "person new to the public history"}, {"author"})
        self.assertIn(("commit", "local address"), {(one["file"], one["kind"]) for one in found})
        self.assertIn("home folder", {one["kind"] for one in found if one["where"] == "name"})
        self.assertEqual(9, sum(one["kind"] == "file name" for one in found))

    def test_a_secret_that_only_a_merge_adds(self):
        self.repo.git("checkout", "-q", "-b", "side")
        self.repo.write("side.txt", "x")
        self.repo.commit("side")
        self.repo.git("checkout", "-q", "work")
        self.repo.write("work.txt", "x")
        self.repo.commit("work")
        self.repo.git("merge", "-q", "--no-ff", "--no-commit", "side")
        self.repo.write("side.txt", TEXTS["token"][0])
        self.repo.commit("merge")
        self.assertIn("token", self.kinds())

    def test_values_of_this_mac(self):
        private = {"/Us" + "ers/jdoe77": "home folder", "Jane Q Doe": "full name", "players_name": "Steam account"}
        self.repo.write("a.txt", "C:\\\\x JANE-q-doe\n%2FUs" + "ers%2Fjdoe77\n")
        self.repo.write("b.bin", b"\0\1" + "players_name".encode("utf-16-le") + b"\0")
        self.repo.commit("add")
        everything = [{"kind": kind, "path": "*", "value": ".*", "reason": "x"} for kind in ("value of this Mac: full name", "value of this Mac: home folder")]
        self.assertLessEqual({"value of this Mac: " + what for what in private.values()}, self.kinds(private=private, allow=everything))

    def test_a_first_name_alone(self):
        patterns = scan.private_patterns({"janinedoe": "user name", "Janine Q Doering": "full name"})
        for text in ("Us" + "ers/janine", "for Doering", "(Janine)"):
            self.assertIn("value of this Mac: part of a name", {one[0] for one in scan.look_in(text, patterns)}, text)
        self.assertEqual([], scan.look_in("janitor doe ninedoor", patterns))

    def test_binaries(self):
        path = b"/Us" + b"ers/somebody/x"
        self.repo.write("plain.bin", b"\0\1" + path + b"\0")
        self.repo.write("wide.bin", b"\1\0" + path.decode().encode("utf-16-le") + b"\0\0")
        self.repo.write("packed.gz", gzip.compress(path + b"\n"))
        zipped = io.BytesIO()
        with zipfile.ZipFile(zipped, "w", zipfile.ZIP_DEFLATED) as archive:
            archive.writestr("in/side.txt", path)
            archive.writestr("in/some.p12", b"x")
        self.repo.write("packed.zip", zipped.getvalue())
        self.repo.write("broken.gz", b"\x1f\x8b\x08broken")
        self.repo.commit("add")
        found = {(one["file"], one["kind"]) for one in self.results()}
        for name in ("plain.bin", "wide.bin", "packed.gz", "packed.zip"):
            self.assertLessEqual({(name, "binary file"), (name, "home folder")}, found)
        self.assertIn(("packed.zip", "file name"), found)
        self.assertIn(("broken.gz", "unreadable archive"), found)

    @unittest.skipUnless(shutil.which("openssl"), "needs openssl to make a certificate")
    def test_keys_and_certificates_by_content(self):
        def openssl(*arguments):
            subprocess.run(["openssl", *arguments], check=True, cwd=self.folder, capture_output=True)
        openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", "k", "-out", "c", "-subj", "/CN=made up", "-days", "1")
        openssl("req", "-new", "-key", "k", "-out", "r.der", "-outform", "DER", "-subj", "/CN=made up")
        openssl("x509", "-in", "c", "-outform", "DER", "-out", "c.der")
        openssl("rsa", "-in", "k", "-outform", "DER", "-out", "k.der")
        openssl("pkcs8", "-topk8", "-nocrypt", "-in", "k", "-outform", "DER", "-out", "k8.der")
        openssl("pkcs12", "-export", "-inkey", "k", "-in", "c", "-passout", "pass:x", "-out", "p.der")
        openssl("ecparam", "-name", "prime256v1", "-genkey", "-noout", "-outform", "DER", "-out", "e.der")
        expected = {"r": "certificate", "c": "certificate", "k": "private key", "k8": "private key", "p": "private key", "e": "private key"}
        for name, kind in expected.items():
            data = (self.folder / f"{name}.der").read_bytes()
            with self.subTest(name=name):
                self.assertTrue(scan.is_binary(data))
                self.assertIn(kind, {one[0] for one in scan.look_in_binary(data, [])})
                self.assertIn(kind, {one[0] for one in scan.look_in_binary(b"\xcf\xfa\xed\xfe\0" + data, [])}, "inside another file")
        packed = "".join((self.folder / "c").read_text().splitlines()[1:-1])
        self.assertIn("certificate", {one[0] for one in scan.look_in(packed, [])}, "base64 without its header")

    def test_large_files_patches_and_licences(self):
        self.repo.write("large.txt", "word\n" * 300_000)
        self.repo.write("a.patch", "GIT binary " + "patch\n")
        self.repo.write("tools/patches/thing/0001-Notice-x.patch", "x")
        self.repo.write("third_party/bare/x.c", "x")
        self.repo.write("third_party/fine/x.c", "x")
        self.repo.write("third_party/fine/LICENSE", "x")
        self.repo.commit("add")
        found = self.results()
        self.assertIn("large file", {one["kind"] for one in found})
        self.assertIn(("a.patch", "binary file"), {(one["file"], one["kind"]) for one in found})
        self.assertEqual({"tools/patches/thing", "third_party/bare"}, {one["file"] for one in found if one["kind"] == "no licence text"})

    def test_allow_list(self):
        self.repo.write("a.txt", "/Us" + "ers/example/x\n/Us" + "ers/somebody/x\n")
        self.repo.commit("add")
        entry = {"kind": "home folder", "path": "a.txt", "value": "example", "reason": "made up"}
        self.assertEqual(["somebody"], [one["raw"] for one in self.results(allow=[entry])])
        for wrong in ({**entry, "reason": ""}, {**entry, "value": ""}, {**entry, "kind": "binary file"}):
            with self.assertRaises(scan.SystemExit2):
                self.results(allow=[wrong])

    def test_an_allowed_binary_does_not_cover_another_of_its_size(self):
        first, second = b"\0first build", b"\0other build"
        self.repo.write("a.bin", first)
        self.repo.commit("add")
        self.repo.write("a.bin", second)
        self.repo.commit("change")
        entry = {"kind": "binary file", "path": "a.bin", "reason": "made up"}
        for data, last in ((first, True), (second, False)):
            found = [one for one in self.results(allow=[{**entry, "sha256": hashlib.sha256(data).hexdigest()}]) if one["kind"] == "binary file"]
            self.assertEqual([last], [one["last"] for one in found])

    def test_exit_codes(self):
        def code(*more):
            with contextlib.redirect_stdout(io.StringIO()) as said, contextlib.redirect_stderr(io.StringIO()):
                result = scan.main(["--repo", str(self.repo.path), "--base", "base", "--allow", str(self.folder / "none"), "--private", str(self.folder / "none"), *more])
            return result, said.getvalue()
        self.repo.commit("nothing")
        self.assertEqual(0, code("work")[0])
        secret = TEXTS["token"][2]
        self.repo.write("a.txt", secret)
        self.repo.commit("add")
        result, said = code("work")
        self.assertEqual(1, result)
        self.assertNotIn(secret, said)
        self.assertRegex(said, r"work: 2 commits, 1 findings.*\n  token: gi\*+ \(\d+ characters\)\n    \w{9} a\.txt, line 1, still there")
        self.assertEqual(2, code("no-such-branch")[0])


if __name__ == "__main__":
    unittest.main()
