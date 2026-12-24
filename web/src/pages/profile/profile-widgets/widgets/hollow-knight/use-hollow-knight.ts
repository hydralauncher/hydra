import { useContext, useEffect, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { useUserDetails } from "@renderer/hooks";
import type { WidgetSettings } from "../../layout/layout-document";
import { useProfileGeneration } from "../use-profile-generation";
import { readSlotSection } from "../slot-game/slot-section";
import { makeSlotSettings } from "../slot-game/slot-settings";
import {
  useGameSlots,
  useSlotSection,
  type GameSlotsInfo,
  type SlotSectionState,
} from "../slot-game/use-slot-section";
import {
  addLauncherAchievements,
  isUsableHollowKnightSlot,
  readHollowKnightSlots,
} from "./hollow-knight-data";
import {
  isHollowKnightProfileType,
  isHollowKnightType,
  type HollowKnightSection,
  type HollowKnightSlot,
} from "./hollow-knight-types";
import {
  loadStoredAchievements,
  type StoredAchievement,
} from "./stored-achievements";

export const HOLLOW_KNIGHT_SLOTS = [1, 2, 3, 4] as const;

const slotSettings = makeSlotSettings(HOLLOW_KNIGHT_SLOTS);

export const normalizeHollowKnightSettings = slotSettings.normalize;

export const readHollowKnightSlot = slotSettings.read;

export const defaultHollowKnightSlot = (
  slots: readonly HollowKnightSlot[] | null,
  active: number | null
) => slotSettings.defaultSlot(slots, active, isUsableHollowKnightSlot);

export const hasUsableHollowKnightSlot = (
  slots: readonly HollowKnightSlot[] | null
) => Boolean(slots?.some(isUsableHollowKnightSlot));

export const useHollowKnightSection = (
  widgetId: string,
  settings: WidgetSettings,
  type: string,
  isEditing: boolean
): SlotSectionState<HollowKnightSection> =>
  useLauncherAchievements(
    type,
    useSlotSection(
      widgetId,
      settings,
      type,
      isEditing,
      readSlotSection,
      readHollowKnightSlot
    )
  );

// On a Steam copy the save misses achievements Steam already had, so the ones
// Hydra stored fill the gaps.
function useLauncherAchievements(
  type: string,
  state: SlotSectionState<HollowKnightSection>
): SlotSectionState<HollowKnightSection> {
  const generation = useProfileGeneration();
  const userId = useContext(userProfileContext).userProfile?.id;
  const viewerId = useUserDetails().userDetails?.id;
  const { section } = state;
  const applies =
    isHollowKnightProfileType(type) &&
    section !== null &&
    section.state !== "hidden";
  const [loaded, setLoaded] = useState<{
    userId: string;
    viewerId: string;
    list: StoredAchievement[];
  } | null>(null);

  useEffect(() => {
    if (!applies || !userId || !viewerId) return;
    let cancelled = false;
    loadStoredAchievements(userId, viewerId, generation)
      .then((list) => {
        if (!cancelled) setLoaded({ userId, viewerId, list });
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [applies, userId, viewerId, generation]);

  if (
    !applies ||
    !loaded?.list.length ||
    loaded.userId !== userId ||
    loaded.viewerId !== viewerId
  ) {
    return state;
  }
  return {
    ...state,
    section: {
      ...section,
      state: "ok",
      data: addLauncherAchievements(section.data, loaded.list),
    },
  };
}

export const useHollowKnightSlots =
  (): GameSlotsInfo<HollowKnightSlot> | null =>
    useGameSlots("hollow-knight", isHollowKnightType, readHollowKnightSlots);
