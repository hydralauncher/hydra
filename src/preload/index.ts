// See the Electron documentation for details on how to use preload scripts:
// https://www.electronjs.org/docs/latest/tutorial/process-model#preload-scripts
import { contextBridge, ipcRenderer } from "electron";
import { randomUUID } from "node:crypto";

import type {
  SystemPowerAction,
  GameShop,
  DownloadProgress,
  UserPreferences,
  ScreenshotInputStatus,
  AppUpdaterEvent,
  StartGameDownloadPayload,
  GameRunning,
  UpdateProfileRequest,
  SeedingStatus,
  UserAchievement,
  Theme,
  FriendRequestSync,
  FriendPresenceSync,
  Notification,
  NotificationSync,
  UserFriend,
  ShortcutLocation,
  CreateSteamShortcutOptions,
  AchievementCustomNotificationPosition,
  AchievementNotificationInfo,
  AchievementNotificationRequest,
  ProtonVersion,
  ProtonFlavor,
  ProtonInstallProgress,
  CompatLogEntry,
  TorrentFilesResponse,
  DownloadLayoutState,
  EmulatorSystem,
  EmulatorBinary,
  EmulatorInstallProgress,
  RecompilationInstallProgress,
  RecompilationPrepareProgress,
  Ps4PkgAccept,
  Ps4PkgJobEvent,
  RecompilationRef,
  RecompilationRomSource,
  RetroArchCoreName,
  RetroArchCoreInstallProgress,
  RetroArchInstallProgress,
  Ps2MemcardScanInput,
  Ps2MemcardScanProgress,
  Ps2MemoryCardSaveRecord,
  Ps2ExportResult,
  EmulationBackupProgress,
  EmulationCloudSave,
  EmulationSaveMetadata,
  EmulationSavePlatform,
  MemcardFormatState,
  MemcardRestoreResult,
  MemcardRestoreTarget,
  ArtworkAssetType,
  ArtworkKind,
  ArtworkPage,
  GameArtworkSelection,
  GameArtworkOptions,
  GameAssetsOptions,
  GameLauncherStatusPayload,
  CloudSaveAutomaticSyncModeChangedEvent,
  CloudSaveAutomaticSyncEvent,
  CloudSaveConflictResolution,
  CloudSaveOverview,
  RetroArchLocalBatteryCandidate,
  RetroArchLegacyBatteryCandidate,
  CloudSaveV2FileDetails,
  CloudSaveSyncIpcProgressPayload,
  CloudSaveSyncProgressPayload,
  SyncCloudSaveOnGamePageResult,
  SyncGameCloudSaveResult,
  SelectCloudSaveCustomPathResult,
  CloudSaveCustomPathApproval,
  CloudSaveModalSyncResult,
  SelectCloudSaveCustomPathApprovalResult,
  ConfirmCloudSaveCustomPathApprovalResult,
  ConfirmCloudSaveCustomPathRebindApprovalResult,
  LegacySaveExportIpcProgress,
  LegacySaveExportProgress,
  LegacySaveExportResult,
  OpenCheckoutOptions,
  AchievementSouvenirSyncStatus,
  SteamSyncState,
  SteamSyncFinishedPayload,
  SteamSyncRunStatus,
  SteamConnectErrorCode,
  ExtractionFailure,
  FriendsSnapshot,
  ChatAttachmentUploadProgress,
  ChatAttachmentUploadRequest,
  ChatMessageRejectedSync,
  ChatMessageSync,
  ChatMessageVisibilitySync,
  ChatReactionSync,
  ChatTypingSync,
  ChatUnreadState,
  ChatWindowState,
  PendingChatFriend,
  EpicConnectionState,
  EpicSyncState,
  EpicSyncFinished,
  EpicOperationResult,
  EpicStartAuthResult,
  EpicGameInstallOptions,
  StartEpicGameDownloadPayload,
  StartEpicGameUpdatePayload,
  EpicManagedOperationResult,
  EpicCloudSaveState,
  EpicCloudSaveSettings,
  ResolveEpicCloudSaveConflictPayload,
  EpicLaunchOptions,
  EpicLinuxCompatibility,
  LocalScreenshot,
  LocalScreenshotDraft,
  LocalScreenshotUploadOptions,
  ScreenshotUploadProgress,
} from "@types";
import type { AuthPage, Downloader } from "@shared";
import { NATIVE_WINDOW_DECORATIONS_ARGUMENT } from "../shared/window-layout";
import type { AxiosProgressEvent } from "axios";

const fileExplorerApi = {
  readDirectory: (path: string) => ipcRenderer.invoke("readDirectory", path),
  getPathInfo: (path: string) => ipcRenderer.invoke("getPathInfo", path),
  listDrives: () => ipcRenderer.invoke("listDrives"),
};

const invokeCloudSaveOperation = async <TResult = SyncGameCloudSaveResult>(
  channel:
    | "syncGameCloudSave"
    | "syncGameCloudSaveFromModal"
    | "syncCloudSaveAfterCustomPathRebind"
    | "resolveCloudSaveConflict",
  args: unknown[],
  onProgress?: (progress: CloudSaveSyncProgressPayload) => void
) => {
  const operationId = randomUUID();
  const listener = (
    _event: Electron.IpcRendererEvent,
    progress: CloudSaveSyncIpcProgressPayload
  ) => {
    if (progress.operationId === operationId) onProgress?.(progress);
  };
  ipcRenderer.on("on-cloud-save-sync-progress", listener);
  try {
    return (await ipcRenderer.invoke(channel, operationId, ...args)) as TResult;
  } finally {
    ipcRenderer.removeListener("on-cloud-save-sync-progress", listener);
  }
};

const invokeGameArtifactExport = async (
  gameArtifactId: string,
  suggestedName: string,
  onProgress?: (progress: LegacySaveExportProgress) => void
): Promise<LegacySaveExportResult> => {
  const operationId = randomUUID();
  const listener = (
    _event: Electron.IpcRendererEvent,
    progress: LegacySaveExportIpcProgress
  ) => {
    if (progress.operationId === operationId) onProgress?.(progress);
  };

  ipcRenderer.on("on-game-artifact-export-progress", listener);
  try {
    return await ipcRenderer.invoke(
      "exportGameArtifact",
      operationId,
      gameArtifactId,
      suggestedName
    );
  } finally {
    ipcRenderer.removeListener("on-game-artifact-export-progress", listener);
  }
};

contextBridge.exposeInMainWorld("electron", {
  onCloudSaveAutomaticSyncModeChanged: (
    callback: (event: CloudSaveAutomaticSyncModeChangedEvent) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      payload: CloudSaveAutomaticSyncModeChangedEvent
    ) => callback(payload);
    ipcRenderer.on("on-cloud-save-automatic-sync-mode-changed", listener);
    return () =>
      ipcRenderer.removeListener(
        "on-cloud-save-automatic-sync-mode-changed",
        listener
      );
  },
  onCloudSaveAutomaticSync: (
    callback: (event: CloudSaveAutomaticSyncEvent) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      payload: CloudSaveAutomaticSyncEvent
    ) => callback(payload);
    ipcRenderer.on("on-cloud-save-automatic-sync", listener);
    return () =>
      ipcRenderer.removeListener("on-cloud-save-automatic-sync", listener);
  },
  getCloudSaveOverview: (objectId: string, shop: GameShop) =>
    ipcRenderer.invoke(
      "getCloudSaveOverview",
      objectId,
      shop
    ) as Promise<CloudSaveOverview>,
  getCloudSaveV2FileDetails: (objectId: string, shop: GameShop) =>
    ipcRenderer.invoke(
      "getCloudSaveV2FileDetails",
      objectId,
      shop
    ) as Promise<CloudSaveV2FileDetails>,
  getRetroArchLocalBatteryCandidates: (objectId: string, shop: GameShop) =>
    ipcRenderer.invoke(
      "getRetroArchLocalBatteryCandidates",
      objectId,
      shop
    ) as Promise<RetroArchLocalBatteryCandidate[]>,
  selectRetroArchLocalBattery: (
    objectId: string,
    shop: GameShop,
    romPath: string,
    signature: string
  ) =>
    ipcRenderer.invoke(
      "selectRetroArchLocalBattery",
      objectId,
      shop,
      romPath,
      signature
    ) as Promise<void>,
  getRetroArchLegacyBatteryCandidates: (objectId: string, shop: GameShop) =>
    ipcRenderer.invoke(
      "getRetroArchLegacyBatteryCandidates",
      objectId,
      shop
    ) as Promise<RetroArchLegacyBatteryCandidate[]>,
  selectRetroArchLegacyBattery: (
    objectId: string,
    shop: GameShop,
    rawPath: string
  ) =>
    ipcRenderer.invoke(
      "selectRetroArchLegacyBattery",
      objectId,
      shop,
      rawPath
    ) as Promise<void>,
  deleteGameCloudSaveData: (objectId: string, shop: GameShop) =>
    ipcRenderer.invoke(
      "deleteGameCloudSaveData",
      objectId,
      shop
    ) as Promise<void>,
  selectCloudSaveCustomPath: (
    objectId: string,
    shop: GameShop,
    kind: "file" | "dir" = "dir"
  ) =>
    ipcRenderer.invoke(
      "selectCloudSaveCustomPath",
      objectId,
      shop,
      kind
    ) as Promise<SelectCloudSaveCustomPathResult>,
  selectEmulatorDestination: (
    objectId: string,
    shop: GameShop,
    rawPath: string,
    kind: "save" | "state"
  ) =>
    ipcRenderer.invoke(
      "selectEmulatorDestination",
      objectId,
      shop,
      rawPath,
      kind
    ) as Promise<{ canceled: boolean }>,
  removeEmulatorDestination: (
    objectId: string,
    shop: GameShop,
    rawPath: string,
    kind: "save" | "state"
  ) =>
    ipcRenderer.invoke(
      "removeEmulatorDestination",
      objectId,
      shop,
      rawPath,
      kind
    ) as Promise<void>,
  createCloudSaveCustomPathRebindApproval: (
    objectId: string,
    shop: GameShop,
    rawPath: string
  ) =>
    ipcRenderer.invoke(
      "createCloudSaveCustomPathRebindApproval",
      objectId,
      shop,
      rawPath
    ) as Promise<CloudSaveCustomPathApproval>,
  confirmCloudSaveCustomPathRebindApproval: (
    approvalId: string,
    objectId: string,
    shop: GameShop
  ) =>
    ipcRenderer.invoke(
      "confirmCloudSaveCustomPathRebindApproval",
      approvalId,
      objectId,
      shop
    ) as Promise<ConfirmCloudSaveCustomPathRebindApprovalResult>,
  getPendingCloudSaveCustomPathApproval: (objectId: string, shop: GameShop) =>
    ipcRenderer.invoke(
      "getPendingCloudSaveCustomPathApproval",
      objectId,
      shop
    ) as Promise<CloudSaveCustomPathApproval | null>,
  selectCloudSaveCustomPathApproval: (
    approvalId: string,
    selectedPath?: string,
    selectionMode?: "file" | "dir"
  ) =>
    ipcRenderer.invoke(
      "selectCloudSaveCustomPathApproval",
      approvalId,
      selectedPath,
      selectionMode
    ) as Promise<SelectCloudSaveCustomPathApprovalResult>,
  confirmCloudSaveCustomPathApproval: (approvalId: string) =>
    ipcRenderer.invoke(
      "confirmCloudSaveCustomPathApproval",
      approvalId
    ) as Promise<ConfirmCloudSaveCustomPathApprovalResult>,
  dismissCloudSaveCustomPathApproval: (approvalId: string) =>
    ipcRenderer.invoke(
      "dismissCloudSaveCustomPathApproval",
      approvalId
    ) as Promise<void>,
  removeCloudSaveCustomPath: (
    objectId: string,
    shop: GameShop,
    rawPath: string
  ) =>
    ipcRenderer.invoke(
      "removeCloudSaveCustomPath",
      objectId,
      shop,
      rawPath
    ) as Promise<void>,
  setCloudSaveAutomaticSyncEnabled: (
    objectId: string,
    shop: GameShop,
    enabled: boolean
  ) =>
    ipcRenderer.invoke(
      "setCloudSaveAutomaticSyncEnabled",
      objectId,
      shop,
      enabled
    ) as Promise<boolean>,
  syncCloudSaveOnGamePage: (objectId: string, shop: GameShop) =>
    ipcRenderer.invoke(
      "syncCloudSaveOnGamePage",
      objectId,
      shop
    ) as Promise<SyncCloudSaveOnGamePageResult>,
  syncGameCloudSave: (
    objectId: string,
    shop: GameShop,
    onProgress?: (progress: CloudSaveSyncProgressPayload) => void
  ) =>
    invokeCloudSaveOperation("syncGameCloudSave", [objectId, shop], onProgress),
  syncGameCloudSaveFromModal: (
    objectId: string,
    shop: GameShop,
    approvalId: string | null,
    onProgress?: (progress: CloudSaveSyncProgressPayload) => void
  ) =>
    invokeCloudSaveOperation<CloudSaveModalSyncResult>(
      "syncGameCloudSaveFromModal",
      [objectId, shop, approvalId],
      onProgress
    ),
  syncCloudSaveAfterCustomPathRebind: (
    objectId: string,
    shop: GameShop,
    rawPath: string,
    onProgress?: (progress: CloudSaveSyncProgressPayload) => void
  ) =>
    invokeCloudSaveOperation(
      "syncCloudSaveAfterCustomPathRebind",
      [objectId, shop, rawPath],
      onProgress
    ),
  resolveCloudSaveConflict: (
    objectId: string,
    shop: GameShop,
    resolution: CloudSaveConflictResolution,
    onProgress?: (progress: CloudSaveSyncProgressPayload) => void
  ) =>
    invokeCloudSaveOperation(
      "resolveCloudSaveConflict",
      [objectId, shop, resolution],
      onProgress
    ),
  /* Torrenting */
  startGameDownload: (payload: StartGameDownloadPayload) =>
    ipcRenderer.invoke("startGameDownload", payload),
  saveGlobalTrackers: (
    manual: string[],
    url: string | null,
    appendManual: boolean,
    appendUrl: boolean
  ) =>
    ipcRenderer.invoke(
      "saveGlobalTrackers",
      manual,
      url,
      appendManual,
      appendUrl
    ) as Promise<void>,
  addGameToQueue: (payload: StartGameDownloadPayload) =>
    ipcRenderer.invoke("addGameToQueue", payload),
  cancelGameDownload: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("cancelGameDownload", shop, objectId),
  pauseGameDownload: (shop: GameShop, objectId: string, confirmed?: boolean) =>
    ipcRenderer.invoke("pauseGameDownload", shop, objectId, confirmed),
  getDownloadPauseWarning: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("getDownloadPauseWarning", shop, objectId),
  resumeGameDownload: (
    shop: GameShop,
    objectId: string,
    strategy?: "interruptActive" | "queueIfActive"
  ) => ipcRenderer.invoke("resumeGameDownload", shop, objectId, strategy),
  pauseGameSeed: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("pauseGameSeed", shop, objectId),
  resumeGameSeed: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("resumeGameSeed", shop, objectId),
  updateDownloadQueuePosition: (
    shop: GameShop,
    objectId: string,
    direction: "up" | "down"
  ) =>
    ipcRenderer.invoke(
      "updateDownloadQueuePosition",
      shop,
      objectId,
      direction
    ),
  setDownloadQueuePosition: (
    shop: GameShop,
    objectId: string,
    targetIndex: number
  ) =>
    ipcRenderer.invoke("setDownloadQueuePosition", shop, objectId, targetIndex),
  setPausedDownloadPosition: (
    shop: GameShop,
    objectId: string,
    targetIndex: number
  ) =>
    ipcRenderer.invoke(
      "setPausedDownloadPosition",
      shop,
      objectId,
      targetIndex
    ),
  moveDownloadPlacement: (
    shop: GameShop,
    objectId: string,
    targetArea: "hero" | "queue" | "paused",
    targetIndex?: number,
    confirmed?: boolean
  ) =>
    ipcRenderer.invoke(
      "moveDownloadPlacement",
      shop,
      objectId,
      targetArea,
      targetIndex,
      confirmed
    ),
  getDownloadLayoutState: () =>
    ipcRenderer.invoke(
      "getDownloadLayoutState"
    ) as Promise<DownloadLayoutState>,
  onDownloadProgress: (cb: (value: DownloadProgress | null) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      value: DownloadProgress | null
    ) => cb(value);
    ipcRenderer.on("on-download-progress", listener);
    return () => ipcRenderer.removeListener("on-download-progress", listener);
  },
  onHardDelete: (cb: () => void) => {
    const listener = (_event: Electron.IpcRendererEvent) => cb();
    ipcRenderer.on("on-hard-delete", listener);
    return () => ipcRenderer.removeListener("on-hard-delete", listener);
  },
  onSeedingStatus: (cb: (value: SeedingStatus[]) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      value: SeedingStatus[]
    ) => cb(value);
    ipcRenderer.on("on-seeding-status", listener);
    return () => ipcRenderer.removeListener("on-seeding-status", listener);
  },
  getTorrentFiles: (magnet: string) =>
    ipcRenderer.invoke("getTorrentFiles", magnet) as Promise<
      { ok: true; data: TorrentFilesResponse } | { ok: false; error: string }
    >,
  getDebridFiles: (magnet: string, provider: Downloader) =>
    ipcRenderer.invoke("getDebridFiles", magnet, provider) as Promise<
      { ok: true; data: TorrentFilesResponse } | { ok: false; error: string }
    >,

  /* Catalogue */
  getGameShopDetails: (
    objectId: string,
    shop: GameShop,
    language: string,
    options?: GameArtworkOptions
  ) =>
    ipcRenderer.invoke("getGameShopDetails", objectId, shop, language, options),
  getRandomGame: () => ipcRenderer.invoke("getRandomGame"),
  getGameStats: (objectId: string, shop: GameShop) =>
    ipcRenderer.invoke("getGameStats", objectId, shop),
  getCatalogueNames: (list: "developers" | "publishers") =>
    ipcRenderer.invoke("getCatalogueNames", list),
  getGameAssets: (
    objectId: string,
    shop: GameShop,
    options?: GameAssetsOptions
  ) => ipcRenderer.invoke("getGameAssets", objectId, shop, options),
  onUpdateAchievements: (
    objectId: string,
    shop: GameShop,
    cb: (achievements: UserAchievement[]) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      achievements: UserAchievement[]
    ) => cb(achievements);
    ipcRenderer.on(`on-update-achievements-${objectId}-${shop}`, listener);
    return () =>
      ipcRenderer.removeListener(
        `on-update-achievements-${objectId}-${shop}`,
        listener
      );
  },

  /* Emulators */
  getEmulatorConfigs: () => ipcRenderer.invoke("getEmulatorConfigs"),
  getRpcs3ConfigRootStatus: () =>
    ipcRenderer.invoke("getRpcs3ConfigRootStatus"),
  getEmulatorDiscIdentityStatus: (objectId: string, shop: GameShop) =>
    ipcRenderer.invoke("getEmulatorDiscIdentityStatus", objectId, shop),
  setRpcs3ConfigRoot: (root: string) =>
    ipcRenderer.invoke("setRpcs3ConfigRoot", root),
  getShadps4DataDirStatus: () => ipcRenderer.invoke("getShadps4DataDirStatus"),
  setShadps4DataDir: (dir: string | null) =>
    ipcRenderer.invoke("setShadps4DataDir", dir),
  detectEmulators: () => ipcRenderer.invoke("detectEmulators"),
  detectEmulator: (
    system: EmulatorSystem,
    options?: { includeDriveRoots?: boolean }
  ) => ipcRenderer.invoke("detectEmulator", system, options),
  previewEmulatorExecutable: (
    system: EmulatorSystem,
    executablePath?: string | null
  ) => ipcRenderer.invoke("previewEmulatorExecutable", system, executablePath),
  setEmulatorExecutablePath: (
    system: EmulatorSystem,
    executablePath: string | null
  ) => ipcRenderer.invoke("setEmulatorExecutablePath", system, executablePath),
  setEmulatorBiosPath: (system: EmulatorSystem, biosPath: string | null) =>
    ipcRenderer.invoke("setEmulatorBiosPath", system, biosPath),
  addRomFolder: (
    system: EmulatorSystem,
    folderPath: string,
    scanSubfolders: boolean,
    language?: string
  ) =>
    ipcRenderer.invoke(
      "addRomFolder",
      system,
      folderPath,
      scanSubfolders,
      language
    ),
  registerRomFolder: (
    system: EmulatorSystem,
    folderPath: string,
    scanSubfolders: boolean
  ) =>
    ipcRenderer.invoke("registerRomFolder", system, folderPath, scanSubfolders),
  removeRomFolder: (system: EmulatorSystem, folderId: string) =>
    ipcRenderer.invoke("removeRomFolder", system, folderId),
  listEmulatorRoms: (system: EmulatorSystem) =>
    ipcRenderer.invoke("listEmulatorRoms", system),
  toggleRomFolderSubfolders: (
    system: EmulatorSystem,
    folderId: string,
    scanSubfolders: boolean
  ) =>
    ipcRenderer.invoke(
      "toggleRomFolderSubfolders",
      system,
      folderId,
      scanSubfolders
    ),
  rescanEmulator: (system: EmulatorSystem, language?: string) =>
    ipcRenderer.invoke("rescanEmulator", system, language),
  checkEmulatorFirmware: (
    system: EmulatorSystem,
    executablePath: string | null
  ) => ipcRenderer.invoke("checkEmulatorFirmware", system, executablePath),
  checkShadps4TrophyKey: (executablePath: string | null) =>
    ipcRenderer.invoke("checkShadps4TrophyKey", executablePath),
  checkEmulatorBios: (
    system: EmulatorSystem,
    executablePath: string | null,
    manualBiosPath?: string | null
  ) =>
    ipcRenderer.invoke(
      "checkEmulatorBios",
      system,
      executablePath,
      manualBiosPath ?? null
    ),
  getEmulatorInstallOptions: (binary: EmulatorBinary) =>
    ipcRenderer.invoke("getEmulatorInstallOptions", binary),
  installEmulator: (binary: EmulatorBinary, optionId: string) =>
    ipcRenderer.invoke("installEmulator", binary, optionId),
  onEmulatorInstallProgress: (
    cb: (payload: EmulatorInstallProgress) => void
  ) => {
    const listener = (_event: unknown, payload: EmulatorInstallProgress) =>
      cb(payload);
    ipcRenderer.on("on-emulator-install-progress", listener);
    return () =>
      ipcRenderer.removeListener("on-emulator-install-progress", listener);
  },
  getRecompilationInstallState: (ref: RecompilationRef) =>
    ipcRenderer.invoke("getRecompilationInstallState", ref),
  installRecompilation: (ref: RecompilationRef, parentDirectory?: string) =>
    ipcRenderer.invoke("installRecompilation", ref, parentDirectory),
  uninstallRecompilation: (ref: RecompilationRef) =>
    ipcRenderer.invoke("uninstallRecompilation", ref),
  openRecompilationFolder: (ref: RecompilationRef) =>
    ipcRenderer.invoke("openRecompilationFolder", ref),
  playRecompilation: (ref: RecompilationRef) =>
    ipcRenderer.invoke("playRecompilation", ref),
  closeRecompilation: (ref: RecompilationRef) =>
    ipcRenderer.invoke("closeRecompilation", ref),
  getRecompilationRomState: (ref: RecompilationRef) =>
    ipcRenderer.invoke("getRecompilationRomState", ref),
  setRecompilationRom: (
    ref: RecompilationRef,
    choice: { source: RecompilationRomSource; path?: string }
  ) => ipcRenderer.invoke("setRecompilationRom", ref, choice),
  checkRecompilationRom: (ref: RecompilationRef, path: string) =>
    ipcRenderer.invoke("checkRecompilationRom", ref, path),
  extractRecompilationRomPkg: (ref: RecompilationRef, pkgPath: string) =>
    ipcRenderer.invoke("extractRecompilationRomPkg", ref, pkgPath),
  hasPs4GameFolder: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("hasPs4GameFolder", shop, objectId),
  checkPs4Pkg: (
    shop: GameShop,
    objectId: string,
    pkgPath: string,
    accept: Ps4PkgAccept
  ) => ipcRenderer.invoke("checkPs4Pkg", shop, objectId, pkgPath, accept),
  applyPs4Update: (shop: GameShop, objectId: string, pkgPath: string) =>
    ipcRenderer.invoke("applyPs4Update", shop, objectId, pkgPath),
  extractPs4GamePkg: (
    shop: GameShop,
    objectId: string,
    pkgPath?: string | null
  ) => ipcRenderer.invoke("extractPs4GamePkg", shop, objectId, pkgPath),
  cancelPs4PkgJob: () => ipcRenderer.invoke("cancelPs4PkgJob"),
  onPs4PkgJob: (cb: (event: Ps4PkgJobEvent) => void) => {
    const listener = (_event: unknown, payload: Ps4PkgJobEvent) => cb(payload);
    ipcRenderer.on("on-ps4-pkg-job", listener);
    return () => ipcRenderer.removeListener("on-ps4-pkg-job", listener);
  },
  prepareRecompilation: (ref: RecompilationRef) =>
    ipcRenderer.invoke("prepareRecompilation", ref),
  onRecompilationPrepareProgress: (
    cb: (payload: RecompilationPrepareProgress) => void
  ) => {
    const listener = (_event: unknown, payload: RecompilationPrepareProgress) =>
      cb(payload);
    ipcRenderer.on("on-recompilation-prepare-progress", listener);
    return () =>
      ipcRenderer.removeListener("on-recompilation-prepare-progress", listener);
  },
  onRecompilationInstallProgress: (
    cb: (payload: RecompilationInstallProgress) => void
  ) => {
    const listener = (_event: unknown, payload: RecompilationInstallProgress) =>
      cb(payload);
    ipcRenderer.on("on-recompilation-install-progress", listener);
    return () =>
      ipcRenderer.removeListener("on-recompilation-install-progress", listener);
  },
  /* RetroArch */
  getRetroArchConfig: () => ipcRenderer.invoke("getRetroArchConfig"),
  detectRetroArch: (options?: { includeDriveRoots?: boolean }) =>
    ipcRenderer.invoke("detectRetroArch", options),
  previewRetroArchExecutable: (executablePath?: string | null) =>
    ipcRenderer.invoke("previewRetroArchExecutable", executablePath ?? null),
  setRetroArchExecutablePath: (executablePath: string | null) =>
    ipcRenderer.invoke("setRetroArchExecutablePath", executablePath),
  setRetroArchCoresDir: (coresDir: string | null) =>
    ipcRenderer.invoke("setRetroArchCoresDir", coresDir),
  getRetroArchInstallOptions: () =>
    ipcRenderer.invoke("getRetroArchInstallOptions"),
  installRetroArch: (optionId: string) =>
    ipcRenderer.invoke("installRetroArch", optionId),
  installRetroArchCore: (core: RetroArchCoreName) =>
    ipcRenderer.invoke("installRetroArchCore", core),
  installAllRetroArchCores: () =>
    ipcRenderer.invoke("installAllRetroArchCores"),
  onRetroArchCoreInstallProgress: (
    cb: (payload: RetroArchCoreInstallProgress) => void
  ) => {
    const listener = (_event: unknown, payload: RetroArchCoreInstallProgress) =>
      cb(payload);
    ipcRenderer.on("on-retroarch-core-install-progress", listener);
    return () =>
      ipcRenderer.removeListener(
        "on-retroarch-core-install-progress",
        listener
      );
  },
  onRetroArchInstallProgress: (
    cb: (payload: RetroArchInstallProgress) => void
  ) => {
    const listener = (_event: unknown, payload: RetroArchInstallProgress) =>
      cb(payload);
    ipcRenderer.on("on-retroarch-install-progress", listener);
    return () =>
      ipcRenderer.removeListener("on-retroarch-install-progress", listener);
  },
  importRetroArchRoms: (
    folders: { path: string; scanSubfolders: boolean }[],
    language: string
  ) => ipcRenderer.invoke("importRetroArchRoms", folders, language),
  cancelRetroArchImport: (requestId: string) =>
    ipcRenderer.invoke("cancelRetroArchImport", requestId),
  rescanRetroArch: (language?: string) =>
    ipcRenderer.invoke("rescanRetroArch", language),
  listRetroArchRoms: () => ipcRenderer.invoke("listRetroArchRoms"),
  getActiveRetroArchImport: () =>
    ipcRenderer.invoke("getActiveRetroArchImport"),
  previewRetroArchRomFolder: (folderPath: string, scanSubfolders: boolean) =>
    ipcRenderer.invoke("previewRetroArchRomFolder", folderPath, scanSubfolders),
  checkRetroArchExecutable: () =>
    ipcRenderer.invoke("checkRetroArchExecutable"),
  removeRetroArch: (options?: { removeGames?: boolean }) =>
    ipcRenderer.invoke("removeRetroArch", options),
  addRetroArchRomFolder: (folderPath: string, scanSubfolders: boolean) =>
    ipcRenderer.invoke("addRetroArchRomFolder", folderPath, scanSubfolders),
  changeRetroArchRomFolder: (folderId: string, newPath: string) =>
    ipcRenderer.invoke("changeRetroArchRomFolder", folderId, newPath),
  removeRetroArchRomFolder: (folderId: string) =>
    ipcRenderer.invoke("removeRetroArchRomFolder", folderId),
  toggleRetroArchSubfolders: (folderId: string, scanSubfolders: boolean) =>
    ipcRenderer.invoke("toggleRetroArchSubfolders", folderId, scanSubfolders),
  onRetroArchImportProgress: (
    cb: (
      payload:
        | {
            type: "progress";
            requestId: string;
            phase: "scanning" | "matching";
            processed: number;
            total: number;
            percent: number;
            currentFile: string | null;
            status: "matched" | "unmatched" | null;
            discovered: number;
            matched: number;
            sizeBytes: number;
          }
        | {
            type: "done" | "cancelled";
            requestId: string;
            fileCount: number;
            sizeBytes: number;
            matched: number;
            unmatched: number;
            unmatchedFiles: { name: string; reason: "unmatched" }[];
          }
        | {
            type: "error";
            requestId: string;
            message: string;
          }
    ) => void
  ) => {
    const channel = "on-retroarch-import-progress";
    const listener = (_event: Electron.IpcRendererEvent, payload: unknown) =>
      cb(payload as Parameters<typeof cb>[0]);
    ipcRenderer.on(channel, listener);
    return () => ipcRenderer.removeListener(channel, listener);
  },
  onRetroArchImportStatus: (cb: (importing: boolean) => void) => {
    const channel = "on-retroarch-import-status";
    const listener = (_event: Electron.IpcRendererEvent, importing: boolean) =>
      cb(importing);
    ipcRenderer.on(channel, listener);
    return () => ipcRenderer.removeListener(channel, listener);
  },
  previewRomFolder: (
    system: EmulatorSystem,
    folderPath: string,
    scanSubfolders: boolean
  ) =>
    ipcRenderer.invoke("previewRomFolder", system, folderPath, scanSubfolders),
  getEmulatorRomPaths: (system: EmulatorSystem) =>
    ipcRenderer.invoke("getEmulatorRomPaths", system),
  addEmulatorRomPath: (system: EmulatorSystem, folderPath: string) =>
    ipcRenderer.invoke("addEmulatorRomPath", system, folderPath),
  getRpcs3DefaultSources: () => ipcRenderer.invoke("getRpcs3DefaultSources"),
  removeEmulator: (
    system: EmulatorSystem,
    options?: { removeGames?: boolean }
  ) => ipcRenderer.invoke("removeEmulator", system, options),
  checkEmulatorExecutable: (system: EmulatorSystem) =>
    ipcRenderer.invoke("checkEmulatorExecutable", system),
  importLaunchboxRoms: (
    system: EmulatorSystem,
    folders: { path: string; scanSubfolders: boolean }[],
    language: string
  ) => ipcRenderer.invoke("importLaunchboxRoms", system, folders, language),
  cancelLaunchboxImport: (requestId: string) =>
    ipcRenderer.invoke("cancelLaunchboxImport", requestId),
  scanPs2Memcards: (input: Ps2MemcardScanInput) =>
    ipcRenderer.invoke("scanPs2Memcards", input),
  cancelPs2MemcardScan: (requestId: string) =>
    ipcRenderer.invoke("cancelPs2MemcardScan", requestId),
  onPs2MemcardScanProgress: (
    requestId: string,
    cb: (payload: Ps2MemcardScanProgress) => void
  ) => {
    const channel = `on-ps2-memcard-scan-progress-${requestId}`;
    const listener = (_event: Electron.IpcRendererEvent, payload: unknown) =>
      cb(payload as Ps2MemcardScanProgress);
    ipcRenderer.on(channel, listener);
    return () => ipcRenderer.removeListener(channel, listener);
  },
  listPs2MemcardSaves: (): Promise<Ps2MemoryCardSaveRecord[]> =>
    ipcRenderer.invoke("listPs2MemcardSaves"),
  forgetPs2MemcardSave: (cardFilePath: string, folderName: string) =>
    ipcRenderer.invoke("forgetPs2MemcardSave", cardFilePath, folderName),
  forgetPs2MemcardCard: (cardFilePath: string) =>
    ipcRenderer.invoke("forgetPs2MemcardCard", cardFilePath),
  exportPs2Save: (
    cardFilePath: string,
    folderName: string,
    suggestedName: string
  ): Promise<Ps2ExportResult> =>
    ipcRenderer.invoke(
      "exportPs2Save",
      cardFilePath,
      folderName,
      suggestedName
    ),
  scanPs1Memcards: (input: Ps2MemcardScanInput) =>
    ipcRenderer.invoke("scanPs1Memcards", input),
  cancelPs1MemcardScan: (requestId: string) =>
    ipcRenderer.invoke("cancelPs1MemcardScan", requestId),
  onPs1MemcardScanProgress: (
    requestId: string,
    cb: (payload: Ps2MemcardScanProgress) => void
  ) => {
    const channel = `on-ps1-memcard-scan-progress-${requestId}`;
    const listener = (_event: Electron.IpcRendererEvent, payload: unknown) =>
      cb(payload as Ps2MemcardScanProgress);
    ipcRenderer.on(channel, listener);
    return () => ipcRenderer.removeListener(channel, listener);
  },
  listPs1MemcardSaves: (): Promise<Ps2MemoryCardSaveRecord[]> =>
    ipcRenderer.invoke("listPs1MemcardSaves"),
  forgetPs1MemcardSave: (cardFilePath: string, identifier: string) =>
    ipcRenderer.invoke("forgetPs1MemcardSave", cardFilePath, identifier),
  forgetPs1MemcardCard: (cardFilePath: string) =>
    ipcRenderer.invoke("forgetPs1MemcardCard", cardFilePath),
  exportPs1Save: (
    cardFilePath: string,
    identifier: string,
    suggestedName: string
  ): Promise<Ps2ExportResult> =>
    ipcRenderer.invoke(
      "exportPs1Save",
      cardFilePath,
      identifier,
      suggestedName
    ),
  uploadEmulationSave: (
    platform: EmulationSavePlatform,
    cardFilePath: string,
    folderName: string
  ): Promise<EmulationCloudSave> =>
    ipcRenderer.invoke(
      "uploadEmulationSave",
      platform,
      cardFilePath,
      folderName
    ),
  uploadWiiEmulationSave: (
    dataBinPath: string,
    objectId: string
  ): Promise<EmulationCloudSave> =>
    ipcRenderer.invoke("uploadWiiEmulationSave", dataBinPath, objectId),
  uploadEmulationSavesForCard: (
    platform: EmulationSavePlatform,
    cardFilePath: string
  ): Promise<{ uploaded: number; total: number }> =>
    ipcRenderer.invoke("uploadEmulationSavesForCard", platform, cardFilePath),
  onEmulationBackupProgress: (
    cb: (payload: EmulationBackupProgress) => void
  ) => {
    const channel = "on-emulation-backup-progress";
    const listener = (_event: Electron.IpcRendererEvent, payload: unknown) =>
      cb(payload as EmulationBackupProgress);
    ipcRenderer.on(channel, listener);
    return () => ipcRenderer.removeListener(channel, listener);
  },
  getActiveEmulationBackups: (): Promise<EmulationBackupProgress[]> =>
    ipcRenderer.invoke("getActiveEmulationBackups"),
  listEmulationSaves: (
    platform: EmulationSavePlatform,
    objectId?: string | null
  ): Promise<EmulationCloudSave[]> =>
    ipcRenderer.invoke("listEmulationSaves", platform, objectId),
  listLocalEmulationSaves: (
    platform: EmulationSavePlatform
  ): Promise<Ps2MemoryCardSaveRecord[]> =>
    ipcRenderer.invoke("listLocalEmulationSaves", platform),
  getMemcardRestoreTargets: (
    platform: EmulationSavePlatform,
    metadata?: EmulationSaveMetadata | Record<string, unknown> | null
  ): Promise<MemcardRestoreTarget[]> =>
    ipcRenderer.invoke("getMemcardRestoreTargets", platform, metadata),
  inspectMemcard: (
    platform: EmulationSavePlatform,
    cardFilePath: string
  ): Promise<MemcardFormatState> =>
    ipcRenderer.invoke("inspectMemcard", platform, cardFilePath),
  restoreEmulationSave: (
    platform: EmulationSavePlatform,
    saveId: string,
    targetCardFilePath: string,
    metadata?: EmulationSaveMetadata | Record<string, unknown> | null,
    sourceFileName?: string
  ): Promise<MemcardRestoreResult> =>
    ipcRenderer.invoke(
      "restoreEmulationSave",
      platform,
      saveId,
      targetCardFilePath,
      metadata,
      sourceFileName
    ),
  deleteEmulationSave: (saveId: string): Promise<void> =>
    ipcRenderer.invoke("deleteEmulationSave", saveId),
  updateEmulationSaveLabel: (
    saveId: string,
    label: string
  ): Promise<EmulationCloudSave> =>
    ipcRenderer.invoke("updateEmulationSaveLabel", saveId, label),
  onClassicsImportProgress: (
    cb: (
      payload:
        | {
            type: "progress";
            requestId: string;
            system: EmulatorSystem;
            phase: "scanning" | "matching";
            processed: number;
            total: number;
            percent: number;
            currentFile: string | null;
            status: "matched" | "wrong_platform" | "unmatched" | null;
            discovered: number;
            matched: number;
            sizeBytes: number;
          }
        | {
            type: "done" | "cancelled";
            requestId: string;
            system: EmulatorSystem;
            unsupportedPackages: number;
            fileCount: number;
            sizeBytes: number;
            matched: number;
            unmatched: number;
            unmatchedFiles: {
              name: string;
              reason: "wrong_platform" | "unmatched" | "unsupported_package";
            }[];
          }
        | {
            type: "error";
            requestId: string;
            system: EmulatorSystem;
            message: string;
          }
    ) => void
  ) => {
    const channel = "on-classics-import-progress";
    const listener = (_event: Electron.IpcRendererEvent, payload: unknown) =>
      cb(payload as Parameters<typeof cb>[0]);
    ipcRenderer.on(channel, listener);
    return () => ipcRenderer.removeListener(channel, listener);
  },

  /* User preferences */
  getUserPreferences: () => ipcRenderer.invoke("getUserPreferences"),
  updateUserPreferences: (preferences: Partial<UserPreferences>) =>
    ipcRenderer.invoke("updateUserPreferences", preferences),
  onUserPreferencesUpdated: (
    cb: (preferences: UserPreferences | null) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      preferences: UserPreferences | null
    ) => cb(preferences);
    ipcRenderer.on("on-user-preferences-updated", listener);
    return () =>
      ipcRenderer.removeListener("on-user-preferences-updated", listener);
  },
  getScreenshotInputStatus: (): Promise<ScreenshotInputStatus> =>
    ipcRenderer.invoke("getScreenshotInputStatus"),
  onScreenshotInputStatusChange: (
    cb: (status: ScreenshotInputStatus) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      status: ScreenshotInputStatus
    ) => cb(status);
    ipcRenderer.on("on-screenshot-input-status-change", listener);
    return () =>
      ipcRenderer.removeListener("on-screenshot-input-status-change", listener);
  },
  autoLaunch: (autoLaunchProps: { enabled: boolean; minimized: boolean }) =>
    ipcRenderer.invoke("autoLaunch", autoLaunchProps),
  authenticateRealDebrid: (apiToken: string) =>
    ipcRenderer.invoke("authenticateRealDebrid", apiToken),
  authenticatePremiumize: (apiToken: string) =>
    ipcRenderer.invoke("authenticatePremiumize", apiToken),
  authenticateAllDebrid: (apiToken: string) =>
    ipcRenderer.invoke("authenticateAllDebrid", apiToken),
  authenticateTorBox: (apiToken: string) =>
    ipcRenderer.invoke("authenticateTorBox", apiToken),

  /* Download sources */
  addDownloadSource: (url: string) =>
    ipcRenderer.invoke("addDownloadSource", url),
  removeDownloadSource: (url: string, removeAll?: boolean) =>
    ipcRenderer.invoke("removeDownloadSource", url, removeAll),
  getDownloadSources: () => ipcRenderer.invoke("getDownloadSources"),
  syncDownloadSources: () => ipcRenderer.invoke("syncDownloadSources"),
  getDownloadSourcesCheckBaseline: () =>
    ipcRenderer.invoke("getDownloadSourcesCheckBaseline"),
  getDownloadSourcesSinceValue: () =>
    ipcRenderer.invoke("getDownloadSourcesSinceValue"),

  /* Library */
  toggleAutomaticCloudSync: (
    shop: GameShop,
    objectId: string,
    automaticCloudSync: boolean
  ) =>
    ipcRenderer.invoke(
      "toggleAutomaticCloudSync",
      shop,
      objectId,
      automaticCloudSync
    ),
  setGameHydraPlaytimeEnabled: (
    shop: GameShop,
    objectId: string,
    enabled: boolean
  ) =>
    ipcRenderer.invoke("setGameHydraPlaytimeEnabled", shop, objectId, enabled),
  toggleGameMangohud: (
    shop: GameShop,
    objectId: string,
    autoRunMangohud: boolean
  ) =>
    ipcRenderer.invoke("toggleGameMangohud", shop, objectId, autoRunMangohud),
  toggleGameGamemode: (
    shop: GameShop,
    objectId: string,
    autoRunGamemode: boolean
  ) =>
    ipcRenderer.invoke("toggleGameGamemode", shop, objectId, autoRunGamemode),
  isGamemodeAvailable: () => ipcRenderer.invoke("isGamemodeAvailable"),
  isSteamAppExecutable: (appId: string, executablePath: string) =>
    ipcRenderer.invoke("isSteamAppExecutable", appId, executablePath),
  installGameOnSteam: (steamAppId: string) =>
    ipcRenderer.invoke("installGameOnSteam", steamAppId),
  uninstallGameOnSteam: (steamAppId: string) =>
    ipcRenderer.invoke("uninstallGameOnSteam", steamAppId),
  isMangohudAvailable: () => ipcRenderer.invoke("isMangohudAvailable"),
  isWinetricksAvailable: () => ipcRenderer.invoke("isWinetricksAvailable"),
  addGameToLibrary: (
    shop: GameShop,
    objectId: string,
    title: string,
    platform?: string | null
  ) => ipcRenderer.invoke("addGameToLibrary", shop, objectId, title, platform),
  addCustomGameToLibrary: (
    title: string,
    executablePath: string,
    iconUrl?: string,
    logoImageUrl?: string,
    libraryHeroImageUrl?: string
  ) =>
    ipcRenderer.invoke(
      "addCustomGameToLibrary",
      title,
      executablePath,
      iconUrl,
      logoImageUrl,
      libraryHeroImageUrl
    ),
  copyCustomGameAsset: (
    sourcePath: string,
    assetType: "icon" | "logo" | "hero" | "grid"
  ) => ipcRenderer.invoke("copyCustomGameAsset", sourcePath, assetType),
  downloadGameArtwork: (artworkUrl: string): Promise<string | null> =>
    ipcRenderer.invoke("downloadGameArtwork", artworkUrl),
  saveTempFile: (fileName: string, fileData: Uint8Array) =>
    ipcRenderer.invoke("saveTempFile", fileName, fileData),
  deleteTempFile: (filePath: string) =>
    ipcRenderer.invoke("deleteTempFile", filePath),
  cleanupUnusedAssets: () => ipcRenderer.invoke("cleanupUnusedAssets"),
  updateCustomGame: (params: {
    shop: GameShop;
    objectId: string;
    title: string;
    iconUrl?: string;
    logoImageUrl?: string;
    libraryHeroImageUrl?: string;
    customCoverImageUrl?: string | null;
    originalIconPath?: string;
    originalLogoPath?: string;
    originalHeroPath?: string;
    customOriginalCoverPath?: string;
  }) => ipcRenderer.invoke("updateCustomGame", params),
  updateGameCustomAssets: (params: {
    shop: GameShop;
    objectId: string;
    title: string;
    customIconUrl?: string | null;
    customLogoImageUrl?: string | null;
    customHeroImageUrl?: string | null;
    customCoverImageUrl?: string | null;
    customOriginalIconPath?: string | null;
    customOriginalLogoPath?: string | null;
    customOriginalHeroPath?: string | null;
    customOriginalCoverPath?: string | null;
    customArtworkIds?: Partial<Record<ArtworkAssetType, number | null>>;
    clearArtworkTypes?: ArtworkAssetType[];
  }) => ipcRenderer.invoke("updateGameCustomAssets", params),
  getGameArtwork: (
    shop: GameShop,
    objectId: string,
    kind: ArtworkKind,
    page?: number
  ): Promise<ArtworkPage | null> =>
    ipcRenderer.invoke("getGameArtwork", shop, objectId, kind, page),
  getCoverPoster: (url: string): Promise<string | null> =>
    ipcRenderer.invoke("getCoverPoster", url),
  getGameArtworkSelection: (
    shop: GameShop,
    objectId: string
  ): Promise<GameArtworkSelection | null> =>
    ipcRenderer.invoke("getGameArtworkSelection", shop, objectId),
  setGameArtworkSelection: (params: {
    shop: GameShop;
    objectId: string;
    type: ArtworkAssetType;
    url?: string;
    artworkId?: number;
    clear?: boolean;
  }): Promise<GameArtworkSelection | null> =>
    ipcRenderer.invoke("setGameArtworkSelection", params),
  createGameShortcut: (
    shop: GameShop,
    objectId: string,
    location: ShortcutLocation
  ) => ipcRenderer.invoke("createGameShortcut", shop, objectId, location),
  updateExecutablePath: (
    shop: GameShop,
    objectId: string,
    executablePath: string | null
  ) =>
    ipcRenderer.invoke("updateExecutablePath", shop, objectId, executablePath),
  updateTrackingExecutablePaths: (
    shop: GameShop,
    objectId: string,
    trackingExecutablePaths: string[]
  ) =>
    ipcRenderer.invoke(
      "updateTrackingExecutablePaths",
      shop,
      objectId,
      trackingExecutablePaths
    ),
  addGameToFavorites: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("addGameToFavorites", shop, objectId),
  removeGameFromFavorites: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("removeGameFromFavorites", shop, objectId),
  assignGameToCollection: (
    shop: GameShop,
    objectId: string,
    collectionIds: string[]
  ) =>
    ipcRenderer.invoke("assignGameToCollection", shop, objectId, collectionIds),
  setCollectionGameOrder: (
    collectionId: string,
    games: { shop: GameShop; objectId: string }[]
  ) => ipcRenderer.invoke("setCollectionGameOrder", collectionId, games),
  setGameVisibility: (
    shop: GameShop,
    objectId: string,
    field: "isHiddenFromOthers" | "isConcealed",
    value: boolean
  ): Promise<{ isHiddenFromOthers: boolean; isConcealed: boolean }> =>
    ipcRenderer.invoke("setGameVisibility", shop, objectId, field, value),
  clearNewDownloadOptions: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("clearNewDownloadOptions", shop, objectId),
  toggleGamePin: (shop: GameShop, objectId: string, pinned: boolean) =>
    ipcRenderer.invoke("toggleGamePin", shop, objectId, pinned),
  updateLaunchOptions: (
    shop: GameShop,
    objectId: string,
    launchOptions: string | null
  ) => ipcRenderer.invoke("updateLaunchOptions", shop, objectId, launchOptions),

  selectGameWinePrefix: (
    shop: GameShop,
    objectId: string,
    winePrefixPath: string | null
  ) =>
    ipcRenderer.invoke("selectGameWinePrefix", shop, objectId, winePrefixPath),
  selectGameProtonPath: (
    shop: GameShop,
    objectId: string,
    protonPath: string | null
  ) => ipcRenderer.invoke("selectGameProtonPath", shop, objectId, protonPath),
  getInstalledProtonVersions: () =>
    ipcRenderer.invoke("getInstalledProtonVersions") as Promise<
      ProtonVersion[]
    >,
  getGameLaunchProtonVersion: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("getGameLaunchProtonVersion", shop, objectId),
  verifyExecutablePathInUse: (executablePath: string) =>
    ipcRenderer.invoke("verifyExecutablePathInUse", executablePath),
  getLibrary: (includeConcealed = false) =>
    ipcRenderer.invoke("getLibrary", includeConcealed),
  getHiddenLibrary: () => ipcRenderer.invoke("getHiddenLibrary"),
  refreshLibraryAssets: () => ipcRenderer.invoke("refreshLibraryAssets"),
  getRemoteLibrarySyncState: () =>
    ipcRenderer.invoke("getRemoteLibrarySyncState"),
  getClassicsImportStatus: (): Promise<boolean> =>
    ipcRenderer.invoke("getClassicsImportStatus"),
  getActiveClassicsImport: (): Promise<{
    requestId: string;
    system: EmulatorSystem;
    phase: "scanning" | "matching" | "done";
    processed: number;
    total: number;
    percent: number;
    currentFile: string | null;
    status: "matched" | "wrong_platform" | "unmatched" | null;
    discovered: number;
    matched: number;
    sizeBytes: number;
  } | null> => ipcRenderer.invoke("getActiveClassicsImport"),
  openGameInstaller: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("openGameInstaller", shop, objectId),
  hasGameInstaller: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("hasGameInstaller", shop, objectId),
  hasDownloadFolder: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("hasDownloadFolder", shop, objectId),
  getExecutablePickerPath: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("getExecutablePickerPath", shop, objectId),
  openGameInstallerPath: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("openGameInstallerPath", shop, objectId),
  openGameWinetricks: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("openGameWinetricks", shop, objectId),
  /* Proton manager */
  getProtonManagerState: () => ipcRenderer.invoke("getProtonManagerState"),
  listInstalledProtonTools: () =>
    ipcRenderer.invoke("listInstalledProtonTools"),
  listProtonReleases: (flavor: ProtonFlavor, force?: boolean) =>
    ipcRenderer.invoke("listProtonReleases", flavor, force),
  installProtonRelease: (flavor: ProtonFlavor, tag: string) =>
    ipcRenderer.invoke("installProtonRelease", flavor, tag),
  cancelProtonInstall: (flavor: ProtonFlavor, tag: string) =>
    ipcRenderer.invoke("cancelProtonInstall", flavor, tag),
  getActiveProtonInstalls: () => ipcRenderer.invoke("getActiveProtonInstalls"),
  removeProtonTool: (locationPath: string) =>
    ipcRenderer.invoke("removeProtonTool", locationPath),
  openProtonFolder: (folderPath: string) =>
    ipcRenderer.invoke("openProtonFolder", folderPath),
  onProtonInstallProgress: (cb: (progress: ProtonInstallProgress) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      progress: ProtonInstallProgress
    ) => cb(progress);
    ipcRenderer.on("on-proton-install-progress", listener);
    return () =>
      ipcRenderer.removeListener("on-proton-install-progress", listener);
  },
  /* Per-game Wine tools */
  runGameWinecfg: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("runGameWinecfg", shop, objectId),
  getGameWinetricksCatalog: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("getGameWinetricksCatalog", shop, objectId),
  installGameWinetricksVerbs: (
    shop: GameShop,
    objectId: string,
    verbs: string[]
  ) => ipcRenderer.invoke("installGameWinetricksVerbs", shop, objectId, verbs),
  openGameWinetricksGui: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("openGameWinetricksGui", shop, objectId),
  runExecutableInGamePrefix: (
    shop: GameShop,
    objectId: string,
    executablePath: string
  ) =>
    ipcRenderer.invoke(
      "runExecutableInGamePrefix",
      shop,
      objectId,
      executablePath
    ),
  killGameWineserver: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("killGameWineserver", shop, objectId),
  openGameWinePrefixFolder: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("openGameWinePrefixFolder", shop, objectId),
  /* Logs */
  getCompatLogEntries: () => ipcRenderer.invoke("getCompatLogEntries"),
  clearCompatLogEntries: () => ipcRenderer.invoke("clearCompatLogEntries"),
  listLogFiles: () => ipcRenderer.invoke("listLogFiles"),
  readLogFile: (name: string, offset?: number | null) =>
    ipcRenderer.invoke("readLogFile", name, offset),
  openLogsFolder: () => ipcRenderer.invoke("openLogsFolder"),
  onCompatLog: (cb: (entry: CompatLogEntry) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      entry: CompatLogEntry
    ) => cb(entry);
    ipcRenderer.on("on-compat-log", listener);
    return () => ipcRenderer.removeListener("on-compat-log", listener);
  },
  openGameExecutablePath: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("openGameExecutablePath", shop, objectId),
  getGameSaveFolder: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("getGameSaveFolder", shop, objectId),
  openGameSaveFolder: (
    shop: GameShop,
    objectId: string,
    saveFolderPath: string
  ) => ipcRenderer.invoke("openGameSaveFolder", shop, objectId, saveFolderPath),
  openGame: (
    shop: GameShop,
    objectId: string,
    executablePath: string,
    launchOptions?: string | null,
    epicLaunchOptions?: EpicLaunchOptions
  ) =>
    ipcRenderer.invoke(
      "openGame",
      shop,
      objectId,
      executablePath,
      launchOptions,
      epicLaunchOptions
    ),
  openClassicsGame: (
    shop: GameShop,
    objectId: string,
    discPath?: string,
    force?: boolean
  ) => ipcRenderer.invoke("openClassicsGame", shop, objectId, discPath, force),
  updateClassicsDisc: (
    shop: GameShop,
    objectId: string,
    patch: {
      selectedDiscPath?: string | null;
      dontAskDiscSelection?: boolean;
      platform?: string | null;
      addDisc?: {
        path: string;
        label: string;
        fileName: string;
        isExecutable?: boolean;
      };
      removeDiscPath?: string;
    }
  ) => ipcRenderer.invoke("updateClassicsDisc", shop, objectId, patch),
  getEmulatorRomExtensions: (system: EmulatorSystem) =>
    ipcRenderer.invoke("getEmulatorRomExtensions", system),
  closeGame: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("closeGame", shop, objectId),
  removeGameFromLibrary: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("removeGameFromLibrary", shop, objectId),
  removeGame: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("removeGame", shop, objectId),
  deleteGameFolder: (
    shop: GameShop,
    objectId: string,
    options?: { deleteSourceArchive?: boolean; keepEpicUpdateFiles?: boolean }
  ) => ipcRenderer.invoke("deleteGameFolder", shop, objectId, options),
  recheckInstalledExecutable: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("recheckInstalledExecutable", shop, objectId),
  hasSourceArchive: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("hasSourceArchive", shop, objectId),
  getGameByObjectId: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("getGameByObjectId", shop, objectId),
  getGameReviewPlaytime: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("getGameReviewPlaytime", shop, objectId),
  resetGameAchievements: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("resetGameAchievements", shop, objectId),
  changeGamePlayTime: (shop: GameShop, objectId: string, playtime: number) =>
    ipcRenderer.invoke("changeGamePlayTime", shop, objectId, playtime),
  resetGamePlayTime: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("resetGamePlayTime", shop, objectId),
  extractGameDownload: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("extractGameDownload", shop, objectId),
  scanInstalledGames: (
    additionalDirectories?: string[],
    includeDefaultDirectories?: boolean,
    addGamesToLibrary?: boolean,
    requestId?: string
  ) =>
    ipcRenderer.invoke(
      "scanInstalledGames",
      additionalDirectories,
      includeDefaultDirectories,
      addGamesToLibrary,
      requestId
    ),
  cancelScanInstalledGames: (requestId: string) =>
    ipcRenderer.invoke("cancelScanInstalledGames", requestId),
  addScannedGames: (picks: { objectId: string; executablePath: string }[]) =>
    ipcRenderer.invoke("addScannedGames", picks),
  getDefaultWinePrefixSelectionPath: () =>
    ipcRenderer.invoke("getDefaultWinePrefixSelectionPath"),
  createSteamShortcut: (
    shop: GameShop,
    objectId: string,
    options?: CreateSteamShortcutOptions
  ) => ipcRenderer.invoke("createSteamShortcut", shop, objectId, options),
  deleteSteamShortcut: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("deleteSteamShortcut", shop, objectId),
  checkSteamShortcut: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("checkSteamShortcut", shop, objectId),
  getGamesRunning: () => ipcRenderer.invoke("getGamesRunning"),
  onGamesRunning: (
    cb: (
      gamesRunning: Pick<
        GameRunning,
        "id" | "sessionDurationInMillis" | "recompilationSlug"
      >[]
    ) => void
  ) => {
    const listener = (_event: Electron.IpcRendererEvent, gamesRunning) =>
      cb(gamesRunning);
    ipcRenderer.on("on-games-running", listener);
    return () => ipcRenderer.removeListener("on-games-running", listener);
  },
  onGameSessionSynced: (cb: () => void) => {
    const listener = (_event: Electron.IpcRendererEvent) => cb();
    ipcRenderer.on("on-game-session-synced", listener);
    return () => ipcRenderer.removeListener("on-game-session-synced", listener);
  },
  onGamePlaytimeSynced: (cb: () => void) => {
    const listener = (_event: Electron.IpcRendererEvent) => cb();
    ipcRenderer.on("on-game-playtime-synced", listener);
    return () =>
      ipcRenderer.removeListener("on-game-playtime-synced", listener);
  },
  onLibraryBatchComplete: (cb: () => void) => {
    const listener = (_event: Electron.IpcRendererEvent) => cb();
    ipcRenderer.on("on-library-batch-complete", listener);
    return () =>
      ipcRenderer.removeListener("on-library-batch-complete", listener);
  },
  onRemoteLibrarySyncStateChange: (cb: (syncing: boolean) => void) => {
    const listener = (_event: Electron.IpcRendererEvent, syncing: boolean) =>
      cb(syncing);
    ipcRenderer.on("on-remote-library-sync-state", listener);
    return () =>
      ipcRenderer.removeListener("on-remote-library-sync-state", listener);
  },
  onDownloadsUpdated: (cb: () => void) => {
    const listener = (_event: Electron.IpcRendererEvent) => cb();
    ipcRenderer.on("on-downloads-updated", listener);
    return () => ipcRenderer.removeListener("on-downloads-updated", listener);
  },
  onClassicsImportStatus: (cb: (importing: boolean) => void) => {
    const listener = (_event: Electron.IpcRendererEvent, importing: boolean) =>
      cb(importing);
    ipcRenderer.on("on-classics-import-status", listener);
    return () =>
      ipcRenderer.removeListener("on-classics-import-status", listener);
  },
  onGameInstallerClosed: (
    cb: (shop: GameShop, objectId: string, executableFound: boolean) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      shop: GameShop,
      objectId: string,
      executableFound: boolean
    ) => cb(shop, objectId, executableFound);
    ipcRenderer.on("on-game-installer-closed", listener);
    return () =>
      ipcRenderer.removeListener("on-game-installer-closed", listener);
  },
  onExtractionComplete: (cb: (shop: GameShop, objectId: string) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      shop: GameShop,
      objectId: string
    ) => cb(shop, objectId);
    ipcRenderer.on("on-extraction-complete", listener);
    return () => ipcRenderer.removeListener("on-extraction-complete", listener);
  },
  onExtractionProgress: (
    cb: (shop: GameShop, objectId: string, progress: number) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      shop: GameShop,
      objectId: string,
      progress: number
    ) => cb(shop, objectId, progress);
    ipcRenderer.on("on-extraction-progress", listener);
    return () => ipcRenderer.removeListener("on-extraction-progress", listener);
  },
  onExtractionFailed: (
    cb: (
      shop: GameShop,
      objectId: string,
      failure: ExtractionFailure | null
    ) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      shop: GameShop,
      objectId: string,
      failure: ExtractionFailure | null
    ) => cb(shop, objectId, failure);
    ipcRenderer.on("on-extraction-failed", listener);
    return () => ipcRenderer.removeListener("on-extraction-failed", listener);
  },
  onDownloadHalted: (cb: (gameTitle: string) => void) => {
    const listener = (_event: Electron.IpcRendererEvent, gameTitle: string) =>
      cb(gameTitle);
    ipcRenderer.on("on-download-halted", listener);
    return () => ipcRenderer.removeListener("on-download-halted", listener);
  },
  onGameExecutableNotFound: (
    cb: (shop: GameShop, objectId: string) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      shop: GameShop,
      objectId: string
    ) => cb(shop, objectId);
    ipcRenderer.on("on-game-executable-not-found", listener);
    return () =>
      ipcRenderer.removeListener("on-game-executable-not-found", listener);
  },
  onArchiveDeletionPrompt: (cb: (archivePaths: string[]) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      archivePaths: string[]
    ) => cb(archivePaths);
    ipcRenderer.on("on-archive-deletion-prompt", listener);
    return () =>
      ipcRenderer.removeListener("on-archive-deletion-prompt", listener);
  },
  deleteArchive: (filePath: string) =>
    ipcRenderer.invoke("deleteArchive", filePath),

  /* Hardware */
  getDiskFreeSpace: (path: string) =>
    ipcRenderer.invoke("getDiskFreeSpace", path),
  checkFolderWritePermission: (path: string) =>
    ipcRenderer.invoke("checkFolderWritePermission", path),
  getNetworkInterfaces: () => ipcRenderer.invoke("getNetworkInterfaces"),

  /* Cloud save */
  uploadSaveGame: (
    objectId: string,
    shop: GameShop,
    downloadOptionTitle: string | null
  ) =>
    ipcRenderer.invoke("uploadSaveGame", objectId, shop, downloadOptionTitle),
  downloadGameArtifact: (
    objectId: string,
    shop: GameShop,
    gameArtifactId: string
  ) =>
    ipcRenderer.invoke("downloadGameArtifact", objectId, shop, gameArtifactId),
  exportGameArtifact: (
    gameArtifactId: string,
    suggestedName: string,
    onProgress?: (progress: LegacySaveExportProgress) => void
  ): Promise<LegacySaveExportResult> =>
    invokeGameArtifactExport(gameArtifactId, suggestedName, onProgress),
  cancelGameArtifactExport: (): Promise<boolean> =>
    ipcRenderer.invoke("cancelGameArtifactExport"),
  getGameArtifacts: (objectId: string, shop: GameShop) =>
    ipcRenderer.invoke("getGameArtifacts", objectId, shop),
  getGameBackupPreview: (objectId: string, shop: GameShop) =>
    ipcRenderer.invoke("getGameBackupPreview", objectId, shop),
  selectGameBackupPath: (
    shop: GameShop,
    objectId: string,
    backupPath: string | null
  ) => ipcRenderer.invoke("selectGameBackupPath", shop, objectId, backupPath),
  onUploadComplete: (objectId: string, shop: GameShop, cb: () => void) => {
    const listener = (_event: Electron.IpcRendererEvent) => cb();
    ipcRenderer.on(`on-upload-complete-${objectId}-${shop}`, listener);
    return () =>
      ipcRenderer.removeListener(
        `on-upload-complete-${objectId}-${shop}`,
        listener
      );
  },
  onBackupDownloadProgress: (
    objectId: string,
    shop: GameShop,
    cb: (progress: AxiosProgressEvent) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      progress: AxiosProgressEvent
    ) => cb(progress);
    ipcRenderer.on(`on-backup-download-progress-${objectId}-${shop}`, listener);
    return () =>
      ipcRenderer.removeListener(
        `on-backup-download-progress-${objectId}-${shop}`,
        listener
      );
  },
  onBackupDownloadComplete: (
    objectId: string,
    shop: GameShop,
    cb: (success: boolean) => void
  ) => {
    const listener = (_event: Electron.IpcRendererEvent, success: boolean) =>
      cb(success);
    ipcRenderer.on(`on-backup-download-complete-${objectId}-${shop}`, listener);
    return () =>
      ipcRenderer.removeListener(
        `on-backup-download-complete-${objectId}-${shop}`,
        listener
      );
  },

  /* Clipboard (renderer-side `navigator.clipboard.*` is deprecated in Electron 40+;
     direct `electron.clipboard` access from preload is also deprecated, so go through main via IPC) */
  clipboard: {
    writeText: (text: string) =>
      ipcRenderer.invoke("clipboardWriteText", text) as Promise<void>,
    writeImage: (ownerId: string, screenshotId: string) =>
      ipcRenderer.invoke(
        "clipboardWriteImage",
        ownerId,
        screenshotId
      ) as Promise<boolean>,
  },

  /* Misc */
  ping: () => ipcRenderer.invoke("ping"),
  getVersion: () => ipcRenderer.invoke("getVersion"),
  getDefaultDownloadsPath: () => ipcRenderer.invoke("getDefaultDownloadsPath"),
  getScreenshotsPath: () => ipcRenderer.invoke("getScreenshotsPath"),
  getScreenshotsFolderPath: () =>
    ipcRenderer.invoke("getScreenshotsFolderPath"),
  getLocalScreenshots: () => ipcRenderer.invoke("getLocalScreenshots"),
  getLocalScreenshotsForGame: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("getLocalScreenshotsForGame", shop, objectId),
  deleteLocalScreenshotsForGame: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("deleteLocalScreenshotsForGame", shop, objectId),
  countLocalScreenshotFilesForGame: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("countLocalScreenshotFilesForGame", shop, objectId),
  getPublishedScreenshotIdsForGame: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("getPublishedScreenshotIdsForGame", shop, objectId),
  forgetPublishedScreenshots: (screenshotIds: string[]) =>
    ipcRenderer.invoke("forgetPublishedScreenshots", screenshotIds),
  uploadLocalScreenshot: (
    clientId: string,
    options: LocalScreenshotUploadOptions
  ) => ipcRenderer.invoke("uploadLocalScreenshot", clientId, options),
  updateLocalScreenshotDraft: (clientId: string, draft: LocalScreenshotDraft) =>
    ipcRenderer.invoke("updateLocalScreenshotDraft", clientId, draft),
  deleteLocalScreenshot: (clientId: string) =>
    ipcRenderer.invoke("deleteLocalScreenshot", clientId),
  openScreenshotsFolder: () => ipcRenderer.invoke("openScreenshotsFolder"),
  onLocalScreenshotsChange: (cb: (screenshots: LocalScreenshot[]) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      screenshots: LocalScreenshot[]
    ) => cb(screenshots);
    ipcRenderer.on("on-local-screenshots-change", listener);
    return () =>
      ipcRenderer.removeListener("on-local-screenshots-change", listener);
  },
  onLocalScreenshotsMissing: (cb: (count: number) => void) => {
    const listener = (_event: Electron.IpcRendererEvent, count: number) =>
      cb(count);
    ipcRenderer.on("on-local-screenshots-missing", listener);
    return () =>
      ipcRenderer.removeListener("on-local-screenshots-missing", listener);
  },
  onScreenshotUploadProgress: (
    cb: (progress: ScreenshotUploadProgress) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      progress: ScreenshotUploadProgress
    ) => cb(progress);
    ipcRenderer.on("on-screenshot-upload-progress", listener);
    return () =>
      ipcRenderer.removeListener("on-screenshot-upload-progress", listener);
  },

  getAchievementSouvenirSyncStatus: () =>
    ipcRenderer.invoke("getAchievementSouvenirSyncStatus"),
  getAchievementSouvenirSyncDetails: () =>
    ipcRenderer.invoke("getAchievementSouvenirSyncDetails"),
  retryAchievementSouvenirSync: () =>
    ipcRenderer.invoke("retryAchievementSouvenirSync"),
  cleanupAchievementSouvenirSync: () =>
    ipcRenderer.invoke("cleanupAchievementSouvenirSync"),
  onAchievementSouvenirSyncStatus: (
    cb: (status: AchievementSouvenirSyncStatus) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      status: AchievementSouvenirSyncStatus
    ) => cb(status);
    ipcRenderer.on("on-achievement-souvenir-sync-status", listener);
    return () =>
      ipcRenderer.removeListener(
        "on-achievement-souvenir-sync-status",
        listener
      );
  },
  onAchievementSouvenirSyncCompleted: (cb: (syncedCount: number) => void) => {
    const listener = (_event: Electron.IpcRendererEvent, syncedCount: number) =>
      cb(syncedCount);
    ipcRenderer.on("on-achievement-souvenir-sync-completed", listener);
    return () =>
      ipcRenderer.removeListener(
        "on-achievement-souvenir-sync-completed",
        listener
      );
  },
  onAchievementSouvenirScreenshotsMissing: (cb: (count: number) => void) => {
    const listener = (_event: Electron.IpcRendererEvent, count: number) =>
      cb(count);
    ipcRenderer.on("on-achievement-souvenir-screenshots-missing", listener);
    return () =>
      ipcRenderer.removeListener(
        "on-achievement-souvenir-screenshots-missing",
        listener
      );
  },
  openFolder: (folderPath: string) =>
    ipcRenderer.invoke("openFolder", folderPath),
  getAppSessionId: () => ipcRenderer.invoke("getAppSessionId"),
  isStaging: () => ipcRenderer.invoke("isStaging"),
  isPortableVersion: Boolean(process.env.PORTABLE_EXECUTABLE_FILE),
  openExternal: (src: string) => ipcRenderer.invoke("openExternal", src),
  openCheckout: (options?: OpenCheckoutOptions) =>
    ipcRenderer.invoke("openCheckout", options),
  notifyCloudGiftResolved: (giftId: string) =>
    ipcRenderer.invoke("notifyCloudGiftResolved", giftId),
  getCloudIframeUrl: () => ipcRenderer.invoke("getCloudIframeUrl"),
  showOpenDialog: (options: Electron.OpenDialogOptions) =>
    ipcRenderer.invoke("showOpenDialog", options),
  ...fileExplorerApi,
  showItemInFolder: (path: string) =>
    ipcRenderer.invoke("showItemInFolder", path),
  getImageDataUrl: (imageUrl: string) =>
    ipcRenderer.invoke("getImageDataUrl", imageUrl),
  getFileIcon: (filePath: string) =>
    ipcRenderer.invoke("getFileIcon", filePath),
  getProcessedImage: (
    imageUrl: string | null,
    options: { width: number; height: number; preserveAnimation?: boolean }
  ) => ipcRenderer.invoke("getProcessedImage", imageUrl, options),
  hydraApi: {
    get: (
      url: string,
      options?: {
        params?: unknown;
        needsAuth?: boolean;
        needsSubscription?: boolean;
        ifModifiedSince?: Date;
        timeout?: number;
      }
    ) =>
      ipcRenderer.invoke("hydraApiCall", {
        method: "get",
        url,
        params: options?.params,
        options: {
          needsAuth: options?.needsAuth,
          needsSubscription: options?.needsSubscription,
          ifModifiedSince: options?.ifModifiedSince,
          timeout: options?.timeout,
        },
      }),
    getResponse: <T = unknown>(
      url: string,
      options?: {
        params?: unknown;
        needsAuth?: boolean;
        acceptedStatuses?: number[];
      }
    ) =>
      ipcRenderer.invoke("hydraApiCall", {
        method: "getResponse",
        url,
        params: options?.params,
        options: {
          needsAuth: options?.needsAuth,
          acceptedStatuses: options?.acceptedStatuses,
        },
      }) as Promise<{ status: number; data: T }>,
    post: (
      url: string,
      options?: {
        data?: unknown;
        needsAuth?: boolean;
        needsSubscription?: boolean;
      }
    ) =>
      ipcRenderer.invoke("hydraApiCall", {
        method: "post",
        url,
        data: options?.data,
        options: {
          needsAuth: options?.needsAuth,
          needsSubscription: options?.needsSubscription,
        },
      }),
    postResponse: <T = unknown>(
      url: string,
      options?: {
        data?: unknown;
        needsAuth?: boolean;
        needsSubscription?: boolean;
        acceptedStatuses?: number[];
      }
    ) =>
      ipcRenderer.invoke("hydraApiCall", {
        method: "postResponse",
        url,
        data: options?.data,
        options: {
          needsAuth: options?.needsAuth,
          needsSubscription: options?.needsSubscription,
          acceptedStatuses: options?.acceptedStatuses,
        },
      }) as Promise<{ status: number; data: T }>,
    put: (
      url: string,
      options?: {
        data?: unknown;
        needsAuth?: boolean;
        needsSubscription?: boolean;
      }
    ) =>
      ipcRenderer.invoke("hydraApiCall", {
        method: "put",
        url,
        data: options?.data,
        options: {
          needsAuth: options?.needsAuth,
          needsSubscription: options?.needsSubscription,
        },
      }),
    patch: (
      url: string,
      options?: {
        data?: unknown;
        needsAuth?: boolean;
        needsSubscription?: boolean;
      }
    ) =>
      ipcRenderer.invoke("hydraApiCall", {
        method: "patch",
        url,
        data: options?.data,
        options: {
          needsAuth: options?.needsAuth,
          needsSubscription: options?.needsSubscription,
        },
      }),
    delete: (
      url: string,
      options?: {
        needsAuth?: boolean;
        needsSubscription?: boolean;
      }
    ) =>
      ipcRenderer.invoke("hydraApiCall", {
        method: "delete",
        url,
        options: {
          needsAuth: options?.needsAuth,
          needsSubscription: options?.needsSubscription,
        },
      }),
  },
  canInstallCommonRedist: () => ipcRenderer.invoke("canInstallCommonRedist"),
  installCommonRedist: () => ipcRenderer.invoke("installCommonRedist"),
  installHydraDeckyPlugin: () => ipcRenderer.invoke("installHydraDeckyPlugin"),
  getHydraDeckyPluginInfo: () => ipcRenderer.invoke("getHydraDeckyPluginInfo"),
  checkHomebrewFolderExists: () =>
    ipcRenderer.invoke("checkHomebrewFolderExists"),
  platform: process.platform,
  isWayland:
    process.platform === "linux" &&
    (process.env.XDG_SESSION_TYPE?.toLowerCase() === "wayland" ||
      Boolean(process.env.WAYLAND_DISPLAY)),
  hasNativeWindowDecorations: process.argv.includes(
    NATIVE_WINDOW_DECORATIONS_ARGUMENT
  ),

  /* Auto update */
  onAutoUpdaterEvent: (cb: (value: AppUpdaterEvent) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      value: AppUpdaterEvent
    ) => cb(value);

    ipcRenderer.on("autoUpdaterEvent", listener);

    return () => {
      ipcRenderer.removeListener("autoUpdaterEvent", listener);
    };
  },
  onCommonRedistProgress: (
    cb: (value: { log: string; complete: boolean }) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      value: { log: string; complete: boolean }
    ) => cb(value);
    ipcRenderer.on("common-redist-progress", listener);
    return () => ipcRenderer.removeListener("common-redist-progress", listener);
  },
  onPreflightProgress: (
    cb: (value: { status: string; detail: string | null }) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      value: { status: string; detail: string | null }
    ) => cb(value);
    ipcRenderer.on("preflight-progress", listener);
    return () => ipcRenderer.removeListener("preflight-progress", listener);
  },
  onGameLauncherStatus: (cb: (value: GameLauncherStatusPayload) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      value: GameLauncherStatusPayload
    ) => cb(value);
    ipcRenderer.on("game-launcher-status", listener);
    return () => ipcRenderer.removeListener("game-launcher-status", listener);
  },
  getGameLauncherStatuses: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("getGameLauncherStatuses", shop, objectId),
  resetCommonRedistPreflight: () =>
    ipcRenderer.invoke("resetCommonRedistPreflight"),
  checkForUpdates: () => ipcRenderer.invoke("checkForUpdates"),
  restartAndInstallUpdate: () => ipcRenderer.invoke("restartAndInstallUpdate"),

  /* Profile */
  getMe: () => ipcRenderer.invoke("getMe"),
  updateProfile: (updateProfile: UpdateProfileRequest) =>
    ipcRenderer.invoke("updateProfile", updateProfile),
  getProfileImageMetadata: (imagePath: string) =>
    ipcRenderer.invoke("getProfileImageMetadata", imagePath),
  processProfileImage: (imagePath: string) =>
    ipcRenderer.invoke("processProfileImage", imagePath),
  cropProfileImage: (
    imagePath: string,
    params: {
      left: number;
      top: number;
      width: number;
      height: number;
      outputWidth: number;
      outputHeight: number;
      rotation?: number;
    }
  ) => ipcRenderer.invoke("cropProfileImage", imagePath, params),
  onSyncFriendRequests: (cb: (friendRequests: FriendRequestSync) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      friendRequests: FriendRequestSync
    ) => cb(friendRequests);
    ipcRenderer.on("on-sync-friend-requests", listener);
    return () =>
      ipcRenderer.removeListener("on-sync-friend-requests", listener);
  },
  onSyncNotificationCount: (cb: (notification: NotificationSync) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      notification: NotificationSync
    ) => cb(notification);
    ipcRenderer.on("on-sync-notification-count", listener);
    return () =>
      ipcRenderer.removeListener("on-sync-notification-count", listener);
  },
  onLeaderboardNotification: (cb: (notification: Notification) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      notification: Notification
    ) => cb(notification);
    ipcRenderer.on("on-leaderboard-notification", listener);
    return () =>
      ipcRenderer.removeListener("on-leaderboard-notification", listener);
  },
  syncFriendRequests: (friendRequestCount: number) =>
    ipcRenderer.invoke("syncFriendRequests", friendRequestCount),

  onCloudGiftResolved: (cb: (giftId: string) => void) => {
    const listener = (_event: Electron.IpcRendererEvent, giftId: string) =>
      cb(giftId);
    ipcRenderer.on("on-cloud-gift-resolved", listener);
    return () => ipcRenderer.removeListener("on-cloud-gift-resolved", listener);
  },

  /* User */
  getComparedUnlockedAchievements: (
    objectId: string,
    shop: GameShop,
    userId: string
  ) =>
    ipcRenderer.invoke(
      "getComparedUnlockedAchievements",
      objectId,
      shop,
      userId
    ),
  getUnlockedAchievements: (objectId: string, shop: GameShop) =>
    ipcRenderer.invoke("getUnlockedAchievements", objectId, shop),
  deleteAchievementSouvenir: (payload: { souvenirId: string }) =>
    ipcRenderer.invoke("deleteAchievementSouvenir", payload),
  getRetroAchievementsAchievements: (
    objectId: string,
    shop: GameShop,
    raGameId: number
  ) =>
    ipcRenderer.invoke(
      "getRetroAchievementsAchievements",
      objectId,
      shop,
      raGameId
    ),
  resetRetroAchievementsAchievements: (pendingSouvenirsOnly = false) =>
    ipcRenderer.invoke(
      "resetRetroAchievementsAchievements",
      pendingSouvenirsOnly
    ),
  openRetroAchievementsConnectionWindow: () =>
    ipcRenderer.invoke("openRetroAchievementsConnectionWindow"),
  minimizeRetroAchievementsConnectionWindow: () =>
    ipcRenderer.invoke("minimizeRetroAchievementsConnectionWindow"),
  closeRetroAchievementsConnectionWindow: () =>
    ipcRenderer.invoke("closeRetroAchievementsConnectionWindow"),
  completeRetroAchievementsConnectionWindow: () =>
    ipcRenderer.invoke("completeRetroAchievementsConnectionWindow"),
  linkRetroAchievementsEmulatorAccount: (username: string, password: string) =>
    ipcRenderer.invoke(
      "linkRetroAchievementsEmulatorAccount",
      username,
      password
    ),
  onRetroAchievementsConnected: (cb: () => void) => {
    const listener = (_event: Electron.IpcRendererEvent) => cb();
    ipcRenderer.on("on-retroachievements-connected", listener);
    return () =>
      ipcRenderer.removeListener("on-retroachievements-connected", listener);
  },
  getEpicConnection: () =>
    ipcRenderer.invoke("getEpicConnection") as Promise<EpicConnectionState>,
  getGameLinuxCompatibility: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke(
      "getGameLinuxCompatibility",
      shop,
      objectId
    ) as Promise<EpicLinuxCompatibility | null>,
  getEpicGameInstallOptions: (epicObjectId: string, requestId?: string) =>
    ipcRenderer.invoke(
      "getEpicGameInstallOptions",
      epicObjectId,
      requestId
    ) as Promise<EpicGameInstallOptions>,
  cancelEpicGameInstallOptions: (requestId: string) =>
    ipcRenderer.invoke(
      "cancelEpicGameInstallOptions",
      requestId
    ) as Promise<void>,
  invalidateEpicGameInstallOptions: (epicObjectId: string) =>
    ipcRenderer.invoke(
      "invalidateEpicGameInstallOptions",
      epicObjectId
    ) as Promise<void>,
  startEpicGameDownload: (payload: StartEpicGameDownloadPayload) =>
    ipcRenderer.invoke(
      "startEpicGameDownload",
      payload
    ) as Promise<EpicManagedOperationResult>,
  startEpicGameUpdate: (payload: StartEpicGameUpdatePayload) =>
    ipcRenderer.invoke(
      "startEpicGameUpdate",
      payload
    ) as Promise<EpicManagedOperationResult>,
  getEpicCloudSaveState: (epicObjectId: string) =>
    ipcRenderer.invoke(
      "getEpicCloudSaveState",
      epicObjectId
    ) as Promise<EpicCloudSaveState>,
  setEpicCloudSaveSettings: (
    epicObjectId: string,
    settings: EpicCloudSaveSettings
  ) =>
    ipcRenderer.invoke(
      "setEpicCloudSaveSettings",
      epicObjectId,
      settings
    ) as Promise<EpicManagedOperationResult>,
  syncEpicCloudSaves: (epicObjectId: string) =>
    ipcRenderer.invoke(
      "syncEpicCloudSaves",
      epicObjectId
    ) as Promise<EpicCloudSaveState>,
  resolveEpicCloudSaveConflict: (
    payload: ResolveEpicCloudSaveConflictPayload
  ) =>
    ipcRenderer.invoke(
      "resolveEpicCloudSaveConflict",
      payload
    ) as Promise<EpicCloudSaveState>,
  onEpicCloudSaveStateChanged: (cb: (state: EpicCloudSaveState) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      state: EpicCloudSaveState
    ) => cb(state);
    ipcRenderer.on("on-epic-cloud-save-state-changed", listener);
    return () => {
      ipcRenderer.removeListener("on-epic-cloud-save-state-changed", listener);
    };
  },
  startEpicAuth: () =>
    ipcRenderer.invoke("startEpicAuth") as Promise<EpicStartAuthResult>,
  cancelEpicAuth: (operationId: string) =>
    ipcRenderer.invoke(
      "cancelEpicAuth",
      operationId
    ) as Promise<EpicOperationResult>,
  disconnectEpic: (connectionId: string) =>
    ipcRenderer.invoke(
      "disconnectEpic",
      connectionId
    ) as Promise<EpicOperationResult>,
  onEpicConnectionChanged: (cb: (state: EpicConnectionState) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      state: EpicConnectionState
    ) => cb(state);
    ipcRenderer.on("on-epic-connection-changed", listener);
    return () =>
      ipcRenderer.removeListener("on-epic-connection-changed", listener);
  },
  startEpicSync: (connectionId: string) =>
    ipcRenderer.invoke("startEpicSync", connectionId) as Promise<EpicSyncState>,
  getEpicSyncState: () =>
    ipcRenderer.invoke("getEpicSyncState") as Promise<EpicSyncState>,
  cancelEpicSync: (connectionId: string) =>
    ipcRenderer.invoke(
      "cancelEpicSync",
      connectionId
    ) as Promise<EpicOperationResult>,
  syncEpicGameOnGamePage: (objectId: string) =>
    ipcRenderer.invoke("syncEpicGameOnGamePage", objectId) as Promise<boolean>,
  onEpicSyncProgress: (cb: (state: EpicSyncState) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      state: EpicSyncState
    ) => cb(state);
    ipcRenderer.on("on-epic-sync-progress", listener);
    return () => ipcRenderer.removeListener("on-epic-sync-progress", listener);
  },
  onEpicSyncFinished: (cb: (result: EpicSyncFinished) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      result: EpicSyncFinished
    ) => cb(result);
    ipcRenderer.on("on-epic-sync-finished", listener);
    return () => ipcRenderer.removeListener("on-epic-sync-finished", listener);
  },
  startSteamOAuth: (lng: string) => ipcRenderer.invoke("startSteamOAuth", lng),
  disconnectSteam: (deleteImportedData: boolean) =>
    ipcRenderer.invoke("disconnectSteam", deleteImportedData),
  startSteamSync: () => ipcRenderer.invoke("startSteamSync"),
  cancelSteamSync: () => ipcRenderer.invoke("cancelSteamSync"),
  getSteamSyncState: () => ipcRenderer.invoke("getSteamSyncState"),
  syncSteamGameOnGamePage: (steamAppId: string) =>
    ipcRenderer.invoke("syncSteamGameOnGamePage", steamAppId),
  reconcileSteamSyncRun: (latestSyncRunStatus: SteamSyncRunStatus | null) =>
    ipcRenderer.invoke("reconcileSteamSyncRun", latestSyncRunStatus),
  onSteamSyncProgress: (cb: (state: SteamSyncState) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      state: SteamSyncState
    ) => cb(state);
    ipcRenderer.on("on-steam-sync-progress", listener);
    return () => ipcRenderer.removeListener("on-steam-sync-progress", listener);
  },
  onSteamSyncFinished: (cb: (payload: SteamSyncFinishedPayload) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      payload: SteamSyncFinishedPayload
    ) => cb(payload);
    ipcRenderer.on("on-steam-sync-finished", listener);
    return () => ipcRenderer.removeListener("on-steam-sync-finished", listener);
  },

  /* Auth */
  getAuth: () => ipcRenderer.invoke("getAuth"),
  signOut: () => ipcRenderer.invoke("signOut"),
  openAuthWindow: (page: AuthPage) =>
    ipcRenderer.invoke("openAuthWindow", page),
  minimizeAuthWindow: () => ipcRenderer.invoke("minimizeAuthWindow"),
  closeAuthWindow: () => ipcRenderer.invoke("closeAuthWindow"),
  onSignIn: (cb: () => void) => {
    const listener = (_event: Electron.IpcRendererEvent) => cb();
    ipcRenderer.on("on-signin", listener);
    return () => ipcRenderer.removeListener("on-signin", listener);
  },
  onAccountUpdated: (cb: () => void) => {
    const listener = (_event: Electron.IpcRendererEvent) => cb();
    ipcRenderer.on("on-account-updated", listener);
    return () => ipcRenderer.removeListener("on-account-updated", listener);
  },
  onSteamConnected: (cb: () => void) => {
    const listener = (_event: Electron.IpcRendererEvent) => cb();
    ipcRenderer.on("on-steam-connected", listener);
    return () => ipcRenderer.removeListener("on-steam-connected", listener);
  },
  onSteamConnectError: (cb: (code: SteamConnectErrorCode) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      code: SteamConnectErrorCode
    ) => cb(code);
    ipcRenderer.on("on-steam-connect-error", listener);
    return () => ipcRenderer.removeListener("on-steam-connect-error", listener);
  },
  onSignOut: (cb: () => void) => {
    const listener = (_event: Electron.IpcRendererEvent) => cb();
    ipcRenderer.on("on-signout", listener);
    return () => ipcRenderer.removeListener("on-signout", listener);
  },

  /* Notifications */
  publishNewRepacksNotification: (newRepacksCount: number) =>
    ipcRenderer.invoke("publishNewRepacksNotification", newRepacksCount),
  getLocalNotifications: () => ipcRenderer.invoke("getLocalNotifications"),
  getLocalNotificationsCount: () =>
    ipcRenderer.invoke("getLocalNotificationsCount"),
  markLocalNotificationRead: (id: string) =>
    ipcRenderer.invoke("markLocalNotificationRead", id),
  markLocalNotificationUnread: (id: string) =>
    ipcRenderer.invoke("markLocalNotificationUnread", id),
  markAllLocalNotificationsRead: () =>
    ipcRenderer.invoke("markAllLocalNotificationsRead"),
  deleteLocalNotification: (id: string) =>
    ipcRenderer.invoke("deleteLocalNotification", id),
  clearAllLocalNotifications: () =>
    ipcRenderer.invoke("clearAllLocalNotifications"),
  onLocalNotificationCreated: (cb: (notification: unknown) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      notification: unknown
    ) => cb(notification);
    ipcRenderer.on("on-local-notification-created", listener);
    return () =>
      ipcRenderer.removeListener("on-local-notification-created", listener);
  },
  onAchievementUnlocked: (cb: (suppressSound?: boolean) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      suppressSound?: boolean
    ) => cb(suppressSound);
    ipcRenderer.on("on-achievement-unlocked", listener);
    return () =>
      ipcRenderer.removeListener("on-achievement-unlocked", listener);
  },
  onInAppAchievementUnlocked: (
    cb: (
      position: AchievementCustomNotificationPosition,
      achievements: AchievementNotificationInfo[]
    ) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      position: AchievementCustomNotificationPosition,
      achievements: AchievementNotificationInfo[]
    ) => cb(position, achievements);
    ipcRenderer.on("on-achievement-unlocked-in-app", listener);
    return () =>
      ipcRenderer.removeListener("on-achievement-unlocked-in-app", listener);
  },
  onPrepareAchievementNotification: (
    cb: (request: AchievementNotificationRequest) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      request: AchievementNotificationRequest
    ) => cb(request);
    ipcRenderer.on("prepare-achievement-notification", listener);
    return () =>
      ipcRenderer.removeListener("prepare-achievement-notification", listener);
  },
  onStartAchievementNotification: (
    cb: (requestId: string, visible: boolean) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      requestId: string,
      visible: boolean
    ) => cb(requestId, visible);
    ipcRenderer.on("start-achievement-notification", listener);
    return () =>
      ipcRenderer.removeListener("start-achievement-notification", listener);
  },
  achievementNotificationHostReady: () =>
    ipcRenderer.invoke("achievementNotificationHostReady"),
  achievementNotificationContentReady: (requestId: string) =>
    ipcRenderer.invoke("achievementNotificationContentReady", requestId),
  achievementNotificationStarted: (requestId: string) =>
    ipcRenderer.invoke("achievementNotificationStarted", requestId),
  achievementNotificationSoundPlayed: (requestId: string, batchId: string) =>
    ipcRenderer.invoke(
      "achievementNotificationSoundPlayed",
      requestId,
      batchId
    ),
  achievementNotificationFinished: (requestId: string) =>
    ipcRenderer.invoke("achievementNotificationFinished", requestId),
  achievementNotificationFailed: (requestId?: string, reason?: string) =>
    ipcRenderer.invoke("achievementNotificationFailed", requestId, reason),
  updateAchievementCustomNotificationWindow: () =>
    ipcRenderer.invoke("updateAchievementCustomNotificationWindow"),
  showAchievementTestNotification: () =>
    ipcRenderer.invoke("showAchievementTestNotification"),

  /* Themes */
  addCustomTheme: (theme: Theme) => ipcRenderer.invoke("addCustomTheme", theme),
  getAllCustomThemes: () => ipcRenderer.invoke("getAllCustomThemes"),
  deleteAllCustomThemes: () => ipcRenderer.invoke("deleteAllCustomThemes"),
  deleteCustomTheme: (themeId: string) =>
    ipcRenderer.invoke("deleteCustomTheme", themeId),
  updateCustomTheme: (themeId: string, code: string) =>
    ipcRenderer.invoke("updateCustomTheme", themeId, code),
  getCustomThemeById: (themeId: string) =>
    ipcRenderer.invoke("getCustomThemeById", themeId),
  getActiveCustomTheme: () => ipcRenderer.invoke("getActiveCustomTheme"),
  toggleCustomTheme: (themeId: string, isActive: boolean) =>
    ipcRenderer.invoke("toggleCustomTheme", themeId, isActive),
  copyThemeAchievementSound: (themeId: string, sourcePath: string) =>
    ipcRenderer.invoke("copyThemeAchievementSound", themeId, sourcePath),
  removeThemeAchievementSound: (themeId: string) =>
    ipcRenderer.invoke("removeThemeAchievementSound", themeId),
  getThemeSoundPath: (themeId: string) =>
    ipcRenderer.invoke("getThemeSoundPath", themeId),
  getThemeSoundDataUrl: (themeId: string) =>
    ipcRenderer.invoke("getThemeSoundDataUrl", themeId),
  importThemeSoundFromStore: (
    themeId: string,
    themeName: string,
    storeUrl: string
  ) =>
    ipcRenderer.invoke(
      "importThemeSoundFromStore",
      themeId,
      themeName,
      storeUrl
    ),

  /* Editor */
  openEditorWindow: (themeId: string) =>
    ipcRenderer.invoke("openEditorWindow", themeId),
  onCustomThemeUpdated: (cb: () => void) => {
    const listener = (_event: Electron.IpcRendererEvent) => cb();
    ipcRenderer.on("on-custom-theme-updated", listener);
    return () =>
      ipcRenderer.removeListener("on-custom-theme-updated", listener);
  },
  onNewDownloadOptions: (
    cb: (gamesWithNewOptions: { gameId: string; count: number }[]) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      gamesWithNewOptions: { gameId: string; count: number }[]
    ) => cb(gamesWithNewOptions);
    ipcRenderer.on("on-new-download-options", listener);
    return () =>
      ipcRenderer.removeListener("on-new-download-options", listener);
  },
  closeEditorWindow: (themeId?: string) =>
    ipcRenderer.invoke("closeEditorWindow", themeId),

  /* Main Window Controls */
  minimizeMainWindow: () => ipcRenderer.invoke("minimizeMainWindow"),
  toggleMaximizeMainWindow: () =>
    ipcRenderer.invoke("toggleMaximizeMainWindow"),
  closeMainWindow: () => ipcRenderer.invoke("closeMainWindow"),
  isMainWindowMaximized: () =>
    ipcRenderer.invoke("isMainWindowMaximized") as Promise<boolean>,
  onWindowMaximizeChange: (cb: (isMaximized: boolean) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      isMaximized: boolean
    ) => cb(isMaximized);
    ipcRenderer.on("on-window-maximize-change", listener);
    return () =>
      ipcRenderer.removeListener("on-window-maximize-change", listener);
  },

  /* Big Picture */
  openBigPictureWindow: () => ipcRenderer.invoke("openBigPictureWindow"),
  executeSystemPowerAction: (action: SystemPowerAction) =>
    ipcRenderer.invoke("executeSystemPowerAction", action),

  /* Friends */
  openFriendsWindow: () => ipcRenderer.invoke("openFriendsWindow"),
  minimizeFriendsWindow: () => ipcRenderer.invoke("minimizeFriendsWindow"),
  closeFriendsWindow: () => ipcRenderer.invoke("closeFriendsWindow"),
  friendsWindowReady: () => ipcRenderer.invoke("friendsWindowReady"),
  prefetchFriends: () => ipcRenderer.invoke("prefetchFriends"),
  getFriendsSnapshot: () =>
    ipcRenderer.invoke("getFriendsSnapshot") as Promise<FriendsSnapshot | null>,
  openFriendProfileInMainWindow: (userId: string) =>
    ipcRenderer.invoke("openFriendProfileInMainWindow", userId),
  openAddFriendModalInMainWindow: () =>
    ipcRenderer.invoke("openAddFriendModalInMainWindow"),
  showToastInMainWindow: (toast: {
    title: string;
    message?: string;
    type: "success" | "error" | "warning";
    duration?: number;
  }) => ipcRenderer.invoke("showToastInMainWindow", toast),
  onShowToast: (
    cb: (toast: {
      title: string;
      message?: string;
      type: "success" | "error" | "warning";
      duration?: number;
    }) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      toast: Parameters<typeof cb>[0]
    ) => cb(toast);
    ipcRenderer.on("on-show-toast", listener);
    return () => ipcRenderer.removeListener("on-show-toast", listener);
  },

  /* Chat */
  openChatWindow: (friend: UserFriend) =>
    ipcRenderer.invoke("openChatWindow", friend),
  minimizeChatWindow: () => ipcRenderer.invoke("minimizeChatWindow"),
  closeChatWindow: () => ipcRenderer.invoke("closeChatWindow"),
  openGameInMainWindow: (gamePath: string) =>
    ipcRenderer.invoke("openGameInMainWindow", gamePath),
  openChatNotificationSettings: () =>
    ipcRenderer.invoke("openChatNotificationSettings"),
  consumePendingChatFriends: () =>
    ipcRenderer.invoke("consumePendingChatFriends") as Promise<
      PendingChatFriend[]
    >,
  onChatFriendsPending: (cb: () => void) => {
    const listener = () => cb();
    ipcRenderer.on("on-chat-friends-pending", listener);
    return () =>
      ipcRenderer.removeListener("on-chat-friends-pending", listener);
  },
  setChatWindowState: (state: ChatWindowState) =>
    ipcRenderer.invoke("setChatWindowState", state),
  getChatUnreadState: () =>
    ipcRenderer.invoke("getChatUnreadState") as Promise<ChatUnreadState>,
  markChatRead: (friendId: string, seq: number) =>
    ipcRenderer.invoke("markChatRead", friendId, seq),
  refreshOfficialChat: () =>
    ipcRenderer.invoke("refreshOfficialChat") as Promise<void>,
  onChatMessage: (cb: (sync: ChatMessageSync) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      sync: ChatMessageSync
    ) => cb(sync);
    ipcRenderer.on("on-chat-message", listener);
    return () => ipcRenderer.removeListener("on-chat-message", listener);
  },
  onChatTyping: (cb: (sync: ChatTypingSync) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      sync: ChatTypingSync
    ) => cb(sync);
    ipcRenderer.on("on-chat-typing", listener);
    return () => ipcRenderer.removeListener("on-chat-typing", listener);
  },
  onChatReaction: (cb: (sync: ChatReactionSync) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      sync: ChatReactionSync
    ) => cb(sync);
    ipcRenderer.on("on-chat-reaction", listener);
    return () => ipcRenderer.removeListener("on-chat-reaction", listener);
  },
  onChatMessageVisibility: (cb: (sync: ChatMessageVisibilitySync) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      sync: ChatMessageVisibilitySync
    ) => cb(sync);
    ipcRenderer.on("on-chat-message-visibility", listener);
    return () =>
      ipcRenderer.removeListener("on-chat-message-visibility", listener);
  },
  onChatMessageRejected: (cb: (sync: ChatMessageRejectedSync) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      sync: ChatMessageRejectedSync
    ) => cb(sync);
    ipcRenderer.on("on-chat-message-rejected", listener);
    return () =>
      ipcRenderer.removeListener("on-chat-message-rejected", listener);
  },
  uploadChatAttachment: (request: ChatAttachmentUploadRequest) =>
    ipcRenderer.invoke("uploadChatAttachment", request) as Promise<{
      id: string;
    }>,
  onChatAttachmentUploadProgress: (
    cb: (progress: ChatAttachmentUploadProgress) => void
  ) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      progress: ChatAttachmentUploadProgress
    ) => cb(progress);
    ipcRenderer.on("on-chat-attachment-upload-progress", listener);
    return () =>
      ipcRenderer.removeListener(
        "on-chat-attachment-upload-progress",
        listener
      );
  },
  onChatMessageSound: (cb: () => void) => {
    const listener = () => cb();
    ipcRenderer.on("on-chat-message-sound", listener);
    return () => ipcRenderer.removeListener("on-chat-message-sound", listener);
  },
  onChatUnreadUpdated: (cb: (state: ChatUnreadState) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      state: ChatUnreadState
    ) => cb(state);
    ipcRenderer.on("on-chat-unread-updated", listener);
    return () => ipcRenderer.removeListener("on-chat-unread-updated", listener);
  },
  onChatResync: (cb: () => void) => {
    const listener = () => cb();
    ipcRenderer.on("on-chat-resync", listener);
    return () => ipcRenderer.removeListener("on-chat-resync", listener);
  },

  onOpenAddFriendModal: (cb: () => void) => {
    const listener = () => cb();
    ipcRenderer.on("on-open-add-friend-modal", listener);
    return () =>
      ipcRenderer.removeListener("on-open-add-friend-modal", listener);
  },
  onFriendsUpdated: (cb: () => void) => {
    const listener = () => cb();
    ipcRenderer.on("on-friends-updated", listener);
    return () => ipcRenderer.removeListener("on-friends-updated", listener);
  },
  onFriendPresence: (cb: (presence: FriendPresenceSync) => void) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      presence: FriendPresenceSync
    ) => cb(presence);
    ipcRenderer.on("on-friend-presence", listener);
    return () => ipcRenderer.removeListener("on-friend-presence", listener);
  },
  onProfileUpdated: (cb: () => void) => {
    const listener = () => cb();
    ipcRenderer.on("on-profile-updated", listener);
    return () => ipcRenderer.removeListener("on-profile-updated", listener);
  },
  onNavigate: (cb: (path: string) => void) => {
    const listener = (_event: Electron.IpcRendererEvent, path: string) =>
      cb(path);
    ipcRenderer.on("on-navigate", listener);
    return () => ipcRenderer.removeListener("on-navigate", listener);
  },

  /* Game Launcher Window */
  showGameLauncherWindow: () => ipcRenderer.invoke("showGameLauncherWindow"),
  closeGameLauncherWindow: () => ipcRenderer.invoke("closeGameLauncherWindow"),
  openMainWindow: () => ipcRenderer.invoke("openMainWindow"),
  isMainWindowOpen: () => ipcRenderer.invoke("isMainWindowOpen"),

  /* LevelDB Generic CRUD */
  leveldb: {
    get: (
      key: string,
      sublevelName?: string | null,
      valueEncoding?: "json" | "utf8"
    ) => ipcRenderer.invoke("leveldbGet", key, sublevelName, valueEncoding),
    put: (
      key: string,
      value: unknown,
      sublevelName?: string | null,
      valueEncoding?: "json" | "utf8"
    ) =>
      ipcRenderer.invoke("leveldbPut", key, value, sublevelName, valueEncoding),
    del: (key: string, sublevelName?: string | null) =>
      ipcRenderer.invoke("leveldbDel", key, sublevelName),
    clear: (sublevelName: string) =>
      ipcRenderer.invoke("leveldbClear", sublevelName),
    values: (sublevelName: string) =>
      ipcRenderer.invoke("leveldbValues", sublevelName),
    iterator: (sublevelName: string) =>
      ipcRenderer.invoke("leveldbIterator", sublevelName),
  },

  //UPDATEDD
  pauseGameTransfer: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("pauseGameTransfer", shop, objectId),
  resumeGameTransfer: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("resumeGameTransfer", shop, objectId),
  cancelGameTransfer: (shop: GameShop, objectId: string) =>
    ipcRenderer.invoke("cancelGameTransfer", shop, objectId),

  // Add these to the electron object in contextBridge.exposeInMainWorld
  on: (channel: string, listener: (...args: any[]) => void) => {
    ipcRenderer.on(channel, listener);
  },
  off: (channel: string, listener: (...args: any[]) => void) => {
    ipcRenderer.off(channel, listener);
  },
  getAvailableDrives: () => ipcRenderer.invoke("getAvailableDrives"),
  transferGameFiles: (shop: GameShop, objectId: string, destParent: string) =>
    ipcRenderer.invoke("transferGameFiles", shop, objectId, destParent),
});

const reportNetworkStatus = (online: boolean, switched = false) => {
  ipcRenderer.invoke("updateNetworkStatus", { online, switched }).catch(() => {
    return undefined;
  });
};

if (globalThis.window !== undefined) {
  globalThis.addEventListener("online", () => reportNetworkStatus(true, true));
  globalThis.addEventListener("offline", () => reportNetworkStatus(false));

  const connection = (
    navigator as Navigator & {
      connection?: {
        addEventListener?: (type: string, listener: () => void) => void;
      };
    }
  ).connection;

  connection?.addEventListener?.("change", () =>
    reportNetworkStatus(navigator.onLine, true)
  );
}
