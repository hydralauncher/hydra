#!/usr/bin/env python3
"""Writes the signed update.json that offers a release of the Decky plugin to
the installed ones (crates/hydra-decky, update.rs, reads it).

  decky_manifest.py --version 1.2.0 --zip Hydra.zip --key key.pem --out update.json

Its `manifest` is JSON as text, and `signature` the Ed25519 signature of that
text's bytes. The key signs the app's manifests too (manifest.py), so the
manifest names its product.
"""

import argparse
import json
import os
import tempfile

import manifest

PRODUCT = "decky-plugin"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--version", required=True)
    parser.add_argument("--zip", required=True)
    parser.add_argument("--key", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    if not manifest.SEMVER.match(args.version):
        manifest.fail(f"{args.version!r} is not a semver version")
    text = json.dumps(
        {
            "product": PRODUCT,
            "version": args.version,
            "size": os.path.getsize(args.zip),
            "sha512": manifest.sha512_base64(args.zip),
        }
    )
    with tempfile.TemporaryDirectory() as folder:
        path = os.path.join(folder, "manifest.json")
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        manifest.sign(argparse.Namespace(manifest=path, key=args.key))
        with open(path + ".sig", encoding="ascii") as f:
            signature = f.read()
    with open(args.out, "w", encoding="utf-8", newline="\n") as f:
        json.dump({"manifest": text, "signature": signature}, f)
        f.write("\n")


if __name__ == "__main__":
    main()
