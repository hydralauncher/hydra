import type { WidgetSettings } from "../layout/layout-document";
import { readId } from "../layout/layout-rules";

export interface MusicSettings {
  trackId: string | null;
}

export const readMusicSettings = (settings: WidgetSettings): MusicSettings => {
  const trackId = readId("music", "trackId", settings.trackId);
  return { trackId: trackId && /^[1-9]\d*$/.test(trackId) ? trackId : null };
};

export function normalizeMusicSettings(
  settings: WidgetSettings
): WidgetSettings {
  const { trackId } = readMusicSettings(settings);
  return trackId ? { trackId } : {};
}
