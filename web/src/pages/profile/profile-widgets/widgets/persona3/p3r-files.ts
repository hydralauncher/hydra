import type { Raw } from "../slot-game/raw-read";
import { P3R_AIGIS } from "./p3r-types";

const MAIN_FILES: Record<string, string[]> = {
  today: ["calendar"],
  "social-links": ["links"],
  calendar: ["calendar"],
  requests: ["board", "requests"],
  tartarus: ["tartarus"],
};

const EPISODE_FILES: Record<string, string[]> = {
  "social-stats": ["abyss"],
  requests: ["board", "requests-episode"],
  tartarus: ["abyss"],
};

export const p3rFiles = (
  tile: string,
  language: string,
  data: Raw
): string[] => {
  const isEpisode = data.story === P3R_AIGIS;
  const extra = (isEpisode ? EPISODE_FILES : MAIN_FILES)[tile] ?? [];
  return [
    "tables",
    ...(language === "en" ? [] : [`text/${language}`]),
    ...(tile === "persona" ? [`lore/${language}`] : []),
    ...extra,
  ];
};
