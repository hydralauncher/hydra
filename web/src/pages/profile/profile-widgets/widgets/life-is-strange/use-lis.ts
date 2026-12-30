import { useHasGameSave } from "../slot-game/stats-section";
import { isLisType, LIS_GAME } from "./lis-types";

export const useHasLisSave = () => useHasGameSave(LIS_GAME, isLisType);
