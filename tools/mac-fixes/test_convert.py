#!/usr/bin/env python3
"""Tests of convert.py: python3 -B tools/mac-fixes/test_convert.py"""

import ast
import unittest

import convert


def steps(body: str, module: str = '"""Game fix for A Game"""') -> convert.Steps:
    lines = "\n".join(f"    {line}" for line in body.split("\n"))
    return convert.Script(f"{module}\ndef main() -> None:\n{lines}\n").convert()


class Convert(unittest.TestCase):
    def test_settings_become_data(self):
        found = steps(
            "util.append_argument('-a -b')\n"
            "util.winedll_override('DInput8', util.OverrideOrder.NATIVE_BUILTIN)\n"
            "util.set_environment('SteamDeck', '0')\n"
            "util.protontricks('winxp')\n"
            "util.regedit_add('HKCU\\\\Software\\\\A')\n"
            "util.regedit_add('HKCU\\\\Software\\\\A', 'x', 'REG_DWORD', '0x10')"
        )
        self.assertEqual(found.group(), convert.WORKS, found.problems)
        self.assertEqual(
            found.settings,
            {
                "arguments": ["-a", "-b"],
                "dlls": {"dinput8": "n,b"},
                "environment": {"SteamDeck": "0"},
                "windows": "winxp64",
                "registry": [{"key": "HKCU\\Software\\A", "name": "x", "data": 16}],
            },
        )

    def test_groups(self):
        for body, group in {
            "util.protontricks('d3dcompiler_47')": convert.MICROSOFT_IN_WINE,
            "util.protontricks('mfc42')": convert.MICROSOFT,
            "util.protontricks('physx')": convert.OTHER_COMPONENT,
            "util.set_cpu_topology_limit(2)": convert.PATCH,
            "util.set_environment('PULSE_LATENCY_MSEC', '60')": convert.LINUX,
            "util.replace_command('a.exe', 'b.exe')": convert.NOT_CONVERTIBLE,
            "util.something_new()": convert.NOT_CONVERTIBLE,
            "util.set_environment('PATH', '/tmp')": convert.NOT_CONVERTIBLE,
            "util.append_argument(name)": convert.NOT_CONVERTIBLE,
            "pass": convert.NOT_CONVERTIBLE,
            "util.set_ini_options('a', 'b.ini')": convert.FILES,
            "open('a.cfg', 'w')": convert.FILES,
            "subprocess.call(['mv', 'a', 'b'])": convert.FILES,
            "util.protontricks('xliveless')": convert.PROTECTION,
            "util.append_argument('-eac-nop-loaded')": convert.PROTECTION,
        }.items():
            with self.subTest(body):
                self.assertEqual(steps(body).group(), group)

    def test_one_unknown_step_leaves_the_script_out(self):
        found = steps("util.append_argument('-a')\nif x:\n    util.append_argument('-b')")
        self.assertEqual(found.group(), convert.NOT_CONVERTIBLE)

    def test_nothing_runs(self):
        found = steps("raise SystemExit", '"""T"""\nraise SystemExit("it ran")')
        self.assertEqual(found.group(), convert.NOT_CONVERTIBLE)

    def test_title_and_reason(self):
        script = convert.Script(
            '"""Game fix for A Game"""\ndef main():\n    """Black screen"""\n'
            "    # without it\n    util.append_argument('-a')\n"
        )
        self.assertEqual(script.title(), "A Game")
        self.assertEqual(script.reason(), "Black screen without it")

    def test_games_of_proton(self):
        found = lambda text: [n.value for n in convert.games_of(ast.parse(text).body[0].test)]
        self.assertEqual(found("if appid in ['1', '2']: pass"), ["1", "2"])
        self.assertEqual(found("if os.environ.get('SteamGameId', 0) == '3': pass"), ["3"])
        self.assertEqual(found("if vendor in ['4']: pass"), [])


if __name__ == "__main__":
    unittest.main()
