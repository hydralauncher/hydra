import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { after, describe, it } from "node:test";
import ts from "typescript";
import type { ProtonManager as ProtonManagerClass } from "./proton-manager";
import type { ProtonInstallProgress, UserPreferences } from "@types";

const TOOL_VERSION = "GE-Proton10-4";
const OTHER_VERSION = "GE-Proton10-3";
const ARCHIVE_NAME = `${TOOL_VERSION}.tar.gz`;
const CHECKSUM_NAME = `${TOOL_VERSION}.sha512sum`;
const RELEASES_URL_PART = "api.github.com/repos/GloriousEggroll";
const DOWNLOAD_URL = `https://example.invalid/${ARCHIVE_NAME}`;
const CHECKSUM_URL = `https://example.invalid/${CHECKSUM_NAME}`;
/** Mirrors TEMP_PREFIX in proton-manager.ts. */
const TEMP_PREFIX = ".hydra-proton-tmp-";
const SYSTEM_BINARY_DIRS = ["/usr/bin", "/bin"];

const requireModule = createRequire(import.meta.url);

const transpile = (file: string) =>
  ts.transpileModule(fs.readFileSync(new URL(file, import.meta.url), "utf8"), {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ESNext,
      esModuleInterop: true,
    },
  }).outputText;

const protonPathsSource = transpile("./proton-paths.ts");
const protonManagerSource = transpile("./proton-manager.ts");

const roots: string[] = [];

after(async () => {
  await Promise.all(
    roots.map((root) => fs.promises.rm(root, { recursive: true, force: true }))
  );
});

const createRoot = async () => {
  const root = await fs.promises.mkdtemp(
    path.join(os.tmpdir(), "hydra-proton-manager-")
  );
  roots.push(root);
  return root;
};

/** Creates a folder that passes isValidProtonDirectory(). */
const createProtonBuild = async (toolPath: string, internalName?: string) => {
  await fs.promises.mkdir(toolPath, { recursive: true });
  await fs.promises.writeFile(path.join(toolPath, "proton"), "#!/bin/sh\n");
  await fs.promises.writeFile(path.join(toolPath, "toolmanifest.vdf"), "");
  if (internalName) {
    await fs.promises.writeFile(
      path.join(toolPath, "compatibilitytool.vdf"),
      `"compatibilitytools" { "compat_tools" { "${internalName}" { "display_name" "${internalName}" } } }`
    );
  }
  return toolPath;
};

interface FixtureOptions {
  preferences?: Partial<UserPreferences>;
  fetch?: typeof fetch;
}

const createFixture = async (options: FixtureOptions = {}) => {
  const root = await createRoot();
  const home = path.join(root, "home");
  const userData = path.join(root, "userData");
  await fs.promises.mkdir(home, { recursive: true });

  const compatLog: { level: string; message: string }[] = [];
  const progress: ProtonInstallProgress[] = [];
  const fakeProcess = Object.create(process, {
    platform: { value: "linux" },
    arch: { value: "x64" },
  });

  const systemPath = {
    SystemPath: {
      getPath: (name: string) => (name === "home" ? home : userData),
    },
  };
  const protonPaths: Record<string, unknown> = {};
  new Function("exports", "require", "process", protonPathsSource)(
    protonPaths,
    (name: string) =>
      name === "./system-path" ? systemPath : requireModule(name),
    fakeProcess
  );

  const log =
    (level: string) =>
    (_source: string, message: string): void => {
      compatLog.push({ level, message });
    };

  const modules: Record<string, unknown> = {
    electron: {
      BrowserWindow: {
        getAllWindows: () => [
          {
            isDestroyed: () => false,
            webContents: {
              isDestroyed: () => false,
              send: (channel: string, payload: ProtonInstallProgress) => {
                if (channel === "on-proton-install-progress") {
                  progress.push(payload);
                }
              },
            },
          },
        ],
      },
      shell: { openPath: async () => "" },
    },
    "@main/level": {
      levelKeys: { userPreferences: "userPreferences" },
      db: {
        get: async () => options.preferences ?? null,
        put: async () => undefined,
      },
    },
    "@main/helpers/find-system-binary": {
      findSystemBinary: (name: string) =>
        SYSTEM_BINARY_DIRS.map((dir) => path.join(dir, name)).find((file) =>
          fs.existsSync(file)
        ) ?? null,
    },
    "./compat-log": {
      CompatLog: {
        info: log("info"),
        warn: log("warn"),
        error: log("error"),
      },
    },
    "./logger": { logger: { error: () => {}, warn: () => {} } },
    "./system-path": systemPath,
    "./proton-paths": protonPaths,
    "./flatpak-compatibility-tools": {
      findFlatpakCompatibilityTools: async () => [],
      getFlatpakInstallationRoots: () => [],
    },
    "./steam": { getSteamLibraryFolders: async () => [] },
  };

  const exports: { ProtonManager?: typeof ProtonManagerClass } = {};
  new Function("exports", "require", "process", "fetch", protonManagerSource)(
    exports,
    (name: string) => modules[name] ?? requireModule(name),
    fakeProcess,
    options.fetch ?? (() => assert.fail("unexpected network request"))
  );

  const steamRoot = path.join(home, ".local", "share", "Steam");
  return {
    ProtonManager: exports.ProtonManager!,
    home,
    steamCompatDir: path.join(steamRoot, "compatibilitytools.d"),
    steamCommonDir: path.join(steamRoot, "steamapps", "common"),
    hydraProtonDir: path.join(userData, "tools", "proton"),
    compatLog,
    progress,
  };
};

describe("ProtonManager.listInstalled", () => {
  it("lists a build reached through ~/.steam/steam and ~/.local/share/Steam once", async () => {
    const f = await createFixture();
    await createProtonBuild(path.join(f.steamCompatDir, TOOL_VERSION));
    await fs.promises.mkdir(path.join(f.home, ".steam"), { recursive: true });
    await fs.promises.symlink(
      path.join(f.home, ".local", "share", "Steam"),
      path.join(f.home, ".steam", "steam")
    );

    const tools = await f.ProtonManager.listInstalled();

    assert.equal(tools.length, 1);
    assert.equal(tools[0].name, TOOL_VERSION);
    assert.deepEqual(tools[0].duplicateOf, []);
    assert.equal(tools[0].removable, true);
  });

  it("marks the same build in two folders as duplicates of each other", async () => {
    const f = await createFixture();
    const steamCopy = await createProtonBuild(
      path.join(f.steamCompatDir, TOOL_VERSION),
      TOOL_VERSION
    );
    const hydraCopy = await createProtonBuild(
      path.join(f.hydraProtonDir, TOOL_VERSION),
      TOOL_VERSION
    );
    await createProtonBuild(
      path.join(f.steamCompatDir, OTHER_VERSION),
      OTHER_VERSION
    );

    const tools = await f.ProtonManager.listInstalled();
    const byLocation = new Map(tools.map((tool) => [tool.locationPath, tool]));

    assert.equal(tools.length, 3);
    assert.deepEqual(byLocation.get(steamCopy)?.duplicateOf, [hydraCopy]);
    assert.deepEqual(byLocation.get(hydraCopy)?.duplicateOf, [steamCopy]);
    assert.equal(byLocation.get(hydraCopy)?.source, "hydra");
    assert.deepEqual(
      byLocation.get(path.join(f.steamCompatDir, OTHER_VERSION))?.duplicateOf,
      []
    );
  });

  it("skips unfinished installs and folders that are not Proton builds", async () => {
    const f = await createFixture();
    await createProtonBuild(path.join(f.steamCompatDir, `${TEMP_PREFIX}abc`));
    await fs.promises.mkdir(path.join(f.steamCompatDir, "empty"), {
      recursive: true,
    });

    assert.deepEqual(await f.ProtonManager.listInstalled(), []);
  });

  it("lists Valve's Proton from steamapps/common as not removable", async () => {
    const f = await createFixture();
    await createProtonBuild(path.join(f.steamCommonDir, "Proton 9.0"));

    const [tool] = await f.ProtonManager.listInstalled();

    assert.equal(tool.source, "steam");
    assert.equal(tool.removable, false);
  });
});

describe("ProtonManager.resolveAutoProton", () => {
  const AUTO_MARKER = ".hydra-auto-proton";

  it("gives a new prefix the preferred installed build and records it", async () => {
    const f = await createFixture();
    const build = await createProtonBuild(
      path.join(f.steamCompatDir, TOOL_VERSION)
    );
    const prefix = path.join(f.home, "Games", "new-game");

    const picked = await f.ProtonManager.resolveAutoProton(prefix, {
      remember: true,
    });

    assert.equal(picked, build);
    assert.equal(
      (
        await fs.promises.readFile(path.join(prefix, AUTO_MARKER), "utf8")
      ).trim(),
      build
    );
  });

  it("keeps umu's own Proton for a prefix made before a build was installed", async () => {
    const f = await createFixture();
    await createProtonBuild(path.join(f.steamCompatDir, TOOL_VERSION));
    const prefix = path.join(f.home, "Games", "old-game");
    await fs.promises.mkdir(path.join(prefix, "drive_c"), { recursive: true });

    assert.equal(
      await f.ProtonManager.resolveAutoProton(prefix, { remember: true }),
      null
    );
    assert.equal(fs.existsSync(path.join(prefix, AUTO_MARKER)), false);
  });

  it("keeps the recorded build even after a newer one is installed", async () => {
    const f = await createFixture();
    const recorded = await createProtonBuild(
      path.join(f.steamCompatDir, OTHER_VERSION)
    );
    const prefix = path.join(f.home, "Games", "game");
    await fs.promises.mkdir(path.join(prefix, "drive_c"), { recursive: true });
    await fs.promises.writeFile(path.join(prefix, AUTO_MARKER), recorded);
    await createProtonBuild(path.join(f.steamCompatDir, TOOL_VERSION));

    assert.equal(await f.ProtonManager.resolveAutoProton(prefix), recorded);
  });

  it("only previews the choice when not asked to remember it", async () => {
    const f = await createFixture();
    await createProtonBuild(path.join(f.steamCompatDir, TOOL_VERSION));
    const prefix = path.join(f.home, "Games", "preview");

    await f.ProtonManager.resolveAutoProton(prefix);
    assert.equal(fs.existsSync(prefix), false);
  });
});

describe("ProtonManager.remove", () => {
  it("deletes a build from a folder Hydra manages", async () => {
    const f = await createFixture();
    const toolPath = await createProtonBuild(
      path.join(f.hydraProtonDir, TOOL_VERSION)
    );

    await f.ProtonManager.remove(toolPath);

    assert.equal(fs.existsSync(toolPath), false);
    assert.ok(
      f.compatLog.some((entry) => entry.message === `Removed ${toolPath}`)
    );
  });

  it("removes only the link for a symlinked build, never its target", async () => {
    const f = await createFixture();
    const target = await createProtonBuild(
      path.join(f.steamCommonDir, "Proton 9.0")
    );
    const link = path.join(f.steamCompatDir, "Proton-9-link");
    await fs.promises.mkdir(f.steamCompatDir, { recursive: true });
    await fs.promises.symlink(target, link);

    await f.ProtonManager.remove(link);

    assert.equal(fs.existsSync(link), false);
    assert.equal(fs.existsSync(path.join(target, "proton")), true);
  });

  it("refuses builds outside the folders Hydra manages", async () => {
    const f = await createFixture();
    const valve = await createProtonBuild(
      path.join(f.steamCommonDir, "Proton 9.0")
    );

    await assert.rejects(f.ProtonManager.remove(valve), /not managed by Hydra/);
    await assert.rejects(
      f.ProtonManager.remove(path.join(f.steamCompatDir, "..", "..", "Steam")),
      /not managed by Hydra/
    );
    await assert.rejects(
      f.ProtonManager.remove(f.steamCompatDir),
      /not managed by Hydra/
    );
    assert.equal(fs.existsSync(path.join(valve, "proton")), true);
  });

  it("refuses folders that are not Proton builds", async () => {
    const f = await createFixture();
    const notProton = path.join(f.hydraProtonDir, "documents");
    await fs.promises.mkdir(notProton, { recursive: true });

    await assert.rejects(
      f.ProtonManager.remove(notProton),
      /Not a Proton build/
    );
    assert.equal(fs.existsSync(notProton), true);
  });
});

/** Builds a real GE-Proton style archive: one top-level folder. */
const createArchive = async () => {
  const root = await createRoot();
  await createProtonBuild(path.join(root, TOOL_VERSION), TOOL_VERSION);
  const archivePath = path.join(root, ARCHIVE_NAME);
  const result = spawnSync("tar", [
    "-czf",
    archivePath,
    "-C",
    root,
    TOOL_VERSION,
  ]);
  assert.equal(result.status, 0, String(result.stderr));
  const archive = await fs.promises.readFile(archivePath);
  const sha512 = crypto.createHash("sha512").update(archive).digest("hex");
  return { archive, sha512 };
};

const createRelease = () => ({
  tag_name: TOOL_VERSION,
  html_url: "https://example.invalid/release",
  published_at: "2026-01-01T00:00:00Z",
  prerelease: false,
  draft: false,
  assets: [
    { name: ARCHIVE_NAME, size: 1, browser_download_url: DOWNLOAD_URL },
    { name: CHECKSUM_NAME, size: 1, browser_download_url: CHECKSUM_URL },
  ],
});

const createFetch = (archive: Buffer, checksum: string) => {
  const requests: string[] = [];
  const fakeFetch = async (
    input: string | URL | Request,
    init?: RequestInit
  ) => {
    const url = String(input);
    requests.push(url);
    init?.signal?.throwIfAborted();
    if (url.includes(RELEASES_URL_PART)) {
      return Response.json([createRelease()]);
    }
    if (url === DOWNLOAD_URL) return new Response(new Uint8Array(archive));
    if (url === CHECKSUM_URL) {
      return new Response(`${checksum}  ${ARCHIVE_NAME}\n`);
    }
    return new Response(null, { status: 404 });
  };
  return { fetch: fakeFetch as typeof fetch, requests };
};

const listTempDirs = async (dir: string) =>
  (await fs.promises.readdir(dir).catch(() => [] as string[])).filter((name) =>
    name.startsWith(TEMP_PREFIX)
  );

describe("ProtonManager.install", () => {
  it("downloads, verifies and extracts a build into the chosen folder", async () => {
    const { archive, sha512 } = await createArchive();
    const network = createFetch(archive, sha512);
    const f = await createFixture({
      preferences: { protonInstallTarget: "hydra" },
      fetch: network.fetch,
    });

    const installedPath = await f.ProtonManager.install(
      "ge-proton",
      TOOL_VERSION
    );

    const expected = path.join(f.hydraProtonDir, TOOL_VERSION);
    assert.equal(installedPath, await fs.promises.realpath(expected));
    assert.equal(fs.existsSync(path.join(expected, "proton")), true);
    assert.deepEqual(await listTempDirs(f.hydraProtonDir), []);
    assert.deepEqual(
      [...new Set(f.progress.map((event) => event.stage))],
      ["downloading", "verifying", "extracting", "done"]
    );
    assert.ok(network.requests.includes(CHECKSUM_URL));
    assert.ok(
      f.compatLog.some((entry) => entry.message === "Checksum verified")
    );
    assert.deepEqual(f.ProtonManager.getActiveInstalls(), []);
  });

  it("returns the existing build without downloading it again", async () => {
    const { archive, sha512 } = await createArchive();
    const network = createFetch(archive, sha512);
    const f = await createFixture({ fetch: network.fetch });
    const existing = await createProtonBuild(
      path.join(f.steamCompatDir, TOOL_VERSION),
      TOOL_VERSION
    );

    const installedPath = await f.ProtonManager.install(
      "ge-proton",
      TOOL_VERSION
    );

    assert.equal(installedPath, await fs.promises.realpath(existing));
    assert.equal(network.requests.includes(DOWNLOAD_URL), false);
  });

  it("fails on a checksum mismatch and leaves nothing behind", async () => {
    const { archive } = await createArchive();
    const network = createFetch(archive, "0".repeat(128));
    const f = await createFixture({
      preferences: { protonInstallTarget: "hydra" },
      fetch: network.fetch,
    });

    await assert.rejects(
      f.ProtonManager.install("ge-proton", TOOL_VERSION),
      /Checksum verification failed/
    );

    assert.equal(
      fs.existsSync(path.join(f.hydraProtonDir, TOOL_VERSION)),
      false
    );
    assert.deepEqual(await listTempDirs(f.hydraProtonDir), []);
    const last = f.progress.at(-1);
    assert.equal(last?.stage, "failed");
    assert.equal(last?.message, "Checksum verification failed");
    assert.ok(f.compatLog.some((entry) => entry.level === "error"));
    assert.deepEqual(f.ProtonManager.getActiveInstalls(), []);
  });

  it("reports a failure before the download starts, e.g. an unknown version", async () => {
    const { archive, sha512 } = await createArchive();
    const f = await createFixture({
      fetch: createFetch(archive, sha512).fetch,
    });

    await assert.rejects(
      f.ProtonManager.install("ge-proton", "GE-Proton1-1"),
      /Version GE-Proton1-1 not found/
    );

    assert.deepEqual(f.progress.at(-1), {
      flavor: "ge-proton",
      version: "GE-Proton1-1",
      stage: "failed",
      downloadedBytes: 0,
      totalBytes: 0,
      message: "Version GE-Proton1-1 not found",
    });
    assert.deepEqual(f.ProtonManager.getActiveInstalls(), []);
  });

  it("refuses to start the same install twice at once", async () => {
    const { archive, sha512 } = await createArchive();
    const f = await createFixture({
      preferences: { protonInstallTarget: "hydra" },
      fetch: createFetch(archive, sha512).fetch,
    });

    const first = f.ProtonManager.install("ge-proton", TOOL_VERSION);
    await assert.rejects(
      f.ProtonManager.install("ge-proton", TOOL_VERSION),
      /is already being installed/
    );
    await first;
  });

  it("reports a cancelled install as cancelled, not failed", async () => {
    const { archive, sha512 } = await createArchive();
    const f = await createFixture({
      preferences: { protonInstallTarget: "hydra" },
      fetch: createFetch(archive, sha512).fetch,
    });

    const install = f.ProtonManager.install("ge-proton", TOOL_VERSION);
    assert.equal(
      f.ProtonManager.cancelInstall("ge-proton", TOOL_VERSION),
      true
    );

    await assert.rejects(install, /^Error: cancelled$/);
    assert.equal(f.progress.at(-1)?.stage, "cancelled");
    assert.equal(
      fs.existsSync(path.join(f.hydraProtonDir, TOOL_VERSION)),
      false
    );
    assert.equal(
      f.ProtonManager.cancelInstall("ge-proton", TOOL_VERSION),
      false
    );
  });
});
