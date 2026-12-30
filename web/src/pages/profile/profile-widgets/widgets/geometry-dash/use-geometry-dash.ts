import { useHasGameSave } from "../slot-game/stats-section";
import { isGeometryDashType } from "./geometry-dash-types";

export const useHasGeometryDashSave = () =>
  useHasGameSave("geometry-dash", isGeometryDashType);
