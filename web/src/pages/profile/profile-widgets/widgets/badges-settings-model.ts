import type { WidgetSettings } from "../layout/layout-document";
import { maxOf } from "../layout/layout-rules";

export const badgesShownMax = () => maxOf("badges", "order", "maxItems");
const badgesHiddenMax = () => maxOf("badges", "hidden", "maxItems");
const badgeNameMax = (key: string) => maxOf("badges", key, "maxLength");

export interface BadgesSettings {
  order: string[] | null;
  hidden: string[];
}

const readNames = (value: unknown, key: string, max: number) =>
  Array.isArray(value)
    ? [
        ...new Set(
          value.filter(
            (name): name is string =>
              typeof name === "string" &&
              name.length > 0 &&
              name.length <= badgeNameMax(key)
          )
        ),
      ].slice(0, max)
    : null;

export function readBadgesSettings(settings: WidgetSettings): BadgesSettings {
  return {
    order: readNames(settings.order, "order", badgesShownMax()),
    hidden: readNames(settings.hidden, "hidden", badgesHiddenMax()) ?? [],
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
  ].slice(0, badgesShownMax());
  const visible = new Set(shown);
  return { shown, hidden: earned.filter((item) => !visible.has(item)) };
}
