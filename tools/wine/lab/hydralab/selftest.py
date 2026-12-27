"""Proves the lab on things whose answer is known: programs that crash, hang and
lie; reordering on bare ARM; clocks that drift; and noise with nothing in it."""

import json
import os
import random
import shutil
import subprocess
import tempfile
import threading
import time
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from . import HERE, WORKSPACE, LabError, build, caches, frames, games, idle, memory, night, output_folder, played, programs, renderers, report, runners, session, starts, stats
from .agent import Agent
from .lock import lock_file, only_one
from .judge import clock_faults, judge


class Expected(unittest.TestCase):
    """The constants the programs check against, from builds that never saw Windows."""

    def test_native_builds_agree(self):
        wanted = (HERE / "tests/src/expected.h").read_text()
        for arch, flags in (("arm64", ["-O0"]), ("arm64", ["-O2"]), ("x86_64", ["-O2"])):
            made = subprocess.run([str(build.build_native("expected", arch, flags))], capture_output=True, text=True, check=True).stdout
            self.assertEqual(made, wanted, f"{arch} {flags}")

    def test_the_ordering_test_can_fail(self):
        """Bare ARM must show reordering, and x86 under Rosetta must not."""
        def weak(arch):
            seen = {}
            for _ in range(5):
                for line in subprocess.run([str(build.build_native("litmus", arch, ["-O2"])), "2000"], capture_output=True, text=True, check=True).stdout.splitlines():
                    name, count, _ = line.split()
                    seen[name] = seen.get(name, 0) + int(count)
            return seen
        bare, translated = weak("arm64"), weak("x86_64")
        self.assertGreater(bare["mp"], 0, "message passing never reordered on ARM: the test is too blunt")
        self.assertGreater(bare["stream_mp"], 0, "the stream never reordered on ARM: the test is too blunt")
        self.assertGreater(translated["sb"], 0, "the two threads never raced")
        for name in ("mp", "stream_mp", "sb_fenced", "lb", "2+2w", "corr"):
            self.assertEqual(translated[name], 0, name)


class Sides(unittest.TestCase):
    """`lab night --sides`: two settings of our own runtime, and no CrossOver."""

    def test_only_crossover_has_its_renderers_tried(self):
        for kind, expected in (("crossover", 1), ("wine", 0)):
            tried = []
            fake = SimpleNamespace(theirs=SimpleNamespace(id="a", entry={"kind": kind}), ours=SimpleNamespace(id="b"), third=None, failed={}, choice={}, try_theirs=tried.append,
                                   step=lambda *_: ({"passed": True}, None), keep=lambda *_: None)
            night.Night.one(fake, 0, 0, SimpleNamespace(key="game/i386", api="Direct3D 9"))
            self.assertEqual(len(tried), expected)

    def test_a_plan_without_tries_is_shorter(self):
        game = SimpleNamespace(api="Direct3D 9", measure=[15, 30], clock=None)
        self.assertEqual(night.plan([game], 3, False), 45 * 14)
        self.assertEqual(night.plan([game], 3), 45 * 18)


class GameTime(unittest.TestCase):
    CLOCK = {"after": "race", "step_ms": 50, "from_s": 1, "to_s": 2, "began_ms": 3000, "first_ms": 1000}

    def frames(self, each, seconds):
        # Two frames while loading, and one long one after the line that says the race is there.
        return [100.0, 101.0] + [104.0 + each * n for n in range(int(seconds / each))]

    def test_a_slow_and_a_fast_side_show_the_same_part(self):
        fast, wrong = frames.in_game_time(self.frames(0.01, 5), self.CLOCK, 100.0)
        self.assertIsNone(wrong)
        self.assertAlmostEqual(fast[0], 104 + 0.95, delta=0.02)
        self.assertAlmostEqual(fast[-1], 104 + 1.95, delta=0.02)
        slow, wrong = frames.in_game_time(self.frames(0.2, 20), self.CLOCK, 100.0)
        self.assertIsNone(wrong)
        self.assertAlmostEqual(slow[0], 104 + 0.95 * 4, delta=0.21)
        self.assertAlmostEqual(slow[-1], 104 + 1.95 * 4, delta=0.21)

    def test_too_short_or_without_the_line_is_no_result(self):
        self.assertIn("only reached", frames.in_game_time(self.frames(0.2, 5), self.CLOCK, 100.0)[1])
        self.assertIn("never said", frames.in_game_time(self.frames(0.01, 5), {**self.CLOCK, "began_ms": None}, 100.0)[1])


class Third(unittest.TestCase):
    def test_every_side_comes_as_often_and_as_early(self):
        self.assertEqual(night.steps(0, 1, "ABC"), [(side, False) for side in "ABCCBA"])
        self.assertEqual(night.steps(1, 0, "ABC"), [(side, True) for side in "CBA"] + [(side, False) for side in "CBAABC"])


class Harmless(unittest.TestCase):
    def test_only_the_named_file_is_let_through(self):
        with tempfile.TemporaryDirectory() as folder:
            for name in ("moons", "other"):
                Path(folder, name).mkdir()
                Path(folder, name, "Hyperion.dll").touch()
            self.assertEqual(games.anti_cheats(folder, {"moons/Hyperion.dll": "a moon"}), {"Hyperion": "other/Hyperion.dll"})
            shutil.rmtree(Path(folder, "other"))
            self.assertEqual(games.anti_cheats(folder, {"moons/Hyperion.dll": "a moon"}), {})
            self.assertEqual(games.anti_cheats(folder), {"Hyperion": "moons/Hyperion.dll"})


class SameWork(unittest.TestCase):
    """Two sides may both pass and still have been given different work."""

    def result(self, *said):
        return {"runs": [{"program": "game", "arch": "x86_64", "runner": runner, "passed": True, "said": words} for runner, words in said]}

    def test_sides_that_agree_say_nothing(self):
        self.assertEqual(report.unequal(self.result(("a", ["GL 2.1", "5 karts"]), ("b", ["5 karts", "GL 2.1"]))), [])

    def test_a_different_api_version_is_told(self):
        told = report.unequal(self.result(("a", ["GL 2.1", "5 karts"]), ("b", ["GL 4.1", "5 karts"])))
        self.assertEqual(told, ['game/x86_64: a "GL 2.1"; b "GL 4.1"'])

    def test_a_side_whose_log_says_nothing_is_told(self):
        self.assertEqual(len(report.unequal(self.result(("a", []), ("b", ["GL 4.1"])))), 1)

    def test_what_only_one_side_says_is_told(self):
        self.assertIn("simple", report.unequal(self.result(("a", ["5 karts", "simple"]), ("b", ["5 karts"])))[0])


class Judging(unittest.TestCase):
    def program(self, **entry):
        return programs.Program({"id": "x", "checks": 1, **entry}, "x86_64", "/x.exe", "test")

    def lines(self, *extra, nonce="n", checks=1, failed=0):
        return [[1, '@lab begin {"program":"x","arch":"x86_64","nonce":"%s","scale":"quick"}' % nonce],
                [2, '@lab check {"name":"a","ok":true,"got":"1","want":"1"}'], *extra,
                [9, '@lab end {"checks":%d,"failed":%d,"nonce":"%s"}' % (checks, failed, nonce)]]

    def verdict(self, lines, program=None, **raw):
        return judge(program or self.program(), {"launched": True, "target_seen": True, "exit_code": 0, "lines": lines, **raw}, "n", "quick")["passed"]

    def test_only_a_complete_run_passes(self):
        good = self.lines()
        self.assertTrue(self.verdict(good))
        self.assertFalse(self.verdict(good, exit_code=1))
        self.assertFalse(self.verdict(good, timed_out=True))
        self.assertFalse(self.verdict(good, crash="Unhandled page fault"))
        self.assertFalse(self.verdict(good, left_running=["x"]))
        self.assertFalse(self.verdict(good, launched=False))
        self.assertFalse(self.verdict([]))
        self.assertFalse(self.verdict(good[:-1]))
        self.assertFalse(self.verdict(good + good))
        self.assertFalse(self.verdict(self.lines(nonce="old")))
        self.assertFalse(self.verdict(self.lines(checks=2)))
        self.assertFalse(self.verdict(good + [[10, "@lab check {broken"]]))
        self.assertFalse(self.verdict(self.lines([3, '@lab check {"name":"b","ok":true,"got":"1","want":"1"}'], checks=2)))
        self.assertFalse(self.verdict(good, self.program(window=True)))
        self.assertTrue(self.verdict(good, self.program(window=True), first_window_ms=5))

    def test_clocks(self):
        def phase(host_ms, guest_ms):
            return [(0, "phase", {"name": "p", "at": "begin", "qpc_us": 0}), (host_ms, "phase", {"name": "p", "at": "end", "qpc_us": guest_ms * 1000})]
        self.assertFalse(clock_faults(phase(1000, 1000)))
        self.assertFalse(clock_faults(phase(1000, 985)))
        self.assertTrue(clock_faults(phase(1000, 900)))
        self.assertTrue(clock_faults(phase(400, 800)))


class Statistics(unittest.TestCase):
    def noisy(self, source, centre, count, spread=0.05):
        """Benchmark-like noise: a little jitter, and now and then a slow run."""
        return [centre * (1 + abs(source.gauss(0, spread))) * (1.4 if source.random() < 0.05 else 1) for _ in range(count)]

    def test_known_values(self):
        self.assertAlmostEqual(stats.t_quantile(0.95, 10), 2.2281, 3)
        self.assertAlmostEqual(stats.t_quantile(0.99, 4), 4.6041, 3)
        self.assertAlmostEqual(stats.t_quantile(0.95, 7.5), 2.3337, 2)
        self.assertAlmostEqual(stats.mann_whitney([1, 2, 3, 4, 5], [6, 7, 8, 9, 10]), 2 / 252, 9)
        self.assertAlmostEqual(stats.mann_whitney([1, 4], [2, 3]), 1.0, 9)

    def test_noise_is_not_a_win(self):
        source, wrong, total = random.Random(1), 0, 0
        for _ in range(60):
            pairs = [(str(k), "lower", self.noisy(source, 10, 15), self.noisy(source, 10, 15)) for k in range(60)]
            wrong += sum(verdict["verdict"] in ("faster", "slower") for verdict in stats.compare(pairs))
            total += 60
        self.assertLess(wrong / total, 0.002, f"{wrong} of {total}")

    def test_a_real_difference_is_found(self):
        source, found = random.Random(2), 0
        for _ in range(100):
            pairs = [(str(k), "lower", self.noisy(source, 11.5 if k < 20 else 10, 15), self.noisy(source, 10, 15)) for k in range(60)]
            found += sum(verdict["verdict"] == "slower" for verdict in stats.compare(pairs)[:20])
        self.assertGreater(found / 2000, 0.6)

    def test_few_runs_decide_nothing(self):
        self.assertEqual(stats.compare([("x", "lower", [1, 1, 1], [9, 9, 9])])[0]["verdict"], "too few")

    def test_direction(self):
        source = random.Random(3)
        fast, slow = [self.noisy(source, centre, 15, 0.01) for centre in (5, 10)]
        self.assertEqual(stats.compare([("time", "lower", fast, slow)])[0]["verdict"], "faster")
        self.assertEqual(stats.compare([("rate", "higher", fast, slow)])[0]["verdict"], "slower")
        self.assertLess(stats.compare([("rate", "higher", slow, fast)])[0]["ratio"], 1)

    def test_unclear_is_not_parity(self):
        outcomes = {("a", "x86_64"): {"base": (15, 15, []), "ours": (15, 15, [])}}
        against = lambda word, provisional=False: report.judge_parity("base", "ours", outcomes, [{"name": "n", "verdict": word}], provisional, {})
        self.assertFalse(against("same"))
        self.assertFalse(against("faster"))
        for word in ("slower", "unclear", "too few"):
            self.assertTrue(against(word))
        self.assertTrue(against("same", provisional=True))


class Frames(unittest.TestCase):
    def capture(self, moments, api=1, count=None):
        """A capture file of presents at these ms."""
        folder = Path(tempfile.mkdtemp())
        self.addCleanup(lambda: [entry.unlink() for entry in folder.iterdir()] and folder.rmdir())
        path = folder / "x.tap"
        path.write_bytes(frames.HEADER.pack(frames.MAGIC, len(moments) if count is None else count, 1_000_000)
                         + b"".join(frames.FRAME.pack(round(moment * 1000), api, 7) for moment in moments))
        return path

    def schedule(self, times):
        moments = [5.0]
        for time in times:
            moments.append(moments[-1] + time)
        return moments

    def test_arithmetic(self):
        times = [10.0] * 200
        times[50] = times[150] = 60.0
        seen = frames.collect(self.capture(self.schedule(times)), None)
        self.assertAlmostEqual(seen["average_ms"], 10.5)
        self.assertAlmostEqual(seen["low_1_percent_fps"], 1000 / 60)
        self.assertEqual((seen["stutters"], seen["frames"], seen["api"]), (2, 201, "DXGI"))
        self.assertEqual(frames.stutters([10.0] * 50 + [20.0] * 50), [], "a steady change of pace is no stutter")
        self.assertEqual(frames.stutters([1.0] * 50 + [4.0] + [1.0] * 50), [], "nobody sees 3 ms")

    def test_a_wrong_capture_is_caught(self):
        times = [10.0] * 60
        times[30] = 60.0
        moments = self.schedule(times)
        truth = [moment * 1000 for moment in moments]
        self.assertNotIn("problem", frames.collect(self.capture(moments), truth))
        late = [moment + (1 if index % 2 else 0) for index, moment in enumerate(moments)]
        for name, path in (("missed frame", self.capture(moments[:20] + moments[21:])), ("late clock", self.capture(late)), ("empty", self.capture([])),
                           ("no file", Path("/no/such.tap"))):
            self.assertIn("problem", frames.collect(path, truth), name)
        self.assertEqual(frames.collect(self.capture(moments, count=len(moments) + 5), truth)["lost"], 5)

    def test_renderer_names(self):
        root = "/x/lib/wine/x86_64-windows/"
        self.assertEqual(frames.renderer("DXGI", ["/x/apple_gptk/wine/d3d11.dll", root + "d3d9.dll", root + "wined3d.dll"]), "D3DMetal")
        self.assertEqual(frames.renderer("Direct3D 9", ["/x/apple_gptk/wine/d3d11.dll", root + "d3d9.dll", "/x/libMoltenVK.dylib"]), "wined3d on MoltenVK")
        self.assertEqual(frames.renderer("OpenGL", ["/x/apple_gptk/wine/d3d11.dll", root + "opengl32.dll"]), "OpenGL")
        self.assertEqual(frames.renderer("DXGI", ["/x/dxvk/d3d11.dll", "/x/libMoltenVK.dylib"]), "DXVK on MoltenVK")
        self.assertIsNone(frames.renderer("DXGI", []))


class Manifests(unittest.TestCase):
    def test_others_programs(self):
        own = build.build_programs()["cpu_int.c", "x86_64"]
        with tempfile.TemporaryDirectory() as folder:
            manifest = Path(folder) / "m.json"
            def load(**entry):
                manifest.write_text(json.dumps({"programs": [{"id": "other", "protocol": "exit-code", "exe": {"x86_64": "a.exe"}, **entry}]}))
                return programs.load([manifest], ["other"])
            with self.assertRaises(LabError):
                load()  # the file isn't there
            (Path(folder) / "a.exe").write_bytes(own.read_bytes())
            self.assertEqual([program.key for program in load()], ["other/x86_64"])
            for wrong in ({"chekcs": 1}, {"id": "a b"}, {"protocol": "lab"}, {"id": "cpu_int"}):
                with self.assertRaises(LabError, msg=str(wrong)):
                    load(**wrong)


class OneAtATime(unittest.TestCase):
    def test_a_second_lab_waits_its_turn(self):
        with tempfile.TemporaryDirectory() as folder:
            path, said = Path(folder) / "lock", []
            first = only_one(path=path).__enter__()
            with self.assertRaisesRegex(LabError, "another lab run is measuring .process"):
                only_one(path=path).__enter__()
            threading.Timer(1.5, first.__exit__, (None, None, None)).start()
            with only_one(wait=True, say=said.append, path=path):
                self.assertEqual(len(said), 1)
            path.unlink()  # swept away while nobody holds it
            with only_one(path=path), self.assertRaises(LabError):
                only_one(path=path).__enter__()

    def test_the_lock_is_the_users_and_not_the_folders(self):
        self.assertEqual(lock_file(), lock_file())
        self.assertNotIn(str(output_folder()), str(lock_file()))


class Games(unittest.TestCase):
    def entry(self, folder, **more):
        return {"id": "g", "protocol": "exit-code", "exe": {"x86_64": "g.exe"}, "measure_s": [1, 2],
                "game": {"folder": str(folder), "anti_cheat": {"value": "none", "source": "a test"}}, **more}

    def test_a_game_starts_with_the_labs_settings_every_time(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            (folder / "own.config").write_text("backend=opengl")
            program = SimpleNamespace(entry={"files": {"bin/config": "own.config"}}, origin=folder / "m.json")
            games.settle_files(program, folder / "copy")
            (folder / "copy/bin/config").write_text("backend=vulkan")
            games.settle_files(program, folder / "copy")
            self.assertEqual((folder / "copy/bin/config").read_text(), "backend=opengl")

    def test_a_game_behind_a_link(self):
        """A game on another disk: the copy must be one, and the search for anti-cheats must look inside."""
        with tempfile.TemporaryDirectory() as folder:
            real, link, place = Path(folder, "disk/game"), Path(folder, "game"), Path(folder, "copy")
            (real / "sub").mkdir(parents=True)
            (real / "sub/settings.cfg").write_text("the player's")
            (real / "sub/BEService.exe").touch()
            link.symlink_to(real)
            games.duplicate(link, place)
            self.assertFalse(place.is_symlink())
            (place / "sub/settings.cfg").write_text("the lab's")
            self.assertEqual((real / "sub/settings.cfg").read_text(), "the player's")
            self.assertEqual(list(games.anti_cheats(link)), ["BattlEye"])

    def test_no_game_with_an_anti_cheat(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            (folder / "g.exe").write_bytes(b"")
            (folder / "battle_music.ogg").write_bytes(b"")
            manifest = folder / "m.json"
            def load(entry):
                manifest.write_text(json.dumps({"programs": [entry]}))
                return programs.load([manifest], ["g"])
            self.assertEqual(len(load(self.entry(folder))), 1)
            unknown = self.entry(folder)
            unknown["game"]["anti_cheat"] = {"value": "unverified"}
            with self.assertRaisesRegex(LabError, "anti_cheat"):
                load(unknown)
            for name in ("EasyAntiCheat", "BEService_x64.exe", "start_protected_game.exe", "GameGuard.des", "pbcl.dll", "EAAntiCheat.Installer.exe"):
                (folder / "sub" / name).mkdir(parents=True)
                with self.assertRaisesRegex(LabError, "anti-cheat", msg=name):
                    load(self.entry(folder))
                (folder / "sub" / name).rmdir()

    def test_a_window_for_each_architecture(self):
        entry = self.entry("/x", measure_s={"x86_64": [1, 2], "i386": [3, 4]})
        entry["exe"]["i386"] = "g32.exe"
        games.check(entry, "test")
        self.assertEqual([programs.Program(entry, arch, "/x/g.exe", "test").measure for arch in build.ARCHES], [entry["measure_s"][arch] for arch in build.ARCHES])
        for wrong in ({"x86_64": [1, 2]}, [2, 1], [1]):
            with self.assertRaisesRegex(LabError, "measure_s"):
                games.check({**entry, "measure_s": wrong}, "test")

    def test_how_a_game_ended(self):
        program = programs.Program(self.entry("/x"), "x86_64", "/x/g.exe", "test")
        def reasons(**raw):
            return "; ".join(judge(program, {"launched": True, "target_seen": True, "first_window_ms": 5, "wall_ms": 2100, "first_frame_ms": 100, "lines": [], **raw}, "n", "full")["reasons"])
        self.assertEqual(reasons(stopped=True, still_for_ms=10), "")
        self.assertIn("stopped drawing 9 s", reasons(stopped=True, still_for_ms=9000))
        self.assertIn("access violation", reasons(exit_code=5, lines=[[1, "@tap exit c0000005"]]))
        self.assertIn("ended by itself", reasons(exit_code=0))


class Manifested(unittest.TestCase):
    def test_the_comparison_with_crossover(self):
        chosen = json.loads((HERE / "games/comparison.json").read_text())["games"]
        self.assertEqual((len(chosen), len({entry["title"] for entry in chosen})), (20, 20))
        self.assertEqual(sum(entry["bits"] == 32 for entry in chosen), 10)
        self.assertLessEqual({"Direct3D 8", "Direct3D 9", "Direct3D 10", "Direct3D 11", "Direct3D 12", "OpenGL"}, {entry["api"] for entry in chosen})
        for entry in chosen:
            self.assertTrue(all(entry[name] for name in ("engine", "launcher", "licence", "repeats", "source")), entry["title"])
            self.assertLessEqual(entry["disk_gb"] or 0, 20, entry["title"])
        for wave in (1, 2, 3, 4):
            self.assertLess(sum(entry["disk_gb"] or 0 for entry in chosen if entry["wave"] == wave), 40)

    def test_every_game_in_the_list(self):
        """Its fields, its hash and its search for anti-cheats, wherever it is installed."""
        for path in sorted((HERE / "games/run").glob("*.json")):
            about = json.loads(path.read_text())
            if "programs" not in about:
                continue
            with self.subTest(game=path.stem):
                for entry in about["programs"]:
                    programs.check_entry(entry, path.name)
                    for own in entry.get("files", {}).values():
                        self.assertTrue((path.parent / own).is_file(), own)
                for package in about.get("packages", []):
                    self.assertRegex(package["sha256"], "^[0-9a-f]{64}$")
                    self.assertTrue(package["url"].startswith("https://github.com/"))
                try:
                    games.source(about["programs"][0])
                except LabError:
                    continue  # not on this Mac
                self.assertTrue(programs.load([path], [entry["id"] for entry in about["programs"]]))


class Final(unittest.TestCase):
    def result(self, busy=0, **more):
        runs = [{"warm_up": False, "doubts": ["busy"] if index < busy else []} for index in range(100)]
        return {"complete": True, "scale": "full", "rounds": 15, "lab": {"changed": False}, "skipped": {}, "sessions": [{"ok": True}], "runs": runs, **more}

    def test_only_quiet_whole_runs_are_final(self):
        self.assertEqual(idle.not_final(self.result(busy=5)), [])
        self.assertTrue(idle.not_final(self.result(busy=6)))
        for wrong in ({"complete": False}, {"rounds": 14}, {"scale": "quick"}, {"skipped": {"window/i386": "x"}}, {"lab": {"changed": True}}, {"sessions": [{"ok": False}]},
                      {"runs": []}, {"runs": [{"warm_up": False, "doubts": ["locked"]}] + self.result()["runs"]}):
            self.assertTrue(idle.not_final(self.result(**wrong)), wrong)

    def test_a_busy_mac_is_noticed(self):
        quiet = {"locked": False, "display_awake": True, "thermal": "nominal", "low_power": False}
        self.assertEqual(idle.in_the_way(quiet, True, 0.5), [])
        self.assertEqual(len(idle.in_the_way({**quiet, "locked": True}, False, 3)), 3)


class Windows(unittest.TestCase):
    def test_without_windows(self):
        """Programs of others count as opening one, unless they say they don't."""
        def program(name, origin, **entry):
            return programs.Program({"id": name, **entry}, "x86_64", "/x.exe", origin)
        every = [program("a", "lab"), program("b", "lab", window=True), program("c", "m.json"), program("d", "m.json", window=False), program("e", "m.json", window=False, frames=True)]
        self.assertEqual([entry.id for entry in programs.choose_by_window(every, "none")[0]], ["a", "d"])
        self.assertEqual([entry.id for entry in programs.choose_by_window(every, "only")[0]], ["b", "c", "e"])


class Renderers(unittest.TestCase):
    """The choice, the environment and the proof of what was loaded."""

    def setUp(self):
        self.folder = Path(tempfile.mkdtemp(prefix="hydra-lab-renderers-"))
        self.addCleanup(shutil.rmtree, self.folder)
        def make(name, dlls=(), **more):
            for dll in dlls:
                (self.folder / name / "lib/wine" / dll).parent.mkdir(parents=True, exist_ok=True)
                (self.folder / name / "lib/wine" / dll).write_bytes(b"")
            (self.folder / name).mkdir(exist_ok=True)
            (self.folder / name / "renderer.json").write_text(json.dumps({"name": name, **more}))
        make("mtld3d", ["aarch64-windows/d3d9.dll", "i386-windows/d3d9.dll", "i386-windows/d3d8.dll"], env={"HDR": "false"})
        make("dxmt", ["aarch64-windows/d3d11.dll", "aarch64-windows/d3d12.dll", "i386-windows/d3d11.dll"])
        make("dxvk", ["aarch64-windows/d3d11.dll"], needs=["driver"])
        make("vkd3d-proton", ["aarch64-windows/d3d12.dll"], needs=["driver", "dxvk"])
        make("driver", vulkan="icd.json")

    def test_the_environment(self):
        root = self.folder.resolve()
        self.assertEqual(renderers.environment(renderers.layers(["mtld3d", "dxmt"], self.folder)),
                         {"WINEDLLPATH_PREPEND": f"{root}/mtld3d/lib/wine:{root}/dxmt/lib/wine", "HDR": "false"})
        chosen = renderers.layers(["vkd3d-proton"], self.folder)
        self.assertEqual([manifest["name"] for _, manifest in chosen], ["vkd3d-proton", "driver", "dxvk"])
        self.assertEqual(renderers.environment(chosen)["VK_DRIVER_FILES"], f"{root}/driver/icd.json")
        with self.assertRaisesRegex(LabError, "no renderer nothing"):
            renderers.layers(["nothing"], self.folder)

    def test_which_renderer_should_draw(self):
        chosen = renderers.layers(["mtld3d", "dxmt"], self.folder)
        for api, arch, names in (("DXGI", "x86_64", {"dxmt"}), ("DXGI", "i386", {"dxmt"}), ("Direct3D 9", "x86_64", {"mtld3d"}), ("Direct3D 8", "i386", {"mtld3d"}),
                                 ("Direct3D 8", "x86_64", set()), ("OpenGL", "x86_64", set()), (None, "x86_64", set())):
            self.assertEqual(renderers.given(chosen, api, arch), names, (api, arch))
        self.assertEqual(renderers.given(renderers.layers(["dxvk", "vkd3d-proton"], self.folder), "DXGI", "x86_64"), {"dxvk", "vkd3d-proton"})

    def test_another_renderer_is_a_failure(self):
        self.assertIn("wined3d on MoltenVK drew it, and not dxmt", frames.wrong_renderer("wined3d on MoltenVK", {"dxmt"}))
        for seen, names in (("DXMT", {"dxmt"}), ("VKD3D-Proton on KosmicKrisp", {"dxvk", "vkd3d-proton"}), ("wined3d on OpenGL", set()), (None, {"dxmt"})):
            self.assertIsNone(frames.wrong_renderer(seen, names))

    def test_the_real_ones(self):
        """The lab's runners against the app's own presets, and ours as built."""
        entries = {entry["id"]: entry for entry in json.loads((HERE / "runners.json").read_text())["runners"]}
        presets = WORKSPACE / "app/crates/hydra-launch/src/mac_wine/presets.json"
        if presets.exists():
            named = json.loads(presets.read_text())
            self.assertEqual(entries["hydra-renderers"]["renderers"], named[0]["renderers"], "the app's default preset is another one now")
            self.assertEqual(entries["hydra-renderers"].get("d3d12", []), named[0].get("d3d12", []), "the app has other renderers for Direct3D 12 now")
            self.assertEqual(entries["hydra-vulkan"]["renderers"], next(preset["renderers"] for preset in named if preset["id"] == "vulkan"))
        if not renderers.installed().exists():
            self.skipTest("no renderers built")
        chosen = renderers.layers(entries["hydra-renderers"]["renderers"], renderers.installed())
        for arch in build.ARCHES:
            self.assertEqual((renderers.given(chosen, "DXGI", arch), renderers.given(chosen, "Direct3D 9", arch)), ({"dxmt"}, {"mtld3d"}))
        known = runners.load()
        plain, ours = known["hydra"], known["hydra-renderers"]
        self.assertIsNone(ours.missing())
        self.assertNotIn("WINEDLLPATH_PREPEND", plain.environment())
        self.assertNotIn("WINEDLLPATH_PREPEND", ours.bare_environment(), "the app makes a prefix without renderers")
        self.assertIn("/dxmt/lib/wine", ours.environment()["WINEDLLPATH_PREPEND"])
        self.assertNotEqual(plain.folder, ours.folder)
        for12 = ours.environment(api="Direct3D 12")["WINEDLLPATH_PREPEND"]
        self.assertTrue("/vkd3d-proton/lib/wine" in for12 and "/dxmt/" not in for12, for12)
        self.assertEqual((ours.given("DXGI", "x86_64", "Direct3D 12"), ours.given("DXGI", "x86_64", "Direct3D 11")), ({"vkd3d-proton"}, {"dxmt"}))

    def test_what_a_game_must_not_load(self):
        """CrossOver's launcher drops WINEDLLOVERRIDES and wants --dll; Wine reads the variable."""
        known = runners.load()
        theirs, ours = known["crossover"], known["hydra"]
        self.assertIn("--dll winebrowser.exe=d --wait a.exe", " ".join(theirs.command("a.exe", [], ["winebrowser.exe"])))
        self.assertNotIn("--dll", theirs.command("a.exe", []))
        self.assertEqual(ours.environment({}, ["winebrowser.exe"])["WINEDLLOVERRIDES"], "winemenubuilder.exe=d;winebrowser.exe=d")
        self.assertEqual(ours.environment()["WINEDLLOVERRIDES"], "winemenubuilder.exe=d")

    def test_nothing_the_lab_starts_can_write_into_crossover(self):
        theirs, ours = runners.load()["crossover"], runners.load()["hydra"]
        self.assertEqual(theirs.command("a.exe", [])[:len(theirs.guard())], theirs.guard())
        self.assertEqual((ours.guard(), ours.command("a.exe", [])[0]), ([], str(ours.loader())))
        folder = Path(tempfile.mkdtemp(prefix="hydra-lab-selftest-"))
        self.addCleanup(shutil.rmtree, folder)
        theirs.app = folder / "Some.app"
        theirs.app.mkdir()
        (theirs.app / "icon").write_text("theirs")
        for place, allowed in ((theirs.app / "icon", False), (theirs.app / "new", False), (folder / "outside", True)):
            done = theirs.tool("/bin/sh", "-c", 'echo changed > "$0"', place)
            self.assertEqual(done.returncode == 0, allowed, place)
        self.assertEqual(((theirs.app / "icon").read_text(), (theirs.app / "new").exists()), ("theirs", False))
        self.assertEqual(theirs.tool("/bin/cat", theirs.app / "icon").stdout, "theirs")
        self.assertNotEqual(theirs.tool("/bin/ln", theirs.app / "icon", folder / "link").returncode, 0)

    def test_vulkan_drivers_are_named(self):
        self.assertEqual(frames.loaded(["/o/kosmickrisp/lib/libvulkan_kosmickrisp.dylib", "/o/dxvk/lib/wine/aarch64-windows/d3d11.dll"]), ["DXVK", "KosmicKrisp"])
        self.assertEqual(frames.loaded(["/x/libMoltenVK.dylib"]), ["MoltenVK"])

    def test_a_fall_back_to_another_api_is_a_failure(self):
        for wanted, seen, images, fine in (("Direct3D 12", "DXGI", ["/x/dxmt/d3d12.dll"], True), ("Direct3D 12", "DXGI", ["/x/dxmt/d3d11.dll"], False), ("OpenGL", "DXGI", [], False),
                                           ("Direct3D 9", "Direct3D 9", ["/x/d3d9.dll"], True), ("Vulkan", "Vulkan", ["/x/libvulkan.1.dylib"], True), (None, "DXGI", [], True)):
            self.assertEqual(frames.another_api(wanted, seen, images) is None, fine, (wanted, seen))
        self.assertEqual(frames.renderer("Vulkan", ["/x/libvulkan_kosmickrisp.dylib"]), "KosmicKrisp")

    def test_frames_from_metals_hud(self):
        line = "2026-12-25 20:32:{:02d}.500 wine[1:2] metal-HUD: {},141.00,1147.43," + ",".join(["16.00,1.00"] * 60) + "\n"
        log = self.folder / "err.txt"
        log.write_text("noise\n" + "".join(line.format(second, second * 60) * 2 for second in range(10, 20)))  # each line twice
        seen = frames.collect_hud(log, "Vulkan", 5)
        self.assertEqual((seen["frames"], round(seen["average_fps"], 1), seen["source"]), (5 * 60 + 1, 62.5, "Metal HUD"))
        self.assertIn("problem", frames.collect_hud(self.folder / "none", "Vulkan"))

    def test_a_game_that_a_person_played(self):
        def line(process, second, times):
            return f"2026-12-26 03:{second // 60:02d}:{second % 60:02d}.000 wine[{process}:9] [x] metal-HUD: {second * 100 + int(process)},141.00,1147.43," + ",".join(f"{time:.2f},1.00" for time in times) + "\n"
        log = self.folder / "played.log"
        usual, frozen = [10.0] * 100, [10.0] * 85 + [150.0]
        text = [line("7", second, frozen if second in (50, 100, 199) else usual) for second in range(1, 201)]
        text += [line("8", second, [100.0] * 10) for second in range(1, 201)]  # a launcher beside it
        log.write_text("".join(entry * 2 for entry in text))
        seen = played.summary(log, 120, 15)
        self.assertEqual((seen["measured"]["freezes"], round(seen["measured"]["frozen_ms"])), (1, 150))  # not the one before, nor the one while it quit
        self.assertAlmostEqual(seen["measured"]["average_fps"], 100, delta=1)
        self.assertEqual(sum(part["freezes"] for part in seen["slices"]), 3)
        short = played.summary(log, 300, 15)
        self.assertNotIn("measured", short)
        self.assertIn("not measured", played.table([short]))
        log.write_text("nothing\n")
        self.assertRaises(LabError, played.summary, log)

    def test_a_game_that_wine_counted(self):
        def lines(clock, rates):
            text, now = "0168:trace:fps:wglSwapBuffers @ approx 1.00fps, total 1.00fps\n", 5000.0
            for rate, length in [(0, 0)] + rates:
                now += length
                text += f"{f'{now:.3f}:' if clock else ''}0168:trace:fps:wined3d_cs_exec_present 01DB2178 @ approx {rate:.2f}fps\n"
            return text
        log = self.folder / "counted.log"
        rates = [(200, 1.6)] * 20 + [(100, 1.6)] * 60 + [(20, 4.0)] + [(500, 1.5)] * 10
        log.write_text(lines(True, rates))
        seen = played.summary(log, 80, 15)
        self.assertEqual((seen["counted"]["slowest_stretch_fps"], round(seen["counted"]["longest_stretch_s"], 1)), (20, 4.0))
        self.assertAlmostEqual(seen["counted"]["average_fps"], 96, delta=1)  # by time, not by line
        self.assertNotIn("measured", seen)
        self.assertIn("not known: Wine's own counter", played.table([seen]))
        self.assertIn("not measured", played.table([played.summary(log, 300, 15)]))
        log.write_text(lines(False, rates))
        self.assertRaises(LabError, played.summary, log)
        self.assertAlmostEqual(played.slowest_stretch([(index / 100, 10.0) for index in range(1000) if not 400 < index < 500]), 34, delta=20)

    def test_what_people_played(self):
        for game in json.loads((HERE / "games/played.json").read_text())["games"]:
            for run in game["runs"]:
                self.assertEqual("measured" in run, "no_figure" not in run, run["time"])
                self.assertTrue(run["weaknesses"] and run["log"] and run["renderer"])
            sides = {run["side"] for run in game["runs"] if "measured" in run}
            self.assertTrue(len(sides) == 2 or "no claim" in game["conclusion"])

    def test_a_match_that_ends_by_itself(self):
        entry = {"id": "g", "protocol": "exit-code", "measure_s": [5, 55], "over": "Game ended"}
        program = programs.Program(entry, "x86_64", "/g.exe", "m")
        raw = {"launched": True, "target_seen": True, "exit_code": 0, "first_window_ms": 1, "first_frame_ms": 1000, "wall_ms": 40000, "lines": []}
        over = judge(program, {**raw, "game_over": True}, "", "full")
        self.assertEqual((over["passed"], over["void"]), (False, True))
        for early in (raw, {**raw, "game_over": True, "exit_code": 3}):
            self.assertNotIn("void", judge(program, early, "", "full"))
        self.assertEqual(dict(report.passes({"runs": [{"void": True}]})), {})

    def test_the_night(self):
        self.assertEqual(night.steps(0, 0), [("A", True), ("B", True), ("A", False), ("B", False), ("B", False), ("A", False)])
        self.assertEqual([side for side, _ in night.steps(1, 2)], ["B", "A", "A", "B"])
        run = lambda fps, passed=True, errors=0: {"passed": passed, "driver_errors": errors, "frames": {"average_fps": fps}}
        self.assertEqual(night.best([("", run(50)), ("dxmt", run(60)), ("dxvk", run(118, errors=9)), ("d3dmetal", run(90, False))]), "dxmt")
        self.assertEqual((night.best([("", run(50)), ("dxmt", run(50))]), night.best([("dxmt", run(9, False))])), ("", ""))
        fine = {"locked": False, "display_awake": True, "prompts": []}
        self.assertIsNone(night.in_the_way(fine))
        self.assertIn("SecurityAgent", night.in_the_way({**fine, "prompts": ["SecurityAgent"]}))
        self.assertIn(night.DIALOG, night.in_the_way({**fine, "prompts": [night.DIALOG]}))
        self.assertIsNone(night.in_the_way({**fine, "prompts": [night.DIALOG]}, 0, 1))
        self.assertIn(night.DIALOG, night.in_the_way({**fine, "prompts": [night.DIALOG] * 2}, 0, 1))
        self.assertIn("SecurityAgent", night.in_the_way({**fine, "prompts": ["SecurityAgent"]}, 0, 1))
        self.assertIsNone(night.in_the_way({**fine, "prompts": ["CrossOver"]}, 1))
        self.assertIn("CrossOver", night.in_the_way({**fine, "prompts": ["CrossOver"] * 2}, 1))
        self.assertIn("locked", night.in_the_way({**fine, "locked": True}))
        self.assertEqual(len(night.other_wines(" 12 /x/bin/wineserver\n 13 /x/wineserverless\n 14 /bin/ls\n")), 1)
        self.assertEqual(frames.describe([10.0] * 98 + [100.0, 250.0])["freezes"], 2)

    def test_the_users_caches_come_back(self):
        base, store = self.folder / "C", self.folder / "store"
        mine = {"com.codeweavers.CrossOver.wineloader/a": "theirs", "dxmt/game.exe/b": "seen", "dxmt/other.exe/c": "other", "gg.hydralauncher.hydra.wine/d": "ours"}
        for name, text in mine.items():
            (base / name).parent.mkdir(parents=True)
            (base / name).write_text(text)
        program = SimpleNamespace(key="game/i386", id="game", arch="i386", executable=Path("/g/game.exe"), entry={}, api="Direct3D 9")
        sides = [SimpleNamespace(id="x", entry={"kind": "crossover"}, folder=self.folder / "x"),
                 SimpleNamespace(id="h", entry={"kind": "wine"}, folder=self.folder / "h", layers_for=lambda api: [(None, {"cache": {"ONE": ".", "TWO": "pso"}})])]
        there = lambda: {str(path.relative_to(base)): path.read_text() for path in base.rglob("*") if path.is_file()}
        made = caches.Caches([program], sides, base, store)
        with made:
            self.assertEqual(there(), {"dxmt/other.exe/c": "other"})  # not the lab's game, so not touched
            (base / "dxmt/game.exe").mkdir()
            (base / "dxmt/game.exe/new").write_text("the lab's")
            (base / "d3dm/game.exe").mkdir(parents=True)
            names = made.variables(sides[1], program)
            self.assertTrue(names["ONE"].endswith("/h/game-i386/") and names["TWO"].endswith("/h/game-i386/pso"))
            self.assertEqual(made.variables(sides[0], program), {})
            made.empty(sides[0], program)
            self.assertFalse((base / "dxmt/game.exe").exists())
        self.assertEqual(there(), mine)
        self.assertFalse((base / "d3dm/game.exe").exists())
        made.__enter__()  # and then the Mac crashes
        self.assertEqual(caches.Caches([], [], base, store).put_back(), 3)
        self.assertEqual(there(), mine)

    def test_a_lock_that_waits_for_a_person(self):
        path = self.folder / "lock"
        with subprocess.Popen(["/usr/bin/lockf", "-k", "-s", "-t", "0", str(path), "/bin/sleep", "30"]) as holder:
            try:
                time.sleep(0.5)
                self.assertRaises(LabError, only_one(path=path, beside=1).__enter__)
                with only_one(path=path, beside=holder.pid, say=lambda _: None):
                    pass
            finally:
                holder.terminate()

    def test_whose_memory_it_is(self):
        listing = "  1 C:\\Program Files (x86)\\Steam\\steam.exe\n 2 /x/steamwebhelper.exe\n 3 farcry3_d3d11.exe\n 4 /o/bin/wineserver\n 5 /Applications/Steam.app/steam_osx\n 6 upc.exe\n"
        seen = memory.sample(listing, lambda pid: pid << 20)
        self.assertEqual(seen, {"steam": 3, "game": 3, "wine": 4, "ubisoft": 6})
        block = bytearray(b"x") * (200 << 20)
        self.assertGreater(memory.footprint(os.getpid()), len(block))
        log = self.folder / "memory.jsonl"
        log.write_text("".join(json.dumps({"t": 0, "mib": one}) + "\n" for one in ({"steam": 9}, {"game": 10, "steam": 1}, {"game": 30, "steam": 3})))
        self.assertIn("| game | 20 | 30 |", memory.summary(log))

    def test_the_report_names_them(self):
        def run(runner, renderer, **more):
            return {"program": "p", "arch": "x86_64", "runner": runner, "renderer": renderer, "images": ["x"], "frames": {"api": "DXGI"}, **more}
        text = "\n".join(report.loaded_table({"runs": [run("a", "D3DMetal"), run("a", "D3DMetal"), run("b", "DXMT"), run("b", None, loaded=["DXMT", "wined3d"])]}, ["a", "b"]))
        self.assertIn("| p/x86_64 | D3DMetal (×2) | DXMT (×1), not known, loaded DXMT, wined3d (×1) |", text)
        self.assertEqual(frames.loaded(["/o/dxmt/lib/wine/aarch64-windows/d3d11.dll", "/o/mtld3d/lib/wine/aarch64-unix/mtld3d.so"]), ["DXMT", "mtld3d"])


class Faults(unittest.TestCase):
    """Real programs going wrong under every runner that is installed."""

    MODES = {"silent": "it reported nothing", "crash": "it crashed: Unhandled page fault", "hang": "still running", "early": "0 end records", "wrong": "second: 0, not 1",
             "liar": "totals don't match", "stale": "from another run", "code": "exit code 5", "clock": "by the Mac's clock"}

    beside = None

    def test_every_fault_is_caught(self):
        folder = Path(tempfile.mkdtemp(prefix="hydra-lab-selftest-"))
        with only_one(beside=self.beside), Agent(build.build_agent()) as agent:
            for runner in runners.pick([]):
                runner.no_windows = True  # nothing here needs one
                runner.prepare(agent)
                self.assertTrue(session.hold(agent, runner, folder / f"{runner.id}.txt")["ok"])
                for mode, reason in self.MODES.items():
                    with self.subTest(runner=runner.id, fault=mode):
                        faulty = programs.fault(mode)
                        entry = session.measure(agent, runner, faulty, faulty.executable, "quick", folder, f"{runner.id}-{mode}", True)
                        self.assertFalse(entry["passed"])
                        self.assertIn(reason, "; ".join(entry["reasons"]))
                stopped = agent.ask({"do": "release"}, 60)["stopped"]
                self.assertFalse([command for command in stopped if "fault-" in command], "a faulty program was left running")


class AgainAndAgain(unittest.TestCase):
    def test_what_a_row_of_good_starts_proves(self):
        self.assertAlmostEqual(starts.most_likely_missed(40), 0.0722, places=3)
        self.assertEqual(starts.most_likely_missed(0), 1)

    def test_the_report_names_a_hang_and_its_stacks(self):
        folder = Path(tempfile.mkdtemp(prefix="hydra-lab-selftest-"))
        self.addCleanup(shutil.rmtree, folder)
        good = {"program": "g", "arch": "x86_64", "passed": True, "hung": False, "renderer": "OpenGL", "first_frame_ms": 2000}
        bad = {**good, "passed": False, "hung": True, "log": "two", "stacks": [{"file": "a.txt", "threads": 9, "command": "g.exe"}, {"file": "b.txt", "threads": 0, "command": "x.exe"}]}
        text = starts.summary(folder, {"runners": {"r": {}}, "runs": [good, bad], "stopped_by": "start 2 hung"})
        for part in ("1 of 2 starts went well, 1 hung", "a.txt: 9 threads", "x.exe: NOTHING CAME", "Ended early"):
            self.assertIn(part, text)
        self.assertNotIn("can't be ruled out", text)

    def test_a_hang_is_told_from_other_failures(self):
        self.assertTrue(starts.is_hang({"timed_out": True}))
        self.assertTrue(starts.is_hang({"timed_out": False, "stacks": [{}]}))
        self.assertFalse(starts.is_hang({"timed_out": False, "exit_code": 3}))


class Hanging(unittest.TestCase):
    beside = None

    def test_a_hang_ends_the_row_and_leaves_its_stacks(self):
        """The whole way of `lab starts`, with a program that hangs and shows no window. On
        our own runtime, because macOS guards its processes more than others'."""
        chosen = [runner for runner in runners.pick([]) if runner.id == "hydra-renderers"]
        if not chosen:
            self.skipTest("our runtime isn't there")
        folder = Path(tempfile.mkdtemp(prefix="hydra-lab-selftest-"))
        self.addCleanup(shutil.rmtree, folder, True)
        nobodys = lambda programs, runners: caches.Caches(programs, runners, base=folder, store=folder / "store")
        faulty = programs.fault("hang")
        with only_one(beside=self.beside), Agent(build.build_agent()) as agent, \
                mock.patch.object(night, "Caches", nobodys), mock.patch.object(games, "copy", lambda program, runner: program.executable), \
                mock.patch.object(games, "root", lambda program, executable: executable.parent), mock.patch.object(starts, "FIRST_FRAME_S", 4), \
                mock.patch.object(night, "in_the_way", lambda *_: None):
            chosen[0].no_windows = True
            where, result = starts.Starts(agent, chosen[0], faulty, 3, 1, None, say=lambda text: None).run()
        self.addCleanup(shutil.rmtree, where, True)
        self.assertEqual((len(result["runs"]), result["runs"][0]["hung"], result["complete"]), (1, True, False))
        self.assertIn("start 1 hung", result["stopped_by"])
        kept = {one["command"]: one["threads"] for one in result["runs"][0]["stacks"]}
        self.assertTrue(any("fault-" in command for command in kept), kept)
        self.assertTrue(any("wineserver" in command for command in kept), kept)
        self.assertTrue(all(kept.values()), f"no stack of some: {kept}")
        self.assertTrue(all((where / "logs" / one["file"]).exists() for one in result["runs"][0]["stacks"]))
        self.assertIn("1 hung", starts.summary(where, result))


def main(no_runners=False, beside=None):
    Faults.beside = Hanging.beside = beside
    if no_runners:
        Faults.test_every_fault_is_caught = unittest.skip("asked to start no Windows program")(Faults.test_every_fault_is_caught)
        Hanging.test_a_hang_ends_the_row_and_leaves_its_stacks = unittest.skip("asked to start no Windows program")(Hanging.test_a_hang_ends_the_row_and_leaves_its_stacks)
    result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromModule(__import__(__name__, fromlist=["_"])))
    return 0 if result.wasSuccessful() else 1
