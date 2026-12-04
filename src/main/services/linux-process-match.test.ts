import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, it } from "node:test";

import {
  doesSteamCompatDataPathMatchWinePrefix,
  hasLinuxCompatibilityProcessMatchForPrefix,
  hasLinuxNativeOrAppImageMatch,
  isLinuxGameWindowProcess,
  processReferencesExecutable,
} from "./linux-process-match.js";

describe("Steam compatibility prefix matching", () => {
  it("matches both compatibility roots and their pfx directories", () => {
    assert.equal(
      doesSteamCompatDataPathMatchWinePrefix(
        "/games/compatdata/620",
        "/games/compatdata/620/pfx"
      ),
      true
    );
    assert.equal(
      doesSteamCompatDataPathMatchWinePrefix(
        "/games/compatdata/730",
        "/games/compatdata/620/pfx"
      ),
      false
    );
  });
});

describe("Linux game window process matching", () => {
  it("accepts a descendant of the process launched by Hydra", () => {
    assert.equal(
      isLinuxGameWindowProcess(
        [
          { pid: 10, parentPid: null, exe: "/usr/bin/wrapper", cwd: "/tmp" },
          { pid: 20, parentPid: 10, exe: "/games/game", cwd: "/games" },
        ],
        20,
        10,
        []
      ),
      true
    );
  });

  it("accepts a process that references the configured executable", () => {
    assert.equal(
      isLinuxGameWindowProcess(
        [{ pid: 20, exe: "/games/game", cwd: "/games" }],
        20,
        undefined,
        ["/games/game"]
      ),
      true
    );
  });

  it("accepts a Wine process from the configured compatibility prefix", () => {
    assert.equal(
      isLinuxGameWindowProcess(
        [
          {
            pid: 20,
            exe: "/usr/bin/wine64-preloader",
            cwd: "/tmp",
            environ: { STEAM_COMPAT_DATA_PATH: "/games/prefix" },
          },
        ],
        20,
        undefined,
        ["/games/game.exe"],
        "/games/prefix"
      ),
      true
    );
  });

  it("accepts a Proton process whose compatibility data contains the prefix", () => {
    assert.equal(
      isLinuxGameWindowProcess(
        [
          {
            pid: 20,
            exe: "/usr/bin/wine64-preloader",
            cwd: "/tmp",
            environ: { STEAM_COMPAT_DATA_PATH: "/games/compatdata/10" },
          },
        ],
        20,
        undefined,
        ["/games/game.exe"],
        "/games/compatdata/10/pfx"
      ),
      true
    );
  });

  it("rejects an unrelated active process", () => {
    assert.equal(
      isLinuxGameWindowProcess(
        [{ pid: 20, exe: "/usr/bin/browser", cwd: "/home/user" }],
        20,
        10,
        ["/games/game"]
      ),
      false
    );
  });
});

describe("Symlink-resolved Linux path matching", () => {
  it("matches compatibility, native, window, and prefix paths across symlinked roots", (t) => {
    const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "hydra-symlink-"));
    t.after(() => fs.rmSync(tempRoot, { recursive: true, force: true }));

    const realHome = path.join(tempRoot, "var", "home", "user");
    const realGameDir = path.join(realHome, "Games", "DOOM64");
    const realPrefixDir = path.join(realHome, "Prefixes", "doom");
    fs.mkdirSync(realGameDir, { recursive: true });
    fs.mkdirSync(path.join(realPrefixDir, "pfx"), { recursive: true });

    const realExe = path.join(realGameDir, "DOOM64_x64.exe");
    fs.writeFileSync(realExe, "");

    const symlinkHome = path.join(tempRoot, "home");
    fs.symlinkSync(
      path.join(tempRoot, "var", "home"),
      symlinkHome,
      process.platform === "win32" ? "junction" : "dir"
    );

    const symlinkExe = path.join(
      symlinkHome,
      "user",
      "Games",
      "DOOM64",
      "DOOM64_x64.exe"
    );
    const symlinkPrefix = path.join(symlinkHome, "user", "Prefixes", "doom");

    assert.equal(
      hasLinuxCompatibilityProcessMatchForPrefix(symlinkExe, symlinkPrefix, [
        {
          pid: 100,
          name: "doom64_x64.exe",
          cwd: realGameDir,
          exe: "/usr/bin/wine64-preloader",
          appImagePath: null,
          steamCompatDataPath: realPrefixDir,
        },
      ]),
      true
    );

    assert.equal(
      hasLinuxNativeOrAppImageMatch(symlinkExe, [
        {
          pid: 101,
          name: "doom64_x64.exe",
          cwd: realGameDir,
          exe: realExe,
          appImagePath: null,
          steamCompatDataPath: null,
        },
      ]),
      true
    );

    assert.equal(
      processReferencesExecutable({ cwd: realGameDir }, symlinkExe),
      true
    );

    assert.equal(
      doesSteamCompatDataPathMatchWinePrefix(
        realPrefixDir,
        path.join(symlinkPrefix, "pfx")
      ),
      true
    );
  });
});
