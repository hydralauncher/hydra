import type { LayoutWidget } from "../layout/layout-document";
import { readAchSettings } from "../widgets/ach-settings-model";
import { readLevelStyle } from "../widgets/level-settings-model";
import { readNoteSettings } from "../widgets/note-settings-model";
import { readRevSettings } from "../widgets/rev-settings-model";

export type HoverKind = "picture" | "light" | "band";

export function hoverKind({
  type,
  settings,
  size,
}: LayoutWidget): HoverKind | null {
  switch (type) {
    case "now":
    case "favgames":
    case "shots":
      return "picture";
    case "rev":
      return readRevSettings(settings).look === "art" ? "picture" : "light";
    case "ach":
      return readAchSettings(settings).look === "shot" ? "picture" : "light";
    case "level":
      return readLevelStyle(settings) === "plain" ? "light" : "band";
    case "note":
      return readNoteSettings(settings).style === "plain" ? "light" : null;
    case "plat":
      return size.w === 1 && size.h === 1 ? null : "light";
    case "playtime":
    case "activity":
    case "friends":
    case "badges":
    case "streak":
    case "genres":
      return "light";
    default:
      return null;
  }
}
