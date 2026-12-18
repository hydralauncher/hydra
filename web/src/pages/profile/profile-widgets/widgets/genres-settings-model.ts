import type { WidgetSettings } from "../layout/layout-document";

export const GENRES_LOOKS = ["strip", "radial", "bars"] as const;
export type GenresLook = (typeof GENRES_LOOKS)[number];

export const readGenresLook = (settings: WidgetSettings): GenresLook =>
  GENRES_LOOKS.find((look) => look === settings.look) ?? "strip";

export const GENRES_SHOWS = ["playtime", "games"] as const;
export type GenresShow = (typeof GENRES_SHOWS)[number];

export const readGenresShow = (settings: WidgetSettings): GenresShow =>
  GENRES_SHOWS.find((show) => show === settings.show) ?? "games";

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
const PADDING = 32;
const ROW = 168;
const GAP = 16;

export function fitGenreRows(
  look: GenresLook,
  size: { w: number; h: number },
  count: number
) {
  const height = size.h * ROW + (size.h - 1) * GAP;
  if (look === "radial") {
    if (size.w >= 2) {
      return Math.min(count, Math.max(1, Math.floor((height - 60) / 30)));
    }
    return size.h >= 2 ? Math.min(count, 4) : 0;
  }
  const columns = size.w >= 2 ? 2 : 1;
  const fit = Math.max(
    1,
    Math.floor((height - PADDING - HEAD_HEIGHT[look]) / ROW_HEIGHT[look])
  );
  return Math.min(count, fit * columns);
}
