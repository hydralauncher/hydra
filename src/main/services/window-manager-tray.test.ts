import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { mock, test } from "node:test";
import { runInNewContext } from "node:vm";
import ts from "typescript";

const game = {
  shop: "steam",
  objectId: "42",
  title: "Sample game",
  executablePath: "/games/Sample Game.exe",
  lastTimePlayed: 100,
};

const { outputText } = ts.transpileModule(
  readFileSync(
    new URL("./window-manager.ts", import.meta.url),
    "utf8"
  ).replaceAll("import.meta.env", "viteEnv"),
  {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2022,
    },
  }
);

type TrayItem = { label?: string; click?: () => Promise<void> };
type Launch = (shop: string, objectId: string) => Promise<void>;

async function createTray(platform: "linux" | "win32", launch: Launch) {
  const listeners = new Map<string, () => Promise<void>>();
  const openedPaths: string[] = [];
  const launchErrors: unknown[] = [];
  let items: TrayItem[] = [];

  class Tray {
    addListener(event: string, listener: () => Promise<void>) {
      listeners.set(event, listener);
    }

    setContextMenu(menu: TrayItem[]) {
      items = menu;
    }

    popUpContextMenu(menu: TrayItem[]) {
      items = menu;
    }

    setToolTip = mock.fn();
  }

  const dependencies: Record<string, unknown> = {
    "@main/level": {
      gamesSublevel: { values: () => ({ all: async () => [game] }) },
    },
    electron: {
      Tray,
      Menu: { buildFromTemplate: (menu: TrayItem[]) => menu },
      nativeTheme: { on: mock.fn() },
      shell: { openPath: (path: string) => openedPaths.push(path) },
    },
    i18next: { t: (key: string) => key },
    "lodash-es": { orderBy: (games: unknown[]) => games },
    "./logger": {
      logger: {
        error: (_message: string, error: unknown) => launchErrors.push(error),
      },
    },
  };
  const exports = {} as {
    WindowManager: {
      createSystemTray: (language: string, launch: Launch) => Promise<void>;
    };
  };
  runInNewContext(outputText, {
    exports,
    process: { platform, env: {} },
    require: (name: string) => dependencies[name] ?? {},
    viteEnv: {},
  });

  await exports.WindowManager.createSystemTray("en", launch);
  if (platform === "win32") {
    await listeners.get("right-click")?.();
  }
  const click = items.find(({ label }) => label === game.title)?.click;
  assert.ok(click);
  return { click, launchErrors, openedPaths };
}

test("Linux system tray runs recently played games through Hydra", async () => {
  const launches: Array<[string, string]> = [];
  const tray = await createTray("linux", async (shop, objectId) => {
    launches.push([shop, objectId]);
  });

  await tray.click();

  assert.deepEqual(launches, [[game.shop, game.objectId]]);
  assert.deepEqual(tray.openedPaths, []);
});

test("Linux system tray logs launch failures", async () => {
  const error = new Error("Launch failed");
  const tray = await createTray("linux", async () => {
    throw error;
  });

  await tray.click();

  assert.deepEqual(tray.launchErrors, [error]);
  assert.deepEqual(tray.openedPaths, []);
});

test("Windows system tray continues to open the executable directly", async () => {
  const tray = await createTray("win32", async () => {
    assert.fail("Windows should open the executable through the shell");
  });

  await tray.click();

  assert.deepEqual(tray.openedPaths, [game.executablePath]);
});
