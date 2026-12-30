import { useHasGameSave } from "../slot-game/stats-section";
import { isTerrariaType } from "./terraria-types";

export const useHasTerrariaSave = () =>
  useHasGameSave("terraria", isTerrariaType);
