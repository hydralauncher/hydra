import { useHasGameSave } from "../slot-game/stats-section";
import { isNineSolsType } from "./nine-sols-types";

export const useHasNineSolsSave = () =>
  useHasGameSave("nine-sols", isNineSolsType);
