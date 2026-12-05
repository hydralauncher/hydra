import type { AuthPage, Downloader } from "@shared";
import type {
  LocalScreenshot,
  LocalScreenshotDraft,
  LocalScreenshotUploadOptions,
  ScreenshotUploadProgress,
  SystemPowerAction,
  AppUpdaterEvent,
  GameShop,
  Steam250Game,
  DownloadProgress,
  SeedingStatus,
  UserPreferences,
  ScreenshotInputStatus,
  StartGameDownloadPayload,
  RealDebridUser,
  PremiumizeUser,
  AllDebridUser,
  UserProfile,
  UpdateProfileRequest,
  OpenCheckoutOptions,
  GameStats,
  UserDetails,
  FriendRequestSync,
  FriendPresenceSync,
  Notification,
  NotificationSync,
  UserFriend,
  GameArtifact,
  LudusaviBackup,
  UserAchievement,
  ComparedAchievements,
  LibraryGame,
  GameRunning,
  TorBoxUser,
  Theme,
  Auth,
  ShortcutLocation,
  Ps2MemcardScanInput,
  Ps2MemcardScanProgress,
  Ps2MemoryCardSaveRecord,
  Ps2ExportResult,
  ShopAssets,
  ShopDetailsWithAssets,
  AchievementCustomNotificationPosition,
  AchievementNotificationInfo,
  AchievementNotificationRequest,
  Game,
  DiskUsage,
  NetworkInterface,
  DownloadSource,
  LocalNotification,
  ProtonVersion,
  ProtonFlavor,
  ProtonRelease,
  ProtonInstallProgress,
  ProtonManagerState,
  InstalledProtonTool,
  CompatLogEntry,
  LogFileInfo,
  LogFileChunk,
  WinetricksCatalog,
  ToolResult,
  CreateSteamShortcutOptions,
  TorrentFilesResponse,
  DownloadLayoutState,
  EmulatorConfig,
  EmulatorConfigMap,
  EmulatorSystem,
  EmulationBackupProgress,
  EmulatorBinary,
  EmulatorInstallProgress,
  RecompilationActionResult,
  RecompilationInstallProgress,
  RecompilationPrepareProgress,
  Ps4PkgAccept,
  Ps4PkgCheck,
  Ps4PkgJobEvent,
  Ps4PkgResult,
  RecompilationInstallState,
  RecompilationRef,
  RecompilationRomSource,
  RecompilationRomState,
  EmulatorInstallResult,
  ResolvedInstallOption,
  DetectedRom,
  RetroArchConfig,
  RetroArchCoreName,
  RetroArchPlatform,
  RetroArchCoreInstallProgress,
  RetroArchCoreInstallResult,
  RetroArchExecutablePreview,
  RetroArchInstallOption,
  RetroArchInstallProgress,
  RetroArchInstallResult,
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
  RetroArchLocalBatteryCandidate,
  RetroArchLegacyBatteryCandidate,
  CloudSaveOverview,
  CloudSaveV2FileDetails,
  AchievementSouvenirSyncCleanupResult,
  AchievementSouvenirSyncDetails,
  AchievementSouvenirSyncRetryResult,
  AchievementSouvenirSyncStatus,
  CloudSaveSyncProgressPayload,
  SyncCloudSaveOnGamePageResult,
  SyncGameCloudSaveResult,
  SelectCloudSaveCustomPathResult,
  CloudSaveCustomPathApproval,
  CloudSaveModalSyncResult,
  SelectCloudSaveCustomPathApprovalResult,
  ConfirmCloudSaveCustomPathApprovalResult,
  ConfirmCloudSaveCustomPathRebindApprovalResult,
  LegacySaveExportProgress,
  LegacySaveExportResult,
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
} from "@types";
import type { AxiosProgressEvent } from "axios";

export interface DriveInfo {
  root: string;
  label: string;
  free: number;
  total: number;
}

declare global {
  declare module "*.svg" {
    const content: React.FunctionComponent<React.SVGAttributes<SVGElement>>;
    export default content;
  }

  type MainWindowToast = {
    title: string;
    message?: string;
    type: "success" | "error" | "warning";
    duration?: number;
  };

  type FileExplorerEntry = {
    name: string;
    path: string;
    isDirectory: boolean;
    isFile: boolean;
    extension: string;
    size: number;
  };

  type FileExplorerPathInfo = {
    exists: boolean;
    isDirectory: boolean;
    isFile: boolean;
  };

  interface Electron {
    onCloudSaveAutomaticSyncModeChanged: (
      callback: (event: CloudSaveAutomaticSyncModeChangedEvent) => void
    ) => () => void;
    onCloudSaveAutomaticSync: (
      callback: (event: CloudSaveAutomaticSyncEvent) => void
    ) => () => void;
    getCloudSaveOverview: (
      objectId: string,
      shop: GameShop
    ) => Promise<CloudSaveOverview>;
    getCloudSaveV2FileDetails: (
      objectId: string,
      shop: GameShop
    ) => Promise<CloudSaveV2FileDetails>;
    getRetroArchLocalBatteryCandidates: (
      objectId: string,
      shop: GameShop
    ) => Promise<RetroArchLocalBatteryCandidate[]>;
    selectRetroArchLocalBattery: (
      objectId: string,
      shop: GameShop,
      romPath: string,
      signature: string
    ) => Promise<void>;
    getRetroArchLegacyBatteryCandidates: (
      objectId: string,
      shop: GameShop
    ) => Promise<RetroArchLegacyBatteryCandidate[]>;
    selectRetroArchLegacyBattery: (
      objectId: string,
      shop: GameShop,
      rawPath: string
    ) => Promise<void>;
    deleteGameCloudSaveData: (
      objectId: string,
      shop: GameShop
    ) => Promise<void>;
    selectCloudSaveCustomPath: (
      objectId: string,
      shop: GameShop,
      kind?: "file" | "dir"
    ) => Promise<SelectCloudSaveCustomPathResult>;
    selectEmulatorDestination: (
      objectId: string,
      shop: GameShop,
      rawPath: string,
      kind: "save" | "state"
    ) => Promise<{ canceled: boolean }>;
    removeEmulatorDestination: (
      objectId: string,
      shop: GameShop,
      rawPath: string,
      kind: "save" | "state"
    ) => Promise<void>;
    createCloudSaveCustomPathRebindApproval: (
      objectId: string,
      shop: GameShop,
      rawPath: string
    ) => Promise<CloudSaveCustomPathApproval>;
    confirmCloudSaveCustomPathRebindApproval: (
      approvalId: string,
      objectId: string,
      shop: GameShop
    ) => Promise<ConfirmCloudSaveCustomPathRebindApprovalResult>;
    getPendingCloudSaveCustomPathApproval: (
      objectId: string,
      shop: GameShop
    ) => Promise<CloudSaveCustomPathApproval | null>;
    selectCloudSaveCustomPathApproval: (
      approvalId: string,
      selectedPath?: string,
      selectionMode?: "file" | "dir"
    ) => Promise<SelectCloudSaveCustomPathApprovalResult>;
    confirmCloudSaveCustomPathApproval: (
      approvalId: string
    ) => Promise<ConfirmCloudSaveCustomPathApprovalResult>;
    dismissCloudSaveCustomPathApproval: (approvalId: string) => Promise<void>;
    removeCloudSaveCustomPath: (
      objectId: string,
      shop: GameShop,
      rawPath: string
    ) => Promise<void>;
    setCloudSaveAutomaticSyncEnabled: (
      objectId: string,
      shop: GameShop,
      enabled: boolean
    ) => Promise<boolean>;
    syncCloudSaveOnGamePage: (
      objectId: string,
      shop: GameShop
    ) => Promise<SyncCloudSaveOnGamePageResult>;
    syncGameCloudSave: (
      objectId: string,
      shop: GameShop,
      onProgress?: (progress: CloudSaveSyncProgressPayload) => void
    ) => Promise<SyncGameCloudSaveResult>;
    syncGameCloudSaveFromModal: (
      objectId: string,
      shop: GameShop,
      approvalId: string | null,
      onProgress?: (progress: CloudSaveSyncProgressPayload) => void
    ) => Promise<CloudSaveModalSyncResult>;
    syncCloudSaveAfterCustomPathRebind: (
      objectId: string,
      shop: GameShop,
      rawPath: string,
      onProgress?: (progress: CloudSaveSyncProgressPayload) => void
    ) => Promise<SyncGameCloudSaveResult>;
    resolveCloudSaveConflict: (
      objectId: string,
      shop: GameShop,
      resolution: CloudSaveConflictResolution,
      onProgress?: (progress: CloudSaveSyncProgressPayload) => void
    ) => Promise<SyncGameCloudSaveResult>;
    /* Torrenting */
    startGameDownload: (
      payload: StartGameDownloadPayload
    ) => Promise<{ ok: boolean; error?: string }>;
    addGameToQueue: (
      payload: StartGameDownloadPayload
    ) => Promise<{ ok: boolean; error?: string }>;
    cancelGameDownload: (shop: GameShop, objectId: string) => Promise<void>;
    pauseGameDownload: (
      shop: GameShop,
      objectId: string,
      confirmed?: boolean
    ) => Promise<boolean>;
    getDownloadPauseWarning: (
      shop: GameShop,
      objectId: string
    ) => Promise<boolean>;
    resumeGameDownload: (
      shop: GameShop,
      objectId: string,
      strategy?: "interruptActive" | "queueIfActive"
    ) => Promise<boolean>;
    pauseGameSeed: (shop: GameShop, objectId: string) => Promise<void>;
    resumeGameSeed: (shop: GameShop, objectId: string) => Promise<void>;
    saveGlobalTrackers: (
      manual: string[],
      url: string | null,
      appendManual: boolean,
      appendUrl: boolean
    ) => Promise<void>;
    updateDownloadQueuePosition: (
      shop: GameShop,
      objectId: string,
      direction: "up" | "down"
    ) => Promise<boolean>;
    setDownloadQueuePosition: (
      shop: GameShop,
      objectId: string,
      targetIndex: number
    ) => Promise<boolean>;
    setPausedDownloadPosition: (
      shop: GameShop,
      objectId: string,
      targetIndex: number
    ) => Promise<boolean>;
    moveDownloadPlacement: (
      shop: GameShop,
      objectId: string,
      targetArea: "hero" | "queue" | "paused",
      targetIndex?: number,
      confirmed?: boolean
    ) => Promise<boolean>;
    getDownloadLayoutState: () => Promise<DownloadLayoutState>;
    onDownloadProgress: (
      cb: (value: DownloadProgress | null) => void
    ) => () => Electron.IpcRenderer;
    onSeedingStatus: (
      cb: (value: SeedingStatus[]) => void
    ) => () => Electron.IpcRenderer;
    onHardDelete: (cb: () => void) => () => Electron.IpcRenderer;
    getTorrentFiles: (
      magnet: string
    ) => Promise<
      { ok: true; data: TorrentFilesResponse } | { ok: false; error: string }
    >;
    getDebridFiles: (
      magnet: string,
      provider: Downloader
    ) => Promise<
      { ok: true; data: TorrentFilesResponse } | { ok: false; error: string }
    >;

    /* Catalogue */
    getGameShopDetails: (
      objectId: string,
      shop: GameShop,
      language: string,
      options?: GameArtworkOptions
    ) => Promise<ShopDetailsWithAssets | null>;
    getRandomGame: () => Promise<Steam250Game>;
    getGameStats: (objectId: string, shop: GameShop) => Promise<GameStats>;
    getCatalogueNames: (list: "developers" | "publishers") => Promise<string[]>;
    getGameAssets: (
      objectId: string,
      shop: GameShop,
      options?: GameAssetsOptions
    ) => Promise<ShopAssets | null>;
    onUpdateAchievements: (
      objectId: string,
      shop: GameShop,
      cb: (achievements: UserAchievement[]) => void
    ) => () => Electron.IpcRenderer;

    /* Library */
    toggleAutomaticCloudSync: (
      shop: GameShop,
      objectId: string,
      automaticCloudSync: boolean
    ) => Promise<void>;
    setGameHydraPlaytimeEnabled: (
      shop: GameShop,
      objectId: string,
      enabled: boolean
    ) => Promise<void>;
    toggleGameMangohud: (
      shop: GameShop,
      objectId: string,
      autoRunMangohud: boolean
    ) => Promise<void>;
    toggleGameGamemode: (
      shop: GameShop,
      objectId: string,
      autoRunGamemode: boolean
    ) => Promise<void>;
    isGamemodeAvailable: () => Promise<boolean>;
    isSteamAppExecutable: (
      appId: string,
      executablePath: string
    ) => Promise<boolean>;
    installGameOnSteam: (steamAppId: string) => Promise<void>;
    uninstallGameOnSteam: (steamAppId: string) => Promise<void>;
    isMangohudAvailable: () => Promise<boolean>;
    isWinetricksAvailable: () => Promise<boolean>;
    addGameToLibrary: (
      shop: GameShop,
      objectId: string,
      title: string,
      platform?: string | null
    ) => Promise<void>;
    addCustomGameToLibrary: (
      title: string,
      executablePath: string,
      iconUrl?: string,
      logoImageUrl?: string,
      libraryHeroImageUrl?: string
    ) => Promise<Game>;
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
    }) => Promise<Game>;
    copyCustomGameAsset: (
      sourcePath: string,
      assetType: "icon" | "logo" | "hero" | "grid"
    ) => Promise<string>;
    downloadGameArtwork: (artworkUrl: string) => Promise<string | null>;
    cleanupUnusedAssets: () => Promise<{
      deletedCount: number;
      errors: string[];
    }>;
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
    }) => Promise<Game>;
    getGameArtwork: (
      shop: GameShop,
      objectId: string,
      kind: ArtworkKind,
      page?: number
    ) => Promise<ArtworkPage | null>;
    getCoverPoster: (url: string) => Promise<string | null>;
    getGameArtworkSelection: (
      shop: GameShop,
      objectId: string
    ) => Promise<GameArtworkSelection | null>;
    setGameArtworkSelection: (params: {
      shop: GameShop;
      objectId: string;
      type: ArtworkAssetType;
      url?: string;
      artworkId?: number;
      clear?: boolean;
    }) => Promise<GameArtworkSelection | null>;
    createGameShortcut: (
      shop: GameShop,
      objectId: string,
      location: ShortcutLocation
    ) => Promise<boolean>;
    updateExecutablePath: (
      shop: GameShop,
      objectId: string,
      executablePath: string | null
    ) => Promise<void>;
    updateTrackingExecutablePaths: (
      shop: GameShop,
      objectId: string,
      trackingExecutablePaths: string[]
    ) => Promise<void>;
    addGameToFavorites: (shop: GameShop, objectId: string) => Promise<void>;
    removeGameFromFavorites: (
      shop: GameShop,
      objectId: string
    ) => Promise<void>;
    assignGameToCollection: (
      shop: GameShop,
      objectId: string,
      collectionIds: string[]
    ) => Promise<void>;
    setCollectionGameOrder: (
      collectionId: string,
      games: { shop: GameShop; objectId: string }[]
    ) => Promise<void>;
    clearNewDownloadOptions: (
      shop: GameShop,
      objectId: string
    ) => Promise<void>;
    toggleGamePin: (
      shop: GameShop,
      objectId: string,
      pinned: boolean
    ) => Promise<void>;
    updateLaunchOptions: (
      shop: GameShop,
      objectId: string,
      launchOptions: string | null
    ) => Promise<void>;
    selectGameWinePrefix: (
      shop: GameShop,
      objectId: string,
      winePrefixPath: string | null
    ) => Promise<void>;
    selectGameProtonPath: (
      shop: GameShop,
      objectId: string,
      protonPath: string | null
    ) => Promise<void>;
    getInstalledProtonVersions: () => Promise<ProtonVersion[]>;
    getGameLaunchProtonVersion: (
      shop: GameShop,
      objectId: string
    ) => Promise<string | null>;
    verifyExecutablePathInUse: (executablePath: string) => Promise<Game>;
    getLibrary: (includeConcealed?: boolean) => Promise<LibraryGame[]>;
    getHiddenLibrary: () => Promise<LibraryGame[]>;
    setGameVisibility: (
      shop: GameShop,
      objectId: string,
      field: "isHiddenFromOthers" | "isConcealed",
      value: boolean
    ) => Promise<{ isHiddenFromOthers: boolean; isConcealed: boolean }>;
    refreshLibraryAssets: () => Promise<void>;
    getRemoteLibrarySyncState: () => Promise<boolean>;
    openGameInstaller: (shop: GameShop, objectId: string) => Promise<boolean>;
    hasGameInstaller: (shop: GameShop, objectId: string) => Promise<boolean>;
    hasDownloadFolder: (shop: GameShop, objectId: string) => Promise<boolean>;
    getExecutablePickerPath: (
      shop: GameShop,
      objectId: string
    ) => Promise<string | null>;
    openGameInstallerPath: (shop: GameShop, objectId: string) => Promise<void>;
    openGameWinetricks: (shop: GameShop, objectId: string) => Promise<boolean>;
    /* Proton manager */
    getProtonManagerState: () => Promise<ProtonManagerState>;
    listInstalledProtonTools: () => Promise<InstalledProtonTool[]>;
    listProtonReleases: (
      flavor: ProtonFlavor,
      force?: boolean
    ) => Promise<ToolResult<ProtonRelease[]>>;
    installProtonRelease: (
      flavor: ProtonFlavor,
      tag: string
    ) => Promise<ToolResult<string>>;
    cancelProtonInstall: (
      flavor: ProtonFlavor,
      tag: string
    ) => Promise<boolean>;
    getActiveProtonInstalls: () => Promise<ProtonInstallProgress[]>;
    removeProtonTool: (locationPath: string) => Promise<ToolResult<void>>;
    openProtonFolder: (folderPath: string) => Promise<boolean>;
    onProtonInstallProgress: (
      cb: (progress: ProtonInstallProgress) => void
    ) => () => Electron.IpcRenderer;
    /* Per-game Wine tools */
    runGameWinecfg: (
      shop: GameShop,
      objectId: string
    ) => Promise<ToolResult<void>>;
    getGameWinetricksCatalog: (
      shop: GameShop,
      objectId: string
    ) => Promise<ToolResult<WinetricksCatalog>>;
    installGameWinetricksVerbs: (
      shop: GameShop,
      objectId: string,
      verbs: string[]
    ) => Promise<ToolResult<boolean>>;
    openGameWinetricksGui: (
      shop: GameShop,
      objectId: string
    ) => Promise<ToolResult<void>>;
    runExecutableInGamePrefix: (
      shop: GameShop,
      objectId: string,
      executablePath: string
    ) => Promise<ToolResult<void>>;
    killGameWineserver: (
      shop: GameShop,
      objectId: string
    ) => Promise<ToolResult<void>>;
    openGameWinePrefixFolder: (
      shop: GameShop,
      objectId: string
    ) => Promise<ToolResult<void>>;
    /* Logs */
    getCompatLogEntries: () => Promise<CompatLogEntry[]>;
    clearCompatLogEntries: () => Promise<boolean>;
    listLogFiles: () => Promise<LogFileInfo[]>;
    readLogFile: (
      name: string,
      offset?: number | null
    ) => Promise<LogFileChunk>;
    openLogsFolder: () => Promise<boolean>;
    onCompatLog: (
      cb: (entry: CompatLogEntry) => void
    ) => () => Electron.IpcRenderer;
    openGameExecutablePath: (shop: GameShop, objectId: string) => Promise<void>;
    getGameSaveFolder: (
      shop: GameShop,
      objectId: string
    ) => Promise<string | null>;
    openGameSaveFolder: (
      shop: GameShop,
      objectId: string,
      saveFolderPath: string
    ) => Promise<boolean>;
    openGame: (
      shop: GameShop,
      objectId: string,
      executablePath: string,
      launchOptions?: string | null,
      epicLaunchOptions?: EpicLaunchOptions
    ) => Promise<void>;
    openClassicsGame: (
      shop: GameShop,
      objectId: string,
      discPath?: string,
      force?: boolean
    ) => Promise<void>;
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
    ) => Promise<LibraryGame>;
    getEmulatorRomExtensions: (system: EmulatorSystem) => Promise<string[]>;
    closeGame: (shop: GameShop, objectId: string) => Promise<boolean>;
    removeGameFromLibrary: (shop: GameShop, objectId: string) => Promise<void>;
    removeGame: (shop: GameShop, objectId: string) => Promise<void>;
    deleteGameFolder: (
      shop: GameShop,
      objectId: string,
      options?: { deleteSourceArchive?: boolean; keepEpicUpdateFiles?: boolean }
    ) => Promise<unknown>;
    hasSourceArchive: (shop: GameShop, objectId: string) => Promise<boolean>;
    recheckInstalledExecutable: (
      shop: GameShop,
      objectId: string
    ) => Promise<boolean>;
    getGameByObjectId: (
      shop: GameShop,
      objectId: string
    ) => Promise<LibraryGame | null>;
    getGameReviewPlaytime: (
      shop: GameShop,
      objectId: string
    ) => Promise<number>;
    getGamesRunning: () => Promise<
      Pick<
        GameRunning,
        "id" | "sessionDurationInMillis" | "recompilationSlug"
      >[]
    >;
    onGamesRunning: (
      cb: (
        gamesRunning: Pick<
          GameRunning,
          "id" | "sessionDurationInMillis" | "recompilationSlug"
        >[]
      ) => void
    ) => () => Electron.IpcRenderer;
    onGameSessionSynced: (cb: () => void) => () => Electron.IpcRenderer;
    onGamePlaytimeSynced: (cb: () => void) => () => Electron.IpcRenderer;
    onLibraryBatchComplete: (cb: () => void) => () => Electron.IpcRenderer;
    onRemoteLibrarySyncStateChange: (
      cb: (syncing: boolean) => void
    ) => () => Electron.IpcRenderer;
    onDownloadsUpdated: (cb: () => void) => () => Electron.IpcRenderer;
    onClassicsImportStatus: (
      cb: (importing: boolean) => void
    ) => () => Electron.IpcRenderer;
    getClassicsImportStatus: () => Promise<boolean>;
    getActiveClassicsImport: () => Promise<{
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
    } | null>;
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
    ) => () => Electron.IpcRenderer;
    resetGameAchievements: (shop: GameShop, objectId: string) => Promise<void>;
    changeGamePlayTime: (
      shop: GameShop,
      objectId: string,
      playtimeInSeconds: number
    ) => Promise<void>;
    resetGamePlayTime: (shop: GameShop, objectId: string) => Promise<void>;
    /* User preferences */
    authenticateRealDebrid: (apiToken: string) => Promise<RealDebridUser>;
    authenticatePremiumize: (apiToken: string) => Promise<PremiumizeUser>;
    authenticateAllDebrid: (apiToken: string) => Promise<AllDebridUser>;
    authenticateTorBox: (apiToken: string) => Promise<TorBoxUser>;
    getUserPreferences: () => Promise<UserPreferences | null>;
    updateUserPreferences: (
      preferences: Partial<UserPreferences>
    ) => Promise<void>;
    /* Emulators */
    getEmulatorConfigs: () => Promise<EmulatorConfigMap>;
    getRpcs3ConfigRootStatus: () => Promise<
      import("@types").Rpcs3ConfigRootStatus
    >;
    getEmulatorDiscIdentityStatus: (
      objectId: string,
      shop: GameShop
    ) => Promise<import("@types").EmulatorDiscIdentityStatus>;
    setRpcs3ConfigRoot: (root: string) => Promise<EmulatorConfig>;
    getShadps4DataDirStatus: () => Promise<
      import("@types").EmulatorSaveLocationStatus
    >;
    setShadps4DataDir: (dir: string | null) => Promise<EmulatorConfig>;
    detectEmulators: () => Promise<EmulatorConfigMap>;
    detectEmulator: (
      system: EmulatorSystem,
      options?: { includeDriveRoots?: boolean }
    ) => Promise<EmulatorConfig>;
    previewEmulatorExecutable: (
      system: EmulatorSystem,
      executablePath?: string | null
    ) => Promise<{
      executablePath: string;
      detectedVersion: string | null;
    } | null>;
    setEmulatorExecutablePath: (
      system: EmulatorSystem,
      executablePath: string | null
    ) => Promise<EmulatorConfig | null>;
    setEmulatorBiosPath: (
      system: EmulatorSystem,
      biosPath: string | null
    ) => Promise<EmulatorConfig>;
    addRomFolder: (
      system: EmulatorSystem,
      folderPath: string,
      scanSubfolders: boolean,
      language?: string
    ) => Promise<{ config: EmulatorConfig; unsupportedPackages: number }>;
    registerRomFolder: (
      system: EmulatorSystem,
      folderPath: string,
      scanSubfolders: boolean
    ) => Promise<EmulatorConfig>;
    removeRomFolder: (
      system: EmulatorSystem,
      folderId: string
    ) => Promise<EmulatorConfig>;
    listEmulatorRoms: (system: EmulatorSystem) => Promise<DetectedRom[]>;
    toggleRomFolderSubfolders: (
      system: EmulatorSystem,
      folderId: string,
      scanSubfolders: boolean
    ) => Promise<EmulatorConfig>;
    rescanEmulator: (
      system: EmulatorSystem,
      language?: string
    ) => Promise<{ config: EmulatorConfig; unsupportedPackages: number }>;
    checkShadps4TrophyKey: (
      executablePath: string | null
    ) => Promise<{ installed: boolean; path: string }>;
    checkEmulatorFirmware: (
      system: EmulatorSystem,
      executablePath: string | null
    ) => Promise<{ installed: boolean; path: string | null }>;
    checkEmulatorBios: (
      system: EmulatorSystem,
      executablePath: string | null,
      manualBiosPath?: string | null
    ) => Promise<{ installed: boolean; detectedPath: string | null }>;
    getEmulatorInstallOptions: (
      binary: EmulatorBinary
    ) => Promise<ResolvedInstallOption[]>;
    installEmulator: (
      binary: EmulatorBinary,
      optionId: string
    ) => Promise<EmulatorInstallResult>;
    onEmulatorInstallProgress: (
      cb: (payload: EmulatorInstallProgress) => void
    ) => () => void;
    getRecompilationInstallState: (
      ref: RecompilationRef
    ) => Promise<RecompilationInstallState | null>;
    installRecompilation: (
      ref: RecompilationRef,
      parentDirectory?: string
    ) => Promise<RecompilationActionResult>;
    uninstallRecompilation: (
      ref: RecompilationRef
    ) => Promise<RecompilationActionResult>;
    openRecompilationFolder: (
      ref: RecompilationRef
    ) => Promise<RecompilationActionResult>;
    playRecompilation: (
      ref: RecompilationRef
    ) => Promise<RecompilationActionResult>;
    closeRecompilation: (
      ref: RecompilationRef
    ) => Promise<RecompilationActionResult>;
    getRecompilationRomState: (
      ref: RecompilationRef
    ) => Promise<RecompilationRomState | null>;
    setRecompilationRom: (
      ref: RecompilationRef,
      choice: { source: RecompilationRomSource; path?: string }
    ) => Promise<RecompilationActionResult>;
    checkRecompilationRom: (
      ref: RecompilationRef,
      path: string
    ) => Promise<RecompilationActionResult>;
    extractRecompilationRomPkg: (
      ref: RecompilationRef,
      pkgPath: string
    ) => Promise<RecompilationActionResult>;
    hasPs4GameFolder: (shop: GameShop, objectId: string) => Promise<boolean>;
    checkPs4Pkg: (
      shop: GameShop,
      objectId: string,
      pkgPath: string,
      accept: Ps4PkgAccept
    ) => Promise<Ps4PkgCheck>;
    applyPs4Update: (
      shop: GameShop,
      objectId: string,
      pkgPath: string
    ) => Promise<Ps4PkgResult>;
    extractPs4GamePkg: (
      shop: GameShop,
      objectId: string,
      pkgPath?: string | null
    ) => Promise<Ps4PkgResult>;
    cancelPs4PkgJob: () => Promise<void>;
    onPs4PkgJob: (cb: (event: Ps4PkgJobEvent) => void) => () => void;
    onRecompilationInstallProgress: (
      cb: (payload: RecompilationInstallProgress) => void
    ) => () => void;
    prepareRecompilation: (
      ref: RecompilationRef
    ) => Promise<RecompilationActionResult>;
    onRecompilationPrepareProgress: (
      cb: (payload: RecompilationPrepareProgress) => void
    ) => () => void;
    /* RetroArch */
    getRetroArchConfig: () => Promise<RetroArchConfig>;
    detectRetroArch: (options?: {
      includeDriveRoots?: boolean;
    }) => Promise<RetroArchConfig>;
    previewRetroArchExecutable: (
      executablePath?: string | null
    ) => Promise<RetroArchExecutablePreview | null>;
    setRetroArchExecutablePath: (
      executablePath: string | null
    ) => Promise<RetroArchConfig | null>;
    setRetroArchCoresDir: (coresDir: string | null) => Promise<RetroArchConfig>;
    getRetroArchInstallOptions: () => Promise<RetroArchInstallOption[]>;
    installRetroArch: (optionId: string) => Promise<RetroArchInstallResult>;
    installRetroArchCore: (
      core: RetroArchCoreName
    ) => Promise<RetroArchCoreInstallResult>;
    installAllRetroArchCores: () => Promise<RetroArchCoreInstallResult[]>;
    onRetroArchCoreInstallProgress: (
      cb: (payload: RetroArchCoreInstallProgress) => void
    ) => () => void;
    onRetroArchInstallProgress: (
      cb: (payload: RetroArchInstallProgress) => void
    ) => () => void;
    importRetroArchRoms: (
      folders: { path: string; scanSubfolders: boolean }[],
      language: string
    ) => Promise<{ requestId: string }>;
    cancelRetroArchImport: (requestId: string) => Promise<void>;
    rescanRetroArch: (language?: string) => Promise<RetroArchConfig>;
    listRetroArchRoms: () => Promise<
      (DetectedRom & { platform: RetroArchPlatform })[]
    >;
    getActiveRetroArchImport: () => Promise<{
      requestId: string;
      phase: "scanning" | "matching" | "done";
      processed: number;
      total: number;
      percent: number;
      currentFile: string | null;
      status: "matched" | "unmatched" | null;
      discovered: number;
      matched: number;
      sizeBytes: number;
    } | null>;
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
    ) => () => void;
    onRetroArchImportStatus: (cb: (importing: boolean) => void) => () => void;
    previewRetroArchRomFolder: (
      folderPath: string,
      scanSubfolders: boolean
    ) => Promise<{ fileCount: number }>;
    checkRetroArchExecutable: () => Promise<{ exists: boolean }>;
    removeRetroArch: (options?: {
      removeGames?: boolean;
    }) => Promise<RetroArchConfig>;
    addRetroArchRomFolder: (
      folderPath: string,
      scanSubfolders: boolean
    ) => Promise<RetroArchConfig>;
    changeRetroArchRomFolder: (
      folderId: string,
      newPath: string
    ) => Promise<RetroArchConfig>;
    removeRetroArchRomFolder: (folderId: string) => Promise<RetroArchConfig>;
    toggleRetroArchSubfolders: (
      folderId: string,
      scanSubfolders: boolean
    ) => Promise<RetroArchConfig>;
    previewRomFolder: (
      system: EmulatorSystem,
      folderPath: string,
      scanSubfolders: boolean
    ) => Promise<{ fileCount: number; sizeBytes: number }>;
    getEmulatorRomPaths: (system: EmulatorSystem) => Promise<string[]>;
    addEmulatorRomPath: (
      system: EmulatorSystem,
      folderPath: string
    ) => Promise<boolean>;
    getRpcs3DefaultSources: () => Promise<{
      gamesDir: string | null;
      gamesYmlPath: string | null;
      gamesYmlEntries: { titleId: string; path: string }[];
    }>;
    removeEmulator: (
      system: EmulatorSystem,
      options?: { removeGames?: boolean }
    ) => Promise<EmulatorConfig>;
    checkEmulatorExecutable: (
      system: EmulatorSystem
    ) => Promise<{ exists: boolean }>;
    importLaunchboxRoms: (
      system: EmulatorSystem,
      folders: { path: string; scanSubfolders: boolean }[],
      language: string
    ) => Promise<{ requestId: string }>;
    cancelLaunchboxImport: (requestId: string) => Promise<void>;
    scanPs2Memcards: (
      input: Ps2MemcardScanInput
    ) => Promise<{ requestId: string }>;
    cancelPs2MemcardScan: (requestId: string) => Promise<void>;
    onPs2MemcardScanProgress: (
      requestId: string,
      cb: (payload: Ps2MemcardScanProgress) => void
    ) => () => Electron.IpcRenderer;
    listPs2MemcardSaves: () => Promise<Ps2MemoryCardSaveRecord[]>;
    forgetPs2MemcardSave: (
      cardFilePath: string,
      folderName: string
    ) => Promise<void>;
    forgetPs2MemcardCard: (cardFilePath: string) => Promise<void>;
    exportPs2Save: (
      cardFilePath: string,
      folderName: string,
      suggestedName: string
    ) => Promise<Ps2ExportResult>;
    scanPs1Memcards: (
      input: Ps2MemcardScanInput
    ) => Promise<{ requestId: string }>;
    cancelPs1MemcardScan: (requestId: string) => Promise<void>;
    onPs1MemcardScanProgress: (
      requestId: string,
      cb: (payload: Ps2MemcardScanProgress) => void
    ) => () => Electron.IpcRenderer;
    listPs1MemcardSaves: () => Promise<Ps2MemoryCardSaveRecord[]>;
    forgetPs1MemcardSave: (
      cardFilePath: string,
      identifier: string
    ) => Promise<void>;
    forgetPs1MemcardCard: (cardFilePath: string) => Promise<void>;
    exportPs1Save: (
      cardFilePath: string,
      identifier: string,
      suggestedName: string
    ) => Promise<Ps2ExportResult>;
    uploadEmulationSave: (
      platform: EmulationSavePlatform,
      cardFilePath: string,
      folderName: string
    ) => Promise<EmulationCloudSave>;
    uploadWiiEmulationSave: (
      dataBinPath: string,
      objectId: string
    ) => Promise<EmulationCloudSave>;
    uploadEmulationSavesForCard: (
      platform: EmulationSavePlatform,
      cardFilePath: string
    ) => Promise<{ uploaded: number; total: number }>;
    onEmulationBackupProgress: (
      cb: (payload: EmulationBackupProgress) => void
    ) => () => Electron.IpcRenderer;
    getActiveEmulationBackups: () => Promise<EmulationBackupProgress[]>;
    listEmulationSaves: (
      platform: EmulationSavePlatform,
      objectId?: string | null
    ) => Promise<EmulationCloudSave[]>;
    listLocalEmulationSaves: (
      platform: EmulationSavePlatform
    ) => Promise<Ps2MemoryCardSaveRecord[]>;
    getMemcardRestoreTargets: (
      platform: EmulationSavePlatform,
      metadata?: EmulationSaveMetadata | Record<string, unknown> | null
    ) => Promise<MemcardRestoreTarget[]>;
    inspectMemcard: (
      platform: EmulationSavePlatform,
      cardFilePath: string
    ) => Promise<MemcardFormatState>;
    restoreEmulationSave: (
      platform: EmulationSavePlatform,
      saveId: string,
      targetCardFilePath: string,
      metadata?: EmulationSaveMetadata | Record<string, unknown> | null,
      sourceFileName?: string
    ) => Promise<MemcardRestoreResult>;
    deleteEmulationSave: (saveId: string) => Promise<void>;
    updateEmulationSaveLabel: (
      saveId: string,
      label: string
    ) => Promise<EmulationCloudSave>;
    onUserPreferencesUpdated: (
      cb: (preferences: UserPreferences | null) => void
    ) => () => Electron.IpcRenderer;
    getScreenshotInputStatus: () => Promise<ScreenshotInputStatus>;
    onScreenshotInputStatusChange: (
      cb: (status: ScreenshotInputStatus) => void
    ) => () => Electron.IpcRenderer;
    autoLaunch: (autoLaunchProps: {
      enabled: boolean;
      minimized: boolean;
    }) => Promise<void>;
    extractGameDownload: (shop: GameShop, objectId: string) => Promise<boolean>;
    scanInstalledGames: (
      additionalDirectories?: string[],
      includeDefaultDirectories?: boolean,
      addGamesToLibrary?: boolean,
      requestId?: string
    ) => Promise<{
      linkedGames: {
        title: string;
        executablePath: string;
        iconUrl: string | null;
      }[];
      addedGames: {
        title: string;
        executablePath: string;
        iconUrl: string | null;
      }[];
      ambiguousMatches: {
        executablePath: string;
        choices: { objectId: string; title: string; iconUrl: string | null }[];
      }[];
      total: number;
    }>;
    cancelScanInstalledGames: (requestId: string) => Promise<void>;
    addScannedGames: (
      picks: { objectId: string; executablePath: string }[]
    ) => Promise<
      {
        title: string;
        executablePath: string;
        iconUrl: string | null;
      }[]
    >;
    onGameInstallerClosed: (
      cb: (shop: GameShop, objectId: string, executableFound: boolean) => void
    ) => () => Electron.IpcRenderer;
    onExtractionComplete: (
      cb: (shop: GameShop, objectId: string) => void
    ) => () => Electron.IpcRenderer;
    onExtractionProgress: (
      cb: (shop: GameShop, objectId: string, progress: number) => void
    ) => () => Electron.IpcRenderer;
    onExtractionFailed: (
      cb: (
        shop: GameShop,
        objectId: string,
        failure: ExtractionFailure | null
      ) => void
    ) => () => Electron.IpcRenderer;
    onDownloadHalted: (
      cb: (gameTitle: string) => void
    ) => () => Electron.IpcRenderer;
    onGameExecutableNotFound: (
      cb: (shop: GameShop, objectId: string) => void
    ) => () => Electron.IpcRenderer;
    onArchiveDeletionPrompt: (
      cb: (archivePaths: string[]) => void
    ) => () => Electron.IpcRenderer;
    deleteArchive: (filePath: string) => Promise<boolean>;
    getDefaultWinePrefixSelectionPath: () => Promise<string | null>;
    createSteamShortcut: (
      shop: GameShop,
      objectId: string,
      options?: CreateSteamShortcutOptions
    ) => Promise<void>;
    deleteSteamShortcut: (shop: GameShop, objectId: string) => Promise<void>;
    checkSteamShortcut: (shop: GameShop, objectId: string) => Promise<boolean>;

    /* Download sources */
    addDownloadSource: (url: string) => Promise<DownloadSource>;
    removeDownloadSource: (
      removeAll = false,
      downloadSourceId?: string
    ) => Promise<void>;
    getDownloadSources: () => Promise<DownloadSource[]>;
    syncDownloadSources: () => Promise<void>;
    getDownloadSourcesCheckBaseline: () => Promise<string | null>;
    getDownloadSourcesSinceValue: () => Promise<string | null>;

    /* Hardware */
    getDiskFreeSpace: (path: string) => Promise<DiskUsage | null>;
    checkFolderWritePermission: (path: string) => Promise<boolean>;
    getNetworkInterfaces: () => Promise<NetworkInterface[]>;

    /* Cloud save */
    uploadSaveGame: (
      objectId: string,
      shop: GameShop,
      downloadOptionTitle: string | null
    ) => Promise<void>;
    downloadGameArtifact: (
      objectId: string,
      shop: GameShop,
      gameArtifactId: string
    ) => Promise<void>;
    exportGameArtifact: (
      gameArtifactId: string,
      suggestedName: string,
      onProgress?: (progress: LegacySaveExportProgress) => void
    ) => Promise<LegacySaveExportResult>;
    cancelGameArtifactExport: () => Promise<boolean>;
    getGameArtifacts: (
      objectId: string,
      shop: GameShop
    ) => Promise<GameArtifact[]>;
    getGameBackupPreview: (
      objectId: string,
      shop: GameShop
    ) => Promise<LudusaviBackup | null>;
    selectGameBackupPath: (
      shop: GameShop,
      objectId: string,
      backupPath: string | null
    ) => Promise<void>;
    onBackupDownloadComplete: (
      objectId: string,
      shop: GameShop,
      cb: (success: boolean) => void
    ) => () => Electron.IpcRenderer;
    onUploadComplete: (
      objectId: string,
      shop: GameShop,
      cb: () => void
    ) => () => Electron.IpcRenderer;
    onBackupDownloadProgress: (
      objectId: string,
      shop: GameShop,
      cb: (progress: AxiosProgressEvent) => void
    ) => () => Electron.IpcRenderer;

    /* Clipboard */
    clipboard: {
      writeText: (text: string) => Promise<void>;
      writeImage: (ownerId: string, screenshotId: string) => Promise<boolean>;
    };

    /* Misc */
    openExternal: (src: string) => Promise<void>;
    openCheckout: (options?: OpenCheckoutOptions) => Promise<void>;
    getCloudIframeUrl: () => Promise<string>;
    getVersion: () => Promise<string>;
    getAppSessionId: () => Promise<string>;
    isStaging: () => Promise<boolean>;
    ping: () => string;
    getDefaultDownloadsPath: () => Promise<string>;
    getScreenshotsPath: () => Promise<string>;
    getScreenshotsFolderPath: () => Promise<string>;
    getLocalScreenshots: () => Promise<LocalScreenshot[]>;
    getLocalScreenshotsForGame: (
      shop: GameShop,
      objectId: string
    ) => Promise<LocalScreenshot[]>;
    deleteLocalScreenshotsForGame: (
      shop: GameShop,
      objectId: string
    ) => Promise<number>;
    countLocalScreenshotFilesForGame: (
      shop: GameShop,
      objectId: string
    ) => Promise<number>;
    getPublishedScreenshotIdsForGame: (
      shop: GameShop,
      objectId: string
    ) => Promise<string[]>;
    forgetPublishedScreenshots: (screenshotIds: string[]) => Promise<number>;
    uploadLocalScreenshot: (
      clientId: string,
      options: LocalScreenshotUploadOptions
    ) => Promise<LocalScreenshot | null>;
    updateLocalScreenshotDraft: (
      clientId: string,
      draft: LocalScreenshotDraft
    ) => Promise<LocalScreenshot | null>;
    deleteLocalScreenshot: (clientId: string) => Promise<void>;
    openScreenshotsFolder: () => Promise<void>;
    onLocalScreenshotsChange: (
      cb: (screenshots: LocalScreenshot[]) => void
    ) => () => Electron.IpcRenderer;
    onLocalScreenshotsMissing: (
      cb: (count: number) => void
    ) => () => Electron.IpcRenderer;
    onScreenshotUploadProgress: (
      cb: (progress: ScreenshotUploadProgress) => void
    ) => () => Electron.IpcRenderer;
    getAchievementSouvenirSyncStatus: () => Promise<AchievementSouvenirSyncStatus>;
    getAchievementSouvenirSyncDetails: () => Promise<AchievementSouvenirSyncDetails>;
    retryAchievementSouvenirSync: () => Promise<AchievementSouvenirSyncRetryResult>;
    cleanupAchievementSouvenirSync: () => Promise<AchievementSouvenirSyncCleanupResult>;
    onAchievementSouvenirSyncStatus: (
      cb: (status: AchievementSouvenirSyncStatus) => void
    ) => () => Electron.IpcRenderer;
    onAchievementSouvenirSyncCompleted: (
      cb: (syncedCount: number) => void
    ) => () => Electron.IpcRenderer;
    onAchievementSouvenirScreenshotsMissing: (
      cb: (count: number) => void
    ) => () => Electron.IpcRenderer;
    openFolder: (folderPath: string) => Promise<string>;
    isPortableVersion: boolean;
    showOpenDialog: (
      options: Electron.OpenDialogOptions
    ) => Promise<Electron.OpenDialogReturnValue>;
    readDirectory: (path: string) => Promise<FileExplorerEntry[]>;
    getPathInfo: (path: string) => Promise<FileExplorerPathInfo>;
    listDrives: () => Promise<string[]>;
    showItemInFolder: (path: string) => Promise<void>;
    getImageDataUrl: (imageUrl: string) => Promise<string | null>;
    getFileIcon: (filePath: string) => Promise<string | null>;
    getProcessedImage: (
      imageUrl: string | null,
      options: { width: number; height: number; preserveAnimation?: boolean }
    ) => Promise<string | null>;
    hydraApi: {
      get: <T = unknown>(
        url: string,
        options?: {
          params?: unknown;
          needsAuth?: boolean;
          needsSubscription?: boolean;
          ifModifiedSince?: Date;
          timeout?: number;
        }
      ) => Promise<T>;
      getResponse: <T = unknown>(
        url: string,
        options?: {
          params?: unknown;
          needsAuth?: boolean;
          acceptedStatuses?: number[];
        }
      ) => Promise<{ status: number; data: T }>;
      post: <T = unknown>(
        url: string,
        options?: {
          data?: unknown;
          needsAuth?: boolean;
          needsSubscription?: boolean;
        }
      ) => Promise<T>;
      postResponse: <T = unknown>(
        url: string,
        options?: {
          data?: unknown;
          needsAuth?: boolean;
          needsSubscription?: boolean;
          acceptedStatuses?: number[];
        }
      ) => Promise<{ status: number; data: T }>;
      put: <T = unknown>(
        url: string,
        options?: {
          data?: unknown;
          needsAuth?: boolean;
          needsSubscription?: boolean;
        }
      ) => Promise<T>;
      patch: <T = unknown>(
        url: string,
        options?: {
          data?: unknown;
          needsAuth?: boolean;
          needsSubscription?: boolean;
        }
      ) => Promise<T>;
      delete: <T = unknown>(
        url: string,
        options?: {
          needsAuth?: boolean;
          needsSubscription?: boolean;
        }
      ) => Promise<T>;
    };
    canInstallCommonRedist: () => Promise<boolean>;
    installCommonRedist: () => Promise<void>;
    installHydraDeckyPlugin: () => Promise<{
      success: boolean;
      path: string;
      currentVersion: string | null;
      expectedVersion: string;
      error?: string;
    }>;
    getHydraDeckyPluginInfo: () => Promise<{
      installed: boolean;
      version: string | null;
      path: string;
      outdated: boolean;
      expectedVersion: string | null;
    }>;
    checkHomebrewFolderExists: () => Promise<boolean>;
    onCommonRedistProgress: (
      cb: (value: { log: string; complete: boolean }) => void
    ) => () => Electron.IpcRenderer;
    onPreflightProgress: (
      cb: (value: { status: string; detail: string | null }) => void
    ) => () => Electron.IpcRenderer;
    onGameLauncherStatus: (
      cb: (value: GameLauncherStatusPayload) => void
    ) => () => Electron.IpcRenderer;
    getGameLauncherStatuses: (
      shop: GameShop,
      objectId: string
    ) => Promise<GameLauncherStatusPayload[]>;
    resetCommonRedistPreflight: () => Promise<void>;
    saveTempFile: (fileName: string, fileData: Uint8Array) => Promise<string>;
    deleteTempFile: (filePath: string) => Promise<void>;
    platform: NodeJS.Platform;
    isWayland: boolean;
    hasNativeWindowDecorations: boolean;

    /* Auto update */
    onAutoUpdaterEvent: (
      cb: (event: AppUpdaterEvent) => void
    ) => () => Electron.IpcRenderer;
    checkForUpdates: () => Promise<boolean>;
    restartAndInstallUpdate: () => Promise<void>;

    /* Auth */
    getAuth: () => Promise<Auth | null>;
    signOut: () => Promise<void>;
    openAuthWindow: (page: AuthPage) => Promise<void>;
    minimizeAuthWindow: () => Promise<void>;
    closeAuthWindow: () => Promise<void>;
    onSignIn: (cb: () => void) => () => Electron.IpcRenderer;
    onAccountUpdated: (cb: () => void) => () => Electron.IpcRenderer;
    onSteamConnected: (cb: () => void) => () => Electron.IpcRenderer;
    onSteamConnectError: (
      cb: (code: SteamConnectErrorCode) => void
    ) => () => Electron.IpcRenderer;
    onSignOut: (cb: () => void) => () => Electron.IpcRenderer;

    /* User */
    getComparedUnlockedAchievements: (
      objectId: string,
      shop: GameShop,
      userId: string
    ) => Promise<ComparedAchievements>;
    getUnlockedAchievements: (
      objectId: string,
      shop: GameShop
    ) => Promise<UserAchievement[]>;
    deleteAchievementSouvenir: (payload: {
      souvenirId: string;
    }) => Promise<void>;
    getRetroAchievementsAchievements: (
      objectId: string,
      shop: GameShop,
      raGameId?: number
    ) => Promise<UserAchievement[] | null>;
    resetRetroAchievementsAchievements: (
      pendingSouvenirsOnly?: boolean
    ) => Promise<void>;
    openRetroAchievementsConnectionWindow: () => Promise<void>;
    minimizeRetroAchievementsConnectionWindow: () => Promise<void>;
    closeRetroAchievementsConnectionWindow: () => Promise<void>;
    completeRetroAchievementsConnectionWindow: () => Promise<void>;
    linkRetroAchievementsEmulatorAccount: (
      username: string,
      password: string
    ) => Promise<boolean>;
    onRetroAchievementsConnected: (
      cb: () => void
    ) => () => Electron.IpcRenderer;
    startEpicSync: (connectionId: string) => Promise<EpicSyncState>;
    getEpicSyncState: () => Promise<EpicSyncState>;
    cancelEpicSync: (connectionId: string) => Promise<EpicOperationResult>;
    syncEpicGameOnGamePage: (objectId: string) => Promise<boolean>;
    onEpicSyncProgress: (cb: (state: EpicSyncState) => void) => () => void;
    onEpicSyncFinished: (cb: (result: EpicSyncFinished) => void) => () => void;
    getEpicConnection: () => Promise<EpicConnectionState>;
    getGameLinuxCompatibility?: (
      shop: GameShop,
      objectId: string
    ) => Promise<EpicLinuxCompatibility | null>;
    getEpicGameInstallOptions: (
      epicObjectId: string,
      requestId?: string
    ) => Promise<EpicGameInstallOptions>;
    cancelEpicGameInstallOptions?: (requestId: string) => Promise<void>;
    invalidateEpicGameInstallOptions?: (epicObjectId: string) => Promise<void>;
    startEpicGameDownload: (
      payload: StartEpicGameDownloadPayload
    ) => Promise<EpicManagedOperationResult>;
    startEpicGameUpdate?: (
      payload: StartEpicGameUpdatePayload
    ) => Promise<EpicManagedOperationResult>;
    getEpicCloudSaveState: (
      epicObjectId: string
    ) => Promise<EpicCloudSaveState>;
    setEpicCloudSaveSettings: (
      epicObjectId: string,
      settings: EpicCloudSaveSettings
    ) => Promise<EpicManagedOperationResult>;
    syncEpicCloudSaves: (epicObjectId: string) => Promise<EpicCloudSaveState>;
    resolveEpicCloudSaveConflict: (
      payload: ResolveEpicCloudSaveConflictPayload
    ) => Promise<EpicCloudSaveState>;
    onEpicCloudSaveStateChanged: (
      callback: (state: EpicCloudSaveState) => void
    ) => () => void;
    startEpicAuth: () => Promise<EpicStartAuthResult>;
    cancelEpicAuth: (operationId: string) => Promise<EpicOperationResult>;
    disconnectEpic: (connectionId: string) => Promise<EpicOperationResult>;
    onEpicConnectionChanged: (
      cb: (state: EpicConnectionState) => void
    ) => () => void;
    startSteamOAuth: (lng: string) => Promise<void>;
    disconnectSteam: (deleteImportedData: boolean) => Promise<void>;
    startSteamSync: () => Promise<SteamSyncState>;
    cancelSteamSync: () => Promise<void>;
    getSteamSyncState: () => Promise<SteamSyncState>;
    syncSteamGameOnGamePage: (steamAppId: string) => Promise<boolean>;
    reconcileSteamSyncRun: (
      latestSyncRunStatus: SteamSyncRunStatus | null
    ) => Promise<void>;
    onSteamSyncProgress: (
      cb: (state: SteamSyncState) => void
    ) => () => Electron.IpcRenderer;
    onSteamSyncFinished: (
      cb: (payload: SteamSyncFinishedPayload) => void
    ) => () => Electron.IpcRenderer;

    /* Profile */
    getMe: () => Promise<UserDetails | null>;
    updateProfile: (
      updateProfile: UpdateProfileRequest
    ) => Promise<UserProfile>;
    updateProfile: (updateProfile: UpdateProfileProps) => Promise<UserProfile>;
    getProfileImageMetadata: (
      path: string
    ) => Promise<{ mimeType: string | null; isAnimated: boolean }>;
    processProfileImage: (
      path: string
    ) => Promise<{ imagePath: string; mimeType: string }>;
    cropProfileImage: (
      path: string,
      params: {
        left: number;
        top: number;
        width: number;
        height: number;
        outputWidth: number;
        outputHeight: number;
        rotation?: number;
      }
    ) => Promise<{ imagePath: string }>;
    onSyncFriendRequests: (
      cb: (friendRequests: FriendRequestSync) => void
    ) => () => Electron.IpcRenderer;
    onSyncNotificationCount: (
      cb: (notification: NotificationSync) => void
    ) => () => Electron.IpcRenderer;
    onLeaderboardNotification: (
      cb: (notification: Notification) => void
    ) => () => Electron.IpcRenderer;
    onCloudGiftResolved: (
      cb: (giftId: string) => void
    ) => () => Electron.IpcRenderer;
    notifyCloudGiftResolved: (giftId: string) => Promise<void>;
    syncFriendRequests: (friendRequestCount: number) => Promise<void>;

    /* Notifications */
    publishNewRepacksNotification: (newRepacksCount: number) => Promise<void>;
    getLocalNotifications: () => Promise<LocalNotification[]>;
    getLocalNotificationsCount: () => Promise<number>;
    markLocalNotificationRead: (id: string) => Promise<void>;
    markLocalNotificationUnread: (id: string) => Promise<void>;
    markAllLocalNotificationsRead: () => Promise<void>;
    deleteLocalNotification: (id: string) => Promise<void>;
    clearAllLocalNotifications: () => Promise<void>;
    onLocalNotificationCreated: (
      cb: (notification: LocalNotification) => void
    ) => () => Electron.IpcRenderer;
    onAchievementUnlocked: (
      cb: (suppressSound?: boolean) => void
    ) => () => Electron.IpcRenderer;
    onInAppAchievementUnlocked?: (
      cb: (
        position: AchievementCustomNotificationPosition,
        achievements: AchievementNotificationInfo[]
      ) => void
    ) => () => Electron.IpcRenderer;
    onPrepareAchievementNotification: (
      cb: (request: AchievementNotificationRequest) => void
    ) => () => Electron.IpcRenderer;
    onStartAchievementNotification: (
      cb: (requestId: string, visible: boolean) => void
    ) => () => Electron.IpcRenderer;
    achievementNotificationHostReady: () => Promise<void>;
    achievementNotificationContentReady: (requestId: string) => Promise<void>;
    achievementNotificationStarted: (requestId: string) => Promise<void>;
    achievementNotificationSoundPlayed: (
      requestId: string,
      batchId: string
    ) => Promise<void>;
    achievementNotificationFinished: (requestId: string) => Promise<void>;
    achievementNotificationFailed: (
      requestId?: string,
      reason?: string
    ) => Promise<void>;
    updateAchievementCustomNotificationWindow: () => Promise<void>;
    showAchievementTestNotification: () => Promise<void>;

    /* Themes */
    addCustomTheme: (theme: Theme) => Promise<void>;
    getAllCustomThemes: () => Promise<Theme[]>;
    deleteAllCustomThemes: () => Promise<void>;
    deleteCustomTheme: (themeId: string) => Promise<void>;
    updateCustomTheme: (themeId: string, code: string) => Promise<void>;
    getCustomThemeById: (themeId: string) => Promise<Theme | null>;
    getActiveCustomTheme: () => Promise<Theme | null>;
    toggleCustomTheme: (themeId: string, isActive: boolean) => Promise<void>;
    copyThemeAchievementSound: (
      themeId: string,
      sourcePath: string
    ) => Promise<void>;
    removeThemeAchievementSound: (themeId: string) => Promise<void>;
    getThemeSoundPath: (themeId: string) => Promise<string | null>;
    getThemeSoundDataUrl: (themeId: string) => Promise<string | null>;
    importThemeSoundFromStore: (
      themeId: string,
      themeName: string,
      storeUrl: string
    ) => Promise<void>;

    /* Editor */
    openEditorWindow: (themeId: string) => Promise<void>;
    onCustomThemeUpdated: (cb: () => void) => () => Electron.IpcRenderer;
    closeEditorWindow: (themeId?: string) => Promise<void>;

    /* Game Launcher Window */
    showGameLauncherWindow: () => Promise<void>;
    closeGameLauncherWindow: () => Promise<void>;
    openMainWindow: () => Promise<void>;
    isMainWindowOpen: () => Promise<boolean>;

    /* Main Window Controls */
    minimizeMainWindow: () => Promise<void>;
    toggleMaximizeMainWindow: () => Promise<void>;
    closeMainWindow: () => Promise<void>;
    isMainWindowMaximized: () => Promise<boolean>;
    onWindowMaximizeChange: (cb: (isMaximized: boolean) => void) => () => void;

    /* Big Picture Window */
    openBigPictureWindow: () => Promise<void>;
    executeSystemPowerAction: (action: SystemPowerAction) => Promise<void>;

    /* Friends Window */
    openFriendsWindow: () => Promise<void>;
    minimizeFriendsWindow: () => Promise<void>;
    closeFriendsWindow: () => Promise<void>;
    friendsWindowReady: () => Promise<void>;
    prefetchFriends: () => Promise<void>;
    getFriendsSnapshot: () => Promise<FriendsSnapshot | null>;
    openFriendProfileInMainWindow: (userId: string) => Promise<void>;
    openAddFriendModalInMainWindow: () => Promise<void>;
    showToastInMainWindow: (toast: MainWindowToast) => Promise<boolean>;
    onShowToast: (
      cb: (toast: MainWindowToast) => void
    ) => () => Electron.IpcRenderer;

    /* Chat Window */
    openChatWindow: (friend: UserFriend) => Promise<void>;
    minimizeChatWindow: () => Promise<void>;
    closeChatWindow: () => Promise<void>;
    openGameInMainWindow: (gamePath: string) => Promise<void>;
    openChatNotificationSettings: () => Promise<void>;
    consumePendingChatFriends: () => Promise<PendingChatFriend[]>;
    onChatFriendsPending: (cb: () => void) => () => Electron.IpcRenderer;
    setChatWindowState: (state: ChatWindowState) => Promise<void>;
    getChatUnreadState: () => Promise<ChatUnreadState>;
    /** Resolves to false when the read could not be saved. */
    markChatRead: (friendId: string, seq: number) => Promise<boolean>;
    refreshOfficialChat: () => Promise<void>;
    onChatMessage: (
      cb: (sync: ChatMessageSync) => void
    ) => () => Electron.IpcRenderer;
    onChatTyping: (
      cb: (sync: ChatTypingSync) => void
    ) => () => Electron.IpcRenderer;
    onChatReaction: (
      cb: (sync: ChatReactionSync) => void
    ) => () => Electron.IpcRenderer;
    onChatMessageVisibility: (
      cb: (sync: ChatMessageVisibilitySync) => void
    ) => () => Electron.IpcRenderer;
    onChatMessageRejected: (
      cb: (sync: ChatMessageRejectedSync) => void
    ) => () => Electron.IpcRenderer;
    /** Reserves an upload and sends the bytes; resolves to the attachment id. */
    uploadChatAttachment: (
      request: ChatAttachmentUploadRequest
    ) => Promise<{ id: string }>;
    onChatAttachmentUploadProgress: (
      cb: (progress: ChatAttachmentUploadProgress) => void
    ) => () => Electron.IpcRenderer;
    onChatMessageSound: (cb: () => void) => () => Electron.IpcRenderer;
    onChatUnreadUpdated: (
      cb: (state: ChatUnreadState) => void
    ) => () => Electron.IpcRenderer;
    onChatResync: (cb: () => void) => () => Electron.IpcRenderer;

    onOpenAddFriendModal: (cb: () => void) => () => Electron.IpcRenderer;
    onFriendsUpdated: (cb: () => void) => () => Electron.IpcRenderer;
    onFriendPresence: (
      cb: (presence: FriendPresenceSync) => void
    ) => () => Electron.IpcRenderer;
    onProfileUpdated: (cb: () => void) => () => Electron.IpcRenderer;
    onNavigate: (cb: (path: string) => void) => () => Electron.IpcRenderer;

    /* Download Options */
    onNewDownloadOptions: (
      cb: (gamesWithNewOptions: { gameId: string; count: number }[]) => void
    ) => () => Electron.IpcRenderer;

    /* LevelDB Generic CRUD */
    leveldb: {
      get: (
        key: string,
        sublevelName?: string | null,
        valueEncoding?: "json" | "utf8"
      ) => Promise<unknown>;
      put: (
        key: string,
        value: unknown,
        sublevelName?: string | null,
        valueEncoding?: "json" | "utf8"
      ) => Promise<void>;
      del: (key: string, sublevelName?: string | null) => Promise<void>;
      clear: (sublevelName: string) => Promise<void>;
      values: (sublevelName: string) => Promise<unknown[]>;
      iterator: (sublevelName: string) => Promise<[string, unknown][]>;
    };

    /* Transfer Game */
    getAvailableDrives: () => Promise<DriveInfo[]>;
    transferGameFiles: (
      shop: GameShop,
      objectId: string,
      destParent: string
    ) => Promise<{
      ok: boolean;
      error?: string;
      needed?: number;
      available?: number;
      newExePath?: string;
    }>;

    // Cancel for game transfers
    cancelGameTransfer: (shop: GameShop, objectId: string) => Promise<void>;

    /* Event listeners for transfer progress */
    on: (channel: string, listener: (...args) => void) => void;
    off: (channel: string, listener: (...args) => void) => void;
  }

  interface Window {
    electron: Electron;
  }
}
