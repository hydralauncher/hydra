export interface SteamShortcutLinuxStatus {
  exists: boolean;
  appId: number | null;
  /** The shortcut starts Hydra (so Hydra's prefix and Proton are used). */
  launchesThroughHydra: boolean;
  /** Steam Play tool forced on the shortcut in Steam's config.vdf, if any. */
  forcedCompatTool: string | null;
  steamRunning: boolean;
}
