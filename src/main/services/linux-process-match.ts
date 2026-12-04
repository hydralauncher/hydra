import fs from "node:fs";
import path from "node:path";

export interface LinuxProcessInfo {
  name: string;
  cwd: string;
  exe: string;
  pid: number;
  appImagePath: string | null;
  steamCompatDataPath: string | null;
}

export const resolveLinuxComparablePath = (targetPath: string): string => {
  try {
    return path.normalize(fs.realpathSync(targetPath)).toLowerCase();
  } catch {
    const directory = path.dirname(targetPath);
    const base = path.basename(targetPath);
    if (directory !== targetPath) {
      try {
        return path
          .normalize(path.join(fs.realpathSync(directory), base))
          .toLowerCase();
      } catch {
        // Fall back to normalizing the raw path when neither target nor parent exists
      }
    }
    return path.normalize(targetPath).toLowerCase();
  }
};

export const hasLinuxNativeOrAppImageMatch = (
  executablePath: string,
  linuxProcesses: LinuxProcessInfo[]
) => {
  const target = resolveLinuxComparablePath(executablePath);

  return linuxProcesses.some(
    (matchedProcess) =>
      (matchedProcess.exe &&
        resolveLinuxComparablePath(matchedProcess.exe) === target) ||
      (matchedProcess.appImagePath &&
        resolveLinuxComparablePath(matchedProcess.appImagePath) === target)
  );
};

interface ProcessLocation {
  cwd?: string | null;
  exe?: string | null;
  appImagePath?: string | null;
}

interface LinuxWindowProcess extends ProcessLocation {
  pid: number;
  parentPid?: number | null;
  environ?: Record<string, string> | null;
}

export const processReferencesExecutable = (
  matchedProcess: ProcessLocation,
  executablePath: string
) => {
  const target = resolveLinuxComparablePath(executablePath);
  const gameDirectory = resolveLinuxComparablePath(
    path.dirname(executablePath)
  );

  return (
    (matchedProcess.cwd
      ? resolveLinuxComparablePath(matchedProcess.cwd) === gameDirectory
      : false) ||
    (matchedProcess.exe
      ? resolveLinuxComparablePath(matchedProcess.exe) === target
      : false) ||
    (matchedProcess.appImagePath
      ? resolveLinuxComparablePath(matchedProcess.appImagePath) === target
      : false)
  );
};

export const hasLaunchedPidMatch = (
  launchedPid: number | undefined,
  executablePath: string,
  pidToProcess: Map<number, LinuxProcessInfo>
) => {
  if (launchedPid === undefined) return false;

  const matchedProcess = pidToProcess.get(launchedPid);
  if (!matchedProcess) return false;

  return processReferencesExecutable(matchedProcess, executablePath);
};

export const doesSteamCompatDataPathMatchWinePrefix = (
  steamCompatDataPath: string | null | undefined,
  winePrefixPath: string | null | undefined
) => {
  if (!steamCompatDataPath || !winePrefixPath) return false;

  const compatDataPath = resolveLinuxComparablePath(steamCompatDataPath);
  const prefixPath = resolveLinuxComparablePath(winePrefixPath);

  return (
    compatDataPath === prefixPath ||
    path.join(compatDataPath, "pfx") === prefixPath
  );
};

export const hasLinuxCompatibilityProcessMatchForPrefix = (
  executablePath: string,
  expectedWinePrefix: string | null | undefined,
  linuxProcesses: LinuxProcessInfo[]
) => {
  if (path.extname(executablePath).toLowerCase() !== ".exe") {
    return false;
  }

  const executableName = path.basename(executablePath).toLowerCase();
  const executableNameWithoutExtension = executableName.replace(/\.exe$/i, "");
  const executableDirectory = resolveLinuxComparablePath(
    path.dirname(executablePath)
  );

  return linuxProcesses.some((process) => {
    if (
      !process.cwd ||
      resolveLinuxComparablePath(process.cwd) !== executableDirectory
    ) {
      return false;
    }

    if (
      expectedWinePrefix &&
      process.steamCompatDataPath &&
      !doesSteamCompatDataPathMatchWinePrefix(
        process.steamCompatDataPath,
        expectedWinePrefix
      )
    ) {
      return false;
    }

    if (
      process.name === executableName ||
      process.name === executableNameWithoutExtension
    ) {
      return true;
    }

    const processRunsUnderWine = process.exe.includes("wine");

    return processRunsUnderWine && process.name.length > 0;
  });
};

const processMatchesWinePrefix = (
  process: LinuxWindowProcess,
  winePrefixPath: string | null | undefined
) => {
  if (!winePrefixPath) return false;

  const winePrefix = process.environ?.WINEPREFIX;
  const steamCompatDataPath = process.environ?.STEAM_COMPAT_DATA_PATH;
  const expectedPrefix = resolveLinuxComparablePath(winePrefixPath);

  return (
    Boolean(
      winePrefix && resolveLinuxComparablePath(winePrefix) === expectedPrefix
    ) ||
    doesSteamCompatDataPathMatchWinePrefix(steamCompatDataPath, winePrefixPath)
  );
};

export const isLinuxGameWindowProcess = (
  processes: LinuxWindowProcess[],
  activeProcessId: number,
  launchedProcessId: number | undefined,
  executablePaths: string[],
  winePrefixPath?: string | null
) => {
  const processById = new Map(
    processes.map((process) => [process.pid, process])
  );
  const visited = new Set<number>();
  let currentProcessId: number | null | undefined = activeProcessId;

  while (currentProcessId && !visited.has(currentProcessId)) {
    if (currentProcessId === launchedProcessId) return true;

    visited.add(currentProcessId);
    const process = processById.get(currentProcessId);
    if (!process) return false;

    if (
      executablePaths.some((executablePath) =>
        processReferencesExecutable(process, executablePath)
      ) ||
      processMatchesWinePrefix(process, winePrefixPath)
    ) {
      return true;
    }

    currentProcessId = process.parentPid;
  }

  return false;
};
