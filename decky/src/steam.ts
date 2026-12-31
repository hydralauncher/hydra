// What the plugin reads from Steam about an app: whether it's a game or a
// non-Steam shortcut, and a shortcut's executable.

/** Steam's app types the plugin follows (tools, soundtracks and runtimes are not). */
export const APP_TYPE_GAME = 1;
export const APP_TYPE_SHORTCUT = 1073741824;

export interface SteamApp {
  appid: number;
  display_name: string;
  app_type: number;
  /** When the app last started, in seconds since the epoch. */
  rt_last_time_played?: number;
}

/** How old Steam's start time of a running app may be: an older one is a past launch's. */
const LAUNCH_TIME_LIMIT_MS = 24 * 60 * 60 * 1000;

/** When a running app started, in milliseconds since the epoch, or `null`. */
export function launchedAt(app: SteamApp, now = Date.now()): number | null {
  const at = (app.rt_last_time_played ?? 0) * 1000;
  return at > 0 && at <= now && now - at < LAUNCH_TIME_LIMIT_MS ? at : null;
}

/** A Steam game or a non-Steam shortcut, else `null`. */
export function steamApp(appId: number): SteamApp | null {
  const store = (window as unknown as { appStore?: { GetAppOverviewByAppID(id: number): SteamApp | null } })
    .appStore;
  const app = store?.GetAppOverviewByAppID(appId) ?? null;
  return app && (app.app_type === APP_TYPE_GAME || app.app_type === APP_TYPE_SHORTCUT) ? app : null;
}

export function isShortcut(app: SteamApp): boolean {
  return app.app_type === APP_TYPE_SHORTCUT;
}

/** How long Steam has to answer for a shortcut's details. */
const DETAILS_TIMEOUT_MS = 4000;

/** A shortcut's executable, as Steam keeps it (quoted). */
export function shortcutExecutable(appId: number): Promise<string | null> {
  // Steam keeps the details of apps it showed; others it loads on request.
  const details = (window as unknown as {
    appDetailsStore?: { GetAppDetails?(id: number): { strShortcutExe?: string } | null | undefined };
  }).appDetailsStore;
  const known = details?.GetAppDetails?.(appId)?.strShortcutExe?.trim();
  if (known) return Promise.resolve(known);
  return new Promise((resolve) => {
    let done = false;
    let registration: { unregister(): void } | null = null;
    const finish = (value: string | null) => {
      if (done) return;
      done = true;
      // the callback can run before the registration is returned
      window.setTimeout(() => registration?.unregister(), 0);
      resolve(value);
    };
    registration = SteamClient.Apps.RegisterForAppDetails(appId, (details) => {
      const executable = details?.strShortcutExe?.trim();
      if (executable) finish(executable);
    });
    window.setTimeout(() => finish(null), DETAILS_TIMEOUT_MS);
  });
}

/** Renames a shortcut in Steam's library. */
export function renameShortcut(appId: string, name: string) {
  try {
    SteamClient.Apps.SetShortcutName(Number(appId), name);
  } catch (error) {
    console.error("Hydra: rename shortcut", error);
  }
}
