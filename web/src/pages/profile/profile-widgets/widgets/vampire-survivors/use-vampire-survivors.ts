import { useHasGameSave } from "../slot-game/stats-section";
import { isVampireSurvivorsType } from "./vampire-survivors-types";

export const useHasVampireSurvivorsSave = () =>
  useHasGameSave("vampire-survivors", isVampireSurvivorsType);
