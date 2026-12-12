import type {
  LeaderboardEntry,
  LeaderboardRequestOptions,
  LeaderboardUser,
} from "../game-details/leaderboard/game-leaderboard";
import { buildLeaderboardBoardPath } from "../../../shared/leaderboard-notifications.js";
import {
  normalizeGlobalLeaderboardResponse,
  normalizeMetricDefinitions,
  type GlobalLeaderboardScope,
  type MetricDefinition,
  type MyGameRanking,
} from "./global-leaderboard";

// Rows the board request returns from the top: the podium, and every friend
// of a board short enough to list whole.
export const RIVAL_TAKE = 8;
// Players listed on each side of the viewer.
export const RIVAL_NEIGHBORS = 2;
export const RIVAL_PODIUM_SIZE = 3;
export const RIVAL_SHORT_BOARD_SIZE = RIVAL_TAKE;
export const RIVAL_TOP_SIZE = 100;
// The best share of a board that is shown as "Top N%" instead of a position.
const RIVAL_TOP_PERCENT_MAX = 25;
const PERCENT = 100;
// A gap is in reach when it takes at most this share of the time left in the
// week, or of what the viewer already has.
const REACH_TIME_SHARE = 0.25;
const REACH_COUNT_SHARE = 0.5;
const REACH_COUNT_MIN = 3;
const TIE_BREAK_SECONDS = 60;
const TIE_BREAK_COUNT = 1;
export const RIVAL_GAME_METRIC = "playtime";
const STREAK_METRIC = "streak";

export interface RivalGameRef {
  shop: string;
  objectId: string;
}

export const gameKey = (game: RivalGameRef) => `${game.shop}:${game.objectId}`;

export interface RivalTarget {
  rank: number;
  value: number;
  user: LeaderboardUser | null;
}

export interface RivalStanding {
  rank: number;
  value: number;
}

export interface RivalBoard {
  entries: LeaderboardEntry[];
  viewer: RivalStanding | null;
  neighbors: LeaderboardEntry[];
  cutoff: RivalTarget | null;
  total: number | null;
  periodStart: string | null;
  periodEnd: string | null;
}

export interface RivalBundle {
  metrics: MetricDefinition[];
  boards: Partial<Record<string, RivalBoard>>;
}

// "alone": no friend on the board. "unranked": the viewer is not on it.
// "solo": the viewer is on it, but the player ahead is unknown.
export type RaceKind =
  "alone" | "unranked" | "solo" | "lead" | "tie" | "behind" | "outside";

export interface Race {
  kind: RaceKind;
  // The viewer's position; tied players share the better one.
  rank: number;
  value: number;
  total: number;
  rival: RivalTarget | null;
  below: LeaderboardEntry | null;
  gap: number;
  need: number;
  isReachable: boolean;
  // Set when the position reads better as "Top N%".
  topPercent: number | null;
  // Lower is closer; Infinity when out of reach.
  score: number;
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  Boolean(value) && typeof value === "object" && !Array.isArray(value);

const normalizeEntries = (value: unknown): LeaderboardEntry[] => {
  if (!Array.isArray(value)) return [];
  try {
    return normalizeGlobalLeaderboardResponse({ entries: value }).entries;
  } catch {
    return [];
  }
};

const normalizeCutoff = (value: unknown): RivalTarget | null => {
  if (
    !isRecord(value) ||
    typeof value.rank !== "number" ||
    typeof value.value !== "number"
  ) {
    return null;
  }
  const [entry] = normalizeEntries([value]);

  return { rank: value.rank, value: value.value, user: entry?.user ?? null };
};

export const normalizeRivalBoard = (response: unknown): RivalBoard => {
  const board = normalizeGlobalLeaderboardResponse(response);
  const viewer =
    isRecord(response) && isRecord(response.viewer) ? response.viewer : null;

  return {
    entries: board.entries,
    viewer: board.viewer
      ? { rank: board.viewer.rank, value: board.viewer.value }
      : null,
    neighbors: normalizeEntries(viewer?.neighbors),
    cutoff: normalizeCutoff(viewer?.toTop),
    total: board.total,
    periodStart: board.periodStart,
    periodEnd: board.periodEnd,
  };
};

export const normalizeRivalBundle = (response: unknown): RivalBundle => {
  if (!isRecord(response) || !isRecord(response.boards)) {
    throw new TypeError("Invalid leaderboards response");
  }

  return {
    metrics: normalizeMetricDefinitions(response),
    boards: Object.fromEntries(
      Object.entries(response.boards).map(([metric, board]) => [
        metric,
        normalizeRivalBoard(board),
      ])
    ),
  };
};

const rivalParams = (scope: GlobalLeaderboardScope, take = RIVAL_TAKE) => ({
  scope,
  take,
  neighbors: RIVAL_NEIGHBORS,
});

export const buildRivalBundleRequest = (
  scope: GlobalLeaderboardScope
): { path: string; options: LeaderboardRequestOptions } => ({
  path: "/leaderboards",
  options: {
    params: { window: "week", ...rivalParams(scope) },
    needsAuth: true,
  },
});

export const buildRivalGameRequest = (
  game: RivalGameRef,
  scope: GlobalLeaderboardScope,
  take = RIVAL_TAKE
): { path: string; options: LeaderboardRequestOptions } => ({
  path: buildLeaderboardBoardPath(RIVAL_GAME_METRIC, game),
  options: {
    params: { range: "week", ...rivalParams(scope, take) },
    needsAuth: true,
  },
});

// The top of one board, for the list the viewer asked to see whole.
export const buildRivalFullRequest = (
  metric: string,
  game: RivalGameRef | null,
  scope: GlobalLeaderboardScope
): { path: string; options: LeaderboardRequestOptions } =>
  game
    ? buildRivalGameRequest(game, scope, RIVAL_TOP_SIZE)
    : {
        path: buildLeaderboardBoardPath(metric, null),
        options: {
          params: { window: "week", ...rivalParams(scope, RIVAL_TOP_SIZE) },
          needsAuth: true,
        },
      };

const getTopPercent = (
  rank: number,
  total: number,
  scope: GlobalLeaderboardScope
) => {
  if (scope !== "global" || rank <= RIVAL_TOP_SIZE || total <= 0) return null;
  const percent = (rank / total) * PERCENT;
  if (percent > RIVAL_TOP_PERCENT_MAX) return null;

  return percent < 1
    ? Math.max(0.1, Math.ceil(percent * 10) / 10)
    : Math.ceil(percent);
};

export interface RaceInput {
  scope: GlobalLeaderboardScope;
  metric: string;
  isTimed: boolean;
  viewer: RivalStanding | null;
  // Players near the viewer, in any order.
  players: LeaderboardEntry[];
  cutoff: RivalTarget | null;
  total: number | null;
  secondsLeft: number;
}

const getRival = (
  { scope, viewer, players, cutoff }: RaceInput,
  rank: number
): { kind: RaceKind; rival: RivalTarget | null } => {
  const value = viewer?.value ?? 0;
  const above = players.find((entry) => entry.rank === rank - 1) ?? null;
  const below = players.find((entry) => entry.rank === rank + 1) ?? null;

  if (scope === "global" && rank > RIVAL_TOP_SIZE && cutoff) {
    return { kind: "outside", rival: cutoff };
  }
  if (above) {
    return { kind: above.value > value ? "behind" : "tie", rival: above };
  }
  if (rank > 1) return { kind: "solo", rival: null };
  if (!below) return { kind: "solo", rival: null };

  return { kind: value > below.value ? "lead" : "tie", rival: below };
};

// Tied players share the best place of their tie: the lowest rank reached
// by stepping up through listed players with the same value.
export const getSharedRank = (
  rank: number,
  value: number,
  players: { rank: number; value: number }[]
) => {
  let shared = rank;
  while (
    players.some((entry) => entry.rank === shared - 1 && entry.value === value)
  ) {
    shared -= 1;
  }
  return shared;
};

export const getRace = (input: RaceInput): Race => {
  const { scope, metric, isTimed, viewer, players, secondsLeft } = input;
  const base = {
    rival: null,
    below: null,
    gap: 0,
    need: 0,
    isReachable: false,
    topPercent: null,
    score: Infinity,
  };
  if (!viewer) {
    return { ...base, kind: "unranked", rank: 0, value: 0, total: 0 };
  }

  const total = Math.max(input.total ?? 0, viewer.rank);
  if (scope === "friends" && total < 2) {
    return { ...base, kind: "alone", rank: 1, value: viewer.value, total };
  }

  const { kind, rival: found } = getRival(input, viewer.rank);
  const known = [...players, viewer];
  const rival =
    found && kind !== "outside"
      ? { ...found, rank: getSharedRank(found.rank, found.value, known) }
      : found;
  const gap = rival ? Math.abs(rival.value - viewer.value) : 0;
  const tieBreak = isTimed ? TIE_BREAK_SECONDS : TIE_BREAK_COUNT;
  const need = kind === "tie" ? tieBreak : gap;
  const isChase = kind === "behind" || kind === "tie" || kind === "outside";
  const limit = isTimed
    ? secondsLeft * REACH_TIME_SHARE
    : Math.max(REACH_COUNT_MIN, viewer.value * REACH_COUNT_SHARE);
  const isReachable = isChase && metric !== STREAK_METRIC && need <= limit;
  const rank = getSharedRank(viewer.rank, viewer.value, known);
  let score = Infinity;
  if (isReachable)
    score = kind === "tie" ? 0 : need / Math.max(viewer.value, 1);

  return {
    kind,
    rank,
    value: viewer.value,
    total,
    rival,
    below: players.find((entry) => entry.rank === viewer.rank + 1) ?? null,
    gap,
    need,
    isReachable,
    topPercent: getTopPercent(viewer.rank, total, scope),
    score,
  };
};

export const getBoardRace = (
  board: RivalBoard | null,
  options: Pick<RaceInput, "scope" | "metric" | "isTimed" | "secondsLeft">
): Race | null =>
  board &&
  getRace({
    ...options,
    viewer: board.viewer,
    players: [...board.entries, ...board.neighbors],
    cutoff: board.cutoff,
    total: board.total,
  });

export const getGameRace = (
  game: MyGameRanking,
  options: Pick<RaceInput, "scope" | "secondsLeft">
): Race =>
  getRace({
    ...options,
    metric: RIVAL_GAME_METRIC,
    isTimed: true,
    viewer: game.value === null ? null : { rank: game.rank, value: game.value },
    players: game.neighbors,
    cutoff: game.cutoff,
    total: game.total,
  });

export interface RivalRow {
  entry: LeaderboardEntry;
  isViewer: boolean;
  gapBefore: boolean;
}

// One list: the podium, then the viewer with the players around them. A
// board of friends short enough is listed whole, and so is every player of
// `board` when `isWhole`. A viewer without a place sees the top of the board.
// Tied players show the same place.
export const getRivalRows = (
  board: RivalBoard,
  race: Race,
  scope: GlobalLeaderboardScope,
  viewerUser: LeaderboardUser,
  isWhole = false
): RivalRow[] => {
  const withPlaces = (kept: LeaderboardEntry[], known: LeaderboardEntry[]) =>
    kept.map((entry, index) => ({
      entry: { ...entry, rank: getSharedRank(entry.rank, entry.value, known) },
      isViewer: entry.user.id === viewerUser.id,
      gapBefore: index > 0 && kept[index - 1].rank < entry.rank - 1,
    }));
  if (!board.viewer) {
    const top = [...board.entries].sort((a, b) => a.rank - b.rank);
    return withPlaces(top, top);
  }
  const viewerRank = board.viewer.rank;
  const cutoff =
    race.kind === "outside" && board.cutoff?.user
      ? [{ ...board.cutoff, user: board.cutoff.user }]
      : [];
  const seen = new Set<string>();
  const players = [
    { rank: viewerRank, value: board.viewer.value, user: viewerUser },
    ...board.entries,
    ...board.neighbors,
    ...cutoff,
  ]
    .filter((entry) => {
      if (seen.has(entry.user.id)) return false;
      seen.add(entry.user.id);
      return true;
    })
    .sort((a, b) => a.rank - b.rank);
  const isShort =
    isWhole || (scope === "friends" && race.total <= RIVAL_SHORT_BOARD_SIZE);
  const kept = players.filter(
    (entry) =>
      isShort ||
      entry.rank <= RIVAL_PODIUM_SIZE ||
      Math.abs(entry.rank - viewerRank) <= RIVAL_NEIGHBORS ||
      cutoff.some((target) => target.user.id === entry.user.id)
  );

  return withPlaces(kept, players);
};

export interface RivalPick<T> {
  id: T;
  race: Race | null;
}

// The board to open first: the one where the least effort moves the viewer up.
export const getClosestRace = <T>(picks: RivalPick<T>[]): RivalPick<T> | null =>
  picks.reduce<RivalPick<T> | null>((best, pick) => {
    const score = pick.race?.score ?? Infinity;
    return score < (best?.race?.score ?? Infinity) ? pick : best;
  }, null);

// Medals only mean something on a board with more players than medals.
export const hasMedals = (race: Race) => race.total > RIVAL_PODIUM_SIZE;
