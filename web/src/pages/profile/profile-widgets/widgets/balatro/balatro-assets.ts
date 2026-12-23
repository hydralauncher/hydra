import { useGameArt, type GameArt } from "../slot-game/game-art";

const FALLBACK_ID = "c_base";

export type BalatroArt = GameArt;

export const useBalatroArt = (assetsBaseUrl: string) =>
  useGameArt(assetsBaseUrl, FALLBACK_ID);
