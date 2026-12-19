import type { WidgetSettings } from "../layout/layout-document";
import { readEnum, readId } from "../layout/layout-rules";

export type ReviewLook = "art" | "plain";

export interface RevSettings {
  reviewId: string | null;
  look: ReviewLook;
}

export const readRevSettings = (settings: WidgetSettings): RevSettings => ({
  reviewId: readId("rev", "reviewId", settings.reviewId),
  look: readEnum<ReviewLook>("rev", "look", settings.look),
});

export const normalizeRevSettings = (
  settings: WidgetSettings
): WidgetSettings => {
  const { reviewId, look } = readRevSettings(settings);
  return reviewId ? { reviewId, look } : { look };
};
