import { useContext, useEffect, useMemo, useRef, useState } from "react";
import { userProfileContext } from "@renderer/context";
import type { WidgetSettings } from "../../layout/layout-document";
import { useGameStatsSource } from "../../layout/game-stats";
import {
  deepEqual,
  loadOverview,
  onOverviewPatched,
  peekOverview,
  reloadOverview,
  type OverviewResponse,
} from "../../layout/overview-api";
import { useSeedWidget, useWidgetSeed } from "../overview-seed";
import { useProfileGeneration } from "../use-profile-generation";
import { normalizeSlotSettings, readSlotSetting } from "./slot-settings";

const REFRESH_DELAY_MS = 300;

const refreshes = new Map<string, Promise<OverviewResponse>>();
const layoutVersions = new Map<string, number>();

onOverviewPatched((userId) => {
  layoutVersions.set(userId, (layoutVersions.get(userId) ?? 0) + 1);
});

function refreshOverview(userId: string, generation: number) {
  const key = `${userId}:${layoutVersions.get(userId) ?? 0}:${generation}`;
  const pending = refreshes.get(key);
  if (pending) return pending;
  const promise = reloadOverview(userId).finally(() => refreshes.delete(key));
  refreshes.set(key, promise);
  return promise;
}

export interface SlotSectionLike {
  slot: number | null;
}

const pickSection = <S extends SlotSectionLike>(
  raw: unknown,
  type: string,
  slot: number | null,
  readSection: (value: unknown) => S | null
): S | null => {
  if (!raw || typeof raw !== "object") return null;
  if ((raw as { type?: unknown }).type !== type) return null;
  const section = readSection(raw);
  if (!section) return null;
  if (slot !== null && section.slot !== null && section.slot !== slot) {
    return null;
  }
  return section;
};

function useOwnLayoutSaves(userId: string | undefined) {
  const [saves, setSaves] = useState(0);
  useEffect(() => {
    if (!userId) return;
    return onOverviewPatched((patched) => {
      if (patched === userId) setSaves((count) => count + 1);
    });
  }, [userId]);
  return saves;
}

export interface SlotSectionState<S> {
  section: S | null;
  pending: boolean;
  unsaved: boolean;
}

const sameSettings = (a: WidgetSettings, b: WidgetSettings) =>
  deepEqual(normalizeSlotSettings(a), normalizeSlotSettings(b));

function useMatchesSaved(
  userId: string | undefined,
  widgetId: string,
  settings: WidgetSettings,
  type: string
) {
  const seedWidget = useSeedWidget(widgetId);
  const cached = userId
    ? peekOverview(userId)?.layout.widgets.find(
        (widget) => widget.id === widgetId
      )
    : undefined;
  const saved = cached ?? seedWidget;
  return saved?.type === type && sameSettings(saved.settings, settings);
}

export function useSlotSection<S extends SlotSectionLike>(
  widgetId: string,
  settings: WidgetSettings,
  type: string,
  isEditing: boolean,
  readSection: (value: unknown) => S | null
): SlotSectionState<S> {
  const userId = useContext(userProfileContext).userProfile?.id;
  const slot = readSlotSetting(settings);
  const seeded = pickSection(
    useWidgetSeed(widgetId, settings, type),
    type,
    slot,
    readSection
  );
  const matchesSaved = useMatchesSaved(userId, widgetId, settings, type);
  const saves = useOwnLayoutSaves(userId);
  const generation = useProfileGeneration();
  const [mountGeneration] = useState(generation);
  const round = `${saves}:${generation}`;
  const [fetched, setFetched] = useState<{
    round: string;
    section: S | null;
  } | null>(null);
  const last = useRef<S | null>(null);
  const needsRefresh =
    seeded === null &&
    matchesSaved &&
    (saves > 0 || generation !== mountGeneration) &&
    Boolean(userId);

  useEffect(() => {
    if (!needsRefresh || !userId) return;
    let cancelled = false;
    const timer = window.setTimeout(() => {
      refreshOverview(userId, generation)
        .then((overview) => {
          if (cancelled) return;
          const section = overview.errors.includes(widgetId)
            ? null
            : pickSection(overview.widgets[widgetId], type, slot, readSection);
          setFetched({ round, section });
        })
        .catch(() => {
          if (!cancelled) setFetched({ round, section: null });
        });
    }, REFRESH_DELAY_MS);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [
    needsRefresh,
    userId,
    widgetId,
    type,
    slot,
    round,
    generation,
    readSection,
  ]);

  const fits = (section: S | null) =>
    section !== null &&
    (slot === null || section.slot === null || section.slot === slot);

  if (seeded) {
    last.current = seeded;
    return { section: seeded, pending: false, unsaved: false };
  }
  if (!matchesSaved) return { section: null, pending: false, unsaved: true };
  if (!needsRefresh) {
    return { section: null, pending: false, unsaved: isEditing };
  }
  if (fetched?.round !== round) {
    const kept = fits(last.current) ? last.current : null;
    return { section: kept, pending: true, unsaved: false };
  }
  const section = fits(fetched.section) ? fetched.section : null;
  last.current = section;
  return { section, pending: false, unsaved: false };
}

export interface GameSlotsInfo<T> {
  slots: T[];
  active: number | null;
}

export function useGameSlots<T>(
  game: string,
  isType: (type: string) => boolean,
  readSlots: (value: unknown) => T[] | null
): GameSlotsInfo<T> | null {
  const { userProfile, isMe } = useContext(userProfileContext);
  const ownerId = isMe ? userProfile?.id : undefined;
  const source = useGameStatsSource(ownerId);
  const missing = Boolean(ownerId) && !source;
  useEffect(() => {
    if (missing && ownerId) loadOverview(ownerId).catch(() => undefined);
  }, [missing, ownerId]);
  return useMemo(() => {
    if (!source) return null;
    const stats = source.gameStats?.[game];
    const record =
      stats && typeof stats === "object"
        ? (stats as { slots?: unknown; active?: unknown })
        : null;
    const own = record ? readSlots(record.slots) : null;
    if (own) return { slots: own, active: readActiveSlot(record?.active) };
    for (const [type, value] of Object.entries(source.sectionSlots)) {
      if (!isType(type)) continue;
      const slots = readSlots(value);
      if (slots) return { slots, active: null };
    }
    return { slots: [], active: null };
  }, [source, game, isType, readSlots]);
}

export const readActiveSlot = (value: unknown): number | null =>
  typeof value === "number" && Number.isInteger(value) && value >= 1
    ? value
    : null;
