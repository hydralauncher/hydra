"""Our Direct3D renderers, chosen as the app chooses them (its
hydra-launch/src/mac_wine/renderers.rs): the ones named, in order, then what they
need. Their folders go into WINEDLLPATH_PREPEND, and nothing is copied."""

import json
import os
from pathlib import Path

from . import LabError, WORKSPACE

# The DLL a program opens for what it presents with, and the folder of each architecture.
OPENS = {"DXGI": ("d3d11.dll", "d3d12.dll"), "Direct3D 9": ("d3d9.dll",), "Direct3D 8": ("d3d8.dll",)}
FOLDERS = {"x86_64": "aarch64-windows", "i386": "i386-windows"}


def installed():
    return Path(os.environ.get("HYDRA_RENDERERS") or WORKSPACE / "out/renderers")


def layers(names, folder):
    """[(folder, manifest)]. One that is missing is an error: Wine would quietly
    use its own instead, and the numbers would pass for ours."""
    order, found = list(names), []
    while len(found) < len(order):
        place = (folder / order[len(found)]).resolve()
        try:
            manifest = json.loads((place / "renderer.json").read_text())
        except (OSError, ValueError) as error:
            raise LabError(f"no renderer {order[len(found)]} in {folder}: {error}")
        order += [need for need in manifest.get("needs", []) if need not in order]
        found.append((place, manifest))
    return found


def environment(chosen):
    result = {"WINEDLLPATH_PREPEND": ":".join(str(place / "lib/wine") for place, _ in chosen if (place / "lib/wine").is_dir())}
    for place, manifest in chosen:
        result.update(manifest.get("env", {}))
        if manifest.get("vulkan"):
            result["VK_DRIVER_FILES"] = str(place / manifest["vulkan"])
    return result


def given(chosen, api, arch, wanted=None):
    """The renderers that may draw for this API: for each DLL, the first folder
    that has it. A program that wants Direct3D 12 must draw with that DLL. Empty when none does, and Wine's own is right."""
    result = set()
    for dll in ("d3d12.dll",) if (api, wanted) == ("DXGI", "Direct3D 12") else OPENS.get(api, ()):
        first = next((manifest["name"] for place, manifest in chosen if (place / "lib/wine" / FOLDERS[arch] / dll).exists()), None)
        if first:
            result.add(first)
    return result
