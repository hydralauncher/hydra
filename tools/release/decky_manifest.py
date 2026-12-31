#!/usr/bin/env python3
"""Writes the signed update.json that offers a release of the Decky plugin to
the installed ones (crates/hydra-decky, update.rs, reads it).

  decky_manifest.py --version 1.2.0 --key key.pem < Hydra.zip > update.json

Its `manifest` is JSON as text, and `signature` the Ed25519 signature of that
text's bytes. The key signs the app's manifests too (manifest.py), so the
manifest names its product.
"""

import argparse
import base64
import contextlib
import hashlib
import json
import os
import sys
import tempfile

import manifest

PRODUCT = "decky-plugin"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--version", required=True)
    parser.add_argument("--key", required=True)
    args = parser.parse_args()
    if not manifest.SEMVER.match(args.version):
        manifest.fail(f"{args.version!r} is not a semver version")
    package = sys.stdin.buffer.read()
    if not package:
        manifest.fail("no zip on stdin")
    text = json.dumps(
        {
            "product": PRODUCT,
            "version": args.version,
            "size": len(package),
            "sha512": base64.b64encode(hashlib.sha512(package).digest()).decode(),
        }
    )
    with tempfile.TemporaryDirectory() as folder:
        path = os.path.join(folder, "manifest.json")
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        # what it prints must not end up in update.json
        with contextlib.redirect_stdout(sys.stderr):
            manifest.sign(argparse.Namespace(manifest=path, key=args.key))
        with open(path + ".sig", encoding="ascii") as f:
            signature = f.read()
    print(json.dumps({"manifest": text, "signature": signature}))


if __name__ == "__main__":
    main()
