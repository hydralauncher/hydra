import fs from "node:fs";
import crypto from "node:crypto";
import path from "node:path";
import { spawn } from "node:child_process";
import { shell } from "electron";
import { db, gamesSublevel, levelKeys } from "@main/level";
import type {
  GameShop,
  UserPreferences,
  WinetricksCatalog,
  WinetricksVerb,
} from "@types";
import { findSystemBinary } from "@main/helpers/find-system-binary";
import { CompatLog } from "./compat-log";
import { Umu } from "./umu";
import { Wine } from "./wine";
import { ProtonManager } from "./proton-manager";
import { getHeroicWinetricksPaths, getHydraToolsDir } from "./proton-paths";

/**
 * Pinned winetricks release. The script is run with the user's rights, so it
 * is fetched from a fixed tag and checked against this hash, never from the
 * moving master branch. Bump both together.
 */
const WINETRICKS_VERSION = "20260125";
const WINETRICKS_SHA256 =
  "431f82fc74000e6c864409f1d8fb495d696c03928808e3e8acffc45179312a7b";
const WINETRICKS_URL = `https://raw.githubusercontent.com/Winetricks/winetricks/${WINETRICKS_VERSION}/src/winetricks`;
const WINESERVER_KILL_TIMEOUT_MS = 15_000;

export interface GameWineContext {
  gameId: string;
  winePrefixPath: string;
  /** null: the prefix runs with umu's own Proton, exactly as the game does. */
  protonPath: string | null;
}

const WINETRICKS_VERB_NAME = /^[a-z0-9_.+-]+$/i;

/** Parses a "<verb>   <description>" line from `winetricks <category> list`. */
const parseWinetricksListLine = (line: string) => {
  const trimmed = line.trim();
  const separator = trimmed.search(/\s/);
  if (separator <= 0) return null;
  const name = trimmed.slice(0, separator);
  const description = trimmed.slice(separator).trim();
  if (!description || !WINETRICKS_VERB_NAME.test(name)) return null;
  return { name, description };
};

const sha256 = (content: string | Buffer) =>
  crypto.createHash("sha256").update(content).digest("hex");

const getManagedWinetricksPath = () =>
  path.join(getHydraToolsDir(), "winetricks");

const isExecutableFile = (filePath: string) => {
  try {
    return fs.statSync(filePath).isFile();
  } catch {
    return false;
  }
};

const getProtonWineBinDir = (protonPath: string) => {
  for (const candidate of ["files", "dist"]) {
    const binDir = path.join(protonPath, candidate, "bin");
    if (fs.existsSync(path.join(binDir, "wine"))) return binDir;
  }
  return null;
};

export class WineTools {
  private static readonly catalogCache = new Map<string, WinetricksVerb[]>();
  private static readonly busyPrefixes = new Set<string>();
  private static pendingWinetricks: Promise<string> | null = null;

  /** umu exits with null when the tool was stopped by a signal (e.g. "Stop Wine processes"). */
  private static assertToolSucceeded(tool: string, code: number | null) {
    if (code !== null && code !== 0) {
      throw new Error(`${tool} exited with code ${code}`);
    }
  }

  /** Resolves the prefix and Proton build a game's tools should run with. */
  public static async resolveGameContext(
    shop: GameShop,
    objectId: string
  ): Promise<GameWineContext> {
    if (process.platform !== "linux") {
      throw new Error("Wine tools are only available on Linux");
    }

    const game = await gamesSublevel
      .get(levelKeys.game(shop, objectId))
      .catch(() => null);
    if (!game) throw new Error("Game not found");

    if (shop === "epic" && game.epicInstallation) {
      throw new Error(
        "Epic-managed games use their own runtime; open Winetricks from the Epic integration instead"
      );
    }

    const winePrefixPath = Wine.getEffectivePrefixPath(
      game.winePrefixPath,
      objectId
    );
    if (!winePrefixPath) throw new Error("This game has no Wine prefix");

    const protonPath = await this.resolveProtonPath(
      game.protonPath,
      winePrefixPath
    );
    return { gameId: objectId, winePrefixPath, protonPath };
  }

  /**
   * The Proton build a game's prefix runs with, resolved the same way as a
   * launch so the tools never touch the prefix with another build.
   */
  public static async resolveProtonPath(
    gameProtonPath: string | null | undefined,
    winePrefixPath: string
  ): Promise<string | null> {
    if (gameProtonPath && Umu.isValidProtonPath(gameProtonPath)) {
      return gameProtonPath;
    }

    const preferences = await db
      .get<string, UserPreferences | null>(levelKeys.userPreferences, {
        valueEncoding: "json",
      })
      .catch(() => null);
    const defaultProtonPath = preferences?.defaultProtonPath;
    if (defaultProtonPath && Umu.isValidProtonPath(defaultProtonPath)) {
      return defaultProtonPath;
    }

    // The tools create the prefix when it's missing, so record the choice
    // exactly as a launch would.
    return ProtonManager.resolveAutoProton(winePrefixPath, { remember: true });
  }

  /** Creates the prefix with umu-run when it doesn't exist yet. */
  public static async ensurePrefix(context: GameWineContext) {
    let valid = false;
    try {
      valid = Wine.validatePrefix(context.winePrefixPath);
    } catch {
      valid = false;
    }
    if (valid) return;

    CompatLog.info(
      "wine-tools",
      "Prefix does not exist yet, creating it first (this can take a minute)",
      context.gameId
    );
    await Umu.preparePrefix({
      winePrefixPath: context.winePrefixPath,
      protonPath: context.protonPath,
      gameId: context.gameId,
    });
  }

  private static async withPrefixLock<T>(
    context: GameWineContext,
    task: () => Promise<T>
  ): Promise<T> {
    if (this.busyPrefixes.has(context.winePrefixPath)) {
      throw new Error("Another tool is already running in this prefix");
    }
    this.busyPrefixes.add(context.winePrefixPath);
    try {
      return await task();
    } finally {
      this.busyPrefixes.delete(context.winePrefixPath);
    }
  }

  public static async runWinecfg(shop: GameShop, objectId: string) {
    const context = await this.resolveGameContext(shop, objectId);
    await this.ensurePrefix(context);
    const code = await Umu.runTool({
      args: ["winecfg"],
      winePrefixPath: context.winePrefixPath,
      protonPath: context.protonPath,
      gameId: context.gameId,
      logSource: "winecfg",
    });
    this.assertToolSucceeded("winecfg", code);
  }

  public static async runExecutable(
    shop: GameShop,
    objectId: string,
    executablePath: string
  ) {
    if (!isExecutableFile(executablePath)) {
      throw new Error("File not found");
    }
    const context = await this.resolveGameContext(shop, objectId);
    await this.ensurePrefix(context);
    const code = await Umu.runTool({
      args: [executablePath],
      cwd: path.dirname(executablePath),
      winePrefixPath: context.winePrefixPath,
      protonPath: context.protonPath,
      gameId: context.gameId,
      logSource: "wine-tools",
    });
    this.assertToolSucceeded(path.basename(executablePath), code);
  }

  /** Runs `wineserver -k` without blocking the main process. */
  private static runWineserverKill(
    wineserverPath: string,
    winePrefixPath: string
  ) {
    return new Promise<{ code: number | null; signal: NodeJS.Signals | null }>(
      (resolve, reject) => {
        const child = spawn(wineserverPath, ["-k"], {
          env: { ...process.env, WINEPREFIX: winePrefixPath },
          shell: false,
          stdio: "ignore",
        });
        const timeout = setTimeout(
          () => child.kill("SIGKILL"),
          WINESERVER_KILL_TIMEOUT_MS
        );
        child.once("error", (error) => {
          clearTimeout(timeout);
          reject(error);
        });
        child.once("close", (code, signal) => {
          clearTimeout(timeout);
          resolve({ code, signal });
        });
      }
    );
  }

  public static async killWineserver(shop: GameShop, objectId: string) {
    const context = await this.resolveGameContext(shop, objectId);
    // A prefix on umu's own Proton is served by the UMU-Proton build umu
    // installed: wineserver only talks to servers of its own version.
    const protonPath =
      context.protonPath ?? (await ProtonManager.findUmuDefaultInstalled());
    if (!protonPath) {
      CompatLog.info(
        "wine-tools",
        `No Wine processes were running in ${context.winePrefixPath}`,
        objectId
      );
      return;
    }
    const binDir = getProtonWineBinDir(protonPath);
    if (!binDir) throw new Error("wineserver not found in this Proton build");

    let result: { code: number | null; signal: NodeJS.Signals | null };
    try {
      result = await this.runWineserverKill(
        path.join(binDir, "wineserver"),
        context.winePrefixPath
      );
    } catch (error) {
      const reason = error instanceof Error ? error.message : String(error);
      CompatLog.error(
        "wine-tools",
        `Could not stop Wine processes in ${context.winePrefixPath}: ${reason}`,
        objectId
      );
      throw new Error(reason);
    }
    // wineserver -k exits with 1 when no server is running for the prefix.
    if (result.code === 1) {
      CompatLog.info(
        "wine-tools",
        `No Wine processes were running in ${context.winePrefixPath}`,
        objectId
      );
      return;
    }
    if (result.code !== 0) {
      const reason = `wineserver exited with ${result.code ?? "signal " + result.signal}`;
      CompatLog.error(
        "wine-tools",
        `Could not stop Wine processes in ${context.winePrefixPath}: ${reason}`,
        objectId
      );
      throw new Error(reason);
    }
    CompatLog.info(
      "wine-tools",
      `Stopped all Wine processes in ${context.winePrefixPath}`,
      objectId
    );
  }

  public static async openPrefixFolder(shop: GameShop, objectId: string) {
    const context = await this.resolveGameContext(shop, objectId);
    const target = fs.existsSync(path.join(context.winePrefixPath, "drive_c"))
      ? path.join(context.winePrefixPath, "drive_c")
      : context.winePrefixPath;
    const error = await shell.openPath(target);
    if (error) throw new Error(error);
  }

  /* ---------------------------------------------------------------------- */
  /* Winetricks (mirrors Heroic's backend/tools Winetricks)                  */
  /* ---------------------------------------------------------------------- */

  /**
   * Hydra keeps its own pinned, verified copy of winetricks (like Heroic),
   * so neither winetricks nor protontricks has to be installed system-wide.
   */
  public static ensureWinetricks(): Promise<string> {
    // Startup and a tool request can both ask for winetricks; share one
    // download so they never write the same temporary file at once.
    this.pendingWinetricks ??= this.refreshWinetricks().finally(() => {
      this.pendingWinetricks = null;
    });
    return this.pendingWinetricks;
  }

  private static async refreshWinetricks(): Promise<string> {
    const managedPath = getManagedWinetricksPath();
    const managedCopy = await fs.promises
      .readFile(managedPath)
      .catch(() => null);
    if (managedCopy && sha256(managedCopy) === WINETRICKS_SHA256) {
      return managedPath;
    }

    try {
      CompatLog.info(
        "winetricks",
        `Downloading Winetricks ${WINETRICKS_VERSION}`
      );
      const response = await fetch(WINETRICKS_URL, {
        headers: { "User-Agent": "Hydra-Launcher" },
      });
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      const script = Buffer.from(await response.arrayBuffer());
      if (sha256(script) !== WINETRICKS_SHA256) {
        throw new Error("Checksum verification failed");
      }

      await fs.promises.mkdir(path.dirname(managedPath), { recursive: true });
      const tempPath = `${managedPath}.download`;
      await fs.promises.writeFile(tempPath, script, { mode: 0o755 });
      await fs.promises.rename(tempPath, managedPath);
      this.catalogCache.clear();
      return managedPath;
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      const fallback =
        getHeroicWinetricksPaths().find(isExecutableFile) ??
        findSystemBinary("winetricks");
      if (fallback) {
        CompatLog.warn(
          "winetricks",
          `Error downloading Winetricks (${message}), using ${fallback}`
        );
        return fallback;
      }
      throw new Error(`Error downloading Winetricks: ${message}`);
    }
  }

  /**
   * Builds the winetricks invocation. Like Heroic, Proton builds that ship
   * protonfixes (Proton-CachyOS, GE-Proton, UMU-Proton) run winetricks through
   * `umu-run winetricks …` inside the Steam Runtime; other builds run Hydra's
   * winetricks script directly with the build's wine binaries.
   */
  private static async getWinetricksInvocation(
    context: GameWineContext,
    args: string[]
  ) {
    const gui = args.includes("--gui");
    const baseEnv: NodeJS.ProcessEnv = {
      ...process.env,
      WINEPREFIX: context.winePrefixPath,
      GAMEID: gui ? "winetricks-gui" : "umu-0",
      UMU_RUNTIME_UPDATE: "0",
      WINETRICKS_LATEST_VERSION_CHECK: "disabled",
    };
    const umuInvocation = (env: NodeJS.ProcessEnv) => {
      const umuArgs = args.filter((arg) => arg !== "-q" && arg !== "--gui");
      const { command, args: commandArgs } = Umu.getCommand(
        gui ? ["", ...umuArgs] : ["winetricks", ...umuArgs]
      );
      return { command, args: commandArgs, env };
    };

    // umu's own Proton (UMU-Proton) ships protonfixes: let umu pick it.
    if (!context.protonPath) return umuInvocation(baseEnv);

    const binDir = getProtonWineBinDir(context.protonPath);
    if (!binDir) {
      throw new Error(
        `${path.basename(context.protonPath)} does not contain a Wine build`
      );
    }

    const useUmu = fs.existsSync(path.join(context.protonPath, "protonfixes"));
    const wine64 = path.join(binDir, "wine64");

    const env: NodeJS.ProcessEnv = {
      ...baseEnv,
      PATH: `${binDir}:${process.env.PATH ?? ""}`,
      PROTONPATH: context.protonPath,
    };

    if (useUmu) return umuInvocation(env);

    const winetricksPath = await this.ensureWinetricks();
    return {
      command: winetricksPath,
      args,
      env: {
        ...env,
        WINE: path.join(binDir, "wine"),
        WINE64: fs.existsSync(wine64) ? wine64 : path.join(binDir, "wine"),
        WINESERVER: path.join(binDir, "wineserver"),
        WINELOADER: path.join(binDir, "wine"),
      },
    };
  }

  /** Heroic's Winetricks.checkDependencies(). */
  private static checkDependencies(gameId: string) {
    for (const dependency of ["7z", "cabextract", "zenity", "unzip", "curl"]) {
      if (!findSystemBinary(dependency)) {
        CompatLog.warn(
          "winetricks",
          `${dependency} not installed! Winetricks might fail to install some packages or even open`,
          gameId
        );
      }
    }
  }

  private static runWinetricks(
    context: GameWineContext,
    args: string[],
    options: { captureOutput?: boolean; detached?: boolean } = {}
  ) {
    return new Promise<{ code: number | null; output: string }>(
      (resolve, reject) => {
        void this.getWinetricksInvocation(context, args)
          .then(({ command, args: commandArgs, env }) => {
            if (!options.captureOutput) {
              CompatLog.info(
                "winetricks",
                `Running winetricks ${args.join(" ")}`,
                context.gameId
              );
            }

            const writer = CompatLog.createLineWriter(
              "winetricks",
              context.gameId,
              "info"
            );
            const child = spawn(command, commandArgs, {
              env,
              shell: false,
              detached: options.detached,
              stdio: ["ignore", "pipe", "pipe"],
            });
            let output = "";

            child.stdout?.on("data", (chunk: Buffer) => {
              if (options.captureOutput) output += chunk.toString();
              else writer.write(chunk);
            });
            child.stderr?.on("data", (chunk: Buffer) => {
              if (!options.captureOutput) writer.write(chunk);
            });
            child.once("error", (error) => {
              writer.flush();
              CompatLog.error(
                "winetricks",
                `Winetricks returned the following error during execution: ${error.message}`,
                context.gameId
              );
              reject(error);
            });
            child.once("close", (code) => {
              writer.flush();
              resolve({ code, output });
            });
          })
          .catch(reject);
      }
    );
  }

  /** Heroic's listInstalled(): reads <prefix>/winetricks.log. */
  private static async listInstalledComponents(winePrefixPath: string) {
    const log = await fs.promises
      .readFile(path.join(winePrefixPath, "winetricks.log"), "utf8")
      .catch(() => "");
    return [
      ...new Set(
        log
          .split("\n")
          .map((line) => line.trim())
          .filter(Boolean)
      ),
    ];
  }

  public static async getWinetricksCatalog(
    shop: GameShop,
    objectId: string
  ): Promise<WinetricksCatalog> {
    const context = await this.resolveGameContext(shop, objectId);
    const cacheKey = context.protonPath ?? "umu-default";

    let verbs = this.catalogCache.get(cacheKey);
    if (!verbs) {
      await this.ensurePrefix(context);
      const parsed: WinetricksVerb[] = [];
      // Heroic lists dlls and fonts. Run one at a time: the first call may
      // still be downloading winetricks itself.
      for (const category of ["dlls", "fonts"] as const) {
        const listing = this.runWinetricks(context, [category, "list"], {
          captureOutput: true,
        }).catch(() => ({ output: "" }));
        const { output } = await listing; // NOSONAR: sequential on purpose

        for (const line of output.split("\n")) {
          const verb = parseWinetricksListLine(line);
          if (verb) parsed.push({ ...verb, category });
        }
      }
      verbs = parsed;
      if (verbs.length) this.catalogCache.set(cacheKey, verbs);
    }

    return {
      verbs,
      installed: await this.listInstalledComponents(context.winePrefixPath),
    };
  }

  public static async installWinetricksVerbs(
    shop: GameShop,
    objectId: string,
    verbs: string[]
  ): Promise<boolean> {
    const safeVerbs = verbs.filter((verb) => /^[a-z0-9_.+=-]+$/i.test(verb));
    if (!safeVerbs.length) throw new Error("No components selected");

    const context = await this.resolveGameContext(shop, objectId);
    return this.withPrefixLock(context, async () => {
      await this.ensurePrefix(context);
      this.checkDependencies(objectId);

      const { code } = await this.runWinetricks(context, ["-q", ...safeVerbs]);
      if (code === 0) {
        CompatLog.info(
          "winetricks",
          `Finished installing ${safeVerbs.join(", ")}`,
          objectId
        );
        return true;
      }
      CompatLog.error(
        "winetricks",
        `winetricks exited with code ${code}; check the lines above for the cause`,
        objectId
      );
      // Throw so the renderer gets { ok: false } instead of reporting "Done".
      throw new Error(`winetricks exited with code ${code}`);
    });
  }

  /** Opens the winetricks GUI (Heroic: `-q --gui`). */
  public static async openWinetricksGui(shop: GameShop, objectId: string) {
    const context = await this.resolveGameContext(shop, objectId);
    await this.ensurePrefix(context);
    this.checkDependencies(objectId);
    await this.runWinetricks(context, ["-q", "--gui"]);
  }
}
