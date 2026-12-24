import type { WidgetSettings } from "../layout/layout-document";
import { readEnum } from "../layout/layout-rules";

export type GenresLook = "strip" | "radial" | "bars";

export const readGenresLook = (settings: WidgetSettings): GenresLook =>
  readEnum<GenresLook>("genres", "look", settings.look);

export type GenresShow = "playtime" | "games";

export const readGenresShow = (settings: WidgetSettings): GenresShow =>
  readEnum<GenresShow>("genres", "show", settings.show);

export const normalizeGenresSettings = (
  settings: WidgetSettings
): WidgetSettings => ({
  look: readGenresLook(settings),
  show: readGenresShow(settings),
});

const TONES = [
  "var(--pw-highlight)",
  "color-mix(in srgb, var(--pw-highlight) 45%, #ffffff)",
  "color-mix(in srgb, var(--pw-highlight) 50%, #0d0d0d)",
  "color-mix(in srgb, var(--pw-highlight) 18%, #ffffff)",
  "color-mix(in srgb, var(--pw-highlight) 26%, #0d0d0d)",
  "color-mix(in srgb, var(--pw-highlight) 72%, #ffffff)",
];

export const genreTone = (index: number) => TONES[index % TONES.length];

const STRIP_TOPS: Record<string, number> = { "1x1": 98, "2x1": 96 };
const STRIP_TOP = 118;
const BARS_TOP = 30;
const ROW = {
  strip: { height: 28, gap: 2 },
  bars: { height: 36, gap: 8 },
};
const MORE_HEIGHT = 18;

export function fitGenreRows(
  look: GenresLook,
  size: { w: number; h: number },
  height: number,
  count: number
): { rows: number; hasMore: boolean } {
  if (look === "radial") {
    if (size.w >= 2) {
      const fit = Math.max(1, Math.floor((height - 28) / 30));
      return { rows: Math.min(count, fit), hasMore: false };
    }
    return { rows: size.h >= 2 ? Math.min(count, 4) : 0, hasMore: false };
  }
  const columns = size.w >= 2 ? 2 : 1;
  const top =
    look === "bars"
      ? BARS_TOP
      : (STRIP_TOPS[`${size.w}x${size.h}`] ?? STRIP_TOP);
  const row = ROW[look];
  const room = height - top + row.gap;
  const lines = Math.max(0, Math.floor(room / (row.height + row.gap)));
  const rows = Math.min(count, lines * columns);
  const left = room - Math.ceil(rows / columns) * (row.height + row.gap);
  return {
    rows,
    hasMore: rows > 0 && rows < count && left >= MORE_HEIGHT,
  };
}
