#!/usr/bin/env python3
"""Writes, edits and signs a Hydra release manifest (hydra-update's
releases.rs reads it through hydra-api's GET /neo/releases).

  manifest.py create --version 4.5.0 --channel stable --packages dist/ \
      --base-url https://builds.example/neo/releases/4.5.0 \
      --schedule 2,10,50,100 --step-hours 24 [--insiders] \
      [--minimum-version 4.4.0] [--notes-url URL] [--summary-en TEXT] \
      [--pulled pulled.json] --out manifest.json
  manifest.py edit manifest.json [--halt | --resume] [--schedule 5,25,100 \
      --step-hours 24] [--pulled pulled.json]
  manifest.py sign manifest.json --key key.pem     # writes manifest.json.sig
  manifest.py public-key --key key.pem             # base64 raw public key

Signing uses OpenSSL 3 (Ed25519 over the file's exact bytes, base64).
"""

import argparse
import base64
import datetime
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import urllib.parse

SCHEMA = 1
HASH_CHUNK_BYTES = 1 << 20

# Package names from tools/package (Hydra-Neo-<version>-<commit>-<suffix>)
KINDS = [
    (re.compile(r"-windows-x64\.zip$"), ("windows", "x64", "zip")),
    (re.compile(r"-windows-arm64\.zip$"), ("windows", "arm64", "zip")),
    (re.compile(r"-x86_64\.AppImage$"), ("linux", "x64", "appimage")),
    (re.compile(r"-(aarch64|arm64)\.AppImage$"), ("linux", "arm64", "appimage")),
    (re.compile(r"-amd64\.deb$"), ("linux", "x64", "deb")),
    (re.compile(r"-arm64\.deb$"), ("linux", "arm64", "deb")),
    # the updater installs the zip; the dmg is the first install
    (re.compile(r"-macos-arm64\.zip$"), ("macos", "arm64", "zip")),
    (re.compile(r"-macos-arm64\.dmg$"), ("macos", "arm64", "dmg")),
]

SEMVER = re.compile(r"^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$")


def fail(message):
    print(f"manifest.py: {message}", file=sys.stderr)
    sys.exit(1)


def stamp(moment):
    return moment.strftime("%Y-%m-%dT%H:%M:%SZ")


def now():
    return datetime.datetime.now(datetime.timezone.utc).replace(second=0, microsecond=0)


def schedule(percentages, step_hours, start=None):
    start = start or now()
    steps = []
    for i, text in enumerate(p for p in percentages.split(",") if p.strip()):
        value = int(text)
        if not 0 <= value <= 100:
            fail(f"percentage {value} is outside 0..100")
        steps.append(
            {"at": stamp(start + datetime.timedelta(hours=step_hours * i)), "percentage": value}
        )
    if steps and [s["percentage"] for s in steps] != sorted(s["percentage"] for s in steps):
        fail("the schedule's percentages must not go down")
    return steps


def sha512_base64(path):
    digest = hashlib.sha512()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(HASH_CHUNK_BYTES), b""):
            digest.update(block)
    return base64.b64encode(digest.digest()).decode()


def artifacts(folder, base_url):
    found = []
    for root, _, files in os.walk(folder):
        for name in sorted(files):
            kind = next((k for pattern, k in KINDS if pattern.search(name)), None)
            if not kind:
                continue
            path = os.path.join(root, name)
            platform, arch, kind = kind
            found.append(
                {
                    "platform": platform,
                    "arch": arch,
                    "kind": kind,
                    "url": f"{base_url.rstrip('/')}/{urllib.parse.quote(name)}",
                    "size": os.path.getsize(path),
                    "sha512": sha512_base64(path),
                }
            )
    if not found:
        fail(f"no packages in {folder}")
    return found


def read_pulled(path):
    if not path or not os.path.exists(path):
        return []
    with open(path, encoding="utf-8") as f:
        pulled = json.load(f)
    if not isinstance(pulled, list) or not all(isinstance(v, str) for v in pulled):
        fail(f"{path} must be a JSON list of versions")
    return sorted(set(pulled))


def write(path, manifest):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(manifest, f, indent=2, ensure_ascii=False)
        f.write("\n")


def create(args):
    if not SEMVER.match(args.version):
        fail(f"{args.version!r} is not a semver version")
    if args.channel not in ("stable", "beta"):
        fail("the channel is stable or beta")
    summary = {"en": args.summary_en} if args.summary_en else {}
    manifest = {
        "schema": SCHEMA,
        "version": args.version,
        "channel": args.channel,
        "publishedAt": stamp(now()),
        "minimumVersion": args.minimum_version or None,
        "rollout": {
            "halted": False,
            "insiders": bool(args.insiders),
            "schedule": schedule(args.schedule, args.step_hours),
        },
        "notes": {"url": args.notes_url or None, "summary": summary},
        "releasePage": args.release_page or None,
        "artifacts": artifacts(args.packages, args.base_url),
        "pulled": read_pulled(args.pulled),
    }
    write(args.out, manifest)
    print(json.dumps(manifest["rollout"], indent=2))


def edit(args):
    with open(args.manifest, encoding="utf-8") as f:
        manifest = json.load(f)
    if manifest.get("schema") != SCHEMA:
        fail(f"{args.manifest} has schema {manifest.get('schema')}, this script writes {SCHEMA}")
    rollout = manifest.setdefault("rollout", {})
    if args.halt:
        rollout["halted"] = True
    if args.resume:
        rollout["halted"] = False
    if args.schedule:
        rollout["schedule"] = schedule(args.schedule, args.step_hours)
    if args.pulled:
        manifest["pulled"] = read_pulled(args.pulled)
        if manifest["version"] in manifest["pulled"]:
            rollout["halted"] = True
    write(args.manifest, manifest)
    print(json.dumps({"version": manifest["version"], "rollout": rollout, "pulled": manifest.get("pulled", [])}, indent=2))


def openssl(*args, data=None):
    result = subprocess.run(["openssl", *args], input=data, capture_output=True)
    if result.returncode != 0:
        fail(f"openssl {' '.join(args)}: {result.stderr.decode(errors='replace').strip()}")
    return result.stdout


def sign(args):
    with tempfile.TemporaryDirectory() as tmp:
        raw = os.path.join(tmp, "signature")
        openssl("pkeyutl", "-sign", "-inkey", args.key, "-rawin", "-in", args.manifest, "-out", raw)
        public = os.path.join(tmp, "public.pem")
        openssl("pkey", "-in", args.key, "-pubout", "-out", public)
        openssl("pkeyutl", "-verify", "-pubin", "-inkey", public, "-rawin", "-in", args.manifest, "-sigfile", raw)
        with open(raw, "rb") as f:
            signature = base64.b64encode(f.read()).decode()
    with open(args.manifest + ".sig", "w", encoding="ascii", newline="\n") as f:
        f.write(signature)
    print(f"signed {args.manifest}")


def public_key(args):
    der = openssl("pkey", "-in", args.key, "-pubout", "-outform", "DER")
    print(base64.b64encode(der[-32:]).decode())


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)

    c = commands.add_parser("create")
    c.add_argument("--version", required=True)
    c.add_argument("--channel", default="stable")
    c.add_argument("--packages", required=True)
    c.add_argument("--base-url", required=True)
    c.add_argument("--schedule", default="2,10,50,100")
    c.add_argument("--step-hours", type=float, default=24)
    c.add_argument("--insiders", action="store_true")
    c.add_argument("--minimum-version")
    c.add_argument("--notes-url")
    c.add_argument("--summary-en")
    c.add_argument("--release-page")
    c.add_argument("--pulled")
    c.add_argument("--out", required=True)
    c.set_defaults(run=create)

    e = commands.add_parser("edit")
    e.add_argument("manifest")
    e.add_argument("--halt", action="store_true")
    e.add_argument("--resume", action="store_true")
    e.add_argument("--schedule")
    e.add_argument("--step-hours", type=float, default=24)
    e.add_argument("--pulled")
    e.set_defaults(run=edit)

    s = commands.add_parser("sign")
    s.add_argument("manifest")
    s.add_argument("--key", required=True)
    s.set_defaults(run=sign)

    k = commands.add_parser("public-key")
    k.add_argument("--key", required=True)
    k.set_defaults(run=public_key)

    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
