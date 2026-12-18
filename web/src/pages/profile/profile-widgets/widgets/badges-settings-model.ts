import type { WidgetSettings } from "../layout/layout-document";

export const BADGES_SHOWN_MAX = 12;
const BADGES_HIDDEN_MAX = 100;

export interface BadgesSettings {
  order: string[] | null;
  hidden: string[];
}

const readNames = (value: unknown, max: number) =>
  Array.isArray(value)
    ? [
        ...new Set(
          value.filter(
            (name): name is string =>
              typeof name === "string" && name.length > 0
          )
        ),
      ].slice(0, max)
    : null;

export function readBadgesSettings(settings: WidgetSettings): BadgesSettings {
  return {
    order: readNames(settings.order, BADGES_SHOWN_MAX),
    hidden: readNames(settings.hidden, BADGES_HIDDEN_MAX) ?? [],
  };
}

export function normalizeBadgesSettings(
  settings: WidgetSettings
): WidgetSettings {
  const { order, hidden } = readBadgesSettings(settings);
  return {
    ...(order ? { order } : {}),
    ...(hidden.length > 0 ? { hidden } : {}),
  };
}

export function splitBadges<Item extends { name: string }>(
  earned: readonly Item[],
  { order, hidden }: BadgesSettings
) {
  const byName = new Map(earned.map((item) => [item.name, item]));
  const ordered = (order ?? []).flatMap((name) => {
    const item = byName.get(name);
    return item ? [item] : [];
  });
  const listed = new Set([...(order ?? []), ...hidden]);
  const shown = [
    ...ordered,
    ...earned.filter((item) => !listed.has(item.name)),
  ].slice(0, BADGES_SHOWN_MAX);
  const visible = new Set(shown);
  return { shown, hidden: earned.filter((item) => !visible.has(item)) };
}
