#!/usr/bin/env python3
"""Packs Hydra's Wine for macOS and its Direct3D renderers into the archive
that Hydra downloads (hydra-launch's mac_wine/managed.rs).

  package-wine-runtime.py --runtime out/wine-arm64 --renderers out/renderers \
      --version 1.0.0 --out dist/ --wine-tools <checkout>/tools/wine \
      --wine-sources build/runtime/dl --renderer-tools <checkout>/tools/wine/renderers \
      --renderer-sources build/renderers [--use dxmt,mtld3d] [--release]

It writes, and publishes nothing:

  hydra-wine-<version>-macos-arm64.tar.zst   the runtime, its renderers and licences
  hydra-wine-<version>-source.tar.zst        the source the LGPL asks for
  hydra-wine-<version>.json                  the manifest: sign it with
                                             tools/release/manifest.py sign
  pin.json                                   for crates/hydra-launch/src/mac_wine

The three files belong in one folder of the server. Needs zstd and Xcode's
command line tools.
"""

import argparse
import datetime
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

SCHEMA = 1
NAME = "hydra-wine"
PRESETS = Path(__file__).resolve().parents[2] / "crates/hydra-launch/src/mac_wine/presets.json"
SEMVER = re.compile(r"^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$")
MACH_O = {b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe"}
# a window of 128 MB, the most a decoder takes without being asked to
ZSTD = ["zstd", "--quiet", "--long=27", "-T4", "-19", "-f", "-o"]
# the folder of somebody who builds; the llvm-mingw project's CI is no person
HOME = re.compile(rb"/Users/(?!runner/|Shared/)[A-Za-z0-9._-]+")
COPYLEFT = re.compile(r"\bL?GPL-")
# what sources.tsv doesn't say; the runtime's README does
WINE_LICENSES = {
    "wine": "LGPL-2.1-or-later",
    "freetype": "FTL",
    "fex": "MIT",
    "gmp": "LGPL-3.0-or-later OR GPL-2.0-or-later",
    "nettle": "LGPL-3.0-or-later OR GPL-2.0-or-later",
    "libtasn1": "LGPL-2.1-or-later",
    "gnutls": "LGPL-2.1-or-later",
    "libusb": "LGPL-2.1-or-later",
    "pcre2": "BSD-3-Clause",
    "proxy-libintl": "LGPL-2.0-or-later",
    "glib": "LGPL-2.1-or-later",
    "gstreamer": "LGPL-2.1-or-later",
    "gst-plugins-base": "LGPL-2.1-or-later",
    "gst-plugins-good": "LGPL-2.1-or-later",
    "gst-plugins-bad": "LGPL-2.1-or-later",
    "gst-plugins-ugly": "LGPL-2.1-or-later",
    "gst-libav": "LGPL-2.1-or-later",
    "ffmpeg": "LGPL-2.1-or-later",
    "vulkan-headers": "Apache-2.0 OR MIT",
    "vulkan-loader": "Apache-2.0",
}
# in sources.tsv, but not in the runtime
NOT_SHIPPED = {"tool", "file"}


def fail(message):
    sys.exit(f"package-wine-runtime.py: {message}")


def run(*command, **options):
    done = subprocess.run([str(c) for c in command], capture_output=True, text=True, **options)
    if done.returncode:
        fail(f"{' '.join(map(str, command))}: {done.stderr.strip() or done.returncode}")
    return done.stdout


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        while block := f.read(1 << 20):
            digest.update(block)
    return digest.hexdigest()


def files_of(root):
    return sorted(p for p in root.rglob("*") if p.is_file() and not p.is_symlink())


def copy_build(source, target):
    """A build may be kept read-only; its copy isn't: a prefix's files get the
    mode of the runtime's, and a later runtime has to replace them."""
    run("cp", "-cRp", source, target)
    # a folder before what is in it
    for path in [target, *target.rglob("*")]:
        if not path.is_symlink():
            path.chmod(path.stat().st_mode | 0o200)


def is_mach_o(path):
    with open(path, "rb") as f:
        return f.read(4) in MACH_O


def build_info(runtime):
    lines = (runtime / "BUILDINFO").read_text().splitlines()
    return dict(line.split("=", 1) for line in lines if "=" in line)


def renderer_names(folder, wanted):
    """The wanted renderers and what they need, or those of the presets."""
    if wanted:
        order = wanted.split(",")
    else:
        presets = json.loads(PRESETS.read_text())
        order = [name for preset in presets for name in preset["renderers"] + preset.get("d3d12", [])]
    found = {}
    while order:
        name = order.pop(0)
        if name in found:
            continue
        file = folder / name / "renderer.json"
        if not file.is_file():
            fail(f"there is no renderer {name} in {folder}")
        found[name] = json.loads(file.read_text())
        order += found[name].get("needs", [])
    return found


def check_traces(root):
    """Nothing we ship may show who built it, or where."""
    found = [str(p.relative_to(root)) for p in files_of(root) if HOME.search(p.read_bytes())]
    if found:
        fail(f"these files hold the path of a home folder: {', '.join(found)}")


def check_renderer(folder, manifest):
    for name, entry in manifest["files"].items():
        if sha256(folder / name) != entry["sha256"]:
            fail(f"{folder / name} is not the file its renderer.json describes")
    if not any((folder / "share/licenses").glob("*")):
        fail(f"{folder} has no licences")
    check_traces(folder)


def signature(path):
    """The team that signed the code, '' for ad hoc."""
    run("codesign", "--verify", "--strict", path)
    shown = subprocess.run(["codesign", "-dv", str(path)], capture_output=True, text=True, check=True).stderr
    team = re.search(r"^TeamIdentifier=(.*)$", shown, re.M)
    return "" if not team or team[1] == "not set" else team[1]


def version_key(text):
    return [int(part) for part in text.split(".")]


def check_code(root, info, release):
    """(signing, team, the oldest macOS all of it runs on)"""
    target = info["deployment_target"]
    minimum, newer = target, []
    teams = {}
    for path in files_of(root):
        if not is_mach_o(path):
            continue
        part = path.relative_to(root).parts
        part = f"renderers/{part[1]}" if part[0] == "renderers" else "wine"
        teams.setdefault(part, set()).add(signature(path))
        for found in re.findall(r"^\s+minos (\S+)$", run("vtool", "-show-build", path), re.M):
            minimum = max(minimum, found, key=version_key)
            if version_key(found) > version_key(target):
                newer.append(f"{path.relative_to(root)} needs macOS {found}")
    if newer:
        message = f"this build is for macOS {target}, but {', '.join(newer)}"
        fail(message) if release else print(f"warning: {message}", file=sys.stderr)
    signing = info["signing"]
    wine = teams["wine"]
    if signing == "profile" and (len(wine) != 1 or "" in wine):
        fail(f"a runtime with a profile needs one developer's signature, found {sorted(wine)}")
    unsigned = sorted(part for part, found in teams.items() if found != wine or "" in found)
    if release and (signing != "profile" or unsigned):
        fail(f"not signed for release: {', '.join(unsigned) or 'a build without a profile'}")
    if unsigned:
        print(f"warning: signed ad hoc, not for release: {', '.join(unsigned)}", file=sys.stderr)
    return signing, next(iter(wine)) if signing == "profile" else None, minimum


def anonymous(entry):
    entry.uid = entry.gid = 0
    entry.uname = entry.gname = ""
    return entry


def add_tree(archive, root, prefix=""):
    for path in sorted(root.rglob("*")):
        if ".git" in path.relative_to(root).parts or path.name == ".DS_Store":
            continue
        archive.add(path, prefix + str(path.relative_to(root)), recursive=False, filter=anonymous)


def add_commit(archive, folder, commit, prefix):
    """A folder as git has it at a commit, with the submodules that are there.
    A working folder also holds build output, logs and notes, which are
    nobody's business."""
    with tempfile.TemporaryFile() as file:
        subprocess.run(["git", "-C", str(folder), "archive", commit], stdout=file, check=True)
        file.seek(0)
        with tarfile.open(fileobj=file) as tar:
            for entry in tar:
                entry.name = prefix + entry.name
                archive.addfile(anonymous(entry), tar.extractfile(entry) if entry.isreg() else None)
    for line in run("git", "-C", folder, "ls-tree", "-r", "-z", commit).split("\0"):
        mode, _, rest = line.partition(" ")
        if mode == "160000":
            module, name = rest.split(" ", 1)[1].split("\t", 1)
            # one that wasn't fetched wasn't needed for the build either
            if (folder / name / ".git").exists():
                add_commit(archive, folder / name, module, f"{prefix}{name}/")


def pack(target, fill):
    with subprocess.Popen(ZSTD + [str(target)], stdin=subprocess.PIPE) as zstd:
        with tarfile.open(fileobj=zstd.stdin, mode="w|", format=tarfile.PAX_FORMAT) as archive:
            fill(archive)
        zstd.stdin.close()
    if zstd.returncode:
        fail("zstd failed")


def patch_id(tools, name):
    """As lib.sh's patch_id: what sources.tsv pins of a source, and its patches."""
    digest = hashlib.sha256()
    for line in (tools / "sources.tsv").read_bytes().splitlines(keepends=True):
        if not line.startswith(b"#") and line.split(b"\t")[1:2] == [name.encode()]:
            digest.update(line)
    for patch in sorted((tools / "patches" / name).rglob("*.patch")):
        digest.update(patch.read_bytes())
    return digest.hexdigest()


def export_wine_tools(tools, info, work, newer=None):
    """The scripts and patches that made the runtime, from git. BUILDINFO names
    the commit they were on, but a build may come before the commit of its
    patches: their hashes decide. `newer` is a later commit to take instead,
    with better notes or tests."""
    exported = work / "wine-tools"
    top = run("git", "-C", tools, "rev-parse", "--show-toplevel").strip()
    prefix = str(tools.resolve().relative_to(Path(top).resolve()))
    changes = run("git", "-C", top, "log", "--format=%H", "--", f"{prefix}/patches", f"{prefix}/sources.tsv").split()
    for commit in [newer] if newer else [info["scripts"], *changes]:
        exported.mkdir()
        tar = subprocess.run(["git", "-C", top, "archive", commit, prefix], capture_output=True, check=True).stdout
        subprocess.run(["tar", "-xf", "-", "-C", str(exported)], input=tar, check=True)
        found = exported / prefix
        if all(patch_id(found, name) == info[f"{name}_patch_id"] for name in ("wine", "fex")):
            return commit, found
        shutil.rmtree(exported)
    if newer:
        fail(f"{newer} has other patches than this runtime")
    fail("no commit has the patches this runtime was built with: commit them first")


def wine_components(tools, downloads):
    """What sources.tsv pins, as it was when the runtime was built."""
    components = []
    for line in (tools / "sources.tsv").read_text().splitlines():
        if not line or line.startswith("#"):
            continue
        kind, name, version, url, digest = line.split("\t")
        if kind in NOT_SHIPPED:
            continue
        license = WINE_LICENSES.get(name) or fail(f"the licence of {name} is not known")
        component = {"name": name, "version": version, "url": url, "license": license}
        if COPYLEFT.search(license):
            source = downloads / url.rsplit("/", 1)[1]
            if kind != "tar" or not source.is_file() or sha256(source) != digest:
                fail(f"the source of {name} ({source}) is missing or not the pinned one")
            component["source"] = source
        components.append(component)
    return components


def renderer_components(renderers, build, downloads):
    components = {}
    for manifest in renderers.values():
        for name, source in manifest["sources"].items():
            version = source.get("version") or source.get("commit", "")
            key = f"{name}-{version}"
            component = {"name": name, "version": version, "url": source["url"], "license": source["license"]}
            if COPYLEFT.search(source["license"]):
                if "commit" in source:
                    path = build / "src" / name
                    run("git", "-C", path, "merge-base", "--is-ancestor", source["commit"], "HEAD")
                    component["commit"] = source["commit"]
                else:
                    path = downloads / source["url"].rsplit("/", 1)[1]
                    if not path.is_file() or sha256(path) != source["sha256"]:
                        fail(f"the source of {name} ({path}) is missing or not the pinned one")
                component["source"] = path
            components[key] = component
    return list(components.values())


def offer(components, source_name, source_hash):
    rows = "\n".join(f"- {c['name']} {c['version']}\n  {c['license']}\n  {c['url']}" for c in components)
    return f"""Hydra's Wine for macOS: licences and source code

This runtime is made of the programs below. Their licence texts are in this
folder, and those of the Direct3D renderers in renderers/<name>/share/licenses.

The complete corresponding source code of the LGPL and GPL parts, with every
change made to them and the scripts that build them, is offered from the same
place as this runtime, at no charge:

  {source_name}
  SHA-256 {source_hash}

You may change these programs and use your version with Hydra: set
HYDRA_MAC_WINE to the folder of your build, and allow it with a file
mac-wine/developer.json in Hydra's data folder that holds
{{"allowEnvironment": true}}.

{rows}
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ("runtime", "renderers", "out", "wine-tools", "wine-sources", "renderer-tools", "renderer-sources"):
        parser.add_argument(f"--{name}", required=True, type=Path)
    parser.add_argument("--version", required=True)
    parser.add_argument("--wine-commit", help="the commit of --wine-tools for the source, if its patches are the runtime's")
    parser.add_argument("--use", help="renderers, instead of those of presets.json")
    parser.add_argument("--release", action="store_true", help="refuse anything signed ad hoc, which also can't run 32-bit programs")
    args = parser.parse_args()
    if not SEMVER.match(args.version):
        fail(f"{args.version} is not a version")
    # the development build is a link that may be switched while this runs
    runtime = args.runtime.resolve()
    args.out.mkdir(parents=True, exist_ok=True)
    stem = f"{NAME}-{args.version}"
    archive, source, manifest = (
        args.out / f"{stem}-macos-arm64.tar.zst",
        args.out / f"{stem}-source.tar.zst",
        args.out / f"{stem}.json",
    )

    # beside the output: cp clones the files instead of copying them
    with tempfile.TemporaryDirectory(dir=args.out, prefix=".pack-") as tmp:
        work = Path(tmp)
        root = work / "runtime"
        copy_build(runtime, root)
        info = build_info(root)
        renderers = renderer_names(args.renderers, args.use)
        (root / "renderers").mkdir()
        for name, description in renderers.items():
            copy_build(args.renderers / name, root / "renderers" / name)
            check_renderer(root / "renderers" / name, description)
        for junk in root.rglob(".DS_Store"):
            junk.unlink()
        check_traces(root)
        signing, team, minimum = check_code(root, info, args.release)

        changed = run("git", "-C", args.renderer_tools, "status", "--porcelain", "--", ".").strip()
        if changed:
            fail(f"commit the changes in {args.renderer_tools} first:\n{changed}")
        commit, wine_tools = export_wine_tools(args.wine_tools, info, work, args.wine_commit)
        wine = wine_components(wine_tools, args.wine_sources)
        components = wine + renderer_components(renderers, args.renderer_sources, args.wine_sources)

        def fill_source(tar):
            add_tree(tar, wine_tools, "tools/wine/")
            add_commit(tar, args.renderer_tools, "HEAD", "tools/wine/renderers/")
            for component in components:
                path = component.get("source")
                if path is None:
                    continue
                if path.is_dir():
                    # our patches to it are in tools/wine/renderers/patches
                    add_commit(tar, path, component["commit"], f"sources/{component['name']}/")
                else:
                    tar.add(path, f"sources/{path.name}", filter=anonymous)

        pack(source, fill_source)
        source_hash = sha256(source)
        (root / "share/licenses/SOURCE-OFFER.txt").write_text(offer(components, source.name, source_hash))

        installed = sum(p.stat().st_size for p in files_of(root))
        pack(archive, lambda tar: add_tree(tar, root))
        shutil.rmtree(root)

    digest = sha256(archive)
    describe = {
        "schema": SCHEMA,
        "name": NAME,
        "version": args.version,
        "createdAt": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "minimumMacos": minimum,
        "signing": signing,
        "team": team,
        "archive": {
            "file": archive.name,
            "size": archive.stat().st_size,
            "sha256": digest,
            "installedSize": installed,
        },
        "source": {"file": source.name, "size": source.stat().st_size, "sha256": source_hash, "commit": commit},
        "renderers": sorted(renderers),
        "buildInfo": info,
        "components": [{k: v for k, v in c.items() if k != "source"} for c in components],
    }
    manifest.write_text(json.dumps(describe, indent=2, ensure_ascii=False) + "\n")
    pin = {"version": args.version, "manifest": f"https://EXAMPLE/{manifest.name}", "sha256": digest}
    (args.out / "pin.json").write_text(json.dumps(pin, indent=2) + "\n")
    for path in (archive, source, manifest):
        print(f"{path} ({path.stat().st_size / 1e6:.1f} MB)")
    print(f"minimum macOS {minimum}, signing {signing}, installed {installed / 1e6:.0f} MB, sha256 {digest}")


if __name__ == "__main__":
    main()
