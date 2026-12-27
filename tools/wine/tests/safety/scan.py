#!/usr/bin/env python3
"""Looks for private or unsafe things in everything a push of a branch would publish.

  scan.py [--base origin/main] [--fail-only] [--json FILE] [branch or commit ...]

Reads every version of every file that the commits since the base added, not only
the last one, and the commits' messages, people and file names. A line that the
base already has in the same file is public and is skipped. Without a branch it
looks at HEAD. Exit code: 0 nothing found, 1 findings, 2 the check itself failed.

The private values of this Mac (user, home, host names, git address, network
addresses, serial number) are read when it runs and never printed. Further ones,
such as Steam account names or an Apple team id, go one per line into
private.local beside this file, which git ignores.

allow.json lists what is meant to be there, each with a reason. An entry has
"kind", "path" (a glob, or "commit" for messages) and "value" (a regular expression
for the whole value), or "sha256" for a binary. Never put a private value in it.
Values that this Mac or private.local supplied can't be allowed at all, except
an address that already stands in the base's commits."""

import argparse
import base64
import bz2
import fnmatch
import getpass
import gzip
import hashlib
import io
import json
import math
import os
import pathlib
import pwd
import re
import socket
import subprocess
import sys
import tarfile
import zipfile

try:
    import lzma
except ImportError:  # some builds of Python lack it; .xz files are then reported as unreadable
    lzma = None

HERE = pathlib.Path(__file__).resolve().parent
MACHINE = "value of this Mac"
LARGE = 1_000_000
UNPACK_LIMIT = 200_000_000


def run(*command, cwd=None):
    """The output of a command that may be missing or fail; empty then."""
    try:
        done = subprocess.run(command, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=30)
    except (OSError, subprocess.TimeoutExpired):
        return ""
    return done.stdout.decode("utf-8", "replace").strip() if done.returncode == 0 else ""


def git(repo, *arguments, data=None):
    done = subprocess.run(["git", "-C", str(repo), *arguments], input=data, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if done.returncode:
        raise SystemExit2(f"git {arguments[0]}: {done.stderr.decode('utf-8', 'replace').strip()}")
    return done.stdout


class SystemExit2(Exception):
    pass


# ---- the values that only this Mac knows ----

def machine_values(repo):
    """{value: what it is}. Short or everyday values are left out: they'd match everywhere."""
    found = {}

    def add(value, what):
        value = (value or "").strip()
        if len(value) >= 4 and value.lower() not in {"root", "user", "admin", "runner", "localhost", "hydra", "build", "macbook"}:
            found.setdefault(value, what)

    me = pwd.getpwuid(os.getuid())
    add(me.pw_name, "user name")
    add(getpass.getuser(), "user name")
    add(me.pw_gecos.split(",")[0], "full name")
    add(str(pathlib.Path.home()), "home folder")
    add(socket.gethostname().split(".")[0], "host name")
    for key in ("ComputerName", "LocalHostName", "HostName"):
        add(run("scutil", "--get", key), "host name")
    # Where the work lies below the home folder says something about its owner too.
    common = run("git", "rev-parse", "--path-format=absolute", "--git-common-dir", cwd=repo)
    for place in filter(None, (common and os.path.dirname(common), run("git", "rev-parse", "--show-toplevel", cwd=repo))):
        place = os.path.relpath(place, pathlib.Path.home())
        if not place.startswith("..") and place.count("/") >= 2:
            add(place, "folder of the work")
    add(run("git", "config", "user.email", cwd=repo), "git address")
    add(run("git", "config", "--global", "user.email"), "git address")
    for address in re.findall(r"(?:inet6?|ether) ([0-9a-f.:]+)", run("ifconfig")):
        if not address.startswith(("127.", "::1", "fe80::1")) and address != "00:00:00:00:00:00":
            add(address, "network address")
    for key, value in re.findall(r'"(IOPlatformSerialNumber|IOPlatformUUID)" = "([^"]+)"', run("ioreg", "-rd1", "-c", "IOPlatformExpertDevice")):
        add(value, "serial number")
    return found


def local_values(path):
    """The lines of private.local, "value" or "what: value"."""
    found = {}
    if path.is_file():
        for line in path.read_text().splitlines():
            line = line.strip()
            if line and not line.startswith("#"):
                what, sep, value = line.partition(": ")
                found[value.strip() if sep else line] = what if sep else "listed in private.local"
    return found


# ---- what to look for in text ----

def rule(kind, pattern, group=0, flags=0, unless=None):
    return kind, re.compile(pattern, flags), group, re.compile(unless, re.I) if unless else None


# Names that stand for "somebody" in a path or an address.
NOBODY = r"(?:<[^>]*>|\$\{?\w*\}?.*|%\w+%?.*|\{.*|\*.*|\.\.\..*)"
VERSION_BEFORE = r"\b(?i:version|release|build|ver)\W{0,4}"
RULES = [
    rule("private key", r"-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY(?: BLOCK)?-----"),
    rule("private key", r"AGE-SECRET-KEY-1[0-9A-Z]{20,}|untrusted comment: [^\n]*secret key"),
    rule("certificate", r"-----BEGIN (?:TRUSTED |X509 |NEW )?(?:CERTIFICATE(?: REQUEST)?|PKCS7|PKCS12|CMS)-----"),
    rule("token", r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b"),
    rule("token", r"\bgh[pousr]_[A-Za-z0-9]{30,}|\bgithub_pat_[A-Za-z0-9_]{40,}|\bglpat-[\w-]{20,}"),
    rule("token", r"\bxox[abeoprs]-[\w-]{10,}|hooks\.slack\.com/services/\w+/\w+/\w+"),
    rule("token", r"\bsk-(?:ant-|proj-|or-)?[A-Za-z0-9_-]{24,}|\b[srp]k_(?:live|test)_[A-Za-z0-9]{16,}"),
    rule("token", r"\bAIza[\w-]{35}|\bya29\.[\w-]{20,}|\bnpm_[A-Za-z0-9]{36}|\bhf_[A-Za-z0-9]{30,}|\bpypi-[\w-]{40,}|\bSG\.[\w-]{16,}\.[\w-]{16,}"),
    rule("token", r"\beyJ[\w-]{10,}\.eyJ[\w-]{10,}\.[\w-]*"),
    rule("token", r"discord(?:app)?\.com/api/webhooks/\d+/[\w-]+|\b\d{8,10}:AA[\w-]{33}\b"),
    rule("password", r"(?i)(?<![a-z])(?:password|passwd|passphrase|pwd|secret|token|api[_-]?key|access[_-]?key|client[_-]?secret|auth[_-]?key|private[_-]?key)[\"']?\s*(?:=|:|=>|:=)\s*[\"']([^\"'\s]{6,})[\"']", 1, unless=NOBODY),
    # An unquoted value counts only when it isn't a word, a call or a variable of a program.
    rule("password", r"(?i)(?<![a-z])(?:password|passwd|passphrase|secret|token|api[_-]?key|access[_-]?key|client[_-]?secret)\s*[=:]\s*((?=[^\s\"']*\d)(?=[^\s\"']*[a-z])[\w+/=!@#%^&*-]{10,})(?=\s|$)", 1),
    rule("password", r"(?i)(?:password|notary|altool|app-specific)[^\n]{0,60}?(?<![a-z-])([a-z]{4}(?:-[a-z]{4}){3})(?![a-z-])", 1),
    rule("URL with sign-in", r"\b[a-z][a-z0-9+.-]*://[^\s/:@\"'<>]*:([^\s/@\"'<>]+)@[\w.-]+", 1, unless=NOBODY),
    rule("URL with sign-in", r"(?i)https?://[^\s\"'<>]+[?&](?:access_token|token|sig|signature|x-amz-signature|x-amz-credential|key|auth|password)=([\w%+/=.-]{8,})", 1),
    rule("e-mail address", r"(?<![\w.+/%-])[A-Za-z0-9][\w.+-]*@(?:[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?\.)+[A-Za-z]{2,24}(?![\w-]|\.\w)"),
    rule("e-mail address", r"^(?:From|Author|Signed-off-by|Co-authored-by): [^<\n]*<([^>\n]*)>", 1, re.M | re.I),
    # Without a look at what stands before /Users: in a binary one text follows the other.
    rule("home folder", r"(?:(?:/|\b)Users|(?<![\w.])/home)/([^/\s\"'`:;,)(\]\[|&\\]+)", 1, unless=NOBODY),
    rule("home folder", r"(?i)\b[a-z]:(?:\\{1,4}|/)users(?:\\{1,4}|/)([^\\/\s\"'`:;,)(|&]+)", 1, unless=NOBODY),
    rule("home folder", r"-Users-([A-Za-z0-9_.]+)-", 1),
    rule("volume", r"(?<![\w.])/Volumes/([^/\"'`:;,)(\n]+)", 1, unless=NOBODY),
    rule("temporary folder", r"/var/folders/\w\w/\w+|/tmp/claude-\d+\S*"),
    rule("host name", r"(?i)\b((?:[a-z0-9-]+\.)*[a-z0-9-]*(?:macbook|imac|mac-?mini|mac-?studio|mac-?pro)[a-z0-9-]*\.(?:local|lan|home))\b", 1),
    rule("host name", r"(?i)(?<![\w./$-])([a-z0-9][a-z0-9-]+\.(?:local|lan|internal|intranet|fritz\.box|home\.arpa))(?![\w(-]|\.\w)", 1),
    rule("local address", r"(?<![\w.-])(10(?:\.\d{1,3}){3}|192\.168(?:\.\d{1,3}){2}|172\.(?:1[6-9]|2\d|3[01])(?:\.\d{1,3}){2}|169\.254(?:\.\d{1,3}){2})(?![\w.])", 1),
    rule("local address", r"(?i)(?<![\w:])(fe80:(?::[0-9a-f]{1,4}|[0-9a-f]{1,4}:){2,}[0-9a-f:]*|f[cd][0-9a-f]{2}(?::[0-9a-f]{0,4}){3,7})(?![\w:])", 1),
    rule("hardware address", r"(?i)(?<![\w:])((?:[0-9a-f]{2}:){5}[0-9a-f]{2})(?![\w:])", 1, unless=r"(?:00:){5}00|(?:ff:){5}ff"),
    rule("Steam id", r"(?<!\d)(7656119\d{10})(?!\d)", 1),
    rule("Steam id", r"\[U:1:(\d+)\]|\bSTEAM_[01]:[01]:\d+", 0),
    rule("Steam id", r"userdata[\\/]+(\d{5,10})\b", 1),
    rule("Steam account", r"(?i)\"(?:AccountName|PersonaName|AutoLoginUser|SteamGuard|RememberPassword(?=\"\s+\"[^01]))\"\s+\"([^\"]+)\"", 1),
    rule("Steam account", r"(?i)(?:\bsteam(?:\.exe|cmd|\.sh)?\b[^\n]*\s[-+]login\s+)([^\s\"'$<{%][^\s\"']*)", 1, unless=r"anonymous"),
    rule("Apple id of a team or key", r"\b(?:Developer ID (?:Application|Installer)|Apple (?:Development|Distribution)|3rd Party Mac Developer \w+|Mac Developer|iPhone Developer): [^\n(\"']*\((\w{10})\)", 1),
    rule("Apple id of a team or key", r"(?i:team[ _-]?(?:id(?:entifier)?)?|key[ _-]?id|issuer|application-identifier|app[ _-]?prefix|certificate leaf\[subject\.OU\])[^\n]{0,24}?[^A-Za-z0-9]((?=[A-Z0-9]*\d)(?=[A-Z0-9]*[A-Z])[A-Z0-9]{10})\b", 1),
    rule("Apple id of a team or key", r"\b((?=[A-Z0-9]*\d)(?=[A-Z0-9]*[A-Z])[A-Z0-9]{10})\.(?:com|gg|org|net|io)\.[\w.*-]+", 1),
    rule("Apple id of a team or key", r"AuthKey_(\w{10})", 1),
    rule("licence to check", r"(?i)\b(?:GNU Affero|AGPL(?:-?3|v3)?|SPDX-License-Identifier: *A?GPL-3[\w.-]*|GNU General Public License[^\n]{0,30}version 3)\b"),
    rule("copyright of others", r"(?i)\bcopyright (?:\(c\) |© )?(?:\d{4}[\d, -]*)(?:by )?([^\n]{3,60})", 1, unless=r"(?:Hydra|Los Broxas).*"),
    rule("project to check", r"(?i)\b(?:NotProton|Metal-?Sharp[\w-]*|metalsharp/mast)\b"),
    rule("Apple or CrossOver binary", r"(?i)\b(?:D3DMetal\.framework|libd3dshared\.dylib|CrossOver\.app/Contents/SharedSupport[\w./-]*)"),
]
# In a binary these are chance or the names of the libraries' own functions.
NOT_IN_BINARY = {"password", "Steam account", "local address", "hardware address", "e-mail address", "licence to check", "host name", "copyright of others"}

SUFFIXES = re.compile(
    r"(?i)(\.(p12|pfx|pem|key|cer|crt|der|csr|certsigningrequest|p8|p7b|mobileprovision|provisionprofile|keychain(-db)?|jks|keystore|ppk|"
    r"gpg|asc|kdbx|vdf|sqlite3?|db|dmp|core|crash|ips|trace|gputrace|log|har|pcap|orig|rej|swp)|"
    r"(^|/)(\.env(\..+)?|\.netrc|\.npmrc|\.pypirc|\.git-credentials|id_(rsa|dsa|ecdsa|ed25519)|ssfn\d+|loginusers.*|\.DS_Store|private\.local|credentials[^/]*))$")

# DER by content: how the first bytes inside the outer SEQUENCE go on.
OID_DATA = bytes.fromhex("06092a864886f70d0107")
DER = [
    ("private key", re.compile(rb"\x02\x01\x03\x30(?:.|\x82..|\x81.|\x80|\x83...)" + re.escape(OID_DATA), re.S), "PKCS#12"),
    ("private key", re.compile(rb"\x02\x01[\x00\x01]\x30.\x06[\x03-\x0a]", re.S), "PKCS#8"),
    ("private key", re.compile(rb"\x02\x01\x00\x02\x82..\x00[\x80-\xff].{100,}\x02\x03\x01\x00\x01", re.S), "RSA"),
    ("private key", re.compile(rb"\x02\x01\x01\x04[\x20\x30\x42].{32,66}\xa0.\x06", re.S), "EC"),
    ("certificate", re.compile(rb"\x30(?:\x82..|\x81.)(?:\xa0\x03\x02\x01.)?\x02[\x01-\x15].{1,21}?\x30.\x06[\x03-\x0a]", re.S), "X.509"),
    ("certificate", re.compile(rb"\x30(?:\x82..|\x81.)\x02\x01\x00\x30(?:.|\x81.|\x82..)\x31.\x30", re.S), "request"),
    ("certificate", re.compile(rb"\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x07\x02\xa0", re.S), "PKCS#7"),
]
DER_START = re.compile(rb"\x30(?:\x82[\x01-\x7f].|\x81[\x80-\xff]|\x80|[\x40-\x7f])", re.S)


def der(data):
    """(kind, what, offset) of each key and certificate in raw bytes."""
    found, end = [], -1
    for start in DER_START.finditer(data):
        if start.start() < end:
            continue
        inside = data[start.end():start.end() + 5000]
        for kind, pattern, what in DER:
            if pattern.match(inside):
                found.append((kind, what, start.start()))
                size = start.group()
                end = start.end() + (int.from_bytes(size[2:4], "big") if size[1] == 0x82 else 0)
                break
    return found


BASE64 = re.compile(r"(?<![A-Za-z0-9+/])M[A-Za-z0-9+/\n\r]{80,}={0,2}")
CANDIDATE = re.compile(r"(?<![A-Za-z0-9+/_=-])[A-Za-z0-9+/_-]{24,}={0,2}(?![A-Za-z0-9+/_=-])")
HEX_SECRET = re.compile(r"(?i)(?:secret|token|password|passwd|api[_-]?key|private|credential|auth)\w*[^\n]{0,12}?\b([0-9a-f]{32,128})\b")


def entropy(text):
    return -sum(n / len(text) * math.log2(n / len(text)) for n in (text.count(c) for c in set(text)))


def looks_random(text):
    """Whether a run of characters is a key and not a name, path or number: mixed
    cases and digits, no words in it, and close to the most its length can hold."""
    text = re.sub(r"(?<![A-Za-z0-9])[0-9a-f]{32,}(?![A-Za-z0-9])", "", text)  # ids of commits in links
    if len(text) < 24:
        return False
    if re.fullmatch(r"(?i)(?:0x)?[0-9a-f_-]+", text) or not (re.search(r"\d", text) and re.search(r"[a-z]", text) and re.search(r"[A-Z]", text)):
        return False
    if text.count("/") >= 2 and len(text) < 64 or re.search(r"[a-z]{8}|[A-Z]{9}", text):
        return False
    # Names of functions and settings are mostly words; keys hardly ever are.
    if sum(map(len, re.findall(r"[A-Z]?[a-z]{3,}|(?<![A-Za-z])[A-Z]{4,}(?![A-Za-z])", text))) >= 0.44 * len(text):
        return False
    return entropy(text) >= min(4.0, 0.88 * math.log2(len(text)))


def look_in(text, private, binary=False):
    """[(kind, value, position)] in a text."""
    found = []
    for pattern, what in private:
        for hit in pattern.finditer(text):
            found.append((f"{MACHINE}: {what}", hit.group(), hit.start()))
    for kind, pattern, group, unless in RULES:
        if binary and kind in NOT_IN_BINARY:
            continue
        for hit in pattern.finditer(text):
            value = hit.group(group) if group and hit.group(group) is not None else hit.group()
            if unless and unless.fullmatch(value):
                continue
            if kind == "local address" and "." in value and (
                    any(int(part) > 255 for part in value.split(".")) or re.search(VERSION_BEFORE + "$", text[max(0, hit.start() - 16):hit.start()])):
                continue
            found.append((kind, value, hit.start(group) if value != hit.group() else hit.start()))
    if not binary:
        taken = [(at, at + len(value)) for _, value, at in found]
        for hit in CANDIDATE.finditer(text):
            if looks_random(hit.group()) and not any(start < hit.end() and hit.start() < end for start, end in taken):
                found.append(("random text", hit.group(), hit.start()))
        for hit in HEX_SECRET.finditer(text):
            found.append(("random text", hit.group(1), hit.start(1)))
        for hit in BASE64.finditer(text):
            packed = re.sub(r"\s", "", hit.group())
            try:
                raw = base64.b64decode(packed[:len(packed) // 4 * 4])
            except ValueError:
                continue
            found += [(kind, f"{what} in base64", hit.start()) for kind, what, at in der(raw) if at < 3]
    return found


def private_patterns(values):
    """One pattern for each private value, blind to case and to how / and spaces are written."""
    made = []
    for value, what in sorted(values.items(), key=lambda one: -len(one[0])):
        pattern = re.escape(value).replace("/", r"(?:/|\\{1,4}|%2[Ff]|-)").replace(r"\ ", r"(?:[ _-]|%20)?")
        edge = value[:1].isalnum()
        made.append((re.compile((r"(?<![A-Za-z0-9])" if edge else "") + pattern + r"(?![A-Za-z0-9])", re.I), what))
    for name in {value for value, what in values.items() if what in ("user name", "full name")}:
        # A first or last name alone, as somebody writes it into a test: "jane" of janedoe.
        for word in re.split(r"[\W_]+", name):
            parts = {word[:n] for n in range(5, len(word))} | {word[-n:] for n in range(5, len(word))} | ({word} if word != name and len(word) > 3 else set())
            if parts:
                longest = "|".join(sorted(map(re.escape, parts), key=len, reverse=True))
                made.append((re.compile(rf"(?<![A-Za-z0-9])(?:{longest})(?![A-Za-z0-9])", re.I), "part of a name"))
    return made


# ---- binaries ----

ASCII = re.compile(rb"[\x20-\x7e]{6,}")
WIDE = re.compile(rb"(?:[\x20-\x7e]\x00){6,}")


def is_binary(data):
    return b"\0" in data[:65536] or data[:2] in (b"\x1f\x8b", b"PK") or data[:3] == b"BZh" or data[:6] == b"\xfd7zXZ\0" or (
        data[:1] == b"\x30" and any(at == 0 for _, _, at in der(data)))


def unpacked(data):
    """[(name, bytes)] of what an archive or a compressed file holds."""
    try:
        for magic, opener in ((b"\x1f\x8b", gzip.open), (b"BZh", bz2.open), (b"\xfd7zXZ\0", lzma and lzma.open)):
            if data.startswith(magic):
                if not opener:
                    raise ValueError("no lzma")
                data = opener(io.BytesIO(data)).read(UNPACK_LIMIT)
                break
        else:
            if data.startswith(b"PK"):
                with zipfile.ZipFile(io.BytesIO(data)) as archive:
                    return [(one.filename, archive.read(one)) for one in archive.infolist() if one.file_size < UNPACK_LIMIT]
            return []
        try:
            with tarfile.open(fileobj=io.BytesIO(data)) as archive:
                return [(one.name, archive.extractfile(one).read() if one.isfile() else b"") for one in archive if one.size < UNPACK_LIMIT]
        except tarfile.TarError:
            return [("content", data)]
    except Exception:  # whatever a damaged archive makes these modules raise
        return None


def look_in_binary(data, private, depth=0):
    """[(kind, value, where)]"""
    found = [(kind, what, f"byte {at}") for kind, what, at in der(data)]
    for pattern, coding in ((ASCII, "ascii"), (WIDE, "utf-16-le")):
        for run_ in pattern.finditer(data):
            for kind, value, at in look_in(run_.group().decode(coding), private, binary=True):
                found.append((kind, value, f"byte {run_.start() + at}"))
    inner = unpacked(data) if depth < 3 else None
    if inner is None:
        found.append(("unreadable archive", "could not look inside", "whole file"))
    else:
        for name, inside in inner:
            found += [(kind, value, f"name of {name}") for kind, value, _ in look_in(name, private)]
            if SUFFIXES.search(name):
                found.append(("file name", name, f"in {name}"))
            if is_binary(inside):
                found += [(kind, value, f"{name}, {where}") for kind, value, where in look_in_binary(inside, private, depth + 1)]
            else:
                text = inside.decode("utf-8", "replace")
                found += [(kind, value, f"{name}, line {text.count(chr(10), 0, at) + 1}") for kind, value, at in look_in(text, private)]
    return found


# ---- git ----

class Blobs:
    """Contents by id, through one git process."""

    def __init__(self, repo):
        self.process = subprocess.Popen(["git", "-C", str(repo), "cat-file", "--batch"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)

    def read(self, name):
        self.process.stdin.write(name.encode() + b"\n")
        self.process.stdin.flush()
        head = self.process.stdout.readline().split()
        if len(head) < 3:
            return b""
        data = self.process.stdout.read(int(head[2]))
        self.process.stdout.read(1)
        return data

    def close(self):
        self.process.stdin.close()
        self.process.wait()
        self.process.stdout.close()


def changes(repo, commit):
    """[(mode, blob, path)] that a commit adds or changes, against each parent."""
    raw = git(repo, "diff-tree", "-r", "-m", "--root", "--no-commit-id", "--no-renames", "-z", commit).split(b"\0")
    found, at = [], 0
    while at + 1 < len(raw):
        if not raw[at].startswith(b":"):
            at += 1
            continue
        _, mode, _, blob, status = raw[at].decode().split(" ")
        if status[0] != "D":
            found.append((mode, blob, raw[at + 1].decode("utf-8", "surrogateescape")))
        at += 2
    return found


def tree(repo, commit):
    """{path: blob}"""
    entries = {}
    for one in git(repo, "ls-tree", "-r", "-z", "--full-tree", commit).split(b"\0"):
        if one:
            head, path = one.split(b"\t", 1)
            entries[path.decode("utf-8", "surrogateescape")] = head.split()[2].decode()
    return entries


# ---- origin and licence ----

LICENCE = re.compile(r"(?i)(^|/)(licen[cs]es?|copying|notice|unlicense)([._-][^/]*)?$")


def without_licence(paths, new):
    """Folders of other people's code, among those the branch touches, that have no
    licence text: third_party/<name>, and a patches folder or one below it."""
    folders = {}
    for path in new:
        hit = re.match(r"(third_party/[^/]+)/|((?:.*/)?patches)/([^/]+)/", path)
        if hit:
            folders[hit.group(1) or f"{hit.group(2)}/{hit.group(3)}"] = [hit.group(1)] if hit.group(1) else [f"{hit.group(2)}/{hit.group(3)}", hit.group(2)]
    licences = {os.path.dirname(path) for path in paths if LICENCE.search(path)}
    return sorted(folder for folder, places in folders.items() if not licences.intersection(places))


# ---- the check ----

class Allowed:
    def __init__(self, path):
        self.entries = json.loads(path.read_text())["allow"] if path and path.is_file() else []
        for entry in self.entries:
            if not all(entry.get(name) for name in ("kind", "path", "reason")) or not entry.get("sha256" if entry["kind"] == "binary file" else "value"):
                raise SystemExit2(f"{path}: an entry needs a kind, a path, a reason, and a value (a binary: its sha256): {entry}")
            entry["compiled"] = re.compile(entry.get("value", ".*"), re.S)
        self.public = set()  # the addresses in the base's commits

    def find(self, kind, path, value, sha256):
        if kind in (MACHINE + ": git address", "e-mail address") and value.lower() in self.public:
            return {"reason": "address of an author in the public history"}
        if kind.startswith(MACHINE):
            return None
        for entry in self.entries:
            if entry["kind"] == kind and fnmatch.fnmatchcase(path, entry["path"]) and entry["compiled"].fullmatch(value) and (
                    "sha256" not in entry or entry["sha256"] == sha256):
                return entry
        return None


def masked(value):
    """Enough to find it again, not enough to use it."""
    value = value.replace("\n", " ")
    keep = 2 if len(value) >= 8 else 1
    return f"{value[:keep]}{'*' * min(8, max(3, len(value) - keep))} ({len(value)} characters)"


class Scan:
    def __init__(self, repo, private, allowed):
        self.repo, self.private, self.allowed, self.cache = repo, private_patterns(private), allowed, {}
        self.blobs = Blobs(repo)

    def contents(self, blob, path, before):
        """[(kind, value, where, sha256)] in one version of a file; `before` is the base's blob."""
        key = blob, before, path
        if key in self.cache:
            return self.cache[key]
        data, sha256, found = self.blobs.read(blob), None, []
        if is_binary(data):
            sha256 = hashlib.sha256(data).hexdigest()
            found.append(("binary file", f"{len(data)} bytes", "whole file"))
            found += look_in_binary(data, self.private)
        else:
            known = set(self.blobs.read(before).split(b"\n")) if before else set()
            lines = data.split(b"\n")
            # Public lines are emptied, so that the numbers of the others stay right.
            text = "\n".join("" if line in known else line.decode("utf-8", "replace") for line in lines)
            if len(data) > LARGE:
                found.append(("large file", f"{len(data)} bytes", "whole file"))
            if any(line.startswith("GIT binary patch") for line in text.split("\n")):
                found.append(("binary file", "inside a patch", "whole file"))
            for kind, value, at in look_in(text, self.private):
                found.append((kind, value, f"line {text.count(chr(10), 0, at) + 1}"))
        found = [(*one, sha256) for one in found]
        self.cache[key] = found
        return found

    def branch(self, name, base):
        start = git(self.repo, "merge-base", base, name).decode().strip()
        commits = git(self.repo, "rev-list", "--reverse", "--topo-order", f"{start}..{name}").decode().split()
        old, last = tree(self.repo, start), tree(self.repo, name)
        public_people = set(git(self.repo, "log", start, "--format=%an <%ae>%n%cn <%ce>").decode("utf-8", "replace").splitlines())
        self.allowed.public = {person.rpartition("<")[2].rstrip(">").lower() for person in public_people}
        results, seen = [], set()

        def report(commit, path, where, kind, value, sha256=None):
            # One line for each value in each file: later versions only repeat it. A binary's
            # value is only its size, so another build of the same size counts on its own.
            digest = sha256 if kind == "binary file" else None
            key = kind, path, value, digest
            if key in seen:
                return
            seen.add(key)
            allowed = self.allowed.find(kind, path, value, sha256)
            results.append({"branch": name, "commit": commit[:9], "file": path, "where": where, "kind": kind, "value": masked(value),
                            "raw": value, "sha256": digest, "allowed": allowed and allowed["reason"]})

        for commit in commits:
            author, committer, message = git(self.repo, "log", "-1", "--format=%an <%ae>%x00%cn <%ce>%x00%B", commit).decode("utf-8", "replace").split("\0", 2)
            for role, person in (("author", author), ("committer", committer)):
                if person not in public_people:
                    report(commit, "commit", role, "person new to the public history", person)
            for kind, value, at in look_in(message, self.private):
                report(commit, "commit", f"message line {message.count(chr(10), 0, at) + 1}", kind, value)
            for mode, blob, path in changes(self.repo, commit):
                for kind, value, _ in look_in(path, self.private):
                    report(commit, path, "name", kind, value)
                if path not in old and SUFFIXES.search(path):
                    report(commit, path, "name", "file name", path)
                if mode == "160000":
                    report(commit, path, "name", "submodule", blob)
                elif old.get(path) != blob:
                    for kind, value, where, sha256 in self.contents(blob, path, old.get(path)):
                        report(commit, path, where, kind, value, sha256)
        for folder in without_licence(last, [path for path in last if last[path] != old.get(path)]):
            report(name if len(commits) == 0 else commits[-1], folder, "name", "no licence text", "folder of patches or of others' code")
        # Does a file made from the branch's last state still have it?
        for one in results:
            path = one["file"]
            if path == "commit" or one["kind"] == "no licence text":
                one["last"] = path != "commit"
            else:
                one["last"] = path in last and (one["where"] == "name" or (old.get(path) != last[path] and any(
                    (kind, value) == (one["kind"], one["raw"]) and one["sha256"] in (None, sha256) for kind, value, _, sha256 in self.contents(last[path], path, old.get(path)))))
        return len(commits), results


def main(arguments=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("revisions", nargs="*", default=["HEAD"])
    parser.add_argument("--base", default="origin/main")
    parser.add_argument("--repo", type=pathlib.Path, default=HERE)
    parser.add_argument("--allow", type=pathlib.Path, default=HERE / "allow.json")
    parser.add_argument("--private", type=pathlib.Path, default=HERE / "private.local")
    parser.add_argument("--fail-only", action="store_true", help="don't list what is allowed")
    parser.add_argument("--json", type=pathlib.Path, help="also write the findings here, masked")
    options = parser.parse_args(arguments)
    scan = None
    try:
        allowed = Allowed(options.allow)
        private = {**machine_values(options.repo), **local_values(options.private)}
        scan = Scan(options.repo, private, allowed)
        everything, bad = [], 0
        print(f"{len(private)} private values of this Mac: {', '.join(sorted(set(private.values())))}")
        if not options.private.is_file():
            print("no private.local: Steam account names and the Apple team id are only found by their form")
        for name in options.revisions:
            count, results = scan.branch(name, options.base)
            findings = [one for one in results if not one["allowed"]]
            bad += len(findings)
            print(f"\n{name}: {count} commits, {len(findings)} findings, {len(results) - len(findings)} allowed")
            for one in findings:
                state = "" if one["file"] == "commit" else ", still there" if one["last"] else ", only in old commits"
                print(f"  {one['kind']}: {one['value']}\n    {one['commit']} {one['file']}, {one['where']}{state}")
            if not options.fail_only:
                reasons = {}
                for one in results:
                    if one["allowed"]:
                        reasons[one["kind"], one["allowed"]] = reasons.get((one["kind"], one["allowed"]), 0) + 1
                for (kind, reason), number in sorted(reasons.items()):
                    print(f"  allowed {number} x {kind}: {reason}")
            everything += results
        if options.json:
            options.json.write_text(json.dumps([{key: value for key, value in one.items() if key != "raw"} for one in everything], indent=1))
        return 1 if bad else 0
    except (SystemExit2, OSError, ValueError, re.error) as error:
        print(f"the check failed: {error}", file=sys.stderr)
        return 2
    finally:
        if scan:
            scan.blobs.close()


if __name__ == "__main__":
    sys.exit(main())
