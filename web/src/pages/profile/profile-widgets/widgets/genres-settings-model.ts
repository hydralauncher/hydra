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

const HEAD_HEIGHT = { strip: 100, radial: 28, bars: 28 };
const ROW_HEIGHT = { strip: 30, radial: 30, bars: 36 };

export function fitGenreRows(
  look: GenresLook,
  size: { w: number; h: number },
  height: number,
  count: number
) {
  if (look === "radial") {
    if (size.w >= 2) {
      return Math.min(count, Math.max(1, Math.floor((height - 28) / 30)));
    }
    return size.h >= 2 ? Math.min(count, 4) : 0;
  }
  const columns = size.w >= 2 ? 2 : 1;
  const fit = Math.max(
    1,
    Math.floor((height - HEAD_HEIGHT[look]) / ROW_HEIGHT[look])
  );
  return Math.min(count, fit * columns);
}
