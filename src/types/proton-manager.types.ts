export type ProtonFlavor = "proton-cachyos" | "ge-proton";

export type ProtonInstallTarget = "steam" | "hydra";

export interface ProtonRelease {
  flavor: ProtonFlavor;
  /** Folder name, like Heroic: the tag, or "<Type>-latest". */
  version: string;
  tag: string;
  isLatest: boolean;
  publishedAt: string;
  prerelease: boolean;
  downloadUrl: string;
  checksumUrl: string | null;
  releaseNotesUrl: string;
  size: number;
  assetName: string;
  installedPath: string | null;
  /** Location of the install as found on disk (for opening/removing). */
  installedLocation: string | null;
  /** A "-latest" install that is older than the newest release. */
  hasUpdate: boolean;
}

export type ProtonInstallStage =
  | "downloading"
  | "verifying"
  | "extracting"
  | "done"
  | "failed"
  | "cancelled";

export interface ProtonInstallProgress {
  flavor: ProtonFlavor;
  version: string;
  stage: ProtonInstallStage;
  downloadedBytes: number;
  totalBytes: number;
  message?: string;
}

export type ProtonInstallSource =
  | "steam"
  | "compatibility_tools"
  | "heroic"
  | "hydra"
  | "system"
  | "flatpak";

export interface InstalledProtonTool {
  name: string;
  /** Internal name from compatibilitytool.vdf or the version file. */
  internalName: string;
  path: string;
  /** Path as found on disk (before resolving symlinks). */
  locationPath: string;
  source: ProtonInstallSource;
  removable: boolean;
  /** Other installs that are the same build in another folder. */
  duplicateOf: string[];
}

export interface ProtonInstallLocation {
  target: ProtonInstallTarget;
  path: string;
  exists: boolean;
}

export interface ProtonManagerState {
  installTarget: ProtonInstallTarget;
  locations: ProtonInstallLocation[];
  scannedFolders: string[];
}

export type CompatLogLevel = "info" | "warn" | "error" | "debug";

export type CompatLogSource =
  | "proton-manager"
  | "winetricks"
  | "winecfg"
  | "wine-tools"
  | "umu"
  | "launch";

export interface CompatLogEntry {
  id: number;
  timestamp: string;
  level: CompatLogLevel;
  source: CompatLogSource;
  message: string;
  gameId?: string | null;
}

export interface LogFileInfo {
  name: string;
  size: number;
  modifiedAt: string;
}

export interface LogFileChunk {
  name: string;
  content: string;
  /** Byte offset to pass on the next read to get only new content. */
  nextOffset: number;
  truncated: boolean;
}

export interface WinetricksVerb {
  name: string;
  description: string;
  category: string;
}

export interface WinetricksCatalog {
  verbs: WinetricksVerb[];
  installed: string[];
}

export type ToolResult<T> =
  | { ok: true; data: T }
  | { ok: false; error: string };
