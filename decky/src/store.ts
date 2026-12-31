import { create } from "zustand";
import type { Account, Cloud, Game, SaveLocations, SessionFile, ShortcutInfo, Status } from "./backend";

/** Games are named by their key: the Steam app id, or `custom:<object id>`. */
export type Route =
  // `from`: the page the player comes back from
  | { name: "home"; from?: "account" }
  | { name: "account" }
  | { name: "game"; key: string };

export interface RunningSession {
  startedAt: number;
  /** The game's playtime when the session started. */
  playTimeAtStart: number;
  /** The session adds to Hydra's playtime (a Steam game whose time Hydra imports from Steam doesn't). */
  counts: boolean;
}

/** The game's playtime now, with the running session's time when it counts. */
export function playTimeNow(session: RunningSession, now: number): number {
  return session.playTimeAtStart + (session.counts ? Math.max(0, now - session.startedAt) : 0);
}

/** A non-Steam game running from Steam that isn't in the library (yet). */
export interface PendingShortcut {
  /** Steam's app id of the shortcut. */
  shortcutId: string;
  /** Steam's name of the shortcut. */
  name: string;
  executable: string;
  startedAt: number;
  info: ShortcutInfo;
}

/** What a sync in progress does, for the glyph: upload, restore, or either. */
export type SyncKind = "upload" | "restore" | "sync";

interface Store {
  /** `null` while the first answer is on its way. */
  status: Status | null;
  /** The backend's error code when the plugin can't work (signed out, …). */
  blocked: string | null;
  recents: Game[];
  /**
   * Games looked up for Steam's game page, by key. `null`: not in the Hydra
   * library.
   */
  pageGames: Record<string, Game | null>;
  /** Steam shortcuts' games: shortcut app id to key, `null` for none. */
  shortcuts: Record<string, string | null>;
  /** Running shortcuts the player may add, by shortcut app id. */
  pending: Record<string, PendingShortcut>;
  /** Shortcut app ids whose game is being added now. */
  adding: Record<string, boolean>;
  /** Keys whose save is being checked with the cloud. */
  checking: Record<string, boolean>;
  /** Keys whose save is syncing now. */
  syncing: Record<string, SyncKind>;
  sessions: Record<string, RunningSession>;
  /** Each game's save folders, once asked. */
  saves: Record<string, SaveLocations>;
  /** The files each game wrote in its last session. */
  sessionFiles: Record<string, SessionFile[]>;
  route: Route;
  setStatus: (status: Status | null, blocked: string | null) => void;
  setAccount: (account: Account) => void;
  /** Another account signed in: forgets this one and its games. */
  clearAccount: () => void;
  setRecents: (recents: Game[]) => void;
  /** A game that was just played: updated, or put first in the recents. */
  putGame: (game: Game) => void;
  /** A game's new state, wherever it is shown. Adds it nowhere. */
  updateGame: (game: Game) => void;
  updateCloud: (key: string, cloud: Cloud) => void;
  setPageGame: (key: string, game: Game | null) => void;
  setShortcut: (shortcutId: string, key: string | null) => void;
  setPending: (shortcutId: string, pending: PendingShortcut | null) => void;
  setAdding: (shortcutId: string, adding: boolean) => void;
  setChecking: (key: string, checking: boolean) => void;
  setSyncing: (key: string, kind: SyncKind | null) => void;
  startSession: (key: string, session: RunningSession) => void;
  endSession: (key: string) => void;
  setSaves: (key: string, saves: SaveLocations) => void;
  setSessionFiles: (key: string, files: SessionFile[]) => void;
  setRoute: (route: Route) => void;
}

type State = Pick<Store, "recents" | "pageGames">;

export function findGame(state: State, key: string): Game | undefined {
  return state.recents.find((g) => g.key === key) ?? state.pageGames[key] ?? undefined;
}

/** A custom game with cloud saves and no save folder: the player must choose one. */
export function needsFolder(
  state: Pick<Store, "recents" | "pageGames" | "saves">,
  key: string
): boolean {
  const game = findGame(state, key);
  const saves = state.saves[key];
  return (
    game?.shop === "custom" &&
    !!game.cloud?.available &&
    !!saves &&
    saves.locations.length === 0
  );
}

function withGame(state: State, game: Game): State {
  const key = game.key;
  return {
    recents: state.recents.map((g) => (g.key === key ? game : g)),
    pageGames: key in state.pageGames ? { ...state.pageGames, [key]: game } : state.pageGames,
  };
}

function without<T>(record: Record<string, T>, key: string): Record<string, T> {
  const copy = { ...record };
  delete copy[key];
  return copy;
}

/** What the store knows of one account's games. */
const EMPTY_LIBRARY = {
  recents: [],
  pageGames: {},
  shortcuts: {},
  pending: {},
  adding: {},
  checking: {},
  syncing: {},
  sessions: {},
  saves: {},
  sessionFiles: {},
};

export const useStore = create<Store>((set) => ({
  status: null,
  blocked: null,
  ...EMPTY_LIBRARY,
  route: { name: "home" },
  setStatus: (status, blocked) => set({ status, blocked }),
  setAccount: (account) =>
    set((state) => (state.status ? { status: { ...state.status, ...account } } : {})),
  clearAccount: () => set({ status: null, blocked: null, ...EMPTY_LIBRARY }),
  setRecents: (recents) =>
    set((state) => {
      // A running game stays listed: one whose session counts no playtime
      // (Steam's own time) keeps its old last played date.
      const listed = new Set(recents.map((game) => game.key));
      const running = Object.keys(state.sessions)
        .filter((key) => !listed.has(key))
        .map((key) => findGame(state, key))
        .filter((game): game is Game => !!game);
      return { recents: [...running, ...recents] };
    }),
  putGame: (game) =>
    set((state) => {
      const next = withGame(state, game);
      const known = state.recents.some((g) => g.key === game.key);
      return known ? next : { ...next, recents: [game, ...next.recents] };
    }),
  updateGame: (game) => set((state) => withGame(state, game)),
  updateCloud: (key, cloud) =>
    set((state) => {
      const game = findGame(state, key);
      return game ? withGame(state, { ...game, cloud }) : {};
    }),
  setPageGame: (key, game) => set((state) => ({ pageGames: { ...state.pageGames, [key]: game } })),
  setShortcut: (shortcutId, key) =>
    set((state) => ({ shortcuts: { ...state.shortcuts, [shortcutId]: key } })),
  setPending: (shortcutId, pending) =>
    set((state) => ({
      pending: pending ? { ...state.pending, [shortcutId]: pending } : without(state.pending, shortcutId),
    })),
  setAdding: (shortcutId, adding) =>
    set((state) => ({
      adding: adding ? { ...state.adding, [shortcutId]: true } : without(state.adding, shortcutId),
    })),
  setChecking: (key, checking) =>
    set((state) => ({
      checking: checking ? { ...state.checking, [key]: true } : without(state.checking, key),
    })),
  setSyncing: (key, kind) =>
    set((state) => ({
      syncing: kind ? { ...state.syncing, [key]: kind } : without(state.syncing, key),
    })),
  startSession: (key, session) =>
    set((state) => ({ sessions: { ...state.sessions, [key]: session } })),
  endSession: (key) => set((state) => ({ sessions: without(state.sessions, key) })),
  setSaves: (key, saves) =>
    set((state) => {
      const game = findGame(state, key);
      const next = { saves: { ...state.saves, [key]: saves } };
      return game && saves.cloud ? { ...next, ...withGame(state, { ...game, cloud: saves.cloud }) } : next;
    }),
  setSessionFiles: (key, files) =>
    set((state) => ({ sessionFiles: { ...state.sessionFiles, [key]: files } })),
  setRoute: (route) => set({ route }),
}));
