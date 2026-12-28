import type { WidgetSettings } from "../layout/layout-document";
import {
  readBool,
  readEnum,
  readId,
  settingRule,
} from "../layout/layout-rules";

export type MusicLook = "record" | "wave";

export interface MusicSettings {
  trackId: string | null;
  look: MusicLook;
  autoplay: boolean;
}

export const readMusicSettings = (settings: WidgetSettings): MusicSettings => {
  const trackId = readId("music", "trackId", settings.trackId);
  return {
    trackId: trackId && /^[1-9]\d*$/.test(trackId) ? trackId : null,
    look: readEnum<MusicLook>("music", "look", settings.look) || "record",
    autoplay: readBool("music", "autoplay", settings.autoplay),
  };
};

// The API refuses settings it has no rule for, so an older API gets none.
export const hasMusicSetting = (key: "look" | "autoplay") =>
  settingRule("music", key) !== null;

export function normalizeMusicSettings(
  settings: WidgetSettings
): WidgetSettings {
  const { trackId, look, autoplay } = readMusicSettings(settings);
  return {
    ...(trackId && { trackId }),
    ...(hasMusicSetting("look") && { look }),
    ...(hasMusicSetting("autoplay") && { autoplay }),
  };
}
