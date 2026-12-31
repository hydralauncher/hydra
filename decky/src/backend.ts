import { callable } from "@decky/api";
import type { UsageAction } from "./usage";

/** One answer of the backend (crates/hydra-decky in this repository). */
export type Answer<T> =
  | { ok: true; data: T }
  | { ok: false; error: string; message?: string };

export type CloudState =
  | "synced"
  | "partial"
  | "local-ahead"
  | "remote-ahead"
  | "conflict"
  | "untracked";

export interface Cloud {
  available: boolean;
  /** Why not, when `available` is false. */
  reason?: string;
  state?: CloudState;
  automatic?: boolean;
  remoteUpdatedAt?: string | null;
  localUpdatedAt?: string | null;
  /** What the last sync did: none, upload, restore, merge or conflict. */
  action?: string | null;
  checkedAt?: string;
}

export interface Game {
  /** The plugin's name for the game: the Steam app id, or `custom:<object id>`. */
  key: string;
  shop: "steam" | "custom";
  /** The Steam app id of a Steam game. */
  objectId: string;
  title: string | null;
  iconUrl: string | null;
  libraryHeroImageUrl: string | null;
  coverImageUrl: string | null;
  /** A custom game's IGDB game: `0` for none of IGDB's, `null` when nobody chose. */
  igdbId?: number | null;
  executablePath: string | null;
  playTimeInMilliseconds: number;
  lastTimePlayed: string | null;
  running: boolean;
  cloud: Cloud | null;
}

/** The signed-in account. */
export interface Account {
  id: string | null;
  displayName: string | null;
  username: string | null;
  profileImageUrl: string | null;
  /** The profile's banner, when the player has one. */
  backgroundImageUrl?: string | null;
  createdAt: string | null;
  hasCloud: boolean;
  /** When Hydra Cloud ends, ended or is next paid; `null` when it never was. */
  cloudEndsAt: string | null;
  /** The subscription pays itself again at its end. */
  cloudRenews: boolean;
  /** The profile's totals: only [`getAccount`] asks for them, `null` when they can't be had. */
  games?: number | null;
  playTimeInSeconds?: number | null;
}

export interface Status extends Account {
  /** The games (keys) the backend holds a session for. */
  running: string[];
  /** The running games whose session adds no Hydra playtime. */
  notCounting: string[];
}

export interface SessionStart {
  /** The game was not in the library and was added. */
  added: boolean;
  countsPlaytime: boolean;
  cloud: Cloud;
  game: Game;
}

export interface SessionEnd {
  cloud: Cloud;
  game: Game | null;
}

export interface SweepChange {
  game: Game;
  cloud: Cloud;
}

/** `ready`: downloaded. `installed`: on the disk, and Decky still runs the version before. */
export interface Update {
  update: "none" | "ready" | "installed";
}

/** A request runs, or a session has yet to be counted or ended. */
export const isBusy = callable<[], boolean>("busy");
export const fetchUpdate = callable<[], Answer<Update>>("update_fetch");
export const installUpdate = callable<[], Answer<Update>>("update_install");

/** Through `usage.ts` only. */
export const recordUsage = callable<[UsageAction], void>("record");

export const getStatus = callable<[], Answer<Status>>("status");
export const getAccount = callable<[], Answer<Account>>("account");
/** Hydra Cloud's checkout page, signed in as this account. */
export const getCheckout = callable<[], Answer<{ url: string }>>("checkout");
export const syncLibrary = callable<[], Answer<unknown>>("sync_library");
export const getRecents = callable<[], Answer<Game[]>>("recents");
export const getGame = callable<[string], Answer<Game>>("game");

// ---- non-Steam games (Steam shortcuts)

/** What the backend knows of a running shortcut. */
export interface ShortcutInfo {
  /** The library's game with this executable. */
  game: Game | null;
  /** The rest only when `game` is null: what the add dialog starts with. */
  title?: string;
  /** Where the title comes from. */
  source?: "steam" | "folder" | "file";
  /** The folder or file name the title comes from. */
  from?: string;
  /** A custom game of the library with the same title, added elsewhere. */
  sameTitle?: Game | null;
  prefix?: string | null;
  hasCloud?: boolean;
}

export interface IgdbTitle {
  id: number;
  title: string;
  releaseYear: number | null;
  publisher: string | null;
  coverImageUrl: string | null;
}

export interface CatalogueMatch {
  objectId: string;
  title: string;
}

export const getShortcut = callable<[string, string, string], Answer<ShortcutInfo>>("shortcut");
export const getIgdbTitles = callable<[string], Answer<IgdbTitle[]>>("igdb_titles");
export const getCatalogueMatch = callable<[string], Answer<CatalogueMatch | null>>(
  "catalogue_match"
);
export const addCustom = callable<
  [string, string, number, string, number | null],
  Answer<SessionStart>
>("add_custom");
export const addCatalogue = callable<[string, string, number, string, string], Answer<SessionStart>>(
  "add_catalogue"
);
/** A custom game's new title and IGDB game (`0`: none, `null`: as it was). */
export const renameGame = callable<[string, string, number | null], Answer<Game>>("rename");
export const bindShortcut = callable<[string, string, number, string], Answer<SessionStart>>("bind");

// ---- save folders

export interface SaveLocation {
  /** A file by its name, a folder by its path from its place. */
  name: string;
  path: string;
  kind: "dir" | "file";
  /** Game folder, Documents, AppData, … */
  where: string | null;
  /** The player chose it. */
  custom: boolean;
  /** What removes it, when the player chose it. */
  rawPath: string | null;
}

export interface SaveLocations {
  locations: SaveLocation[];
  /** Where the folder picker starts. */
  browseFrom: string | null;
  cloud: Cloud | null;
  /** The sync after adding a location failed with this code. */
  syncError?: string;
}

/** A file the game wrote in its last session. */
export interface SessionFile {
  name: string;
  path: string;
  where: string | null;
  modifiedAt: string;
  sizeBytes: number;
  /** What picking it backs up. */
  pick: { path: string; kind: "dir" | "file" };
}

/** A place the save location picker starts from. */
export interface BrowsePlace {
  label: string;
  group: "game" | "windows" | "device";
  path: string;
}

export interface BrowseEntry {
  name: string;
  path: string;
  kind: "dir" | "file";
  sizeBytes: number | null;
  modifiedAt: string | null;
  /** The game's last session wrote it. */
  changed: boolean;
  /** A program file: no save. */
  plain: boolean;
}

/** One folder, as the save location picker shows it. */
export interface Browse {
  places: BrowsePlace[];
  path: string;
  parent: string | null;
  /** The place's label, then the folders down to this one. */
  trail: string[];
  /** The path as the game sees it (`C:\\users\\…` inside a Proton prefix). */
  shown: string;
  entries: BrowseEntry[];
  /** The folder holds more than the list shows. */
  more: boolean;
}

/** `path`: `null` for where the game's saves most likely are. */
/** `listed`: how many entries of the folder to list, when the first page left some out. */
export const browse = callable<[string, string | null, number | null], Answer<Browse>>("browse");

export const getSaveLocations = callable<[string], Answer<SaveLocations>>("save_locations");
export const getSessionFiles = callable<[string], Answer<SessionFile[]>>("session_files");
export const addSaveLocation = callable<[string, string, string], Answer<SaveLocations>>(
  "save_add"
);
export const removeSaveLocation = callable<[string, string], Answer<SaveLocations>>("save_remove");
export const changeSaveLocation = callable<[string, string, string, string], Answer<SaveLocations>>(
  "save_change"
);

export const getCloudStatus = callable<[string], Answer<Cloud>>("cloud_status");
export const syncCloud = callable<[string], Answer<Cloud>>("cloud_sync");
export const resolveCloud = callable<[string, "local" | "cloud"], Answer<Cloud>>(
  "cloud_resolve"
);
export const setCloudAutomatic = callable<[string, boolean], Answer<Cloud>>(
  "cloud_automatic"
);
export const sweep = callable<[], Answer<SweepChange[]>>("sweep");
/** A line in the plugin's log, for problems nobody sees in the panel. */
export const logProblem = callable<[string], void>("log");

export const getSessionsStartedAt = callable<[], Record<string, number>>(
  "sessions_started_at"
);
/** `startedAt`: when the game started (milliseconds since the epoch) if before now, else 0. */
export const startSession = callable<[string, string, boolean, number], Answer<SessionStart | null>>(
  "session_start"
);
export const resumeSession = callable<[string], void>("session_resume");
export const endSession = callable<[string], Answer<SessionEnd>>("session_end");
