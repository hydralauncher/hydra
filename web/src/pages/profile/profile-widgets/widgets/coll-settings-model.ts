import type { WidgetSettings } from "../layout/layout-document";
import { readBool, readEnum, readId } from "../layout/layout-rules";

export type CollLook = "fan" | "grid";

export interface CollSettings {
  collectionId: string | null;
  look: CollLook;
  showName: boolean;
}

export const readCollSettings = (settings: WidgetSettings): CollSettings => ({
  collectionId: readId("coll", "collectionId", settings.collectionId),
  look: readEnum<CollLook>("coll", "look", settings.look),
  showName: readBool("coll", "showName", settings.showName),
});

export function normalizeCollSettings(
  settings: WidgetSettings
): WidgetSettings {
  const { collectionId, look, showName } = readCollSettings(settings);
  return {
    ...(collectionId ? { collectionId } : {}),
    look,
    showName,
  };
}
