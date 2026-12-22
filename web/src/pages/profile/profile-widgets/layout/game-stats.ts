import { useSyncExternalStore } from "react";

export interface GameStatsSource {
  gameStats: Record<string, unknown> | null;
  sectionSlots: Record<string, unknown>;
}

interface OverviewStats {
  gameStats: Record<string, unknown> | null;
  widgets: Record<string, Record<string, unknown>>;
}

const MAX_SOURCES = 24;

const sources = new Map<string, GameStatsSource>();
const listeners = new Set<() => void>();

const collectSectionSlots = (
  widgets: OverviewStats["widgets"]
): Record<string, unknown> => {
  const slots: Record<string, unknown> = {};
  for (const section of Object.values(widgets)) {
    const type = section.type;
    if (typeof type !== "string" || type in slots) continue;
    if (section.slots !== undefined) slots[type] = section.slots;
  }
  return slots;
};

const sameSlots = (
  left: Record<string, unknown>,
  right: Record<string, unknown>
) => {
  const keys = Object.keys(left);
  if (keys.length !== Object.keys(right).length) return false;
  return keys.every(
    (key) => JSON.stringify(left[key]) === JSON.stringify(right[key])
  );
};

export function rememberGameStats(userId: string, overview: OverviewStats) {
  const next: GameStatsSource = {
    gameStats: overview.gameStats,
    sectionSlots: collectSectionSlots(overview.widgets),
  };
  const previous = sources.get(userId);
  const unchanged =
    previous &&
    JSON.stringify(previous.gameStats) === JSON.stringify(next.gameStats) &&
    sameSlots(previous.sectionSlots, next.sectionSlots);
  sources.delete(userId);
  sources.set(userId, unchanged ? previous : next);
  while (sources.size > MAX_SOURCES) {
    const oldest = sources.keys().next().value;
    if (oldest === undefined) break;
    sources.delete(oldest);
  }
  if (!unchanged) listeners.forEach((listener) => listener());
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
