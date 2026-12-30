import { useHasGameSave } from "../slot-game/stats-section";
import { isCyberpunkType } from "./cyberpunk-types";

export const useHasCyberpunkSave = () =>
  useHasGameSave("cyberpunk-2077", isCyberpunkType);
