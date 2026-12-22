import { createContext, useContext, useMemo } from "react";
import type { UserGame } from "@types";
import type { LayoutWidget, WidgetSettings } from "../layout/layout-document";
import {
  deepEqual,
  type OverviewResponse,
  type OverviewSection,
} from "../layout/overview-api";
import {
  previewGames,
  previewKey,
  previewSection,
  usePreviewVersion,
} from "./preview-store";
import {
  profileGeneration,
  useProfileGeneration,
} from "./use-profile-generation";

export interface OverviewSeedValue {
  overview: OverviewResponse;
  widgets: ReadonlyMap<string, LayoutWidget>;
  generation: number;
  ownerId: string | null;
}

export const OverviewSeedContext = createContext<OverviewSeedValue | null>(
  null
);

export const createOverviewSeed = (
  overview: OverviewResponse | null,
  widgets: readonly LayoutWidget[],
  ownerId: string | null = null
): OverviewSeedValue | null =>
  overview
    ? {
        overview,
        widgets: new Map(widgets.map((widget) => [widget.id, widget])),
        generation: profileGeneration(),
        ownerId,
      }
    : null;

export function savedSection(
  value: OverviewSeedValue | null,
  generation: number,
  widgetId: string,
  settings: WidgetSettings,
  type: string
): OverviewSection | null {
  if (!value || value.generation !== generation) return null;
  if (value.overview.errors.includes(widgetId)) return null;
  const section = value.overview.widgets[widgetId];
  const saved = value.widgets.get(widgetId);
  if (!section || !saved) return null;
  if (section.type !== type || saved.type !== type) return null;
  return deepEqual(saved.settings, settings) ? section : null;
}

export function useWidgetSeed(
  widgetId: string | undefined,
  settings: WidgetSettings | undefined,
  type: string
): OverviewSection | null {
  const value = useContext(OverviewSeedContext);
  const generation = useProfileGeneration();
  usePreviewVersion();
  if (!value || !widgetId || !settings) return null;
  const saved = savedSection(value, generation, widgetId, settings, type);
  if (saved || !value.ownerId) return saved;
  return previewSection(previewKey(value.ownerId, type, settings));
}

export function useSeedWidget(widgetId: string | undefined) {
  const value = useContext(OverviewSeedContext);
  return widgetId ? (value?.widgets.get(widgetId) ?? null) : null;
}

export function useSeedGames(): Readonly<Record<string, UserGame>> | null {
  const value = useContext(OverviewSeedContext);
  const version = usePreviewVersion();
  return useMemo(() => {
    if (!value) return null;
    if (!value.ownerId || version === 0) return value.overview.games;
    return { ...previewGames(), ...value.overview.games };
  }, [value, version]);
}

export const seedGameOf = (
  games: Readonly<Record<string, UserGame>> | null,
  key: unknown
): UserGame | null => (typeof key === "string" ? (games?.[key] ?? null) : null);
