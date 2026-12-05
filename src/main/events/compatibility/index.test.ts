import assert from "node:assert/strict";
import fs from "node:fs";
import { describe, it } from "node:test";
import ts from "typescript";

type Handler = (event: unknown, ...args: unknown[]) => unknown;

const LINUX_ONLY_EVENTS = [
  "getProtonManagerState",
  "listInstalledProtonTools",
  "listProtonReleases",
  "installProtonRelease",
  "cancelProtonInstall",
  "getActiveProtonInstalls",
  "removeProtonTool",
  "openProtonFolder",
  "runGameWinecfg",
  "getGameWinetricksCatalog",
  "installGameWinetricksVerbs",
  "openGameWinetricksGui",
  "runExecutableInGamePrefix",
  "killGameWineserver",
  "openGameWinePrefixFolder",
  "getCompatLogEntries",
  "clearCompatLogEntries",
  "listLogFiles",
  "readLogFile",
  "openLogsFolder",
];

const { outputText } = ts.transpileModule(
  fs.readFileSync(new URL("./index.ts", import.meta.url), "utf8"),
  {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ESNext,
    },
  }
);

const load = (
  platform: NodeJS.Platform,
  services: Record<string, Record<string, unknown>> = {}
) => {
  const handlers = new Map<string, Handler>();
  const compatErrors: string[] = [];
  const loggerErrors: string[] = [];
  const modules: Record<string, unknown> = {
    electron: { shell: { openPath: async () => "" } },
    "@main/constants": { logsPath: "/logs" },
    "@main/services": {
      CompatLog: {
        error: (_source: string, message: string) => compatErrors.push(message),
        ...services.CompatLog,
      },
      ProtonManager: { ...services.ProtonManager },
      WineTools: { ...services.WineTools },
      logger: { error: (label: string) => loggerErrors.push(label) },
    },
    "../register-event": {
      registerEvent: (name: string, handler: Handler) => {
        handlers.set(name, handler);
      },
    },
  };
  new Function("exports", "require", "process", outputText)(
    {},
    (name: string) => modules[name] ?? assert.fail(`unexpected import ${name}`),
    { platform }
  );
  return { handlers, compatErrors, loggerErrors };
};

describe("compatibility IPC events", () => {
  it("registers every Proton manager, Wine tools and log handler on Linux", () => {
    const { handlers } = load("linux");
    assert.deepEqual(
      [...handlers.keys()].sort(),
      [...LINUX_ONLY_EVENTS].sort()
    );
  });

  for (const platform of ["win32", "darwin"] as const) {
    it(`registers none of them on ${platform}`, () => {
      assert.equal(load(platform).handlers.size, 0);
    });
  }

  it("returns tool results wrapped as ok", async () => {
    const { handlers } = load("linux", {
      WineTools: { runWinecfg: async () => undefined },
    });
    const result = await handlers.get("runGameWinecfg")!({}, "steam", "123");
    assert.deepEqual(result, { ok: true, data: undefined });
  });

  it("turns a failed tool into { ok: false } and logs it to the activity log", async () => {
    const { handlers, compatErrors, loggerErrors } = load("linux", {
      WineTools: {
        installWinetricksVerbs: async () => {
          throw new Error("winetricks exited with code 1");
        },
      },
    });
    const result = await handlers.get("installGameWinetricksVerbs")!(
      {},
      "steam",
      "123",
      ["vcrun2022"]
    );
    assert.deepEqual(result, {
      ok: false,
      error: "winetricks exited with code 1",
    });
    assert.deepEqual(compatErrors, [
      "winetricks failed: winetricks exited with code 1",
    ]);
    assert.deepEqual(loggerErrors, ["winetricks failed"]);
  });

  it("does not log a cancelled Proton install as an error", async () => {
    const { handlers, compatErrors, loggerErrors } = load("linux", {
      ProtonManager: {
        install: async () => {
          throw new Error("cancelled");
        },
      },
    });
    const result = await handlers.get("installProtonRelease")!(
      {},
      "ge-proton",
      "GE-Proton10-4"
    );
    assert.deepEqual(result, { ok: false, error: "cancelled" });
    assert.equal(compatErrors.length, 0);
    assert.equal(loggerErrors.length, 0);
  });

  it("rejects unknown Proton flavors before reaching the manager", async () => {
    let installs = 0;
    const { handlers } = load("linux", {
      ProtonManager: {
        install: async () => {
          installs++;
          return "/path";
        },
      },
    });
    const result = await handlers.get("installProtonRelease")!(
      {},
      "wine-staging",
      "1.0"
    );
    assert.deepEqual(result, {
      ok: false,
      error: "Unknown Proton flavor: wine-staging",
    });
    assert.equal(installs, 0);
    assert.throws(
      () => handlers.get("cancelProtonInstall")!({}, "../evil", "1.0"),
      /Unknown Proton flavor/
    );
  });
});
