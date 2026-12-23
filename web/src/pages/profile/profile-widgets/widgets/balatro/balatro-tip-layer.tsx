import type { RefObject } from "react";
import { useGameTip } from "../slot-game/game-tip-layer";

const BALATRO_TIP = { host: "bal-tw", tip: "bal-tp", layer: "bal-tip-layer" };

export const useBalatroTip = (
  rootRef: RefObject<HTMLElement | null>,
  isEditing: boolean
) => useGameTip(rootRef, isEditing, BALATRO_TIP);
