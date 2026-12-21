import { useSyncExternalStore } from "react";

export interface GameStatsSource {
  gameStats: Record<string, unknown> | null;
  widgets: Record<string, Record<string, unknown>>;
}

const sources = new Map<string, GameStatsSource>();
const listeners = new Set<() => void>();

export function rememberGameStats(userId: string, source: GameStatsSource) {
  const previous = sources.get(userId);
  if (
    previous &&
    previous.gameStats === source.gameStats &&
    previous.widgets === source.widgets
  ) {
    return;
  }
  sources.set(userId, {
    gameStats: source.gameStats,
    widgets: source.widgets,
  });
  listeners.forEach((listener) => listener());
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

export const useGameStatsSource = (userId: string | undefined) =>
  useSyncExternalStore(subscribe, () =>
    userId ? (sources.get(userId) ?? null) : null
  );
