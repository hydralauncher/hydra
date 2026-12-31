import type { Cloud, Game } from "./backend";
import type { GlyphName } from "./glyphs";
import type { SyncKind } from "./store";

/** The panel's words are English, so its dates and numbers are too, whatever Steam's language. */
export const LOCALE = "en-US";

/** `39h 36m`, `3m`. */
export function formatPlaytime(milliseconds: number): string {
  const minutes = Math.floor(Math.max(0, milliseconds) / 60_000);
  const hours = Math.floor(minutes / 60);
  if (hours === 0) return `${minutes}m`;
  return `${hours}h ${String(minutes % 60).padStart(2, "0")}m`;
}

function startOfDay(date: Date): number {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
}

/** From how many hours a total has no minutes. */
const WHOLE_HOURS_FROM = 100;

/** `2,102h`, and as [`formatPlaytime`] below a hundred hours. */
export function formatTotalPlaytime(milliseconds: number): string {
  // rounded, as the profile shows it
  const hours = Math.round(milliseconds / 3_600_000);
  return hours < WHOLE_HOURS_FROM ? formatPlaytime(milliseconds) : `${hours.toLocaleString(LOCALE)}h`;
}

/** `Jan 5, 2027`. */
export function formatDate(iso: string): string {
  return new Date(iso).toLocaleDateString(LOCALE, { day: "numeric", month: "short", year: "numeric" });
}

/** `June 2024`. */
export function formatMonth(iso: string): string {
  return new Date(iso).toLocaleDateString(LOCALE, { month: "long", year: "numeric" });
}

/** `Today`, `Yesterday`, `Monday`, else the date. */
export function formatDay(iso: string | null | undefined): string {
  if (!iso) return "";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  const days = Math.round((startOfDay(new Date()) - startOfDay(date)) / 86_400_000);
  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  if (days < 7) return date.toLocaleDateString(LOCALE, { weekday: "long" });
  return formatDate(iso);
}

/** `today at 17:40`, `yesterday at 23:05`, `Monday at 09:12`. */
export function formatMoment(iso: string | null | undefined): string {
  if (!iso) return "";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  const day = formatDay(iso);
  const time = date.toLocaleTimeString(LOCALE, { hour: "numeric", minute: "2-digit" });
  const lower = day === "Today" || day === "Yesterday" ? day.toLowerCase() : day;
  return `${lower} at ${time}`;
}

/** `Yesterday, 7:43 PM`, `Dec 27, 9:10 PM`, `Dec 27, 2025`: a save's time, short enough for a column. */
export function formatWhen(iso: string | null | undefined): string {
  if (!iso) return "";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  const days = Math.round((startOfDay(new Date()) - startOfDay(date)) / 86_400_000);
  const time = date.toLocaleTimeString(LOCALE, { hour: "numeric", minute: "2-digit" });
  if (days <= 0) return `Today, ${time}`;
  if (days === 1) return `Yesterday, ${time}`;
  // an older year takes the room of the time
  if (date.getFullYear() !== new Date().getFullYear()) return formatDate(iso);
  const day = date.toLocaleDateString(LOCALE, { day: "numeric", month: "short" });
  return `${day}, ${time}`;
}

const SIZE_UNITS = ["B", "KB", "MB", "GB"];
/** Below this a scaled size keeps one decimal: `1.5 KB`, but `96 KB`. */
const SIZE_DECIMAL_BELOW = 10;

/** `148 B`, `1.5 KB`, `96 KB`. */
export function formatSize(bytes: number): string {
  let value = Math.max(0, bytes);
  let unit = 0;
  while (value >= 1024 && unit < SIZE_UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = unit > 0 && value < SIZE_DECIMAL_BELOW ? 1 : 0;
  return `${value.toFixed(digits)} ${SIZE_UNITS[unit]}`;
}

const STEAM_ART = "https://shared.steamstatic.com/store_item_assets/steam/apps";

// A custom game has only the art the player gave it.

export function heroUrl(game: Game): string | null {
  if (game.libraryHeroImageUrl) return game.libraryHeroImageUrl;
  return game.shop === "custom" ? null : `${STEAM_ART}/${game.objectId}/library_hero.jpg`;
}

/**
 * A game's wide art (460 x 215, with its logo), best first: Steam's own name
 * for it when Steam knows the game (newer games keep it under a hash), the
 * plain name, then Hydra's art. A custom game has its cover alone.
 */
export function headerUrls(game: Game): string[] {
  if (game.shop === "custom") return [];
  const overview = (
    window as unknown as {
      appStore?: { GetAppOverviewByAppID(id: number): { header_filename?: string } | null };
    }
  ).appStore?.GetAppOverviewByAppID(Number(game.objectId));
  const base = `${STEAM_ART}/${game.objectId}`;
  const named = overview?.header_filename ? [`${base}/${overview.header_filename}`] : [];
  return [...named, `${base}/header.jpg`, ...(game.libraryHeroImageUrl ? [game.libraryHeroImageUrl] : [])];
}

/** A custom game's cover. */
export function coverUrl(game: Game): string | null {
  return game.coverImageUrl || game.iconUrl || null;
}

export function iconUrl(game: Game): string | null {
  if (game.iconUrl || game.coverImageUrl) return game.iconUrl || game.coverImageUrl;
  return game.shop === "custom" ? null : `${STEAM_ART}/${game.objectId}/library_600x900.jpg`;
}

/** The title of a game, whatever the backend knows of it. */
export function titleOf(game: Game): string {
  return game.title ?? (game.shop === "custom" ? "Custom game" : `App ${game.objectId}`);
}

// Steam makes a game's Proton files at its first start, and a save can't be restored before that.
const START_ONCE = "Start the game once on this device, then sync again.";

/** What the player can do about a failed request, by the backend's error code. */
export const FAILURES: Record<string, string> = {
  launcher_running: "Close Hydra on the desktop, then try again.",
  offline: "No connection. Try again later.",
  game_running: "Quit the game first.",
  cloud_save_game_running: "Quit the game first.",
  cloud_save_restore_prefix_unresolved: START_ONCE,
  cloud_save_restore_prefix_invalid: START_ONCE,
  cloud_save_restore_profile_unresolved: START_ONCE,
};

/** The words for a failed request: never the backend's code. */
export function failureText(code: string): string {
  return FAILURES[code] ?? "Something went wrong. Try again.";
}

export interface CloudLine {
  label: string;
  detail: string;
  /** The player has something to do. */
  attention: boolean;
}

// The labels are Hydra desktop's (the game page's cloud save button), so
// the button on Steam's game page, this panel and the launcher agree.
const UNAVAILABLE: Record<string, CloudLine> = {
  no_subscription: {
    label: "Cloud save",
    detail: "Cloud saves need a Hydra Cloud subscription",
    attention: false,
  },
  not_installed: {
    label: "Cloud save",
    detail: "Install the game on this device to sync its save",
    attention: false,
  },
  offline: { label: "Unavailable", detail: "Syncs when you reconnect", attention: false },
};

/** The one line that says where a game's save stands. */
export function cloudLine(cloud: Cloud | null | undefined): CloudLine | null {
  if (!cloud) return null;
  if (!cloud.available) {
    return (
      UNAVAILABLE[cloud.reason ?? ""] ?? {
        label: "Unavailable",
        detail: "This game's save can't be synced here",
        attention: false,
      }
    );
  }
  const remote = formatMoment(cloud.remoteUpdatedAt);
  switch (cloud.state) {
    case "synced":
      return {
        label: "Synchronized",
        detail: remote ? remote.charAt(0).toUpperCase() + remote.slice(1) : "",
        attention: false,
      };
    case "local-ahead":
      return { label: "Unsynchronized", detail: "This device's save isn't uploaded yet", attention: false };
    case "remote-ahead":
      return { label: "Unsynchronized", detail: "Newer save in the cloud", attention: true };
    case "conflict":
      return { label: "Conflict", detail: "Choose the save to keep", attention: true };
    case "partial":
      return { label: "Synchronization incomplete", detail: "Sync again to finish", attention: true };
    case "untracked":
      return { label: "Cloud save", detail: "Uploads when you quit the game", attention: false };
    default:
      return null;
  }
}

export interface ButtonStatus {
  glyph: GlyphName;
  /** Hydra desktop's word for the status. */
  label: string;
}

const SYNC_GLYPHS: Record<SyncKind, GlyphName> = {
  upload: "upload",
  restore: "restore",
  sync: "spinner",
};

/** The glyph and word of the button on Steam's game page. */
export function buttonStatus(
  cloud: Cloud | null | undefined,
  checking: boolean,
  syncing: SyncKind | undefined
): ButtonStatus {
  if (syncing) return { glyph: SYNC_GLYPHS[syncing], label: "Synchronizing" };
  if (checking || !cloud) return { glyph: "spinner", label: "Checking" };
  const label = cloudLine(cloud)?.label ?? "Cloud save";
  if (!cloud.available) {
    const cannot = cloud.reason === "no_subscription" || cloud.reason === "not_installed";
    return { glyph: cannot ? "slash" : "x", label };
  }
  switch (cloud.state) {
    case "synced":
      return { glyph: "synced", label };
    case "untracked":
      return { glyph: "cloud", label };
    default:
      return { glyph: "warning", label };
  }
}
