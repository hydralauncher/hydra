import type { WidgetSettings } from "../layout/layout-document";

export type ReviewLook = "art" | "plain";

export interface RevSettings {
  reviewId: string | null;
  look: ReviewLook;
}

export const readRevSettings = (settings: WidgetSettings): RevSettings => ({
  reviewId:
    typeof settings.reviewId === "string" && settings.reviewId
      ? settings.reviewId
      : null,
  look: settings.look === "plain" ? "plain" : "art",
});

export const normalizeRevSettings = (
  settings: WidgetSettings,
): WidgetSettings => {
  const { reviewId, look } = readRevSettings(settings);
  return reviewId ? { reviewId, look } : { look };
};
