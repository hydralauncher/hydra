import assert from "node:assert/strict";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { after, describe, it } from "node:test";
import ts from "typescript";
import type { CompatLog as CompatLogClass } from "./compat-log";

/** Mirrors MAX_LOG_FILE_BYTES in compat-log.ts. */
const LOG_ROTATION_BYTES = 5 * 1024 * 1024;
const ROTATED_LOG_SUFFIX = ".old";
const COMPAT_LOG_FILE = "compatibility.log";

const requireModule = createRequire(import.meta.url);
const { outputText } = ts.transpileModule(
  fs.readFileSync(new URL("./compat-log.ts", import.meta.url), "utf8"),
  {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ESNext,
      esModuleInterop: true,
    },
  }
);

const roots: string[] = [];

after(async () => {
  await Promise.all(
    roots.map((root) => fs.promises.rm(root, { recursive: true, force: true }))
  );
});

const load = async (platform: NodeJS.Platform = "linux") => {
  const logsPath = await fs.promises.mkdtemp(
    path.join(os.tmpdir(), "hydra-compat-log-")
  );
  roots.push(logsPath);
  const broadcasts: unknown[] = [];
  const modules: Record<string, unknown> = {
    electron: {
      BrowserWindow: {
        getAllWindows: () => [
          {
            isDestroyed: () => false,
            webContents: {
              isDestroyed: () => false,
              send: (_channel: string, entry: unknown) =>
                broadcasts.push(entry),
            },
          },
        ],
      },
    },
    "@main/constants": { logsPath },
    "./logger": { logger: { warn: () => {} } },
  };
  const exports: { CompatLog?: typeof CompatLogClass } = {};
  new Function("exports", "require", "process", outputText)(
    exports,
    (name: string) => modules[name] ?? requireModule(name),
    Object.create(process, { platform: { value: platform } })
  );
  const CompatLog = exports.CompatLog!;
  /** Waits for queued appends (they run one after another). */
  const flush = () => Reflect.get(CompatLog, "writeQueue") as Promise<void>;
  return { CompatLog, logsPath, broadcasts, flush };
};

const writeFileOfSize = (filePath: string, size: number) =>
  fs.promises.writeFile(filePath, Buffer.alloc(size, "x"));

describe("CompatLog", () => {
  it("writes entries to compatibility.log and the game's own log", async () => {
    const { CompatLog, logsPath, broadcasts, flush } = await load();
    CompatLog.info("winetricks", "Running winetricks -q vcrun2022", "1091500");
    await flush();

    const compat = await fs.promises.readFile(
      path.join(logsPath, COMPAT_LOG_FILE),
      "utf8"
    );
    assert.match(
      compat,
      /\[INFO\] \[winetricks\] \[1091500\] Running winetricks -q vcrun2022\n$/
    );
    const game = await fs.promises.readFile(
      path.join(logsPath, CompatLog.getGameLogFileName("1091500")),
      "utf8"
    );
    assert.equal(game, compat);
    assert.equal(broadcasts.length, 1);
    assert.equal(CompatLog.getEntries().length, 1);
  });

  it("moves compatibility.log to .old once it reaches the size limit", async () => {
    const { CompatLog, logsPath, flush } = await load();
    const compatLogPath = path.join(logsPath, COMPAT_LOG_FILE);
    await writeFileOfSize(compatLogPath, LOG_ROTATION_BYTES);

    CompatLog.info("proton-manager", "after rotation");
    await flush();

    const rotated = await fs.promises.stat(
      `${compatLogPath}${ROTATED_LOG_SUFFIX}`
    );
    assert.equal(rotated.size, LOG_ROTATION_BYTES);
    const current = await fs.promises.readFile(compatLogPath, "utf8");
    assert.match(current, /after rotation\n$/);
    assert.equal(current.split("\n").filter(Boolean).length, 1);
  });

  it("leaves compatibility.log alone below the size limit", async () => {
    const { CompatLog, logsPath, flush } = await load();
    const compatLogPath = path.join(logsPath, COMPAT_LOG_FILE);
    await writeFileOfSize(compatLogPath, LOG_ROTATION_BYTES - 1);

    CompatLog.info("proton-manager", "appended");
    await flush();

    assert.equal(fs.existsSync(`${compatLogPath}${ROTATED_LOG_SUFFIX}`), false);
    assert.ok(
      (await fs.promises.stat(compatLogPath)).size > LOG_ROTATION_BYTES - 1
    );
  });

  it("keeps a single old copy when rotating again", async () => {
    const { CompatLog, logsPath, flush } = await load();
    const compatLogPath = path.join(logsPath, COMPAT_LOG_FILE);
    await fs.promises.writeFile(
      `${compatLogPath}${ROTATED_LOG_SUFFIX}`,
      "stale"
    );
    await writeFileOfSize(compatLogPath, LOG_ROTATION_BYTES);

    CompatLog.info("proton-manager", "second rotation");
    await flush();

    const rotated = await fs.promises.stat(
      `${compatLogPath}${ROTATED_LOG_SUFFIX}`
    );
    assert.equal(rotated.size, LOG_ROTATION_BYTES);
  });

  it("limits a game's log in place, so a running game keeps writing to it", async () => {
    const { CompatLog, logsPath, flush } = await load();
    const gameLogPath = path.join(
      logsPath,
      CompatLog.getGameLogFileName("1091500")
    );
    await writeFileOfSize(gameLogPath, LOG_ROTATION_BYTES);
    // A game (umu) holding the log open in append mode.
    const gameFd = fs.openSync(gameLogPath, "a");
    const { ino } = fs.fstatSync(gameFd);

    CompatLog.info("winetricks", "tool output", "1091500");
    await flush();
    fs.writeSync(gameFd, "game output\n");
    fs.closeSync(gameFd);

    const rotated = await fs.promises.stat(
      `${gameLogPath}${ROTATED_LOG_SUFFIX}`
    );
    assert.equal(rotated.size, LOG_ROTATION_BYTES);
    // Same file, emptied: the game's later output is still visible.
    assert.equal((await fs.promises.stat(gameLogPath)).ino, ino);
    const current = await fs.promises.readFile(gameLogPath, "utf8");
    assert.match(current, /tool output\n/);
    assert.match(current, /game output\n$/);
  });

  it("rotates a game's log before umu opens it", async () => {
    const { CompatLog, logsPath } = await load();
    const big = path.join(logsPath, "umu-big.log");
    const small = path.join(logsPath, "umu-small.log");
    await writeFileOfSize(big, LOG_ROTATION_BYTES);
    await writeFileOfSize(small, 1);

    assert.equal(CompatLog.prepareGameLogFile(big), big);
    assert.equal(CompatLog.prepareGameLogFile(small), small);
    assert.equal(
      CompatLog.prepareGameLogFile(path.join(logsPath, "umu-missing.log")),
      path.join(logsPath, "umu-missing.log")
    );

    assert.equal(fs.existsSync(big), false);
    assert.equal(
      (await fs.promises.stat(`${big}${ROTATED_LOG_SUFFIX}`)).size,
      LOG_ROTATION_BYTES
    );
    assert.equal(fs.existsSync(`${small}${ROTATED_LOG_SUFFIX}`), false);
  });

  it("makes game ids safe to use as file names", async () => {
    const { CompatLog } = await load();
    assert.equal(
      CompatLog.getGameLogFileName("../epic/ns:game"),
      "umu-.._epic_ns_game.log"
    );
  });

  it("only reads .log and .txt files inside the logs folder", async () => {
    const { CompatLog } = await load();
    await assert.rejects(
      CompatLog.readLogFile("../secrets.log"),
      /Invalid log file name/
    );
    await assert.rejects(
      CompatLog.readLogFile("script.sh"),
      /Invalid log file name/
    );
  });

  it("reads only new bytes after an offset and restarts after a rotation", async () => {
    const { CompatLog, logsPath } = await load();
    const filePath = path.join(logsPath, "main.log");
    await fs.promises.writeFile(filePath, "first\n");

    const initial = await CompatLog.readLogFile("main.log");
    assert.equal(initial.content, "first\n");

    await fs.promises.appendFile(filePath, "second\n");
    const next = await CompatLog.readLogFile("main.log", initial.nextOffset);
    assert.equal(next.content, "second\n");

    await fs.promises.writeFile(filePath, "new\n");
    const afterRotation = await CompatLog.readLogFile(
      "main.log",
      next.nextOffset
    );
    assert.equal(afterRotation.content, "new\n");
  });

  for (const platform of ["win32", "darwin"] as const) {
    it(`never writes or broadcasts compatibility logs on ${platform}`, async () => {
      const { CompatLog, logsPath, broadcasts, flush } = await load(platform);
      const entry = CompatLog.error("proton-manager", "linux only");
      await flush();

      assert.equal(entry.message, "linux only");
      assert.deepEqual(CompatLog.getEntries(), []);
      assert.deepEqual(broadcasts, []);
      assert.deepEqual(await fs.promises.readdir(logsPath), []);
    });
  }
});
