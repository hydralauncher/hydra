#!/usr/bin/env python3
"""Turns the per-game fixes of umu-protonfixes and Proton into data for Hydra
on macOS (crates/hydra-launch/src/mac_wine/fixes/imported.json).

  python3 -I tools/mac-fixes/convert.py --umu <umu-protonfixes> \\
      --proton <Proton> --out imported.json [--report report.json]

Both arguments are git checkouts. Their scripts are only read: this parses them
and never imports or runs one. A script becomes a fix only when every step in
it is a setting that fixes.rs knows; one step it can't convert leaves the whole
script out, because half a fix may do harm. Two kinds of steps are dropped
without that: those for Linux's own drivers, and the install of a Microsoft
component that our Wine replaces, which the fix names in "components". The
report lists all scripts by group, with the reason. Every fix starts as
"untested".
"""

from __future__ import annotations

import argparse
import ast
import collections
import io
import json
import os
import re
import subprocess
import sys
import tokenize

SCHEMA = 1
REASON_LENGTH = 400

# The groups, the one that decides first.
PROTECTION = "touches anti-cheat or copy protection"
FILES = "changes files"
NOT_CONVERTIBLE = "not convertible"
PATCH = "needs a runtime patch"
OTHER_COMPONENT = "needs another company's component"
MICROSOFT = "needs a Microsoft component"
MICROSOFT_IN_WINE = "Microsoft component that our Wine replaces"
LINUX = "Linux only"
WORKS = "works as it is"
GROUPS = (
    PROTECTION,
    FILES,
    NOT_CONVERTIBLE,
    PATCH,
    OTHER_COMPONENT,
    MICROSOFT,
    MICROSOFT_IN_WINE,
    LINUX,
    WORKS,
)

# Left out whatever else a script does.
PROTECTED = re.compile(
    r"(?<![a-z])eac(?![a-z])|easy.?anti.?cheat|battl.?eye|anti.?cheat"
    r"|xliveless|steam_api|insert cd",
    re.IGNORECASE,
)

# Calls and shell commands that write files, in the game's folder or beside
# its saves and settings.
FILE_CALLS = {
    "copy", "copy2", "copyfile", "copyfileobj", "copytree", "extract", "extractall",
    "makedirs", "mkdir", "move", "remove", "rename", "rmtree", "symlink",
    "symlink_to", "touch", "unlink", "urlretrieve", "write", "write_bytes", "write_text",
    "set_ini_options", "set_xml_options", "create_dosbox_conf", "set_dxvk_option",
}
FILE_COMMANDS = re.compile(r"^\s*(cp|mv|ln|sed|touch|rm)\b")

OVERRIDES = {
    "DISABLED": "",
    "NATIVE": "n",
    "BUILTIN": "b",
    "NATIVE_BUILTIN": "n,b",
    "BUILTIN_NATIVE": "b,n",
}

# Variables that the game, or our Wine, reads. fixes.rs has the same list.
ENVIRONMENT = {
    "FNA3D_FORCE_DRIVER",
    "LANG",
    "LC_ALL",
    "OPENSSL_ia32cap",
    "SDL_VIDEO_MINIMIZE_ON_FOCUS_LOSS",
    "SteamDeck",
    "WINE_DBGHELP_OLD_PDB",
    "WINE_FAST_SYNC",
    "force_vk_vendor",
}
# They need a change that Valve or GE made to Wine.
PATCH_ENVIRONMENT = re.compile(
    r"^(WINE_(DISABLE_SFN|NO_OPEN_FILE_SEARCH|BLOCK_HOSTS|HEAP_\w+|LARGE_ADDRESS_AWARE"
    r"|MONO_HIDETYPES|DISABLE_KERNEL_WRITEWATCH|DDRAW_MAXGAMETICKS|CURSOR_SCALE|CPU_TOPOLOGY)"
    r"|PROTON_(OLD_GL_STRING|NO_D3D10|LIMIT_RESOLUTIONS|LIMIT_ADDRESS_SPACE|SET_GAME_DRIVE"
    r"|ENABLE_INT3_HACK|SPOOF_STEAMINPUT_VIDPID|USE_D7VK))$"
)
# Linux's sound, windows and graphics drivers, or other makers' GPUs.
LINUX_ENVIRONMENT = re.compile(
    r"^(PULSE_|MESA_|__GL|radeonsi_|AMD_DEBUG|vk_x11_|WAYLANDDRV_|ENABLE_GAMESCOPE|taskset$"
    r"|SDL_JOYSTICK_HIDAPI$|WINE_DISABLE_VULKAN_OPWR$|WINE_HIDE_|UMU_|MEDIACONV_"
    r"|PROTON_(USE_XALIA|HIDE_\w+_GPU|DLL_COPY)$)"
)

# winetricks verbs. Our Wine has a DLL of its own for these.
IN_WINE = re.compile(
    r"^(d3dcompiler_\d+|d3dx9(_\d+)?|d3dx10(_\d+)?|d3dx11_\d+|d3dxof|directplay|directmusic"
    r"|dm(band|ime|loader|synth|style|usic|script|compos)|dsound|dswave|xact(_x64)?|xaudio29"
    r"|vcrun20\d\d|ucrtbase2019|msxml\d|oleaut32|ole32|gdiplus|usp10|crypt32|l3codecx|quartz"
    r"|wininet|urlmon|tahoma)$"
)
MICROSOFT_VERBS = re.compile(
    r"^(mfc\d+|vcrun6|mdx|dotnet\w+|xna\d+|webview2|ie\d|powershell|corefonts|pptfonts|allfonts"
    r"|arial|courier|lucida|trebuchet|verdana|segoe_script)$"
)
OTHER_VERBS = re.compile(
    r"^(physx|openal|eossdk|ubisoftconnect|cnc_ddraw|cncnet_ra2|dgvoodoo2|rsx3d|sourcehansans"
    r"|fakechinese|fakejapanese\w*)$"
)
WINDOWS_VERSIONS = {"winxp": "winxp64", "win7": "win7", "win81": "win81", "win10": "win10"}

# default_compat_config() in Proton's script.
COMPAT = {
    "nofsync": ("environment", ("WINE_FAST_SYNC", "0")),
    "noesync": ("environment", ("WINE_FAST_SYNC", "0")),
    "fnad3d11": ("environment", ("FNA3D_FORCE_DRIVER", "D3D11")),
    "heapdelayfree": (PATCH, "heap option"),
    "heapzeromemory": (PATCH, "heap option"),
    "heaptopdown": (PATCH, "heap option"),
    "nomfdxgiman": (PATCH, "video without a DXGI device manager"),
    "noforcelgadd": (LINUX, "our Wine doesn't force large addresses"),
}

SAFE_ARGUMENT = re.compile(r"^[A-Za-z0-9_+./=:,-]+$")
SAFE_DLL = re.compile(r"^[A-Za-z0-9_.-]+$")
REGISTRY_ROOTS = {
    "HKCU": "HKCU",
    "HKEY_CURRENT_USER": "HKCU",
    "HKLM": "HKLM",
    "HKEY_LOCAL_MACHINE": "HKLM",
}


class Dynamic(Exception):
    """A value that only running the script would give."""


class Steps:
    """What a script does: its settings, and what kept it from being one."""

    def __init__(self) -> None:
        self.settings: dict = {}
        self.components: list[str] = []
        self.problems: list[tuple[str, str]] = []

    def problem(self, group: str, detail: str) -> None:
        if (group, detail) not in self.problems:
            self.problems.append((group, detail))

    def environment(self, name: str, value: str) -> None:
        if name in ENVIRONMENT:
            self.settings.setdefault("environment", {})[name] = value
        elif PATCH_ENVIRONMENT.match(name):
            self.problem(PATCH, name)
        elif LINUX_ENVIRONMENT.match(name):
            self.problem(LINUX, name)
        else:
            self.problem(NOT_CONVERTIBLE, f"the variable {name}")

    def override(self, dll: str, order: str) -> None:
        if order not in OVERRIDES.values() or not SAFE_DLL.match(dll):
            self.problem(NOT_CONVERTIBLE, f"the DLL override {dll}={order}")
        else:
            self.settings.setdefault("dlls", {})[dll.lower()] = order

    def verb(self, name: str) -> None:
        if name in WINDOWS_VERSIONS:
            self.settings["windows"] = WINDOWS_VERSIONS[name]
        elif IN_WINE.match(name):
            self.components.append(name)
        elif MICROSOFT_VERBS.match(name):
            self.problem(MICROSOFT, name)
        elif OTHER_VERBS.match(name):
            self.problem(OTHER_COMPONENT, name)
        elif name == "sound=alsa":
            self.problem(LINUX, name)
        elif name == "hidewineexports=enable":
            self.problem(PATCH, "hiding Wine from the game")
        else:
            self.problem(NOT_CONVERTIBLE, f"winetricks {name}")

    def registry(self, key: str, name: str, kind: str, data: str) -> None:
        root, _, path = key.partition("\\")
        root = REGISTRY_ROOTS.get(root.upper())
        if root is None or not path.lower().startswith("software\\"):
            # winebus' settings choose between Linux's ways to read controllers
            group = LINUX if path.lower().endswith("services\\winebus") else NOT_CONVERTIBLE
            return self.problem(group, f"the registry key {key}")
        value: str | int = data
        if kind == "REG_DWORD":
            value = int(data, 0)
        elif kind != "REG_SZ":
            return self.problem(NOT_CONVERTIBLE, f"a registry value of type {kind}")
        entry = {"key": f"{root}\\{path}", "name": name, "data": value}
        self.settings.setdefault("registry", []).append(entry)

    def group(self) -> str:
        found = {group for group, _ in self.problems}
        for group in (PROTECTION, FILES, NOT_CONVERTIBLE, PATCH, OTHER_COMPONENT, MICROSOFT):
            if group in found:
                return group
        if self.settings:
            return WORKS
        if self.components:
            return MICROSOFT_IN_WINE
        return LINUX if LINUX in found else NOT_CONVERTIBLE


class Script:
    """One protonfixes script, as a syntax tree."""

    ENTRY_POINTS = ("early", "early_with_id", "main", "main_with_id")

    def __init__(self, text: str) -> None:
        self.text = text
        self.tree = ast.parse(text)
        self.steps = Steps()
        self.functions = {
            node.name: node for node in self.tree.body if isinstance(node, ast.FunctionDef)
        }
        self.constants: dict[str, object] = {}
        self.keys: list[str] = []
        self.running: list[str] = []

    def convert(self) -> Steps:
        if PROTECTED.search(self.text):
            self.steps.problem(PROTECTION, PROTECTED.search(self.text).group(0))
        for node in ast.walk(self.tree):
            if isinstance(node, ast.Call):
                self.look_for_files(node)
        for node in self.tree.body:
            if isinstance(node, ast.Assign):
                self.assign(node)
        for name in self.ENTRY_POINTS:
            if name in self.functions:
                self.run(name)
        # a key made on its own says nothing when a value goes into it
        values = [entry["key"].lower() for entry in self.steps.settings.get("registry", [])]
        for key in self.keys:
            root, _, path = key.partition("\\")
            full = f"{REGISTRY_ROOTS.get(root.upper(), root)}\\{path}".lower()
            if not any(value == full or value.startswith(full + "\\") for value in values):
                self.steps.problem(NOT_CONVERTIBLE, f"the empty registry key {key}")
        if not self.steps.problems and not self.steps.settings and not self.steps.components:
            self.steps.problem(NOT_CONVERTIBLE, "the script does nothing")
        return self.steps

    def look_for_files(self, node: ast.Call) -> None:
        name = called(node)
        last = name.rsplit(".", 1)[-1]
        if last in FILE_CALLS:
            # not "replace", which strings have too
            return self.steps.problem(FILES, last)
        if last == "open":
            mode = [a for a in node.args if isinstance(a, ast.Constant)]
            mode += [k.value for k in node.keywords if k.arg == "mode"]
            if any(
                isinstance(m, ast.Constant)
                and isinstance(m.value, str)
                and re.fullmatch(r"[rwaxbt+]{1,4}", m.value)
                and set(m.value) & set("wax+")
                for m in mode
            ):
                self.steps.problem(FILES, "open")
        elif name.startswith("subprocess."):
            words = [
                w.value
                for argument in node.args
                for w in ast.walk(argument)
                if isinstance(w, ast.Constant) and isinstance(w.value, str)
            ]
            if words and FILE_COMMANDS.match(words[0]):
                self.steps.problem(FILES, words[0].split()[0])

    def value(self, node: ast.expr) -> object:
        if isinstance(node, ast.Constant):
            return node.value
        if isinstance(node, ast.Name) and node.id in self.constants:
            return self.constants[node.id]
        if isinstance(node, ast.BinOp) and isinstance(node.op, ast.Add):
            left, right = self.value(node.left), self.value(node.right)
            if isinstance(left, str) and isinstance(right, str):
                return left + right
        if isinstance(node, ast.Attribute) and node.attr in OVERRIDES:
            return OVERRIDES[node.attr]
        raise Dynamic(ast.unparse(node)[:60])

    def assign(self, node: ast.Assign) -> None:
        target = node.targets[0]
        if isinstance(target, ast.Name):
            try:
                self.constants[target.id] = self.value(node.value)
            except Dynamic:
                self.constants.pop(target.id, None)

    def run(self, name: str) -> None:
        if name in self.running:
            return
        self.running.append(name)
        for statement in self.functions[name].body:
            self.statement(statement)
        self.running.pop()

    def statement(self, node: ast.stmt) -> None:
        if isinstance(node, ast.Expr) and isinstance(node.value, ast.Constant):
            return
        if isinstance(node, (ast.Pass, ast.Import, ast.ImportFrom)):
            return
        if isinstance(node, ast.Return) and node.value is None:
            return
        if isinstance(node, ast.Expr) and isinstance(node.value, ast.Call):
            try:
                self.call(node.value)
            except (Dynamic, IndexError, ValueError) as error:
                self.steps.problem(NOT_CONVERTIBLE, f"a computed value: {error}")
            return
        if isinstance(node, ast.Assign):
            target = node.targets[0]
            if isinstance(target, ast.Subscript) and ast.unparse(target.value) == "os.environ":
                try:
                    pair = self.value(target.slice), self.value(node.value)
                    self.steps.environment(str(pair[0]), str(pair[1]))
                except Dynamic as error:
                    self.steps.problem(NOT_CONVERTIBLE, f"a computed value: {error}")
            else:
                # a use of a value that isn't known is the problem, not this
                self.assign(node)
            return
        what = type(node).__name__.lower()
        self.steps.problem(NOT_CONVERTIBLE, f"it decides while it runs ({what})")

    def call(self, node: ast.Call) -> None:
        name = called(node)
        if name == "log" or name.startswith(("log.", "logging.")):
            return
        if name in self.functions:
            return self.run(name)
        if name.rsplit(".", 1)[-1] in FILE_CALLS or name.startswith("subprocess."):
            if not any(group == FILES for group, _ in self.steps.problems):
                self.steps.problem(NOT_CONVERTIBLE, "it runs a program")
            return
        name = name.removeprefix("util.")
        arguments = [self.value(argument) for argument in node.args]
        named = {k.arg: self.value(k.value) for k in node.keywords if k.arg}
        steps = self.steps
        if name == "protontricks":
            steps.verb(str(arguments[0]))
        elif name == "winedll_override":
            steps.override(str(arguments[0]), str(arguments[1]))
        elif name == "set_environment":
            steps.environment(str(arguments[0]), str(arguments[1]))
        elif name == "append_argument":
            words = str(arguments[0]).split()
            if all(SAFE_ARGUMENT.match(word) for word in words):
                steps.settings.setdefault("arguments", []).extend(words)
            else:
                steps.problem(NOT_CONVERTIBLE, f"the argument {arguments[0]}")
        elif name == "regedit_add":
            if len(arguments) >= 4:
                steps.registry(*(str(argument) for argument in arguments[:4]))
            else:
                self.keys.append(str(arguments[0]))
        elif name in ("disable_esync", "disable_fsync", "disable_ntsync"):
            # our own fast path between Wine's processes has another switch
            steps.environment("WINE_FAST_SYNC", "0")
        elif name in ("set_cpu_topology_limit", "set_cpu_topology", "set_cpu_topology_nosmt"):
            limit = f" ({arguments[0]})" if arguments else ""
            steps.problem(PATCH, f"a limit of CPU cores{limit}")
        elif name == "disable_nvapi":
            steps.problem(LINUX, "NVIDIA's libraries")
        elif name in ("create_dos_device", "set_game_drive"):
            steps.problem(PATCH, "another drive letter")
        elif name == "replace_command":
            steps.problem(NOT_CONVERTIBLE, "it starts another program of the game")
        elif name == "import_saves_folder":
            steps.problem(NOT_CONVERTIBLE, "it copies another game's saves")
        else:
            steps.problem(NOT_CONVERTIBLE, f"{name}{named or ''}")

    def title(self) -> str:
        first = (ast.get_docstring(self.tree) or "").strip().split("\n")[0]
        first = re.sub(r"^(Game fix(es)?|Fix(es)?)( for)?:?\s+", "", first, flags=re.IGNORECASE)
        return first.rstrip(". ")

    def reason(self) -> str:
        """The author's own words: docstrings and comments of what runs."""
        found: list[tuple[int, str]] = []
        lines: set[int] = set()
        for name in self.ENTRY_POINTS:
            function = self.functions.get(name)
            if function is None:
                continue
            lines.update(range(function.lineno, (function.end_lineno or function.lineno) + 1))
            for node in function.body:
                if isinstance(node, ast.Expr) and isinstance(node.value, ast.Constant):
                    found.append((node.lineno, str(node.value.value)))
        for line, comment in comments(self.text).items():
            if line in lines:
                found.append((line, comment))
        # the module's text after its title often tells more
        module = (ast.get_docstring(self.tree) or "").split("\n", 1)
        if len(module) > 1:
            found.insert(0, (0, module[1]))
        return shorten(" ".join(text for _, text in sorted(found)))


def called(node: ast.Call) -> str:
    try:
        return ast.unparse(node.func)
    except ValueError:
        return ""


def comments(text: str) -> dict[int, str]:
    tokens = tokenize.generate_tokens(io.StringIO(text).readline)
    return {
        token.start[0]: token.string.lstrip("# ").strip()
        for token in tokens
        if token.type == tokenize.COMMENT
    }


def shorten(text: str) -> str:
    text = " ".join(text.split())
    if len(text) <= REASON_LENGTH:
        return text
    return text[:REASON_LENGTH].rsplit(" ", 1)[0] + " …"


def commit(folder: str) -> str:
    command = ["git", "-C", folder, "rev-parse", "HEAD"]
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout.strip()


def convert_umu(folder: str) -> list[dict]:
    entries = []
    for store_folder in sorted(os.listdir(folder)):
        if not store_folder.startswith("gamefixes-"):
            continue
        store = store_folder.removeprefix("gamefixes-")
        for file in sorted(os.listdir(os.path.join(folder, store_folder))):
            if not file.endswith(".py") or file in ("__init__.py", "default.py"):
                continue
            path = os.path.join(folder, store_folder, file)
            real = os.path.realpath(path)
            if os.path.commonpath([real, os.path.realpath(folder)]) != os.path.realpath(folder):
                sys.exit(f"{path} leaves the checkout")
            with open(real, encoding="utf-8") as source:
                script = Script(source.read())
            steps = script.convert()
            game = file.removesuffix(".py")
            entries.append(
                {
                    "id": f"umu-{game}" if store == "steam" else f"{store}-{game}",
                    "game": f"{store}:{game.removeprefix('umu-')}",
                    "title": script.title() or game,
                    "source": "umu-protonfixes",
                    "file": os.path.relpath(real, os.path.realpath(folder)),
                    "alias": os.path.islink(path),
                    "reason": script.reason(),
                    "steps": steps,
                }
            )
    return entries


def games_of(test: ast.expr) -> list[ast.Constant]:
    """The games in `appid in ["1", "2"]` and `appid == "1"`."""
    if not isinstance(test, ast.Compare) or len(test.ops) != 1:
        return []
    left = ast.unparse(test.left)
    if "appid" not in left and "SteamGameId" not in left:
        return []
    right = test.comparators[0]
    if isinstance(test.ops[0], ast.In) and isinstance(right, (ast.List, ast.Tuple)):
        found = right.elts
    elif isinstance(test.ops[0], ast.Eq):
        found = [right]
    else:
        return []
    return [n for n in found if isinstance(n, ast.Constant) and str(n.value).isdigit()]


def convert_proton(folder: str) -> list[dict]:
    with open(os.path.join(folder, "proton"), encoding="utf-8") as source:
        text = source.read()
    tree, notes = ast.parse(text), comments(text)
    games: dict[str, dict] = {}

    def game(node: ast.Constant) -> dict:
        entry = games.setdefault(
            str(node.value),
            {
                "id": f"proton-{node.value}",
                "game": f"steam:{node.value}",
                "title": "",
                "source": "proton",
                "file": "proton",
                "alias": False,
                "reason": "",
                "steps": Steps(),
            },
        )
        note = re.sub(r"\s*(- CW bug.*|\(\d+\))$", "", notes.get(node.lineno, ""))
        entry["title"] = entry["title"] or note
        return entry

    def note(entry: dict, what: str) -> None:
        words = f"Proton's own list for this game: {what}."
        entry["reason"] = shorten(f"{entry['reason']} {words}".strip())

    for node in ast.walk(tree):
        if isinstance(node, ast.If):
            for constant in games_of(node.test):
                entry = game(constant)
                for statement in node.body:
                    proton_step(statement, entry, note)
        elif isinstance(node, ast.Assign) and ast.unparse(node.targets[0]) == "default_cpu_limit":
            for key, limit in zip(node.value.keys, node.value.values):
                entry = game(key)
                entry["steps"].problem(PATCH, f"a limit of CPU cores ({limit.value})")
                note(entry, f"at most {limit.value} CPU cores")
    return [games[key] for key in sorted(games, key=int)]


def proton_step(node: ast.stmt, entry: dict, note) -> None:
    steps: Steps = entry["steps"]
    text = ast.unparse(node)
    added = re.findall(r"ret\.add\('(\w+)'\)", text)
    if added:
        for name in added:
            kind, detail = COMPAT.get(name, (LINUX, name))
            if kind == "environment":
                steps.environment(*detail)
            else:
                steps.problem(kind, detail)
            note(entry, name)
        return
    match = re.fullmatch(r"self\.(env|dlloverrides)\['([^']+)'\] = '([^']*)'", text)
    if match:
        where, name, value = match.groups()
        if where == "env":
            steps.environment(name, value)
        else:
            steps.override(name, "" if value == "d" else value)
        note(entry, f"{name}={value}")
        return
    steps.problem(NOT_CONVERTIBLE, text.split("\n")[0][:60])


def fix_of(entry: dict) -> dict:
    fix = {
        "id": entry["id"],
        "games": [entry["game"]],
        "title": entry["title"],
        "source": entry["source"],
        "file": entry["file"],
        "reason": entry["reason"],
        "state": "untested",
        "settings": entry["steps"].settings,
    }
    if entry["steps"].components:
        fix["components"] = sorted(set(entry["steps"].components))
    return fix


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--umu", required=True)
    parser.add_argument("--proton", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--report")
    options = parser.parse_args()

    entries = convert_umu(options.umu) + convert_proton(options.proton)
    fixes, known = [], collections.defaultdict(list)
    for entry in entries:
        # Hydra's games carry Steam's ids; the other shops are only counted
        if entry["steps"].group() != WORKS or not entry["game"].startswith("steam:"):
            continue
        settings = entry["steps"].settings
        if settings in known[entry["game"]]:
            continue  # both sources say the same
        known[entry["game"]].append(settings)
        fixes.append(fix_of(entry))

    sources = {
        "umu-protonfixes": {
            "name": "umu-protonfixes",
            "url": "https://github.com/Open-Wine-Components/umu-protonfixes",
            "commit": commit(options.umu),
            "license": "BSD-2-Clause",
            "credit": "Copyright (c) 2018, Chris Simons, and the umu-protonfixes contributors",
        },
        "proton": {
            "name": "Proton",
            "url": "https://github.com/ValveSoftware/Proton",
            "commit": commit(options.proton),
            "license": "BSD-3-Clause",
            "credit": "Copyright (c) 2018-2022, Valve Corporation",
        },
    }
    with open(options.out, "w", encoding="utf-8") as out:
        json.dump(
            {"schema": SCHEMA, "sources": sources, "fixes": fixes},
            out,
            indent=1,
            ensure_ascii=False,
        )
        out.write("\n")

    counts: dict[str, collections.Counter] = {}
    for entry in entries:
        shop = entry["game"].split(":")[0]
        key = "Proton's lists" if entry["source"] == "proton" else shop
        counts.setdefault(key, collections.Counter())[entry["steps"].group()] += 1
    for key, counter in counts.items():
        print(f"{key}: {sum(counter.values())}")
        for group in GROUPS:
            if counter[group]:
                print(f"  {counter[group]:4} {group}")
    print(f"{len(fixes)} fixes written")

    if options.report:
        report = [
            {
                "game": entry["game"],
                "title": entry["title"],
                "source": entry["source"],
                "group": entry["steps"].group(),
                "why": [f"{group}: {detail}" for group, detail in entry["steps"].problems],
                "components": entry["steps"].components,
                "settings": entry["steps"].settings,
                "alias": entry["alias"],
            }
            for entry in entries
        ]
        with open(options.report, "w", encoding="utf-8") as out:
            json.dump(report, out, indent=1, ensure_ascii=False)


if __name__ == "__main__":
    main()
