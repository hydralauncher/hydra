import type {
  AchievementSouvenirSyncCleanupResult,
  AchievementSouvenirSyncDetails,
  AchievementSouvenirSyncRetryResult,
  AchievementSouvenirSyncStatus,
  GameShop,
  LocalScreenshot,
  LocalScreenshotDraft,
  LocalScreenshotUploadOptions,
  ScreenshotUploadProgress,
} from "@types";

/**
 * Views shared with the desktop app also show state that only exists on a
 * computer running Hydra: screenshots captured on disk, the upload queue for
 * achievement souvenirs, and play sessions. A browser has none of it, so
 * these read as empty and their events never fire.
 */

type Unsubscribe = () => void;
const never = (): Unsubscribe => () => {};

const idleSouvenirSync: AchievementSouvenirSyncStatus = {
  pendingCount: 0,
  failedCount: 0,
  errorCodes: [],
};

export const noLocalState = {
  /* Local screenshots */
  getLocalScreenshots: async (): Promise<LocalScreenshot[]> => [],
  getLocalScreenshotsForGame: async (
    _shop: GameShop,
    _objectId: string
  ): Promise<LocalScreenshot[]> => [],
  deleteLocalScreenshotsForGame: async (_shop: GameShop, _objectId: string) =>
    0,
  countLocalScreenshotFilesForGame: async (
    _shop: GameShop,
    _objectId: string
  ) => 0,
  getPublishedScreenshotIdsForGame: async (
    _shop: GameShop,
    _objectId: string
  ): Promise<string[]> => [],
  forgetPublishedScreenshots: async (_screenshotIds: string[]) => 0,
  deleteLocalScreenshot: async (_clientId: string) => undefined,
  uploadLocalScreenshot: async (
    _clientId: string,
    _options: LocalScreenshotUploadOptions
  ): Promise<LocalScreenshot | null> => null,
  updateLocalScreenshotDraft: async (
    _clientId: string,
    _draft: LocalScreenshotDraft
  ): Promise<LocalScreenshot | null> => null,
  onLocalScreenshotsChange: (
    _cb: (screenshots: LocalScreenshot[]) => void
  ): Unsubscribe => never(),
  onScreenshotUploadProgress: (
    _cb: (progress: ScreenshotUploadProgress) => void
  ): Unsubscribe => never(),

  /* Achievement souvenir upload queue */
  getAchievementSouvenirSyncStatus: async () => idleSouvenirSync,
  getAchievementSouvenirSyncDetails:
    async (): Promise<AchievementSouvenirSyncDetails> => ({
      status: idleSouvenirSync,
      items: [],
    }),
  retryAchievementSouvenirSync:
    async (): Promise<AchievementSouvenirSyncRetryResult> => ({
      status: idleSouvenirSync,
      attemptedCount: 0,
      syncedCount: 0,
      missingScreenshotCount: 0,
    }),
  cleanupAchievementSouvenirSync:
    async (): Promise<AchievementSouvenirSyncCleanupResult> => ({
      status: idleSouvenirSync,
      deletedCount: 0,
      failedFilePaths: [],
    }),
  onAchievementSouvenirSyncStatus: (
    _cb: (status: AchievementSouvenirSyncStatus) => void
  ): Unsubscribe => never(),
  onAchievementSouvenirSyncCompleted: (
    _cb: (syncedCount: number) => void
  ): Unsubscribe => never(),
  onAchievementSouvenirScreenshotsMissing: (
    _cb: (count: number) => void
  ): Unsubscribe => never(),

  /* Play sessions */
  onGameSessionSynced: (_cb: () => void): Unsubscribe => never(),
  onGamePlaytimeSynced: (_cb: () => void): Unsubscribe => never(),
};
