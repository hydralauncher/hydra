import type { ComponentType } from "react";
import type { WidgetSize } from "../layout/grid-model";
import {
  buildDefaultLayout,
  sanitizeLayout,
  type LayoutDocument,
  type WidgetSettings,
  type WidgetShape,
  type WidgetType,
} from "../layout/layout-document";
import {
  DEFAULT_FAV_SETTINGS,
  normalizeFavSettings,
} from "../widgets/fav-settings-model";
import { FavGamesWidget } from "../widgets/favgames-widget";
import { FavWidget } from "../widgets/fav-widget";
import { FriendsWidget } from "../widgets/friends-widget";
import { LevelWidget, useLevelHidden } from "../widgets/level-widget";
import { NowWidget } from "../widgets/now-widget";
import { PlaytimeWidget } from "../widgets/playtime-widget";
import { MAX_SHOTS, ShotsWidget } from "../widgets/shots-widget";
import type { WidgetProps } from "../widgets/widget-props";
import { FavSettings } from "../settings/fav-settings";
import { LevelSettings } from "../settings/level-settings";
import { ShotsSettings } from "../settings/shots-settings";
import type { WidgetSettingsProps } from "../settings/settings-props";

export type WidgetCategory = "profile" | "stats" | "games";

export interface WidgetSpec extends WidgetShape {
  id: WidgetType;
  category: WidgetCategory;
  sizes: readonly WidgetSize[];
  singleton: boolean;
  flush: boolean;
  usesHighlight: boolean;
  cloudOnly: boolean;
  defaultSettings: WidgetSettings;
  Component: ComponentType<WidgetProps>;
  Settings: ComponentType<WidgetSettingsProps> | null;
  infoKey?: string;
  useIsHidden?: () => boolean;
}

const SCREENSHOT_ID_LENGTH = 8;

const normalizeNone = (): WidgetSettings => ({});

const normalizeLevelSettings = (settings: WidgetSettings): WidgetSettings => ({
  style: settings.style === "gradient" ? "gradient" : "plain",
});

const normalizeShotsSettings = (settings: WidgetSettings): WidgetSettings => {
  if (!Array.isArray(settings.screenshotIds)) return {};
  const ids = settings.screenshotIds.filter(
    (id): id is string =>
      typeof id === "string" && id.length === SCREENSHOT_ID_LENGTH
  );
  return { screenshotIds: [...new Set(ids)].slice(0, MAX_SHOTS) };
};

export const WIDGET_REGISTRY: readonly WidgetSpec[] = [
  {
    id: "favgames",
    category: "profile",
    sizes: [
      [4, 1],
      [2, 1],
      [4, 2],
      [2, 2],
    ],
    singleton: true,
    flush: false,
    usesHighlight: false,
    cloudOnly: false,
    defaultSettings: {},
    normalizeSettings: normalizeNone,
    Component: FavGamesWidget,
    Settings: null,
  },
  {
    id: "fav",
    category: "profile",
    sizes: [
      [2, 2],
      [1, 2],
      [3, 2],
    ],
    singleton: false,
    flush: true,
    usesHighlight: true,
    cloudOnly: false,
    defaultSettings: { ...DEFAULT_FAV_SETTINGS },
    normalizeSettings: normalizeFavSettings,
    Component: FavWidget,
    Settings: FavSettings,
  },
  {
    id: "now",
    category: "profile",
    sizes: [
      [2, 1],
      [4, 1],
    ],
    singleton: true,
    flush: true,
    usesHighlight: true,
    cloudOnly: false,
    defaultSettings: {},
    normalizeSettings: normalizeNone,
    Component: NowWidget,
    Settings: null,
  },
  {
    id: "playtime",
    category: "stats",
    sizes: [[1, 1]],
    singleton: true,
    flush: false,
    usesHighlight: true,
    cloudOnly: false,
    defaultSettings: {},
    normalizeSettings: normalizeNone,
    Component: PlaytimeWidget,
    Settings: null,
    infoKey: "widget_playtime_info",
  },
  {
    id: "level",
    category: "stats",
    sizes: [[1, 1]],
    singleton: true,
    flush: false,
    usesHighlight: true,
    cloudOnly: false,
    defaultSettings: { style: "plain" },
    normalizeSettings: normalizeLevelSettings,
    Component: LevelWidget,
    Settings: LevelSettings,
    useIsHidden: useLevelHidden,
  },
  {
    id: "friends",
    category: "stats",
    sizes: [[1, 1]],
    singleton: true,
    flush: false,
    usesHighlight: false,
    cloudOnly: false,
    defaultSettings: {},
    normalizeSettings: normalizeNone,
    Component: FriendsWidget,
    Settings: null,
    infoKey: "widget_friends_info",
  },
  {
    id: "shots",
    category: "profile",
    sizes: [
      [1, 1],
      [2, 1],
      [2, 2],
      [4, 2],
      [4, 3],
    ],
    singleton: false,
    flush: true,
    usesHighlight: false,
    cloudOnly: false,
    defaultSettings: {},
    normalizeSettings: normalizeShotsSettings,
    Component: ShotsWidget,
    Settings: ShotsSettings,
  },
];

const BY_ID = new Map(WIDGET_REGISTRY.map((spec) => [spec.id, spec]));

export const widgetSpec = (type: WidgetType): WidgetSpec =>
  BY_ID.get(type) as WidgetSpec;

export const parseLayout = (input: unknown): LayoutDocument | null =>
  sanitizeLayout(input, widgetSpec);

export const defaultLayout = (): LayoutDocument =>
  buildDefaultLayout(widgetSpec);
