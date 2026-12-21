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
import { OverviewSeedContext } from "../overview-seed";
import { readSection, readSlots } from "./balatro-data";
import { readBalatroSlot } from "./balatro-settings-model";
import { isBalatroType, type BalatroSection } from "./balatro-types";

const REFRESH_DELAY_MS = 300;

const refreshes = new Map<string, Promise<OverviewResponse>>();
const layoutVersions = new Map<string, number>();

onOverviewPatched((userId) => {
  layoutVersions.set(userId, (layoutVersions.get(userId) ?? 0) + 1);
});

function refreshOverview(userId: string) {
  const key = `${userId}:${layoutVersions.get(userId) ?? 0}`;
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

function useOverviewPatches(userId: string | undefined) {
  const [tick, setTick] = useState(0);
  useEffect(() => {
    if (!userId) return;
    return onOverviewPatched((patched) => {
      if (patched === userId) setTick((count) => count + 1);
    });
  }, [userId]);
  return tick;
}

export function useBalatroSection(
  widgetId: string,
  settings: WidgetSettings,
  type: string
): BalatroSection | null {
  const seed = useContext(OverviewSeedContext);
  const userId = useContext(userProfileContext).userProfile?.id;
  const slot = readBalatroSlot(settings);
  const tick = useOverviewPatches(userId);
  const fromSeed = useMemo(() => {
    if (!seed || seed.overview.errors.includes(widgetId)) return null;
    return pickSection(seed.overview.widgets[widgetId], type, slot);
  }, [seed, widgetId, type, slot]);
  const [fetched, setFetched] = useState<BalatroSection | null>(null);
  const hasSeed = fromSeed !== null;

  useEffect(() => {
    if (hasSeed || !userId) return;
    let cancelled = false;
    const timer = window.setTimeout(() => {
      refreshOverview(userId)
        .then((overview) => {
          if (cancelled || overview.errors.includes(widgetId)) return;
          const section = pickSection(overview.widgets[widgetId], type, slot);
          if (section) setFetched(section);
        })
        .catch(() => undefined);
    }, REFRESH_DELAY_MS);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [hasSeed, userId, widgetId, type, slot, tick]);

  if (fromSeed) return fromSeed;
  if (!fetched) return null;
  if (slot !== null && fetched.slot !== null && fetched.slot !== slot) {
    return null;
  }
  return fetched;
}

export function useBalatroSlots() {
  const { userProfile, isMe } = useContext(userProfileContext);
  const source = useGameStatsSource(isMe ? userProfile?.id : undefined);
  return useMemo(() => {
    if (!source) return null;
    const balatro = source.gameStats?.balatro;
    const own =
      balatro && typeof balatro === "object"
        ? readSlots((balatro as { slots?: unknown }).slots)
        : null;
    if (own) return own;
    for (const [type, value] of Object.entries(source.sectionSlots)) {
      if (!isBalatroType(type)) continue;
      const slots = readSlots(value);
      if (slots) return slots;
    }
    return null;
  }, [source]);
}
