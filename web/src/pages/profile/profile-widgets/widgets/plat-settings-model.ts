import type { WidgetSettings } from "../layout/layout-document";
import { maxOf } from "../layout/layout-rules";
import { gameKey } from "./game-art";
import { readGameRef, type GameRef } from "./favgames-settings-model";

export const platShownMax = () => maxOf("plat", "order", "maxItems");

export interface PlatSettings {
  order: GameRef[] | null;
  hidden: GameRef[];
}

const readRefs = (value: unknown, key: string): GameRef[] | null => {
  if (!Array.isArray(value)) return null;
  const maxLength = maxOf("plat", key, "maxLength");
  const seen = new Set<string>();
  const refs: GameRef[] = [];
  for (const entry of value) {
    const ref = readGameRef(entry, maxLength);
    if (!ref || seen.has(gameKey(ref))) continue;
    seen.add(gameKey(ref));
    refs.push(ref);
  }
  return refs.slice(0, maxOf("plat", key, "maxItems"));
};

export function readPlatSettings(settings: WidgetSettings): PlatSettings {
  return {
    order: readRefs(settings.order, "order"),
    hidden: readRefs(settings.hidden, "hidden") ?? [],
  };
}

export function normalizePlatSettings(
  settings: WidgetSettings
): WidgetSettings {
  const { order, hidden } = readPlatSettings(settings);
  return {
    ...(order ? { order } : {}),
    ...(hidden.length > 0 ? { hidden } : {}),
  };
}

export function splitPlatGames<Item extends GameRef>(
  completed: readonly Item[],
  { order, hidden }: PlatSettings
) {
  const byKey = new Map(completed.map((item) => [gameKey(item), item]));
  const ordered = (order ?? []).flatMap((ref) => {
    const item = byKey.get(gameKey(ref));
    return item ? [item] : [];
  });
  const listed = new Set([...(order ?? []), ...hidden].map(gameKey));
  const shown = [
    ...ordered,
    ...completed.filter((item) => !listed.has(gameKey(item))),
  ].slice(0, platShownMax());
  const visible = new Set(shown);
  return { shown, hidden: completed.filter((item) => !visible.has(item)) };
}
