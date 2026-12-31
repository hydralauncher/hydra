import { useBalatroSlots } from "../widgets/balatro/use-balatro";
import { hasUsableBalatroSlot } from "../widgets/balatro/balatro-settings-model";
import {
  hasUsableCupheadSlot,
  useCupheadSlots,
} from "../widgets/cuphead/use-cuphead";
import {
  hasUsableHollowKnightSlot,
  useHollowKnightSlots,
} from "../widgets/hollow-knight/use-hollow-knight";
import { hasUsableRe4Save, useRe4Saves } from "../widgets/re4/use-re4";
import { useHasDaveSave } from "../widgets/dave/use-dave";
import { hasUsableHadesSlot, useHadesSlots } from "../widgets/hades/use-hades";
import {
  hasUsableHades2Slot,
  useHades2Slots,
} from "../widgets/hades2/use-hades2";
import { useHasRe7Save } from "../widgets/re7/use-re7";
import { useHasNineSolsSave } from "../widgets/nine-sols/use-nine-sols";
import {
  hasUsableBmwSlot,
  useBmwSlots,
} from "../widgets/black-myth-wukong/use-bmw";
import type { StatsGame } from "./widget-registry";

export interface GameStatsStatus {
  statsKnown: Record<StatsGame, boolean>;
  hasStats: Record<StatsGame, boolean>;
}

export function useGameStatsStatus(): GameStatsStatus {
  const balatroSlots = useBalatroSlots();
  const hasBalatroStats = hasUsableBalatroSlot(balatroSlots?.slots ?? null);
  const cupheadSlots = useCupheadSlots();
  const hollowKnightSlots = useHollowKnightSlots();
  const re4Saves = useRe4Saves();
  const hasDaveSave = useHasDaveSave();
  const hadesSlots = useHadesSlots();
  const hades2Slots = useHades2Slots();
  const hasRe7Save = useHasRe7Save();
  const hasNineSolsSave = useHasNineSolsSave();
  const bmwSlots = useBmwSlots();
  const statsKnown: Record<StatsGame, boolean> = {
    balatro: balatroSlots !== null,
    cuphead: cupheadSlots !== null,
    "hollow-knight": hollowKnightSlots !== null,
    re4: re4Saves !== null,
    "dave-the-diver": hasDaveSave !== null,
    hades: hadesSlots !== null,
    hades2: hades2Slots !== null,
    "resident-evil-7": hasRe7Save !== null,
    "nine-sols": hasNineSolsSave !== null,
    "black-myth-wukong": bmwSlots !== null,
  };
  const hasStats: Record<StatsGame, boolean> = {
    balatro: hasBalatroStats,
    cuphead: hasUsableCupheadSlot(cupheadSlots?.slots ?? null),
    "hollow-knight": hasUsableHollowKnightSlot(
      hollowKnightSlots?.slots ?? null
    ),
    re4: hasUsableRe4Save(re4Saves?.slots ?? null),
    "dave-the-diver": hasDaveSave === true,
    hades: hasUsableHadesSlot(hadesSlots?.slots ?? null),
    hades2: hasUsableHades2Slot(hades2Slots?.slots ?? null),
    "resident-evil-7": hasRe7Save === true,
    "nine-sols": hasNineSolsSave === true,
    "black-myth-wukong": hasUsableBmwSlot(bmwSlots?.slots ?? null),
  };
  return { statsKnown, hasStats };
}
