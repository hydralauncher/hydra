import assert from "node:assert/strict";
import { EventEmitter } from "node:events";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { after, describe, it } from "node:test";
import ts from "typescript";
import type { WineTools as WineToolsClass } from "./wine-tools";

const SHOP = "steam";
const OBJECT_ID = "1091500";
const UMU_COMMAND = "umu-run";
const WINESERVER_NOT_RUNNING_STATUS = 1;
const FAILED_EXIT_CODE = 1;
const WINESERVER_FAILURE_STATUS = 2;

const requireModule = createRequire(import.meta.url);
const { outputText } = ts.transpileModule(
  fs.readFileSync(new URL("./wine-tools.ts", import.meta.url), "utf8"),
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

/** What the fake winetricks process does once spawned. */
type ChildBehaviour =
  | { exitCode: number | null; stdout?: string }
  | { error: Error };

interface FixtureOptions {
  platform?: NodeJS.Platform;
  toolExitCode?: number | null;
  children?: ChildBehaviour[];
  epicManaged?: boolean;
  /** undefined: the game has its own Proton build; null: "Auto". */
  gameProtonPath?: null;
  /** What "Auto" resolves to (null: umu's own Proton). */
  autoProtonPath?: string | null;
  umuDefaultPath?: string | null;
}

const createFixture = async (options: FixtureOptions = {}) => {
  const root = await fs.promises.mkdtemp(
    path.join(os.tmpdir(), "hydra-wine-tools-")
  );
  roots.push(root);

  // Proton-CachyOS/GE layout with protonfixes: winetricks runs through umu.
  const protonPath = path.join(root, "GE-Proton10-4");
  const binDir = path.join(protonPath, "files", "bin");
  await fs.promises.mkdir(binDir, { recursive: true });
  await fs.promises.mkdir(path.join(protonPath, "protonfixes"));
  await fs.promises.writeFile(path.join(binDir, "wine"), "");
  const winePrefixPath = path.join(root, "prefix");
  await fs.promises.mkdir(winePrefixPath);

  const compatLog: { level: string; message: string }[] = [];
  const toolRuns: { args: string[]; winePrefixPath: string }[] = [];
  const spawns: { command: string; args: string[]; env: NodeJS.ProcessEnv }[] =
    [];
  const children = [...(options.children ?? [])];

  const log =
    (level: string) =>
    (_source: string, message: string): void => {
      compatLog.push({ level, message });
    };

  const modules: Record<string, unknown> = {
    electron: { shell: { openPath: async () => "" } },
    "@main/level": {
      levelKeys: {
        userPreferences: "userPreferences",
        game: (shop: string, id: string) => `${shop}:${id}`,
      },
      db: { get: async () => null },
      gamesSublevel: {
        get: async () => ({
          winePrefixPath,
          protonPath: options.gameProtonPath === null ? null : protonPath,
          ...(options.epicManaged ? { epicInstallation: {} } : {}),
        }),
      },
    },
    "@main/helpers/find-system-binary": {
      findSystemBinary: (name: string) => `/usr/bin/${name}`,
    },
    "./compat-log": {
      CompatLog: {
        info: log("info"),
        warn: log("warn"),
        error: log("error"),
        createLineWriter: () => ({ write: () => {}, flush: () => {} }),
      },
    },
    "./umu": {
      Umu: {
        isValidProtonPath: () => true,
        preparePrefix: async () => undefined,
        getCommand: (args: string[]) => ({ command: UMU_COMMAND, args }),
        runTool: async (run: { args: string[]; winePrefixPath: string }) => {
          toolRuns.push(run);
          return options.toolExitCode === undefined ? 0 : options.toolExitCode;
        },
      },
    },
    "./wine": {
      Wine: {
        getEffectivePrefixPath: (prefix: string) => prefix,
        validatePrefix: () => true,
      },
    },
    "./proton-manager": {
      ProtonManager: {
        resolveAutoProton: async () => options.autoProtonPath ?? null,
        findUmuDefaultInstalled: async () =>
          options.umuDefaultPath === undefined
            ? protonPath
            : options.umuDefaultPath,
      },
    },
    "./proton-paths": {
      getHeroicWinetricksPaths: () => [],
      getHydraToolsDir: () => path.join(root, "tools"),
    },
    "node:child_process": {
      spawn: (
        command: string,
        args: string[],
        spawnOptions: { env: NodeJS.ProcessEnv }
      ) => {
        spawns.push({ command, args, env: spawnOptions.env });
        const child = Object.assign(new EventEmitter(), {
          stdout: new EventEmitter(),
          stderr: new EventEmitter(),
        });
        const behaviour = children.shift() ?? { exitCode: 0 };
        setImmediate(() => {
          if ("error" in behaviour) {
            child.emit("error", behaviour.error);
            return;
          }
          if (behaviour.stdout) {
            child.stdout.emit("data", Buffer.from(behaviour.stdout));
          }
          child.emit("close", behaviour.exitCode);
        });
        return Object.assign(child, { kill: () => true });
      },
    },
  };

  const exports: { WineTools?: typeof WineToolsClass } = {};
  new Function("exports", "require", "process", outputText)(
    exports,
    (name: string) => modules[name] ?? requireModule(name),
    Object.create(process, {
      platform: { value: options.platform ?? "linux" },
    })
  );

  return {
    WineTools: exports.WineTools!,
    winePrefixPath,
    protonPath,
    compatLog,
    toolRuns,
    spawns,
  };
};

describe("WineTools.runWinecfg", () => {
  it("runs winecfg in the game's prefix and succeeds on exit code 0", async () => {
    const f = await createFixture();

    await f.WineTools.runWinecfg(SHOP, OBJECT_ID);

    assert.deepEqual(
      f.toolRuns.map((run) => run.args),
      [["winecfg"]]
    );
    assert.equal(f.toolRuns[0].winePrefixPath, f.winePrefixPath);
  });

  it("fails when winecfg exits with an error code", async () => {
    const f = await createFixture({ toolExitCode: FAILED_EXIT_CODE });

    await assert.rejects(
      f.WineTools.runWinecfg(SHOP, OBJECT_ID),
      /winecfg exited with code 1/
    );
  });

  it("treats winecfg stopped by a signal (Stop Wine processes) as success", async () => {
    const f = await createFixture({ toolExitCode: null });

    await assert.doesNotReject(f.WineTools.runWinecfg(SHOP, OBJECT_ID));
  });

  for (const platform of ["win32", "darwin"] as const) {
    it(`refuses to run on ${platform}`, async () => {
      const f = await createFixture({ platform });

      await assert.rejects(
        f.WineTools.runWinecfg(SHOP, OBJECT_ID),
        /only available on Linux/
      );
      assert.equal(f.toolRuns.length, 0);
    });
  }

  it("leaves Epic-managed games to the Epic integration", async () => {
    const f = await createFixture({ epicManaged: true });

    await assert.rejects(
      f.WineTools.runWinecfg("epic", OBJECT_ID),
      /Epic-managed games use their own runtime/
    );
  });
});

describe("WineTools.installWinetricksVerbs", () => {
  it("returns true and logs success when winetricks exits with 0", async () => {
    const f = await createFixture({ children: [{ exitCode: 0 }] });

    assert.equal(
      await f.WineTools.installWinetricksVerbs(SHOP, OBJECT_ID, [
        "vcrun2022",
        "corefonts",
      ]),
      true
    );

    assert.equal(f.spawns[0].command, UMU_COMMAND);
    assert.deepEqual(f.spawns[0].args, [
      "winetricks",
      "vcrun2022",
      "corefonts",
    ]);
    assert.equal(f.spawns[0].env.WINEPREFIX, f.winePrefixPath);
    assert.equal(f.spawns[0].env.PROTONPATH, f.protonPath);
    assert.ok(
      f.compatLog.some(
        (entry) =>
          entry.level === "info" &&
          entry.message === "Finished installing vcrun2022, corefonts"
      )
    );
  });

  it("rejects with the exit code when winetricks fails", async () => {
    const f = await createFixture({
      children: [{ exitCode: FAILED_EXIT_CODE }],
    });

    await assert.rejects(
      f.WineTools.installWinetricksVerbs(SHOP, OBJECT_ID, ["vcrun2022"]),
      /winetricks exited with code 1/
    );
    assert.ok(f.compatLog.some((entry) => entry.level === "error"));
  });

  it("rejects when winetricks cannot be started", async () => {
    const f = await createFixture({
      children: [{ error: new Error("spawn umu-run ENOENT") }],
    });

    await assert.rejects(
      f.WineTools.installWinetricksVerbs(SHOP, OBJECT_ID, ["vcrun2022"]),
      /ENOENT/
    );
  });

  it("drops component names that are not plain winetricks verbs", async () => {
    const f = await createFixture({ children: [{ exitCode: 0 }] });

    await f.WineTools.installWinetricksVerbs(SHOP, OBJECT_ID, [
      "vcrun2022",
      "; rm -rf ~",
      "$(reboot)",
    ]);

    assert.deepEqual(f.spawns[0].args, ["winetricks", "vcrun2022"]);
  });

  it("refuses an empty selection without running anything", async () => {
    const f = await createFixture();

    await assert.rejects(
      f.WineTools.installWinetricksVerbs(SHOP, OBJECT_ID, ["--gui && sh"]),
      /No components selected/
    );
    assert.equal(f.spawns.length, 0);
  });

  it("allows one tool per prefix at a time and frees it after a failure", async () => {
    const f = await createFixture({
      children: [{ exitCode: FAILED_EXIT_CODE }, { exitCode: 0 }],
    });

    const first = f.WineTools.installWinetricksVerbs(SHOP, OBJECT_ID, [
      "vcrun2022",
    ]);
    await assert.rejects(
      f.WineTools.installWinetricksVerbs(SHOP, OBJECT_ID, ["corefonts"]),
      /Another tool is already running in this prefix/
    );
    await assert.rejects(first, /exited with code 1/);

    assert.equal(
      await f.WineTools.installWinetricksVerbs(SHOP, OBJECT_ID, ["corefonts"]),
      true
    );
  });
});

describe("WineTools.getWinetricksCatalog", () => {
  it("parses the dlls and fonts lists and reads installed components", async () => {
    const f = await createFixture({
      children: [
        {
          exitCode: 0,
          stdout:
            "vcrun2022          Visual C++ 2015-2022 libraries\nwarning: You are using a 64-bit WINEPREFIX\n------\n",
        },
        { exitCode: 0, stdout: "corefonts          MS core fonts\n" },
      ],
    });
    await fs.promises.writeFile(
      path.join(f.winePrefixPath, "winetricks.log"),
      "vcrun2022\nvcrun2022\n\n"
    );

    const catalog = await f.WineTools.getWinetricksCatalog(SHOP, OBJECT_ID);

    assert.deepEqual(catalog, {
      verbs: [
        {
          name: "vcrun2022",
          description: "Visual C++ 2015-2022 libraries",
          category: "dlls",
        },
        { name: "corefonts", description: "MS core fonts", category: "fonts" },
      ],
      installed: ["vcrun2022"],
    });
  });

  it("returns an empty catalog instead of failing when winetricks errors", async () => {
    const f = await createFixture({
      children: [{ error: new Error("boom") }, { error: new Error("boom") }],
    });

    const catalog = await f.WineTools.getWinetricksCatalog(SHOP, OBJECT_ID);

    assert.deepEqual(catalog, { verbs: [], installed: [] });
  });
});

describe("WineTools.killWineserver", () => {
  it("runs the build's wineserver -k without blocking", async () => {
    const f = await createFixture();

    await f.WineTools.killWineserver(SHOP, OBJECT_ID);
    assert.equal(
      f.spawns[0].command,
      path.join(f.protonPath, "files", "bin", "wineserver")
    );
    assert.deepEqual(f.spawns[0].args, ["-k"]);
    assert.equal(f.spawns[0].env.WINEPREFIX, f.winePrefixPath);
  });

  it("treats 'no wineserver running' as success", async () => {
    const f = await createFixture({
      children: [{ exitCode: WINESERVER_NOT_RUNNING_STATUS }],
    });

    await f.WineTools.killWineserver(SHOP, OBJECT_ID);
    assert.ok(
      f.compatLog.some((entry) => entry.message.startsWith("No Wine processes"))
    );
  });

  it("fails on any other wineserver error", async () => {
    const f = await createFixture({
      children: [{ exitCode: WINESERVER_FAILURE_STATUS }],
    });

    await assert.rejects(
      f.WineTools.killWineserver(SHOP, OBJECT_ID),
      /wineserver exited with 2/
    );
  });

  it("uses umu's own Proton for a prefix that runs on it", async () => {
    const f = await createFixture({ gameProtonPath: null });

    await f.WineTools.killWineserver(SHOP, OBJECT_ID);
    assert.equal(
      f.spawns[0].command,
      path.join(f.protonPath, "files", "bin", "wineserver")
    );
  });

  it("has nothing to stop when umu never installed its Proton", async () => {
    const f = await createFixture({
      gameProtonPath: null,
      umuDefaultPath: null,
    });

    await f.WineTools.killWineserver(SHOP, OBJECT_ID);
    assert.equal(f.spawns.length, 0);
  });
});

describe('WineTools with "Auto" Proton', () => {
  it("runs tools with the same build a launch would pick", async () => {
    const f = await createFixture({
      gameProtonPath: null,
      autoProtonPath: "/proton/GE-Proton10-4",
    });

    await f.WineTools.runWinecfg(SHOP, OBJECT_ID);
    assert.equal(
      (f.toolRuns[0] as { protonPath?: string | null }).protonPath,
      "/proton/GE-Proton10-4"
    );
  });

  it("lets umu pick its own Proton for winetricks", async () => {
    const f = await createFixture({ gameProtonPath: null });

    await f.WineTools.installWinetricksVerbs(SHOP, OBJECT_ID, ["vcrun2022"]);
    assert.equal(f.spawns[0].command, UMU_COMMAND);
    assert.deepEqual(f.spawns[0].args, ["winetricks", "vcrun2022"]);
    assert.equal(f.spawns[0].env.PROTONPATH, undefined);
  });
});

describe("WineTools.ensureWinetricks", () => {
  it("rejects a download that doesn't match the pinned release", async () => {
    const f = await createFixture();
    const originalFetch = globalThis.fetch;
    let requestedUrl = "";
    globalThis.fetch = (async (url: string) => {
      requestedUrl = url;
      return new Response("#!/bin/sh\necho tampered\n");
    }) as typeof fetch;

    try {
      const used = await f.WineTools.ensureWinetricks();
      assert.match(requestedUrl, /\/winetricks\/\d{8}\/src\/winetricks$/);
      assert.equal(used, "/usr/bin/winetricks");
      assert.ok(
        f.compatLog.some((entry) =>
          entry.message.includes("Checksum verification failed")
        )
      );
    } finally {
      globalThis.fetch = originalFetch;
    }
  });
});
