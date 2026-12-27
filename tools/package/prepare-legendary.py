#!/usr/bin/env python3
import argparse
import hashlib
import json
import os
import platform as host_platform
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
import uuid
import zipfile
from pathlib import Path

DOWNLOAD_TIMEOUT = 60
VERSION_TIMEOUT = 60
HASH_CHUNK_BYTES = 1024 * 1024
HTTP_OK = 200
INDEX = "managed-runtime.json"
CACHE_MANIFEST = ".runtime-files.json"
PLATFORMS = ("win32", "linux", "darwin")
ARCHES = ("x64", "arm64")
AR_MAGIC = b"!<arch>\n"
AR_HEADER_BYTES = 60
LINUX_REQUIRED = (
    "legendary",
    "legendary.pyz",
    "python-runner",
    "python/bin/python3.13",
)

REPO = Path(__file__).resolve().parents[2]
MANIFEST = REPO / "crates" / "hydra-epic" / "data" / "legendary-manifest.json"
TEMPLATES = REPO / "resources" / "legendary"
ADAPTER = TEMPLATES / "managed.py"


class PrepareError(Exception):
    pass


def host_arch():
    machine = host_platform.machine().lower()
    if machine in ("amd64", "x86_64", "x64"):
        return "x64"
    if machine in ("arm64", "aarch64"):
        return "arm64"
    return machine


def host_os():
    if sys.platform.startswith("win"):
        return "win32"
    if sys.platform == "darwin":
        return "darwin"
    return "linux"


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(HASH_CHUNK_BYTES), b""):
            digest.update(chunk)
    return digest.hexdigest()


def has_checksum(path, expected):
    try:
        return sha256_file(path) == expected
    except FileNotFoundError:
        return False


def download(artifact, target):
    target = Path(target)
    if has_checksum(target, artifact["sha256"]):
        return True
    target.parent.mkdir(parents=True, exist_ok=True)
    handle, temporary = tempfile.mkstemp(
        prefix=target.name + ".download-", dir=str(target.parent)
    )
    try:
        with os.fdopen(handle, "wb") as out:
            request = urllib.request.Request(
                artifact["url"], headers={"User-Agent": "hydra-prepare-legendary"}
            )
            with urllib.request.urlopen(request, timeout=DOWNLOAD_TIMEOUT) as response:
                if response.status != HTTP_OK:
                    raise PrepareError(
                        f"Legendary download failed: HTTP {response.status}"
                    )
                shutil.copyfileobj(response, out)
        if not has_checksum(temporary, artifact["sha256"]):
            raise PrepareError(
                f"Checksum mismatch for {artifact['url']} (expected {artifact['sha256']})"
            )
        os.replace(temporary, target)
    finally:
        if os.path.exists(temporary):
            os.remove(temporary)
    return False


def extract_zip(archive, directory, accept=lambda name: True):
    root = Path(directory).resolve()
    with zipfile.ZipFile(archive) as bundle:
        for info in bundle.infolist():
            name = info.filename
            if not accept(name) or name.endswith("/"):
                continue
            output = (root / name).resolve()
            if (
                "\\" in name
                or name.startswith("/")
                or root not in output.parents
            ):
                raise PrepareError("Managed runtime archive contains an unsafe path")
            output.parent.mkdir(parents=True, exist_ok=True)
            with bundle.open(info) as source, open(output, "wb") as out:
                shutil.copyfileobj(source, out)


def file_entries(directory):
    directory = Path(directory)
    files = []

    def visit(relative):
        absolute = directory / relative
        if absolute.is_symlink():
            raise PrepareError("Managed runtime has an unsupported file")
        if absolute.is_dir():
            for name in sorted(os.listdir(absolute)):
                visit(f"{relative}/{name}")
        elif absolute.is_file():
            files.append({"name": relative, "sha256": sha256_file(absolute)})
        else:
            raise PrepareError("Managed runtime has an unsupported file")

    for name in ("managed.py", "managed-legendary.pyz", "managed-native", "python"):
        if name == "python" and not (directory / name / "python.exe").exists():
            continue
        visit(name)
    return files


def verify_managed_runtime(directory, manifest, fingerprint):
    try:
        index = json.loads((Path(directory) / INDEX).read_text(encoding="utf-8"))
        if (
            index.get("protocolVersion") != manifest["managedRuntime"]["protocolVersion"]
            or index.get("legendaryVersion") != manifest["version"]
            or index.get("fingerprint") != fingerprint
        ):
            return False
        names = [file.get("name") for file in index.get("files", [])]
        if "managed.py" not in names or "managed-legendary.pyz" not in names:
            return False
        return file_entries(directory) == index["files"]
    except (OSError, ValueError, KeyError, PrepareError):
        return False


def json_compact(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=False)


def prepare_managed(directory, platform, arch, manifest):
    config = manifest["managedRuntime"]
    windows = config["windows"].get(arch) if platform == "win32" else None
    if platform == "win32" and windows is None:
        raise PrepareError("Unsupported managed runtime architecture")
    script = ADAPTER.read_bytes()
    if sha256_bytes(script) != config["adapterSha256"]:
        raise PrepareError("Managed Legendary adapter checksum mismatch")
    artifact = manifest["artifacts"]["linux"][arch]
    fingerprint = sha256_bytes(
        json_compact(
            {
                "format": 2,
                "config": config,
                "platform": platform,
                "arch": arch,
                "artifact": artifact,
            }
        ).encode("utf-8")
    )
    if verify_managed_runtime(directory, manifest, fingerprint):
        return
    downloads = REPO / "legendary" / ".downloads" / arch
    directory.mkdir(parents=True, exist_ok=True)
    zipapp = downloads / f"{artifact['sha256']}.pyz"
    download(artifact, zipapp)
    shutil.copyfile(zipapp, directory / "managed-legendary.pyz")
    (directory / "managed.py").write_bytes(script)
    root = directory.resolve()
    for name in ("managed-native", "python") if windows else ("managed-native",):
        generated = (directory / name).resolve()
        if root not in generated.parents:
            raise PrepareError("Invalid managed runtime directory")
        shutil.rmtree(generated, ignore_errors=True)
    native = directory / "managed-native"
    native.mkdir(parents=True, exist_ok=True)
    if windows:
        python = downloads / f"{windows['python']['sha256']}.zip"
        crypto = downloads / f"{windows['crypto']['sha256']}.whl"
        download(windows["python"], python)
        download(windows["crypto"], crypto)
        extract_zip(python, directory / "python")
        extract_zip(
            crypto,
            native,
            lambda name: name.startswith("Cryptodome/") or ".dist-info/" in name,
        )
    else:
        extract_zip(zipapp, native, lambda name: name.startswith("Cryptodome/"))
    index = {
        "protocolVersion": config["protocolVersion"],
        "legendaryVersion": manifest["version"],
        "capabilities": config["capabilities"],
        "fingerprint": fingerprint,
        "files": file_entries(directory),
    }
    (directory / INDEX).write_text(json_compact(index), encoding="utf-8")
    if platform == "linux":
        receipt_path = directory / CACHE_MANIFEST
        receipt = json.loads(receipt_path.read_text(encoding="utf-8"))
        receipt["files"] = runtime_files(directory)
        receipt_path.write_text(json_compact(receipt), encoding="utf-8")


def linux_runtime(manifest, arch):
    runtime = manifest.get("linuxRuntime", {}).get("artifacts", {}).get(arch)
    try:
        valid = (
            re.fullmatch(r"[a-f0-9]{64}", runtime["python"]["sha256"])
            and re.fullmatch(r"[a-f0-9]{64}", runtime["glibc"]["sha256"])
            and re.fullmatch(
                r"ld-linux-[a-z0-9-]+\.so\.[12]", runtime["glibc"]["loader"]
            )
            and re.fullmatch(r"lib/[a-z0-9_-]+", runtime["glibc"]["libraryDirectory"])
        )
    except (TypeError, KeyError):
        valid = False
    if not valid:
        raise PrepareError(f"Invalid Legendary Linux runtime manifest: {arch}")
    return runtime


def extract_tar(archive, directory):
    directory.mkdir(parents=True, exist_ok=True)
    with tarfile.open(archive) as bundle:
        bundle.extractall(directory, filter="tar")


def extract_debian_data(archive):
    if archive[:8] != AR_MAGIC:
        raise PrepareError("Invalid Legendary libc archive")
    offset = len(AR_MAGIC)
    while offset + AR_HEADER_BYTES <= len(archive):
        header = archive[offset : offset + AR_HEADER_BYTES]
        name = header[:16].decode("ascii").strip().rstrip("/")
        try:
            size = int(header[48:58].decode("ascii").strip())
        except ValueError:
            raise PrepareError("Invalid Legendary libc archive")
        if header[58:60] != b"`\n" or offset + AR_HEADER_BYTES + size > len(archive):
            raise PrepareError("Invalid Legendary libc archive")
        start = offset + AR_HEADER_BYTES
        if name == "data.tar.xz":
            return archive[start : start + size]
        offset = start + size + (size % 2)
    raise PrepareError("Legendary libc archive has no data.tar.xz")


def runtime_files(directory):
    directory = Path(directory)
    root = os.path.normpath(directory)
    files = []

    def visit(relative):
        listing = directory / relative if relative else directory
        for name in sorted(os.listdir(listing)):
            entry = f"{relative}/{name}" if relative else name
            if entry in (CACHE_MANIFEST, "LICENSE", "NOTICE.md"):
                continue
            absolute = directory / entry
            if absolute.is_symlink():
                target = os.readlink(absolute)
                resolved = os.path.normpath(os.path.join(absolute.parent, target))
                if os.path.isabs(target) or not resolved.startswith(root + os.sep):
                    raise PrepareError("Legendary runtime contains an external symlink")
                files.append({"name": entry, "target": target})
            elif absolute.is_dir():
                visit(entry)
            elif absolute.is_file():
                files.append(
                    {
                        "name": entry,
                        "sha256": sha256_file(absolute),
                        "executable": bool(absolute.stat().st_mode & 0o111),
                    }
                )
            else:
                raise PrepareError("Legendary runtime contains an unsupported file")

    visit("")
    return files


def verify_linux_runtime(directory, fingerprint):
    try:
        installed = json.loads(
            (Path(directory) / CACHE_MANIFEST).read_text(encoding="utf-8")
        )
        if installed.get("fingerprint") != fingerprint:
            return False
        for required in LINUX_REQUIRED:
            entry = next((f for f in installed["files"] if f["name"] == required), None)
            if not entry or not entry.get("sha256"):
                return False
            if required != "legendary.pyz" and not entry.get("executable"):
                return False
        return runtime_files(directory) == installed["files"]
    except (OSError, ValueError, KeyError, PrepareError):
        return False


def write_executable(path, text):
    path.write_bytes(text.encode("utf-8"))
    path.chmod(0o755)


def prepare_linux(arch, manifest):
    artifact = manifest["artifacts"]["linux"][arch]
    runtime = linux_runtime(manifest, arch)
    launcher = (TEMPLATES / "linux-legendary.sh").read_bytes().decode("utf-8")
    python_launcher = (TEMPLATES / "linux-python.sh").read_bytes().decode("utf-8")
    sitecustomize = (TEMPLATES / "linux-sitecustomize.py").read_bytes().decode("utf-8")
    notices = (TEMPLATES / "THIRD_PARTY_NOTICES.txt").read_bytes().decode("utf-8")
    fingerprint = sha256_bytes(
        json_compact(
            {
                "format": 3,
                "artifact": artifact,
                "runtime": runtime,
                "launcher": launcher,
                "pythonLauncher": python_launcher,
                "sitecustomize": sitecustomize,
                "thirdPartyNotices": notices,
            }
        ).encode("utf-8")
    )
    parent = REPO / "legendary" / "linux"
    directory = parent / arch
    binary = directory / artifact["fileName"]
    if verify_linux_runtime(directory, fingerprint):
        return binary, True
    downloads = REPO / "legendary" / ".downloads" / arch
    zipapp = downloads / f"{artifact['sha256']}.pyz"
    python_archive = downloads / f"{runtime['python']['sha256']}.tar.gz"
    libc_archive = downloads / f"{runtime['glibc']['sha256']}.deb"
    download(artifact, zipapp)
    download(runtime["python"], python_archive)
    download(runtime["glibc"], libc_archive)

    parent.mkdir(parents=True, exist_ok=True)
    staging = Path(tempfile.mkdtemp(prefix=f".prepare-{arch}-", dir=str(parent)))
    backup = parent / f"{arch}.previous-{uuid.uuid4()}"
    backed_up = False
    try:
        extract_tar(python_archive, staging)
        temporary = staging / ".extraction"
        temporary.mkdir()
        libc_data = temporary / "data.tar.xz"
        libc_data.write_bytes(extract_debian_data(libc_archive.read_bytes()))
        libc_root = temporary / "libc"
        extract_tar(libc_data, libc_root)
        shutil.copytree(
            libc_root / runtime["glibc"]["libraryDirectory"],
            staging / "glibc",
            symlinks=True,
        )
        (staging / "licenses").mkdir()
        copyright_text = (
            (libc_root / "usr" / "share" / "doc" / "libc6" / "copyright")
            .read_bytes()
            .decode("utf-8")
        )
        rule = "=" * 72
        (staging / "licenses" / "THIRD_PARTY_NOTICES.txt").write_bytes(
            (
                f"{notices}\n{rule}\nDebian libc6 copyright notice\n{rule}\n\n"
                f"{copyright_text}"
            ).encode("utf-8")
        )
        shutil.copyfile(zipapp, staging / "legendary.pyz")
        write_executable(
            staging / "legendary", launcher.replace("@CACHE_KEY@", artifact["sha256"])
        )
        write_executable(
            staging / "python-runner",
            python_launcher.replace("@LOADER@", runtime["glibc"]["loader"]),
        )
        packages = staging / "python" / "lib" / "python3.13" / "site-packages"
        (packages / "sitecustomize.py").write_bytes(sitecustomize.encode("utf-8"))
        shutil.rmtree(temporary)
        if not (staging / "python" / "bin" / "python3.13").is_file():
            raise PrepareError("Legendary Python runtime is incomplete")
        files = runtime_files(staging)
        (staging / CACHE_MANIFEST).write_text(
            json_compact({"fingerprint": fingerprint, "files": files}),
            encoding="utf-8",
        )
        if directory.exists():
            os.rename(directory, backup)
            backed_up = True
        try:
            os.rename(staging, directory)
        except OSError:
            if backed_up:
                os.rename(backup, directory)
                backed_up = False
            raise
        if backed_up:
            shutil.rmtree(backup, ignore_errors=True)
        return binary, False
    finally:
        shutil.rmtree(staging, ignore_errors=True)


def verify_version(binary, expected):
    try:
        result = subprocess.run(
            [str(binary), "--version"],
            capture_output=True,
            text=True,
            timeout=VERSION_TIMEOUT,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        raise PrepareError(f"Could not run {binary}: {error}")
    match = re.search(
        r"legendary version [\"']([^\"']+)[\"']", result.stdout, re.IGNORECASE
    )
    version = match.group(1) if match else "unknown"
    if version != expected:
        raise PrepareError(f"Unexpected Legendary version: {version}")


def main():
    parser = argparse.ArgumentParser(
        description="Prepare legendary/<win32|linux|darwin>/<arch> for a Hydra build."
    )
    parser.add_argument("--platform", default=host_os())
    parser.add_argument("--arch", default=host_arch())
    args = parser.parse_args()
    if args.platform not in PLATFORMS:
        raise PrepareError(f"Unsupported Legendary platform: {args.platform}")
    if args.arch not in ARCHES:
        raise PrepareError(f"Unsupported Legendary architecture: {args.arch}")
    manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    artifact = manifest["artifacts"][args.platform][args.arch]
    if not re.fullmatch(r"[a-f0-9]{64}", artifact["sha256"]):
        raise PrepareError(
            f"Invalid Legendary artifact manifest: {args.platform}/{args.arch}"
        )
    if args.platform == "linux":
        binary, cached = prepare_linux(args.arch, manifest)
        directory = binary.parent
    else:
        directory = REPO / "legendary" / args.platform / args.arch
        binary = directory / artifact["fileName"]
        cached = download(artifact, binary)
    if args.platform == "darwin":
        # the official executable only: managed installs are Windows and Linux
        binary.chmod(0o755)
    else:
        prepare_managed(directory, args.platform, args.arch, manifest)
    if args.platform == host_os() and args.arch == host_arch():
        verify_version(binary, manifest["version"])
    suffix = " (cache verified)" if cached else ""
    print(f"Legendary {manifest['version']} prepared for {args.platform}/{args.arch}{suffix}.")


if __name__ == "__main__":
    try:
        main()
    except PrepareError as error:
        print(error, file=sys.stderr)
        sys.exit(1)
