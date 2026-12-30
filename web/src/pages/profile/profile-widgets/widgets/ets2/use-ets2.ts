import { useHasGameSave } from "../slot-game/stats-section";
import { isEts2Type } from "./ets2-types";

export const useHasEts2Save = () =>
  useHasGameSave("euro-truck-simulator-2", isEts2Type);
