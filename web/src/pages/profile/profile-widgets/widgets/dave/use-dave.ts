import { useHasGameSave } from "../slot-game/stats-section";
import { isDaveType } from "./dave-types";

export const useHasDaveSave = () =>
  useHasGameSave("dave-the-diver", isDaveType);
