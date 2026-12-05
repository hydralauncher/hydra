import fs from "node:fs";
import path from "node:path";
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { app } from "electron";
import { is } from "@electron-toolkit/utils";
import { SystemPath } from "./system-path";
import { logsPath } from "@main/constants";
import { logger } from "./logger";
import type { ProtonVersion } from "@types";
import { resolveLaunchCommand } from "@main/helpers/resolve-launch-command";
import { evaluateUmuPrefixPreparation } from "./umu-prefix-preparation";
import { Wine } from "./wine";
import { getSteamLibraryFolders } from "./steam";
import { UmuUpdater } from "./umu-updater";
import {
  UmuEarlyExitError,
  observeUmuLaunch,
  watchUmuSetup,
  type UmuStatusListener,
} from "./umu-launch-monitor";
import { getFileSize } from "./umu-output-monitor";
import { spawnSupervisedUmu } from "./umu-supervised-process";
import { EPIC_LINUX_MANAGED_UMU_MAX_BYTES } from "./epic/linux-runtime-constants.js";
import supervisedRuntimeManifest from "../../shared/epic-linux-runtime-manifest.json";
export type { UmuProcessHandle } from "./umu-supervised-process";
import {
  getDirectoryIdentity,
  getHeroicProtonDirs,
  getHydraProtonDir,
  getSteamCompatibilityToolDirs,
  getSteamRoots,
} from "./proton-paths";
import { CompatLog } from "./compat-log";
import {
  findFlatpakCompatibilityTools,
  getFlatpakInstallationRoots,
} from "./flatpak-compatibility-tools";

export type { UmuStatus } from "./umu-launch-monitor";

const isValidProtonDirectory = (directoryPath: string) => {
  const protonFilePath = path.join(directoryPath, "proton");
  const toolManifestPath = path.join(directoryPath, "toolmanifest.vdf");

  return fs.existsSync(protonFilePath) && fs.existsSync(toolManifestPath);
};

const getVersionName = (directoryPath: string) => {
  return path.basename(directoryPath);
};

const getSharedUmuLogPath = () => path.join(logsPath, "umu.log");

const getUmuLogPath = (gameId?: string | null) =>
  gameId
    ? path.join(logsPath, `umu-${gameId.replaceAll(/[^\w.-]/g, "_")}.log`)
    : getSharedUmuLogPath();

const appendUmuLogHeader = (umuLogPath: string, header: string) => {
  fs.appendFileSync(umuLogPath, header);
  const sharedLogPath = getSharedUmuLogPath();
  if (umuLogPath !== sharedLogPath) {
    fs.appendFileSync(
      sharedLogPath,
      `${header.trimEnd()}\nOutput: ${path.basename(umuLogPath)}\n`
    );
  }
};

const getBundledUmuBinaryPath = () =>
  app.isPackaged
    ? path.join(process.resourcesPath, "umu-run")
    : path.join(__dirname, "..", "..", "binaries", "umu", "umu-run");

const getUmuBinaryPath = () =>
  UmuUpdater.getManagedBinaryPath() ?? getBundledUmuBinaryPath();

const parsePythonVersion = (versionText: string): [number, number] | null => {
  const match = versionText.trim().match(/^(\d+)\.(\d+)$/);
  if (!match) return null;

  return [Number(match[1]), Number(match[2])];
};

const hasSupportedPythonVersion = (version: [number, number]) => {
  const [major, minor] = version;
  return major > 3 || (major === 3 && minor >= 10);
};

const getCompatiblePythonPath = (): string | null => {
  const candidates = [
    process.env.HYDRA_UMU_PYTHON,
    "/usr/bin/python3",
    "python3",
  ]
    .filter((value): value is string => Boolean(value))
    .filter((value, index, arr) => arr.indexOf(value) === index);

  for (const candidate of candidates) {
    try {
      const result = spawnSync(
        candidate,
        [
          "-c",
          "import sys; print(f'{sys.version_info[0]}.{sys.version_info[1]}')",
        ],
        {
          stdio: ["ignore", "pipe", "ignore"],
          encoding: "utf8",
          shell: false,
        }
      );

      if (result.status !== 0) continue;

      const version = parsePythonVersion(result.stdout);
      if (!version || !hasSupportedPythonVersion(version)) continue;

      return candidate;
    } catch {
      continue;
    }
  }

  return null;
};

const ensureExecutablePermission = (binaryPath: string) => {
  if (process.platform === "win32") return;

  try {
    const currentMode = fs.statSync(binaryPath).mode;
    const hasAnyExecuteBit = (currentMode & 0o111) !== 0;

    if (!hasAnyExecuteBit) {
      fs.chmodSync(binaryPath, 0o755);
    }
  } catch (error) {
    logger.warn("Failed to ensure umu-run executable permission", {
      binaryPath,
      error,
    });
  }
};

const shellQuote = (value: string) => `'${value.replaceAll("'", "'\\''")}'`;

interface UmuLaunchEnvOptions {
  gameId?: string | null;
  winePrefixPath?: string | null;
  protonPath?: string | null;
  useMangohud?: boolean;
}

const buildUmuLaunchEnv = (
  options?: UmuLaunchEnvOptions
): Record<string, string> => {
  const env: Record<string, string> = { PROTON_LOG: "1" };
  if (options?.gameId) env.GAMEID = `umu-${options.gameId}`;
  if (options?.winePrefixPath) env.WINEPREFIX = options.winePrefixPath;
  if (options?.protonPath) env.PROTONPATH = options.protonPath;
  if (options?.useMangohud) env.MANGOHUD = "1";
  return env;
};

const formatLaunchCommand = (
  env: Record<string, string>,
  command: string,
  args: string[]
) =>
  [
    ...Object.entries(env).map(([key, value]) => `${key}=${shellQuote(value)}`),
    shellQuote(command),
    ...args.map(shellQuote),
  ].join(" ");

const describeLaunch = (
  executablePath: string,
  options?: { protonPath?: string | null; winePrefixPath?: string | null }
) => {
  const proton = options?.protonPath
    ? path.basename(options.protonPath)
    : "umu default Proton";
  const prefix = options?.winePrefixPath
    ? " (prefix: " + options.winePrefixPath + ")"
    : "";
  return `Launching ${path.basename(executablePath)} with ${proton}${prefix}`;
};

export class Umu {
  private static readonly supervisedFallbacks = new Set<string>();
  /** Authenticated integrations use a bounded, private process API. */
  public static launchSupervised = spawnSupervisedUmu;

  /** Only the bundled version has a validated bootstrap protocol today. */
  public static getSupervisedBinaryPath() {
    return getBundledUmuBinaryPath();
  }

  public static getSupervisedRuntime() {
    const managed = UmuUpdater.getManagedBinaryPath();
    const allowed = supervisedRuntimeManifest.umu
      .compatibleManagedRuntimes as Array<{ version: string; sha256: string }>;
    if (managed) {
      const version = path.basename(path.dirname(managed));
      const contract = allowed.find((entry) => entry.version === version);
      if (contract) {
        const info = fs.statSync(managed);
        if (
          info.isFile() &&
          info.size <= EPIC_LINUX_MANAGED_UMU_MAX_BYTES &&
          createHash("sha256")
            .update(fs.readFileSync(managed))
            .digest("hex") === contract.sha256
        )
          return { binaryPath: managed, ...contract };
      }
      if (!this.supervisedFallbacks.has(version)) {
        this.supervisedFallbacks.add(version);
        logger.info("Using bundled UMU for managed integrations", {
          version: supervisedRuntimeManifest.umu.version,
          reason: "protocol-not-validated",
        });
      }
    }
    return {
      binaryPath: getBundledUmuBinaryPath(),
      version: supervisedRuntimeManifest.umu.version,
      sha256: supervisedRuntimeManifest.umu.sha256,
    };
  }

  public static isValidProtonPath(protonPath: string) {
    return isValidProtonDirectory(protonPath);
  }

  public static async getInstalledProtonVersions(): Promise<ProtonVersion[]> {
    const homePath = SystemPath.getPath("home");
    const steamRoots = getSteamRoots(homePath);
    const libraryFolders = await getSteamLibraryFolders().catch(() => []);

    const steamCommonPaths = [
      ...new Set(
        [...steamRoots, ...libraryFolders].map((root) =>
          path.join(root, "steamapps", "common")
        )
      ),
    ];
    const compatibilityToolPaths: Array<{
      path: string;
      source: NonNullable<ProtonVersion["source"]>;
    }> = [
      ...getSteamCompatibilityToolDirs(homePath).map((toolPath) => ({
        path: toolPath,
        source: "compatibility_tools" as const,
      })),
      ...getHeroicProtonDirs(homePath).map((toolPath) => ({
        path: toolPath,
        source: "heroic" as const,
      })),
      { path: getHydraProtonDir(), source: "hydra" as const },
    ];

    const versions: ProtonVersion[] = [];

    for (const steamCommonPath of steamCommonPaths) {
      if (!fs.existsSync(steamCommonPath)) {
        continue;
      }

      const steamCommonEntries = await fs.promises
        .readdir(steamCommonPath, { withFileTypes: true })
        .catch(() => [] as fs.Dirent[]);

      for (const entry of steamCommonEntries) {
        if (!entry.isDirectory() || !entry.name.startsWith("Proton")) {
          continue;
        }

        const candidatePath = path.join(steamCommonPath, entry.name);

        if (!isValidProtonDirectory(candidatePath)) {
          continue;
        }

        const realPath = await fs.promises.realpath(candidatePath);

        versions.push({
          name: getVersionName(realPath),
          path: realPath,
          source: "steam",
        });
      }
    }

    for (const {
      path: compatibilityToolPath,
      source,
    } of compatibilityToolPaths) {
      if (!fs.existsSync(compatibilityToolPath)) {
        continue;
      }

      const compatibilityToolEntries = await fs.promises
        .readdir(compatibilityToolPath, { withFileTypes: true })
        .catch(() => [] as fs.Dirent[]);

      for (const entry of compatibilityToolEntries) {
        if (!entry.isDirectory()) {
          continue;
        }

        const candidatePath = path.join(compatibilityToolPath, entry.name);

        if (!isValidProtonDirectory(candidatePath)) {
          continue;
        }

        const realPath = await fs.promises.realpath(candidatePath);

        const isFlatpakHeroic =
          source === "heroic" &&
          compatibilityToolPath.includes("com.heroicgameslauncher.hgl");
        versions.push({
          name: isFlatpakHeroic
            ? `${getVersionName(candidatePath)} (Heroic Flatpak)`
            : getVersionName(candidatePath),
          path: realPath,
          source,
        });
      }
    }

    const flatpakTools = await findFlatpakCompatibilityTools(
      getFlatpakInstallationRoots(homePath),
      isValidProtonDirectory
    ).catch(() => []);

    for (const tool of flatpakTools) {
      versions.push({ ...tool, source: "compatibility_tools" });
    }

    const uniqueVersions = new Map<string, ProtonVersion>();

    const identities = await Promise.all(
      versions.map((version) => getDirectoryIdentity(version.path))
    );
    versions.forEach((version, index) => {
      const identity = identities[index];
      if (!uniqueVersions.has(identity)) uniqueVersions.set(identity, version);
    });

    return Array.from(uniqueVersions.values()).sort((a, b) =>
      a.name.localeCompare(b.name)
    );
  }

  public static async preparePrefix(options: {
    winePrefixPath: string;
    protonPath?: string | null;
    gameId?: string | null;
    onStatus?: UmuStatusListener;
  }): Promise<void> {
    const umuLogPath = CompatLog.prepareGameLogFile(
      getUmuLogPath(options.gameId)
    );
    const umuBinaryPath = getUmuBinaryPath();
    const pythonPath = getCompatiblePythonPath();
    const command = pythonPath ?? umuBinaryPath;
    const args = pythonPath
      ? [umuBinaryPath, "createprefix"]
      : ["createprefix"];
    const launchEnv = {
      PROTON_LOG: "1",
      WINEPREFIX: options.winePrefixPath,
      ...(options.gameId ? { GAMEID: `umu-${options.gameId}` } : {}),
      ...(options.protonPath ? { PROTONPATH: options.protonPath } : {}),
    };

    fs.mkdirSync(path.dirname(umuLogPath), { recursive: true });
    fs.mkdirSync(path.dirname(options.winePrefixPath), { recursive: true });
    ensureExecutablePermission(umuBinaryPath);
    appendUmuLogHeader(
      umuLogPath,
      `\n[${new Date().toISOString()}] Preparing Wine prefix with umu-run\n`
    );

    CompatLog.info(
      "umu",
      `Preparing Wine prefix at ${options.winePrefixPath} using ${
        options.protonPath ??
        "umu default Proton (UMU-Proton, downloaded on first use)"
      }`,
      options.gameId
    );

    logger.info("Preparing Wine prefix with umu-run", {
      command,
      args,
      env: launchEnv,
      umuLogPath,
    });

    await new Promise<void>((resolve, reject) => {
      const shouldPipeToTerminal = is.dev;
      const logFileDescriptor = shouldPipeToTerminal
        ? null
        : fs.openSync(umuLogPath, "a");
      let settled = false;
      const setupWatcher = watchUmuSetup(
        shouldPipeToTerminal ? null : umuLogPath,
        options.onStatus
      );

      const closeLogFileDescriptor = () => {
        if (!settled && logFileDescriptor !== null) {
          fs.closeSync(logFileDescriptor);
        }
      };
      const finish = (callback: () => void) => {
        if (settled) return;
        closeLogFileDescriptor();
        settled = true;
        callback();
      };
      const child = spawn(command, args, {
        detached: false,
        stdio: shouldPipeToTerminal
          ? "inherit"
          : ["ignore", logFileDescriptor, logFileDescriptor],
        shell: false,
        cwd: SystemPath.getPath("home"),
        env: {
          ...process.env,
          ...launchEnv,
        },
      });

      child.once("error", (error) => {
        setupWatcher.complete();
        CompatLog.error(
          "umu",
          `Could not start umu-run: ${error.message}`,
          options.gameId
        );
        finish(() => {
          logger.error("Failed to start umu-run prefix preparation", {
            errorName: error.name,
            errorMessage: error.message,
            umuLogPath,
          });
          reject(error);
        });
      });
      child.once("close", (code, signal) => {
        const setup = setupWatcher.complete();
        finish(() => {
          let prefixValid = false;

          try {
            prefixValid = Wine.validatePrefix(options.winePrefixPath);
          } catch {
            prefixValid = false;
          }

          const evaluation = evaluateUmuPrefixPreparation(
            code,
            signal,
            prefixValid
          );
          if (evaluation.success) {
            CompatLog.info("umu", "Wine prefix is ready", options.gameId);
            if (evaluation.acceptedNonZeroExit) {
              logger.warn(
                "umu-run returned a non-zero exit after preparing a valid prefix",
                {
                  code,
                  signal,
                  prefixValid,
                  umuLogPath,
                }
              );
            }
            resolve();
            return;
          }

          const errorMessage = setup.failureMessage
            ? `${evaluation.errorMessage}: ${setup.failureMessage}`
            : evaluation.errorMessage;
          CompatLog.error(
            "umu",
            `Prefix preparation failed: ${errorMessage} (see ${path.basename(umuLogPath)})`,
            options.gameId
          );
          logger.error("umu-run failed to prepare a valid Wine prefix", {
            code,
            signal,
            prefixValid,
            umuLogPath,
            errorMessage,
          });
          reject(new Error(errorMessage));
        });
      });
    });
  }

  /** Command + args to invoke umu-run (through Python when available). */
  public static getCommand(args: string[]) {
    const umuBinaryPath = getUmuBinaryPath();
    ensureExecutablePermission(umuBinaryPath);
    const pythonPath = getCompatiblePythonPath();
    return pythonPath
      ? { command: pythonPath, args: [umuBinaryPath, ...args] }
      : { command: umuBinaryPath, args };
  }

  /**
   * Runs a Wine tool (winecfg, regedit, an installer…) inside a prefix through
   * umu-run, streaming its output to the compatibility log. Resolves with the
   * exit code once the process ends.
   */
  public static runTool(options: {
    args: string[];
    winePrefixPath: string;
    protonPath?: string | null;
    gameId?: string | null;
    cwd?: string;
    logSource: "winecfg" | "wine-tools";
    onSpawn?: (pid: number | undefined) => void;
  }): Promise<number | null> {
    const umuBinaryPath = getUmuBinaryPath();
    const pythonPath = getCompatiblePythonPath();
    const command = pythonPath ?? umuBinaryPath;
    const args = pythonPath ? [umuBinaryPath, ...options.args] : options.args;
    const env = {
      ...process.env,
      WINEPREFIX: options.winePrefixPath,
      GAMEID: options.gameId ? `umu-${options.gameId}` : "umu-default",
      ...(options.protonPath ? { PROTONPATH: options.protonPath } : {}),
    };

    ensureExecutablePermission(umuBinaryPath);
    CompatLog.info(
      options.logSource,
      `Running ${options.args.join(" ")} with ${
        options.protonPath
          ? path.basename(options.protonPath)
          : "umu default Proton"
      } in ${options.winePrefixPath}`,
      options.gameId
    );

    return new Promise((resolve, reject) => {
      const writer = CompatLog.createLineWriter(
        options.logSource,
        options.gameId
      );
      const child = spawn(command, args, {
        cwd: options.cwd ?? SystemPath.getPath("home"),
        env,
        shell: false,
        stdio: ["ignore", "pipe", "pipe"],
      });

      child.stdout?.on("data", writer.write);
      child.stderr?.on("data", writer.write);
      child.once("spawn", () => options.onSpawn?.(child.pid));
      child.once("error", (error) => {
        writer.flush();
        CompatLog.error(
          options.logSource,
          `Could not start umu-run: ${error.message}`,
          options.gameId
        );
        reject(error);
      });
      child.once("close", (code, signal) => {
        writer.flush();
        const level = code === 0 ? "info" : "warn";
        CompatLog.add(
          level,
          options.logSource,
          `${options.args[0]} exited (code=${code ?? "null"}${signal ? ", signal=" + signal : ""})`,
          options.gameId
        );
        resolve(code);
      });
    });
  }

  public static async launchExecutable(
    executablePath: string,
    launchParameters: string[] = [],
    options?: {
      winePrefixPath?: string | null;
      protonPath?: string | null;
      gameId?: string | null;
      launchOptions?: string | null;
      useMangohud?: boolean;
      useGamemode?: boolean;
      onStatus?: UmuStatusListener;
      wasGameDetected?: () => boolean;
      onExit?: (exitCode: number | null) => void;
    }
  ): Promise<number | undefined> {
    const QUICK_EXIT_THRESHOLD_MS = 3000;
    const workingDirectory = path.dirname(executablePath);
    const umuLogPath = CompatLog.prepareGameLogFile(
      getUmuLogPath(options?.gameId)
    );
    const umuBinaryPath = getUmuBinaryPath();
    const pythonPath = getCompatiblePythonPath();
    const executableToSpawn = pythonPath ?? umuBinaryPath;
    const executableArgs = pythonPath
      ? [umuBinaryPath, executablePath, ...launchParameters]
      : [executablePath, ...launchParameters];
    const resolvedLaunchCommand = resolveLaunchCommand({
      baseCommand: executableToSpawn,
      baseArgs: executableArgs,
      launchOptions: options?.launchOptions,
      wrapperCommands: [...(options?.useGamemode ? ["gamemoderun"] : [])],
    });

    fs.mkdirSync(path.dirname(umuLogPath), { recursive: true });
    ensureExecutablePermission(umuBinaryPath);

    const launchEnv = {
      ...buildUmuLaunchEnv(options),
      ...resolvedLaunchCommand.env,
    };
    const launchCommand = formatLaunchCommand(
      launchEnv,
      resolvedLaunchCommand.command,
      resolvedLaunchCommand.args
    );

    const launchHeader =
      `\n[${new Date().toISOString()}] Launching with umu-run\n` +
      `Command: ${launchCommand}\n`;

    appendUmuLogHeader(umuLogPath, launchHeader);

    CompatLog.info(
      "launch",
      describeLaunch(executablePath, options),
      options?.gameId
    );
    CompatLog.debug("launch", `Command: ${launchCommand}`, options?.gameId);

    logger.info("Launching game with umu-run", {
      command: launchCommand,
      umuBinaryPath,
      pythonPath,
      cwd: workingDirectory,
      env: launchEnv,
      umuLogPath,
    });

    const shouldPipeToTerminal = is.dev;
    const logStartOffset = getFileSize(umuLogPath);
    const logFileDescriptor = shouldPipeToTerminal
      ? null
      : fs.openSync(umuLogPath, "a");

    try {
      const child = spawn(
        resolvedLaunchCommand.command,
        resolvedLaunchCommand.args,
        {
          detached: true,
          stdio: shouldPipeToTerminal
            ? "inherit"
            : ["ignore", logFileDescriptor, logFileDescriptor],
          shell: false,
          cwd: workingDirectory,
          env: {
            ...process.env,
            ...launchEnv,
          },
        }
      );

      if (options?.onExit) child.once("exit", options.onExit);

      await observeUmuLaunch({
        child,
        umuLogPath: shouldPipeToTerminal ? null : umuLogPath,
        logStartOffset,
        quickExitThresholdMs: QUICK_EXIT_THRESHOLD_MS,
        onStatus: options?.onStatus,
        wasGameDetected: options?.wasGameDetected,
        onLateFailure: (failure) => {
          CompatLog.error(
            "launch",
            `Game process exited unexpectedly: ${failure.message} (see ${path.basename(umuLogPath)})`,
            options?.gameId
          );
          logger.error("umu-run failed after the game launch started", {
            ...failure,
            umuLogPath,
          });
        },
      });
      child.unref();
      return child.pid;
    } catch (error) {
      const logLine =
        error instanceof UmuEarlyExitError
          ? error.message
          : `Failed to spawn umu-run (${resolvedLaunchCommand.command}): ${String(error)}`;
      fs.appendFileSync(
        umuLogPath,
        `[${new Date().toISOString()}] ${logLine}\n`
      );
      CompatLog.error(
        "launch",
        `${logLine} (see ${path.basename(umuLogPath)})`,
        options?.gameId
      );
      throw error;
    } finally {
      if (logFileDescriptor !== null) fs.closeSync(logFileDescriptor);
    }
  }
}
