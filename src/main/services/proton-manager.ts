import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { spawn, type ChildProcess } from "node:child_process";
import { Readable } from "node:stream";
import { BrowserWindow, shell } from "electron";
import { db, levelKeys } from "@main/level";
import type {
  InstalledProtonTool,
  ProtonFlavor,
  ProtonInstallProgress,
  ProtonInstallSource,
  ProtonInstallTarget,
  ProtonManagerState,
  ProtonRelease,
  UserPreferences,
} from "@types";
import { findSystemBinary } from "@main/helpers/find-system-binary";
import { CompatLog } from "./compat-log";
import { logger } from "./logger";
import { SystemPath } from "./system-path";
import {
  getDirectoryIdentity,
  getHeroicProtonDirs,
  getHydraProtonDir,
  getPreferredSteamCompatibilityToolsDir,
  getSteamRoots,
} from "./proton-paths";
import {
  findFlatpakCompatibilityTools,
  getFlatpakInstallationRoots,
} from "./flatpak-compatibility-tools";
import { getSteamLibraryFolders } from "./steam";

interface FlavorDefinition {
  repo: string;
  label: string;
  archiveExtension: ".tar.xz" | ".tar.gz";
}

/** Same repositories and order as Heroic's Wine Manager on Linux. */
export const PROTON_FLAVORS: Record<ProtonFlavor, FlavorDefinition> = {
  "proton-cachyos": {
    repo: "CachyOS/proton-cachyos",
    label: "Proton-CachyOS",
    archiveExtension: ".tar.xz",
  },
  "ge-proton": {
    repo: "GloriousEggroll/proton-ge-custom",
    label: "GE-Proton",
    archiveExtension: ".tar.gz",
  },
};

const RELEASE_CACHE_TTL_MS = 10 * 60 * 1000;
const PROGRESS_THROTTLE_MS = 250;
const TEMP_PREFIX = ".hydra-proton-tmp-";
/**
 * Written into a Wine prefix when "Auto" picked an installed build to create
 * it, so later launches and the Wine tools keep using that same build.
 */
const AUTO_PROTON_MARKER = ".hydra-auto-proton";

interface GithubAsset {
  name: string;
  size: number;
  browser_download_url: string;
}

interface GithubRelease {
  tag_name: string;
  html_url: string;
  published_at: string;
  prerelease: boolean;
  draft: boolean;
  assets: GithubAsset[];
}

interface ActiveInstall {
  abortController: AbortController;
  child: ChildProcess | null;
  progress: ProtonInstallProgress;
}

const isValidProtonDirectory = (directoryPath: string) =>
  fs.existsSync(path.join(directoryPath, "proton")) &&
  fs.existsSync(path.join(directoryPath, "toolmanifest.vdf"));

const readInternalName = async (toolPath: string) => {
  const vdf = await fs.promises
    .readFile(path.join(toolPath, "compatibilitytool.vdf"), "utf8")
    .catch(() => null);

  if (vdf) {
    const withoutComments = vdf.replaceAll(/\/\/[^\n]*/g, "");
    const match = /"compat_tools"\s*\{\s*"([^"]+)"/i.exec(withoutComments);
    if (match?.[1]) return match[1].trim();
  }

  const version = await fs.promises
    .readFile(path.join(toolPath, "version"), "utf8")
    .catch(() => null);
  if (version) {
    // Format: "<timestamp> <name>"
    const parts = version.trim().split(/\s+/);
    if (parts.length > 1) return parts.slice(1).join(" ");
  }

  return path.basename(toolPath);
};

const readDisplayName = async (toolPath: string) => {
  const vdf = await fs.promises
    .readFile(path.join(toolPath, "compatibilitytool.vdf"), "utf8")
    .catch(() => null);
  return vdf
    ? (/"display_name"\s+"([^"]+)"/.exec(vdf)?.[1]?.trim() ?? null)
    : null;
};

const isDigits = (value: string | undefined) =>
  value !== undefined &&
  value !== "" &&
  [...value].every((c) => c >= "0" && c <= "9");

/** True for tags ending in "<number>-<number>", e.g. "GE-Proton10-4". */
const endsWithNumberPair = (tag: string) => {
  const parts = tag.split("-");
  const minor = parts.at(-1);
  const lastMajorChar = parts.at(-2)?.at(-1);
  return isDigits(lastMajorChar) && isDigits(minor);
};

const stripArchiveExtension = (name: string) =>
  name.replace(/\.tar\.(xz|gz|zst)$/i, "");

const CACHYOS_ARCH: Partial<Record<NodeJS.Architecture, string>> = {
  arm64: "arm64",
  x64: "x86_64",
};

/** Mirrors Heroic's isCompatibleDownload(). */
const isCompatibleAsset = (flavor: ProtonFlavor, name: string) => {
  if (flavor === "proton-cachyos") {
    const arch = CACHYOS_ARCH[process.arch];
    return arch !== undefined && name.endsWith(`-${arch}.tar.xz`);
  }

  if (!/\.tar\.(gz|xz)$/.test(name)) return false;
  const isArm64 = /-(aarch64|arm64)\.tar\.(gz|xz)$/.test(name);
  return process.arch === "arm64"
    ? isArm64
    : process.arch === "x64" && !isArm64;
};

const getUserPreferences = () =>
  db
    .get<string, UserPreferences | null>(levelKeys.userPreferences, {
      valueEncoding: "json",
    })
    .catch(() => null);

const isInside = (parent: string, child: string) => {
  const relative = path.relative(parent, child);
  return (
    relative !== "" && !relative.startsWith("..") && !path.isAbsolute(relative)
  );
};

const formatStderr = (stderr: string) => (stderr ? ": " + stderr.trim() : "");

const formatBytes = (bytes: number) => {
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
};

interface ProtonCandidate {
  locationPath: string;
  source: ProtonInstallSource;
}

interface ResolvedProtonCandidate extends ProtonCandidate {
  realPath: string;
  identity: string;
  internalName: string;
  displayName: string | null;
}

const readDirSafe = (directory: string) =>
  fs.promises
    .readdir(directory, { withFileTypes: true })
    .catch(() => [] as fs.Dirent[]);

const resolveCandidate = async (
  candidate: ProtonCandidate
): Promise<ResolvedProtonCandidate> => {
  const realPath = await fs.promises
    .realpath(candidate.locationPath)
    .catch(() => candidate.locationPath);
  const [identity, internalName, displayName] = await Promise.all([
    getDirectoryIdentity(realPath),
    readInternalName(realPath),
    readDisplayName(realPath),
  ]);
  return { ...candidate, realPath, identity, internalName, displayName };
};

const getToolName = (candidate: ResolvedProtonCandidate) => {
  const baseName = path.basename(candidate.locationPath);
  if (candidate.source === "flatpak") return candidate.displayName ?? baseName;
  if (candidate.locationPath.includes("com.heroicgameslauncher.hgl")) {
    return `${baseName} (Heroic Flatpak)`;
  }
  return baseName;
};

const markDuplicates = (tools: InstalledProtonTool[]) => {
  const byInternalName = new Map<string, InstalledProtonTool[]>();
  for (const tool of tools) {
    const key = tool.internalName.toLowerCase();
    byInternalName.set(key, [...(byInternalName.get(key) ?? []), tool]);
  }
  for (const group of byInternalName.values()) {
    if (group.length < 2) continue;
    for (const tool of group) {
      tool.duplicateOf = group
        .filter((other) => other !== tool)
        .map((other) => other.locationPath);
    }
  }
};

/** Swaps a freshly extracted build into place, keeping a backup on update. */
const moveIntoPlace = async (
  extractDir: string,
  finalPath: string,
  isUpdate: boolean
) => {
  if (!isUpdate) {
    if (fs.existsSync(finalPath)) {
      throw new Error(`${finalPath} already exists`);
    }
    await fs.promises.rename(extractDir, finalPath);
    return;
  }

  const backupPath = `${finalPath}_backup`;
  await fs.promises.rm(backupPath, { recursive: true, force: true });
  await fs.promises.rename(finalPath, backupPath);
  try {
    await fs.promises.rename(extractDir, finalPath);
  } catch (error) {
    await fs.promises.rename(backupPath, finalPath);
    throw error;
  }
  await fs.promises.rm(backupPath, { recursive: true, force: true });
};

export class ProtonManager {
  private static readonly releaseCache = new Map<
    ProtonFlavor,
    { fetchedAt: number; releases: GithubRelease[] }
  >();
  private static readonly activeInstalls = new Map<string, ActiveInstall>();

  private static installKey(flavor: ProtonFlavor, tag: string) {
    return `${flavor}:${tag}`;
  }

  public static async getInstallTarget(): Promise<ProtonInstallTarget> {
    const preferences = await getUserPreferences();
    return preferences?.protonInstallTarget ?? "steam";
  }

  public static getInstallDir(target: ProtonInstallTarget) {
    return target === "steam"
      ? getPreferredSteamCompatibilityToolsDir()
      : getHydraProtonDir();
  }

  /** Every writable folder Hydra may install to or remove from. */
  private static getManagedDirs() {
    const homePath = SystemPath.getPath("home");
    return [
      ...getSteamRoots(homePath).map((root) =>
        path.join(root, "compatibilitytools.d")
      ),
      ...getHeroicProtonDirs(homePath),
      getHydraProtonDir(),
    ];
  }

  public static async getState(): Promise<ProtonManagerState> {
    const installTarget = await this.getInstallTarget();
    const locations = (["steam", "hydra"] as const).map((target) => {
      const dir = this.getInstallDir(target);
      return { target, path: dir, exists: fs.existsSync(dir) };
    });

    return {
      installTarget,
      locations,
      scannedFolders: this.getScanFolders().map((folder) => folder.path),
    };
  }

  private static getScanFolders(): Array<{
    path: string;
    source: ProtonInstallSource;
  }> {
    const homePath = SystemPath.getPath("home");
    return [
      ...getSteamRoots(homePath).map((root) => ({
        path: path.join(root, "compatibilitytools.d"),
        source: "compatibility_tools" as const,
      })),
      {
        path: path.join("/usr", "share", "steam", "compatibilitytools.d"),
        source: "system" as const,
      },
      ...getHeroicProtonDirs(homePath).map((dir) => ({
        path: dir,
        source: "heroic" as const,
      })),
      { path: getHydraProtonDir(), source: "hydra" as const },
    ];
  }

  public static async listInstalled(): Promise<InstalledProtonTool[]> {
    const candidates = await this.collectCandidates();
    const resolved = await Promise.all(
      candidates
        .filter((candidate) => isValidProtonDirectory(candidate.locationPath))
        .map(resolveCandidate)
    );

    const managedDirs = this.getManagedDirs();
    const byLocation = new Map<string, InstalledProtonTool>();
    const seenIdentities = new Set<string>();

    for (const candidate of resolved) {
      if (byLocation.has(candidate.locationPath)) continue;
      // ~/.steam/steam is normally a symlink to ~/.local/share/Steam: the same
      // folder seen twice is not a duplicate, so only list it once.
      if (seenIdentities.has(candidate.identity)) continue;
      seenIdentities.add(candidate.identity);

      byLocation.set(candidate.locationPath, {
        name: getToolName(candidate),
        internalName: candidate.internalName,
        path: candidate.realPath,
        locationPath: candidate.locationPath,
        source: candidate.source,
        removable: managedDirs.some((dir) =>
          isInside(dir, candidate.locationPath)
        ),
        duplicateOf: [],
      });
    }

    const tools = [...byLocation.values()];
    markDuplicates(tools);
    return tools.sort((a, b) => a.name.localeCompare(b.name));
  }

  private static async collectCandidates(): Promise<ProtonCandidate[]> {
    const homePath = SystemPath.getPath("home");
    const steamLibraries = await getSteamLibraryFolders().catch(() => []);
    const steamCommonDirs = [
      ...new Set(
        [...getSteamRoots(homePath), ...steamLibraries].map((root) =>
          path.join(root, "steamapps", "common")
        )
      ),
    ];

    const [steamCandidates, scanCandidates, flatpakTools] = await Promise.all([
      Promise.all(
        steamCommonDirs.map(async (commonDir) =>
          (await readDirSafe(commonDir))
            .filter((entry) => entry.name.startsWith("Proton"))
            .map((entry) => ({
              locationPath: path.join(commonDir, entry.name),
              source: "steam" as const,
            }))
        )
      ),
      Promise.all(
        this.getScanFolders().map(async (folder) =>
          (await readDirSafe(folder.path))
            .filter(
              (entry) =>
                !entry.name.startsWith(TEMP_PREFIX) &&
                (entry.isDirectory() || entry.isSymbolicLink())
            )
            .map((entry) => ({
              locationPath: path.join(folder.path, entry.name),
              source: folder.source,
            }))
        )
      ),
      findFlatpakCompatibilityTools(
        getFlatpakInstallationRoots(homePath),
        isValidProtonDirectory
      ).catch(() => []),
    ]);

    return [
      ...steamCandidates.flat(),
      ...scanCandidates.flat(),
      ...flatpakTools.map((tool) => ({
        locationPath: tool.path,
        source: "flatpak" as const,
      })),
    ];
  }

  /**
   * Picks the build "Auto" resolves to, like Heroic: Proton-CachyOS first,
   * then GE-Proton, then UMU-Proton (newest of each). With `anyProton`, also
   * falls back to any other Proton build such as Valve's.
   */
  public static async findPreferredInstalled(
    anyProton = false
  ): Promise<string | null> {
    const preference = [/cachyos/i, /ge-proton/i, /umu-proton/i];
    if (anyProton) preference.push(/proton/i);

    const installed = await this.listInstalled().catch(() => []);
    for (const pattern of preference) {
      const matches = installed.filter(
        (tool) => pattern.test(tool.name) || pattern.test(tool.internalName)
      );
      if (matches.length) return this.pickNewest(matches);
    }
    return null;
  }

  /**
   * What "Auto" (no Proton chosen for the game or as the default) runs a
   * prefix with. A new prefix gets the preferred installed build, recorded
   * in the prefix when `remember` is set. A prefix that already exists
   * without that record was made by umu's own Proton, which it keeps (null),
   * so installing a build never switches existing games to it.
   */
  public static async resolveAutoProton(
    winePrefixPath: string | null,
    options: { remember?: boolean } = {}
  ): Promise<string | null> {
    if (!winePrefixPath) return this.findPreferredInstalled();

    const markerPath = path.join(winePrefixPath, AUTO_PROTON_MARKER);
    const recorded = (
      await fs.promises.readFile(markerPath, "utf8").catch(() => "")
    ).trim();
    if (recorded && isValidProtonDirectory(recorded)) return recorded;

    if (fs.existsSync(path.join(winePrefixPath, "drive_c"))) return null;

    const preferred = await this.findPreferredInstalled();
    if (preferred && options.remember) {
      await fs.promises
        .mkdir(winePrefixPath, { recursive: true })
        .then(() => fs.promises.writeFile(markerPath, `${preferred}\n`))
        .catch((error) =>
          logger.warn("Could not record the Auto Proton build", error)
        );
    }
    return preferred;
  }

  /** Newest installed UMU-Proton: the build umu-run uses by default. */
  public static async findUmuDefaultInstalled(): Promise<string | null> {
    const installed = await this.listInstalled().catch(() => []);
    const umuBuilds = installed.filter((tool) =>
      /umu/i.test(`${tool.name} ${tool.internalName}`)
    );
    return this.pickNewest(umuBuilds);
  }

  private static async pickNewest(tools: InstalledProtonTool[]) {
    if (!tools.length) return null;
    const withTimes = await Promise.all(
      tools.map(async (tool) => ({
        tool,
        mtime:
          (await fs.promises.stat(tool.path).catch(() => null))?.mtimeMs ?? 0,
      }))
    );
    withTimes.sort((a, b) => b.mtime - a.mtime);
    return withTimes[0].tool.path;
  }

  private static async fetchReleases(
    flavor: ProtonFlavor,
    force = false
  ): Promise<GithubRelease[]> {
    const cached = this.releaseCache.get(flavor);
    if (
      !force &&
      cached &&
      Date.now() - cached.fetchedAt < RELEASE_CACHE_TTL_MS
    )
      return cached.releases;

    const { repo } = PROTON_FLAVORS[flavor];
    const response = await fetch(
      `https://api.github.com/repos/${repo}/releases?per_page=30`,
      {
        headers: {
          Accept: "application/vnd.github+json",
          "User-Agent": "Hydra-Launcher",
        },
      }
    );

    if (!response.ok) {
      const reason =
        response.status === 403 || response.status === 429
          ? "GitHub rate limit reached, try again in a few minutes"
          : `GitHub responded with ${response.status}`;
      if (cached) {
        CompatLog.warn(
          "proton-manager",
          `Could not refresh ${PROTON_FLAVORS[flavor].label} releases (${reason}); showing cached list`
        );
        return cached.releases;
      }
      throw new Error(reason);
    }

    const releases = ((await response.json()) as GithubRelease[]).filter(
      (release) => !release.draft
    );
    this.releaseCache.set(flavor, { fetchedAt: Date.now(), releases });
    return releases;
  }

  /**
   * Like Heroic: every release that has a compatible archive, plus a
   * "<Type>-latest" entry on top that always points to the newest release and
   * gets updated in place.
   */
  public static async listReleases(
    flavor: ProtonFlavor,
    force = false
  ): Promise<ProtonRelease[]> {
    const [releases, installed] = await Promise.all([
      this.fetchReleases(flavor, force),
      this.listInstalled(),
    ]);
    const { label } = PROTON_FLAVORS[flavor];

    const versions: ProtonRelease[] = [];
    for (const release of releases) {
      const asset = release.assets.find((candidate) =>
        isCompatibleAsset(flavor, candidate.name)
      );
      if (!asset) continue;

      const checksumName = `${stripArchiveExtension(asset.name)}.sha512sum`;
      const checksumAsset = release.assets.find(
        (candidate) => candidate.name === checksumName
      );

      versions.push({
        flavor,
        version: release.tag_name,
        tag: release.tag_name,
        isLatest: false,
        publishedAt: release.published_at,
        prerelease: release.prerelease,
        downloadUrl: asset.browser_download_url,
        checksumUrl: checksumAsset?.browser_download_url ?? null,
        releaseNotesUrl: release.html_url,
        size: asset.size,
        assetName: asset.name,
        installedPath: null,
        installedLocation: null,
        hasUpdate: false,
      });
    }

    if (versions.length) {
      // Heroic skips special builds (e.g. game specific GE builds) for latest.
      const newest =
        versions.find((release) => endsWithNumberPair(release.tag)) ??
        versions[0];
      versions.unshift({
        ...newest,
        version: `${label}-latest`,
        isLatest: true,
      });
    }

    for (const release of versions) {
      const identifiers = new Set(
        [release.tag, stripArchiveExtension(release.assetName)].map((value) =>
          value.toLowerCase()
        )
      );

      const tool = release.isLatest
        ? installed.find(
            (candidate) =>
              path.basename(candidate.locationPath).toLowerCase() ===
              release.version.toLowerCase()
          )
        : (installed.find(
            (candidate) =>
              path.basename(candidate.locationPath).toLowerCase() ===
              release.version.toLowerCase()
          ) ??
          installed.find(
            (candidate) =>
              // A "-latest" folder belongs to the latest row only.
              !/latest$/i.test(path.basename(candidate.locationPath)) &&
              identifiers.has(candidate.internalName.toLowerCase())
          ));

      if (!tool) continue;
      release.installedPath = tool.path;
      release.installedLocation = tool.locationPath;
      release.hasUpdate =
        release.isLatest && !identifiers.has(tool.internalName.toLowerCase());
    }

    return versions;
  }

  public static getActiveInstalls(): ProtonInstallProgress[] {
    return [...this.activeInstalls.values()].map((install) => install.progress);
  }

  private static emitProgress(progress: ProtonInstallProgress) {
    for (const window of BrowserWindow.getAllWindows()) {
      if (window.isDestroyed() || window.webContents.isDestroyed()) continue;
      window.webContents.send("on-proton-install-progress", progress);
    }
  }

  public static cancelInstall(flavor: ProtonFlavor, version: string) {
    const install = this.activeInstalls.get(this.installKey(flavor, version));
    if (!install) return false;
    install.abortController.abort();
    install.child?.kill("SIGTERM");
    return true;
  }

  /**
   * Downloads, verifies and extracts a version into "<install dir>/<version>"
   * (Heroic's layout). An installed "-latest" build is updated in place.
   * Returns the installed path.
   */
  public static async install(
    flavor: ProtonFlavor,
    version: string
  ): Promise<string> {
    const key = this.installKey(flavor, version);
    if (this.activeInstalls.has(key)) {
      throw new Error(`${version} is already being installed`);
    }

    // Reserve the key before the first await so a second click cannot start
    // the same install while this one is still resolving the release.
    const active: ActiveInstall = {
      abortController: new AbortController(),
      child: null,
      progress: {
        flavor,
        version,
        stage: "downloading",
        downloadedBytes: 0,
        totalBytes: 0,
      },
    };
    this.activeInstalls.set(key, active);

    try {
      return await this.runInstall(flavor, version, active);
    } catch (error) {
      throw this.reportUnfinishedInstall(active, error);
    } finally {
      if (this.activeInstalls.get(key) === active) {
        this.activeInstalls.delete(key);
      }
    }
  }

  /**
   * runInstall reports failures once the download starts; this covers the
   * release lookup and folder setup before that point. Returns the error to
   * rethrow.
   */
  private static reportUnfinishedInstall(
    active: ActiveInstall,
    error: unknown
  ) {
    const { stage } = active.progress;
    if (stage === "failed" || stage === "cancelled" || stage === "done") {
      return error;
    }
    const cancelled = active.abortController.signal.aborted;
    const failure =
      error instanceof Error ? error.message : "Unknown installation error";
    active.progress = {
      ...active.progress,
      stage: cancelled ? "cancelled" : "failed",
      message: cancelled ? undefined : failure,
    };
    this.emitProgress(active.progress);
    return cancelled ? new Error("cancelled") : error;
  }

  private static async runInstall(
    flavor: ProtonFlavor,
    version: string,
    active: ActiveInstall
  ): Promise<string> {
    const releases = await this.listReleases(flavor);
    const release = releases.find((candidate) => candidate.version === version);
    if (!release) throw new Error(`Version ${version} not found`);

    const isUpdate = Boolean(release.installedLocation && release.hasUpdate);
    if (release.installedLocation && !isUpdate) {
      return release.installedPath!;
    }

    const installDir = isUpdate
      ? path.dirname(release.installedLocation!)
      : this.getInstallDir(await this.getInstallTarget());
    const finalPath = isUpdate
      ? release.installedLocation!
      : path.join(installDir, release.version);
    if (isUpdate) {
      // Updated in place only where Hydra may write (never a system build),
      // and never while a game still runs from the old files.
      if (!this.getManagedDirs().some((dir) => isInside(dir, finalPath))) {
        throw new Error(`${finalPath} is not managed by Hydra`);
      }
      await this.assertNotInUse(finalPath);
    }
    await fs.promises.mkdir(installDir, { recursive: true });
    await fs.promises.access(installDir, fs.constants.W_OK).catch(() => {
      throw new Error(`${installDir} is not writable`);
    });

    const tempDir = await fs.promises.mkdtemp(
      path.join(installDir, TEMP_PREFIX)
    );
    const archivePath = path.join(tempDir, release.assetName);
    const extractDir = path.join(tempDir, release.version);

    const { abortController } = active;
    active.progress = { ...active.progress, totalBytes: release.size };

    const update = (patch: Partial<ProtonInstallProgress>) => {
      active.progress = { ...active.progress, ...patch };
      this.emitProgress(active.progress);
    };

    const variant = isUpdate ? "update" : "installation";
    CompatLog.info(
      "proton-manager",
      `Start ${variant} of ${release.version} (${release.assetName}, ${formatBytes(release.size)}) into ${finalPath}`
    );

    try {
      update({});
      const hash = await this.download(
        release.downloadUrl,
        archivePath,
        abortController.signal,
        (downloadedBytes, totalBytes) =>
          update({ downloadedBytes, totalBytes: totalBytes || release.size })
      );

      if (release.checksumUrl) update({ stage: "verifying" });
      await this.verifyChecksum(release, hash, abortController.signal);

      update({ stage: "extracting" });
      await fs.promises.mkdir(extractDir, { recursive: true });
      await this.extract(archivePath, extractDir, active);

      if (!isValidProtonDirectory(extractDir)) {
        throw new Error("The archive does not contain a valid Proton build");
      }

      if (isUpdate) await this.assertNotInUse(finalPath);
      // Abort may arrive during the in-use scan: don't replace the build then.
      if (abortController.signal.aborted) throw new Error("cancelled");
      await moveIntoPlace(extractDir, finalPath, isUpdate);

      update({ stage: "done", downloadedBytes: release.size });
      CompatLog.info(
        "proton-manager",
        `Finished ${variant} of ${release.version} (${release.tag})`
      );
      return fs.promises.realpath(finalPath).catch(() => finalPath);
    } catch (error) {
      throw this.reportInstallError(error, active, release.version, variant);
    } finally {
      await fs.promises
        .rm(tempDir, { recursive: true, force: true })
        .catch(() => undefined);
    }
  }

  /** Reports a failed or cancelled install; returns the error to rethrow. */
  private static reportInstallError(
    error: unknown,
    active: ActiveInstall,
    version: string,
    variant: string
  ) {
    const cancelled = active.abortController.signal.aborted;
    const message =
      error instanceof Error ? error.message : "Unknown installation error";
    active.progress = {
      ...active.progress,
      stage: cancelled ? "cancelled" : "failed",
      message: cancelled ? undefined : message,
    };
    this.emitProgress(active.progress);
    if (cancelled) {
      CompatLog.warn(
        "proton-manager",
        `Installation of ${version} was aborted!`
      );
      return new Error("cancelled");
    }
    CompatLog.error(
      "proton-manager",
      `${variant} of ${version} failed: ${message}`
    );
    logger.error("Proton install failed", {
      flavor: active.progress.flavor,
      version,
      error,
    });
    return error;
  }

  private static async verifyChecksum(
    release: ProtonRelease,
    hash: string,
    signal: AbortSignal
  ) {
    if (!release.checksumUrl) {
      CompatLog.warn(
        "proton-manager",
        `No checksum provided. Download of ${release.version} could be invalid!`
      );
      return;
    }
    const response = await fetch(release.checksumUrl, {
      signal,
      headers: { "User-Agent": "Hydra-Launcher" },
    });
    if (!response.ok) {
      throw new Error(`Could not download checksum (HTTP ${response.status})`);
    }
    const sourceChecksum = (await response.text()).toLowerCase();
    if (!sourceChecksum.includes(hash)) {
      throw new Error("Checksum verification failed");
    }
    CompatLog.info("proton-manager", "Checksum verified");
  }

  private static async download(
    url: string,
    destination: string,
    signal: AbortSignal,
    onProgress: (downloadedBytes: number, totalBytes: number) => void
  ): Promise<string> {
    const response = await fetch(url, {
      signal,
      headers: { "User-Agent": "Hydra-Launcher" },
    });
    if (!response.ok || !response.body) {
      throw new Error(`Download failed (HTTP ${response.status})`);
    }

    const totalBytes = Number(response.headers.get("content-length") ?? 0);
    const hash = crypto.createHash("sha512");
    const output = fs.createWriteStream(destination);
    let downloadedBytes = 0;
    let lastEmit = 0;

    const body = Readable.fromWeb(
      response.body as unknown as import("node:stream/web").ReadableStream
    );

    await new Promise<void>((resolve, reject) => {
      body.on("data", (chunk: Buffer) => {
        hash.update(chunk);
        downloadedBytes += chunk.length;
        const now = Date.now();
        if (now - lastEmit > PROGRESS_THROTTLE_MS) {
          lastEmit = now;
          onProgress(downloadedBytes, totalBytes);
        }
      });
      body.once("error", reject);
      output.once("error", reject);
      output.once("finish", resolve);
      body.pipe(output);
    });

    onProgress(downloadedBytes, totalBytes);
    return hash.digest("hex");
  }

  /** Extracts with the top-level folder stripped, like Heroic (strip: 1). */
  private static extract(
    archivePath: string,
    destination: string,
    active: ActiveInstall
  ) {
    const tarPath = findSystemBinary("tar");
    if (!tarPath) {
      return Promise.reject(
        new Error("Could not run tar: tar is not installed")
      );
    }
    return new Promise<void>((resolve, reject) => {
      const child = spawn(
        tarPath,
        ["-xf", archivePath, "-C", destination, "--strip-components=1"],
        { stdio: ["ignore", "ignore", "pipe"], shell: false }
      );
      active.child = child;
      let stderr = "";
      child.stderr?.on("data", (chunk: Buffer) => {
        stderr += chunk.toString();
      });
      child.once("error", (error) =>
        reject(new Error(`Could not run tar: ${error.message}`))
      );
      child.once("close", (code) => {
        active.child = null;
        if (code === 0) resolve();
        else
          reject(
            new Error(`tar exited with code ${code}${formatStderr(stderr)}`)
          );
      });
    });
  }

  /**
   * Opens a folder in the file manager, but only one Hydra listed itself
   * (an installed build or a scan location), never an arbitrary path.
   */
  public static async openFolder(folderPath: string): Promise<boolean> {
    const requested = path.resolve(folderPath);
    const installed = await this.listInstalled();
    const knownFolders = [
      ...installed.map((tool) => tool.locationPath),
      ...this.getScanFolders().map((folder) => folder.path),
      this.getInstallDir("steam"),
      this.getInstallDir("hydra"),
    ];
    const match = knownFolders.find(
      (folder) => path.resolve(folder) === requested
    );
    if (!match) return false;
    const error = await shell.openPath(match);
    return !error;
  }

  public static async remove(locationPath: string): Promise<void> {
    const managedDirs = this.getManagedDirs();
    if (!managedDirs.some((dir) => isInside(dir, locationPath))) {
      throw new Error("This Proton build is not managed by Hydra");
    }
    if (!isValidProtonDirectory(locationPath)) {
      throw new Error("Not a Proton build");
    }

    const stat = await fs.promises.lstat(locationPath);
    if (stat.isSymbolicLink()) {
      await fs.promises.unlink(locationPath);
    } else {
      await fs.promises.rm(locationPath, { recursive: true, force: true });
    }
    CompatLog.info("proton-manager", `Removed ${locationPath}`);
  }

  /**
   * Throws when a running process uses the build: umu-run carries it in
   * PROTONPATH, and Wine processes map its libraries.
   */
  private static async assertNotInUse(toolPath: string) {
    const realPath = await fs.promises.realpath(toolPath).catch(() => toolPath);
    const roots = [...new Set([toolPath, realPath])];
    const entries = await fs.promises.readdir("/proc").catch(() => []);

    for (const entry of entries) {
      if (!/^\d+$/.test(entry) || Number(entry) === process.pid) continue;
      const processDir = path.join("/proc", entry);
      // Unreadable (another user's process or already gone): not ours.
      const [environ, maps] = await Promise.all([
        fs.promises
          .readFile(path.join(processDir, "environ"), "utf8")
          .catch(() => ""),
        fs.promises
          .readFile(path.join(processDir, "maps"), "utf8")
          .catch(() => ""),
      ]);
      const inUse = roots.some(
        (root) =>
          environ.split("\0").includes(`PROTONPATH=${root}`) ||
          maps.includes(`${root}/`)
      );
      if (inUse) {
        throw new Error(
          `${path.basename(toolPath)} is in use by a running game. Close it and try again`
        );
      }
    }
  }

  /** Clean up leftovers from installs interrupted by a crash or quit. */
  public static async cleanupTemporaryFiles() {
    const dirs = [this.getInstallDir("steam"), this.getInstallDir("hydra")];
    await Promise.all(
      dirs.map(async (dir) => {
        const entries = await readDirSafe(dir);
        await Promise.all(
          entries
            .filter((entry) => entry.name.startsWith(TEMP_PREFIX))
            .map((entry) =>
              fs.promises
                .rm(path.join(dir, entry.name), {
                  recursive: true,
                  force: true,
                })
                .catch(() => undefined)
            )
        );
      })
    );
  }
}
