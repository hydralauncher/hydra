import { useContext, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { UserAchievement } from "@types";
import { userProfileContext } from "@renderer/context";
import type { WidgetSettings } from "../../layout/layout-document";
import { loadGameAchievements } from "../game-achievements";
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
  readHkAchievements,
  readHollowKnightSlots,
} from "./hollow-knight-data";
import {
  isHollowKnightProfileType,
  isHollowKnightType,
  type HollowKnightSection,
  type HollowKnightSlot,
} from "./hollow-knight-types";

const HOLLOW_KNIGHT = { shop: "steam", objectId: "367520" };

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
  const { i18n } = useTranslation();
  const userId = useContext(userProfileContext).userProfile?.id;
  const { section } = state;
  const applies =
    isHollowKnightProfileType(type) &&
    section !== null &&
    section.state !== "hidden";
  const [loaded, setLoaded] = useState<{
    userId: string;
    list: UserAchievement[];
  } | null>(null);

  useEffect(() => {
    if (!applies || !userId) return;
    let cancelled = false;
    loadGameAchievements(userId, HOLLOW_KNIGHT, i18n.language)
      .then((all) => {
        if (cancelled) return;
        const list = all.filter(
          (achievement) => achievement.unlocked !== false
        );
        setLoaded({ userId, list });
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [applies, userId, i18n.language]);

  if (!applies || !userId) return state;
  if (loaded?.userId !== userId) {
    const saved = readHkAchievements(section.data ?? {}).unlocked;
    return saved.length > 0
      ? state
      : { section: null, pending: true, unsaved: false };
  }
  if (loaded.list.length === 0) return state;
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
