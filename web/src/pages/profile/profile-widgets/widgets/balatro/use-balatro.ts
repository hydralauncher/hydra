import { useContext, useEffect, useMemo, useState } from "react";
import { userProfileContext } from "@renderer/context";
import type { WidgetSettings } from "../../layout/layout-document";
import { useGameStatsSource } from "../../layout/game-stats";
import {
  invalidateOverview,
  loadOverview,
  onOverviewPatched,
  type OverviewResponse,
} from "../../layout/overview-api";
import { useWidgetSeed } from "../overview-seed";
import { useProfileGeneration } from "../use-profile-generation";
import { readActiveSlot, readSection, readSlots } from "./balatro-data";
import { readBalatroSlot } from "./balatro-settings-model";
import {
  isBalatroType,
  type BalatroSection,
  type BalatroSlot,
} from "./balatro-types";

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
  invalidateOverview(userId);
  const promise = loadOverview(userId).finally(() => refreshes.delete(key));
  refreshes.set(key, promise);
  return promise;
}

const pickSection = (
  raw: unknown,
  type: string,
  slot: number | null
): BalatroSection | null => {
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

export interface BalatroSectionState {
  section: BalatroSection | null;
  pending: boolean;
}

export function useBalatroSection(
  widgetId: string,
  settings: WidgetSettings,
  type: string
): BalatroSectionState {
  const userId = useContext(userProfileContext).userProfile?.id;
  const slot = readBalatroSlot(settings);
  const seeded = pickSection(
    useWidgetSeed(widgetId, settings, type),
    type,
    slot
  );
  const saves = useOwnLayoutSaves(userId);
  const generation = useProfileGeneration();
  const [mountGeneration] = useState(generation);
  const round = `${saves}:${generation}`;
  const [fetched, setFetched] = useState<{
    round: string;
    section: BalatroSection | null;
  } | null>(null);
  const needsRefresh =
    seeded === null &&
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
            : pickSection(overview.widgets[widgetId], type, slot);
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
  }, [needsRefresh, userId, widgetId, type, slot, round, generation]);

  if (seeded) return { section: seeded, pending: false };
  if (!needsRefresh) return { section: null, pending: false };
  if (fetched?.round !== round) return { section: null, pending: true };
  const section = fetched.section;
  if (
    section &&
    slot !== null &&
    section.slot !== null &&
    section.slot !== slot
  ) {
    return { section: null, pending: false };
  }
  return { section, pending: false };
}

export interface BalatroSlotsInfo {
  slots: BalatroSlot[];
  active: number | null;
}

export function useBalatroSlots(): BalatroSlotsInfo | null {
  const { userProfile, isMe } = useContext(userProfileContext);
  const source = useGameStatsSource(isMe ? userProfile?.id : undefined);
  return useMemo(() => {
    if (!source) return null;
    const balatro = source.gameStats?.balatro;
    const record =
      balatro && typeof balatro === "object"
        ? (balatro as { slots?: unknown; active?: unknown })
        : null;
    const own = record ? readSlots(record.slots) : null;
    if (own) return { slots: own, active: readActiveSlot(record?.active) };
    for (const [type, value] of Object.entries(source.sectionSlots)) {
      if (!isBalatroType(type)) continue;
      const slots = readSlots(value);
      if (slots) return { slots, active: null };
    }
    return null;
  }, [source]);
}
