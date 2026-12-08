import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import {
  PartialInstallError,
  commitPackageFiles,
  removeInstalledFiles,
} from "./install-files.js";
import type { InstalledMod } from "../../../types/mods.types";

interface Sandbox {
  gameDir: string;
  tempDir: string;
  backupDir: string;
}

const makeSandbox = (): Sandbox => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "mods-files-"));
  const gameDir = path.join(root, "game");
  const tempDir = path.join(root, "extracted");
  const backupDir = path.join(root, "backups");
  for (const dir of [gameDir, tempDir, backupDir]) fs.mkdirSync(dir);
  return { gameDir, tempDir, backupDir };
};

const write = (file: string, content: string) => {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, content);
};
const read = (file: string) => fs.readFileSync(file, "utf8");

const step = { fullName: "A-Mod", version: "2.0.0", isDependency: false };

const commit = (
  sb: Sandbox,
  moves: { from: string; to: string }[],
  previous?: InstalledMod,
  ownedByOthers: string[] = []
) =>
  commitPackageFiles({
    gameDir: sb.gameDir,
    tempDir: sb.tempDir,
    moves,
    step,
    previous,
    ownedByOthers: new Set(ownedByOthers),
    backupPathFor: (rel) => path.join(sb.backupDir, "A-Mod", ...rel.split("/")),
  });

const previousVersion = (files: string[], backups = {}): InstalledMod => ({
  fullName: "A-Mod",
  version: "1.0.0",
  files,
  backups,
  enabled: true,
  isDependency: false,
  installedAt: "2026-01-01T00:00:00.000Z",
});

test("a fresh install copies files and backs up a game file it replaces", async () => {
  const sb = makeSandbox();
  write(path.join(sb.tempDir, "new.dll"), "NEW");
  write(path.join(sb.tempDir, "cfg.ini"), "MODDED");
  write(path.join(sb.gameDir, "cfg.ini"), "ORIGINAL");

  const record = await commit(sb, [
    { from: "new.dll", to: "BepInEx/plugins/A-Mod/new.dll" },
    { from: "cfg.ini", to: "cfg.ini" },
  ]);

  assert.equal(read(path.join(sb.gameDir, "cfg.ini")), "MODDED");
  assert.deepEqual(record.files, ["BepInEx/plugins/A-Mod/new.dll", "cfg.ini"]);
  assert.deepEqual(Object.keys(record.backups), ["cfg.ini"]);

  await removeInstalledFiles(sb.gameDir, record);
  assert.equal(read(path.join(sb.gameDir, "cfg.ini")), "ORIGINAL");
  assert.equal(
    fs.existsSync(
      path.join(sb.gameDir, "BepInEx", "plugins", "A-Mod", "new.dll")
    ),
    false
  );
});

test("an upgrade replaces changed files and removes ones the new version dropped", async () => {
  const sb = makeSandbox();
  write(path.join(sb.gameDir, "a.dll"), "OLD-A");
  write(path.join(sb.gameDir, "b.dll"), "OLD-B");
  write(path.join(sb.tempDir, "a.dll"), "NEW-A");
  write(path.join(sb.tempDir, "c.dll"), "NEW-C");

  const record = await commit(
    sb,
    [
      { from: "a.dll", to: "a.dll" },
      { from: "c.dll", to: "c.dll" },
    ],
    previousVersion(["a.dll", "b.dll"])
  );

  assert.equal(read(path.join(sb.gameDir, "a.dll")), "NEW-A");
  assert.equal(read(path.join(sb.gameDir, "c.dll")), "NEW-C");
  assert.equal(fs.existsSync(path.join(sb.gameDir, "b.dll")), false);
  assert.deepEqual(record.files, ["a.dll", "c.dll"]);
  assert.equal(record.version, "2.0.0");
});

test("an upgrade keeps the original game file backed up by the old version", async () => {
  const sb = makeSandbox();
  const backup = path.join(sb.backupDir, "A-Mod", "cfg.ini");
  write(backup, "ORIGINAL");
  write(path.join(sb.gameDir, "cfg.ini"), "V1");
  write(path.join(sb.tempDir, "cfg.ini"), "V2");

  const record = await commit(
    sb,
    [{ from: "cfg.ini", to: "cfg.ini" }],
    previousVersion(["cfg.ini"], { "cfg.ini": backup })
  );

  assert.equal(read(path.join(sb.gameDir, "cfg.ini")), "V2");
  assert.equal(record.backups["cfg.ini"], backup);

  await removeInstalledFiles(sb.gameDir, record);
  assert.equal(read(path.join(sb.gameDir, "cfg.ini")), "ORIGINAL");
});

test("a failed upgrade leaves the old version in place and fully tracked", async () => {
  const sb = makeSandbox();
  write(path.join(sb.gameDir, "a.dll"), "OLD-A");
  write(path.join(sb.gameDir, "b.dll"), "OLD-B");
  write(path.join(sb.tempDir, "a.dll"), "NEW-A");
  write(path.join(sb.tempDir, "z.dll"), "NEW-Z");
  // The game (or a locked/odd destination) makes the second copy fail.
  fs.mkdirSync(path.join(sb.gameDir, "z.dll"));

  let failure: unknown;
  try {
    await commit(
      sb,
      [
        { from: "a.dll", to: "a.dll" },
        { from: "z.dll", to: "z.dll" },
      ],
      previousVersion(["a.dll", "b.dll"])
    );
  } catch (error) {
    failure = error;
  }

  assert.ok(failure instanceof PartialInstallError);
  // Nothing of the old version was deleted before the failure.
  assert.equal(read(path.join(sb.gameDir, "b.dll")), "OLD-B");
  // The record covers the old files plus what the new version managed to write.
  assert.deepEqual([...failure.record.files].sort(), ["a.dll", "b.dll"]);
  assert.equal(failure.record.version, "1.0.0");

  // So the mod can still be uninstalled cleanly.
  await removeInstalledFiles(sb.gameDir, failure.record);
  assert.equal(fs.existsSync(path.join(sb.gameDir, "a.dll")), false);
  assert.equal(fs.existsSync(path.join(sb.gameDir, "b.dll")), false);
});

test("a failed fresh install records the files that were written", async () => {
  const sb = makeSandbox();
  write(path.join(sb.tempDir, "a.dll"), "NEW-A");
  write(path.join(sb.tempDir, "z.dll"), "NEW-Z");
  fs.mkdirSync(path.join(sb.gameDir, "z.dll"));

  await assert.rejects(
    commit(sb, [
      { from: "a.dll", to: "a.dll" },
      { from: "z.dll", to: "z.dll" },
    ]),
    (error: unknown) => {
      assert.ok(error instanceof PartialInstallError);
      assert.deepEqual(error.record.files, ["a.dll"]);
      return true;
    }
  );
  assert.equal(read(path.join(sb.gameDir, "a.dll")), "NEW-A");
});

test("files owned by another mod are overwritten without a foreign backup", async () => {
  const sb = makeSandbox();
  write(path.join(sb.gameDir, "shared.dll"), "OTHER-MOD");
  write(path.join(sb.tempDir, "shared.dll"), "THIS-MOD");

  const record = await commit(
    sb,
    [{ from: "shared.dll", to: "shared.dll" }],
    undefined,
    ["shared.dll"]
  );
  assert.deepEqual(record.backups, {});
});

test("a disabled previous version leaves no stale .old copies", async () => {
  const sb = makeSandbox();
  write(path.join(sb.gameDir, "a.dll.old"), "OLD-A");
  write(path.join(sb.gameDir, "b.dll.old"), "OLD-B");
  write(path.join(sb.tempDir, "a.dll"), "NEW-A");

  const record = await commit(sb, [{ from: "a.dll", to: "a.dll" }], {
    ...previousVersion(["a.dll", "b.dll"]),
    enabled: false,
  });

  assert.equal(read(path.join(sb.gameDir, "a.dll")), "NEW-A");
  assert.equal(fs.existsSync(path.join(sb.gameDir, "a.dll.old")), false);
  assert.equal(fs.existsSync(path.join(sb.gameDir, "b.dll.old")), false);
  assert.equal(record.enabled, true);
});
