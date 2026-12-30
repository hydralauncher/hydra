import { useHasGameSave } from "../slot-game/stats-section";
import { isPersona5RoyalType } from "./persona-5-royal-types";

export const useHasPersona5RoyalSave = () =>
  useHasGameSave("persona-5-royal", isPersona5RoyalType);
