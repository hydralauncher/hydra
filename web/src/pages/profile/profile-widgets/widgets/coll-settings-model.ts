import type { WidgetSettings } from "../layout/layout-document";

export const COLL_LOOKS = ["fan", "grid"] as const;
export type CollLook = (typeof COLL_LOOKS)[number];

export interface CollSettings {
  collectionId: string | null;
  look: CollLook;
  showName: boolean;
}

export const readCollSettings = (settings: WidgetSettings): CollSettings => ({
  collectionId:
    typeof settings.collectionId === "string" && settings.collectionId
      ? settings.collectionId
      : null,
  look: COLL_LOOKS.find((look) => look === settings.look) ?? "fan",
  showName: settings.showName !== false,
});

export function normalizeCollSettings(
  settings: WidgetSettings,
): WidgetSettings {
  const { collectionId, look, showName } = readCollSettings(settings);
  return {
    ...(collectionId ? { collectionId } : {}),
    look,
    showName,
  };
}
