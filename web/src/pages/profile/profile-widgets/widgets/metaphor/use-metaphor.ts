import { useHasGameSave } from "../slot-game/stats-section";
import { isMetaphorType } from "./metaphor-types";

export const useHasMetaphorSave = () =>
  useHasGameSave("metaphor-refantazio", isMetaphorType);
