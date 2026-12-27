#!/usr/bin/env python3
"""Fetch the pinned sources in manifest.json, verify them and apply our patches.

  fetch.py <src-root> <name>...     fetch the named sources (default: all)
  fetch.py --pin <src-root> <name>  print the digest of a source, to fill in the manifest

A git source is fetched by commit. Its "sha256" is the digest of the checked-out
tree, submodules included: SHA-256 over "<mode> <sha256 of content> <path>\\n" for
every tracked file in byte order. GitHub's generated archives are not byte-stable
and leave submodules out, so their hash could not be pinned.

A tarball's "sha256" is that of the file.

The checkout is verified before patches/<name>/*.patch is applied, in name order.
A source is only fetched again when its pin or its patches change.
"""
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tarfile
import urllib.request

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def git(cwd, *args):
    return subprocess.run(["git", "-C", cwd, *args], check=True, stdout=subprocess.PIPE).stdout


def tree_entries(repo, prefix=""):
    reader = subprocess.Popen(["git", "-C", repo, "cat-file", "--batch"],
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    for record in git(repo, "ls-files", "-s", "-z").split(b"\0"):
        if not record:
            continue
        meta, path = record.split(b"\t", 1)
        mode, blob, _ = meta.split(b" ")
        name = prefix + os.fsdecode(path)
        if mode == b"160000":
            submodule = os.path.join(repo, os.fsdecode(path))
            if os.path.exists(os.path.join(submodule, ".git")):
                yield from tree_entries(submodule, name + "/")
            continue
        reader.stdin.write(blob + b"\n")
        reader.stdin.flush()
        size = int(reader.stdout.readline().split()[2])
        content = reader.stdout.read(size)
        reader.stdout.read(1)
        yield name, mode.decode(), hashlib.sha256(content).hexdigest()
    reader.stdin.close()
    reader.wait()


def tree_digest(repo):
    digest = hashlib.sha256()
    for name, mode, content in sorted(tree_entries(repo), key=lambda e: os.fsencode(e[0])):
        digest.update(os.fsencode("%s %s %s\n" % (mode, content, name)))
    return digest.hexdigest()


def file_digest(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def patches(name):
    folder = os.path.join(HERE, "patches", name)
    if not os.path.isdir(folder):
        return []
    return [os.path.join(folder, f) for f in sorted(os.listdir(folder)) if f.endswith(".patch")]


def stamp_of(name, spec):
    digest = hashlib.sha256(json.dumps(spec, sort_keys=True).encode())
    for patch in patches(name):
        digest.update(file_digest(patch).encode())
    return digest.hexdigest()


def fetch_git(spec, dest):
    os.makedirs(dest)
    git(dest, "init", "-q")
    git(dest, "remote", "add", "origin", spec["url"])
    git(dest, "fetch", "-q", "--depth", "1", "origin", spec["commit"])
    git(dest, "-c", "advice.detachedHead=false", "checkout", "-q", "FETCH_HEAD")
    if spec.get("submodules"):
        git(dest, "submodule", "update", "-q", "--init", "--recursive", "--depth", "1")
    if spec.get("version"):
        # The projects stamp `git describe` into their version strings.
        git(dest, "-c", "user.name=hydra", "-c", "user.email=hydra@localhost",
            "tag", "-f", "-a", "-m", "pinned", spec["version"])
    return tree_digest(dest)


def fetch_tar(spec, dest, cache):
    os.makedirs(cache, exist_ok=True)
    archive = os.path.join(cache, os.path.basename(spec["url"]))
    if not os.path.exists(archive) or file_digest(archive) != spec["sha256"]:
        with urllib.request.urlopen(spec["url"]) as response, open(archive + ".part", "wb") as out:
            shutil.copyfileobj(response, out)
        os.replace(archive + ".part", archive)
    digest = file_digest(archive)
    if digest == spec["sha256"]:
        unpack = dest + ".unpack"
        shutil.rmtree(unpack, ignore_errors=True)
        with tarfile.open(archive) as tar:
            if hasattr(tarfile, "data_filter"):
                tar.extractall(unpack, filter="data")
            else:
                tar.extractall(unpack)
        os.rename(os.path.join(unpack, os.listdir(unpack)[0]), dest)
        os.rmdir(unpack)
    return digest


def fetch(root, name, spec):
    dest = os.path.join(root, name)
    stamp_path = dest + ".stamp"
    stamp = stamp_of(name, spec)
    if os.path.isdir(dest) and os.path.exists(stamp_path):
        with open(stamp_path) as handle:
            if handle.read() == stamp:
                print("[fetch] %s: up to date" % name)
                return
    if os.path.exists(stamp_path):
        os.remove(stamp_path)
    shutil.rmtree(dest, ignore_errors=True)
    print("[fetch] %s: %s" % (name, spec.get("commit", spec["url"])), flush=True)
    if "commit" in spec:
        digest = fetch_git(spec, dest)
    else:
        digest = fetch_tar(spec, dest, os.path.join(root, ".downloads"))
    if digest != spec["sha256"]:
        shutil.rmtree(dest, ignore_errors=True)
        sys.exit("[fetch] %s: SHA-256 mismatch\n  expected %s\n  got      %s" % (name, spec["sha256"], digest))
    for patch in patches(name):
        # Not `git apply`: inside this repository's ignored folders it would skip files.
        with open(patch, "rb") as handle:
            subprocess.run(["patch", "-p1", "-s", "-N", "-d", dest], stdin=handle, check=True)
        print("[fetch] %s: applied %s" % (name, os.path.basename(patch)))
    with open(stamp_path, "w") as handle:
        handle.write(stamp)


def main():
    args = sys.argv[1:]
    pin = args[:1] == ["--pin"]
    if pin:
        args = args[1:]
    if not args:
        sys.exit(__doc__)
    root = os.path.abspath(args[0])
    with open(os.path.join(HERE, "manifest.json")) as handle:
        sources = json.load(handle)["sources"]
    names = args[1:] or list(sources)
    for name in names:
        if name not in sources:
            sys.exit("[fetch] no source %s in manifest.json" % name)
    os.makedirs(root, exist_ok=True)
    for name in names:
        if pin:
            dest = os.path.join(root, ".pin-" + name)
            shutil.rmtree(dest, ignore_errors=True)
            print(name, fetch_git(sources[name], dest), flush=True)
            shutil.rmtree(dest, ignore_errors=True)
        else:
            fetch(root, name, sources[name])


if __name__ == "__main__":
    main()
