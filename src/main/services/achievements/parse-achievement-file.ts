import { AchievementSource } from "@shared";
import { UnlockedAchievement } from "@types";
import { existsSync, readdirSync } from "node:fs";
import { achievementsLogger } from "../logger";
import {
  iniParse,
  jsonParse,
  process3DM,
  processCreamAPI,
  processDefault,
  processGoldberg,
  processOnlineFix,
  processRazor1911,
  processRld,
  processSkidrow,
  processUserStats,
} from "./parse-achievement-formats";

const processFltFolder = (filePath: string): UnlockedAchievement[] =>
  readdirSync(filePath).map((achievement) => ({
    name: achievement,
    unlockTime: Date.now(),
  }));

const processSteamCacheAchievement = (
  unlockedAchievements: any[]
): UnlockedAchievement[] => {
  const newUnlockedAchievements: UnlockedAchievement[] = [];

  const achievementIndex = unlockedAchievements.findIndex(
    (element) => element[0] === "achievements"
  );

  if (achievementIndex === -1) {
    achievementsLogger.info("No achievements found in Steam cache file");
    return [];
  }

  const unlockedAchievementsData =
    unlockedAchievements[achievementIndex][1]["data"]["vecHighlight"];

  for (const achievement of unlockedAchievementsData) {
    if (achievement.bAchieved) {
      newUnlockedAchievements.push({
        name: achievement.strID,
        unlockTime: achievement.rtUnlocked * 1000,
      });
    }
  }

  return newUnlockedAchievements;
};

const ACHIEVEMENT_PARSERS: Partial<
  Record<AchievementSource, (filePath: string) => UnlockedAchievement[]>
> = {
  [AchievementSource.codex]: (filePath) => processDefault(iniParse(filePath)),
  [AchievementSource.rune]: (filePath) => processDefault(iniParse(filePath)),
  [AchievementSource.onlineFix]: (filePath) => processOnlineFix(iniParse(filePath)),
  [AchievementSource.goldberg]: (filePath) => processGoldberg(jsonParse(filePath)),
  [AchievementSource.userstats]: (filePath) => processUserStats(iniParse(filePath)),
  [AchievementSource.rld]: (filePath) => processRld(iniParse(filePath)),
  [AchievementSource.skidrow]: (filePath) => processSkidrow(iniParse(filePath)),
  [AchievementSource._3dm]: (filePath) => process3DM(iniParse(filePath)),
  [AchievementSource.ali213]: (filePath) =>
    processDefault(iniParse(filePath), "HaveAchieved", "HaveAchievedTime"),
  [AchievementSource.flt]: processFltFolder,
  [AchievementSource.creamAPI]: (filePath) => processCreamAPI(iniParse(filePath)),
  [AchievementSource.empress]: (filePath) => processGoldberg(jsonParse(filePath)),
  [AchievementSource.razor1911]: processRazor1911,
  [AchievementSource.Steam]: (filePath) =>
    processSteamCacheAchievement(jsonParse(filePath)),
};

export const parseAchievementFile = (
  filePath: string,
  type: AchievementSource
): UnlockedAchievement[] => {
  if (!existsSync(filePath)) return [];

  const parseAchievements = ACHIEVEMENT_PARSERS[type];

  if (!parseAchievements) {
    achievementsLogger.log(
      `Unprocessed ${type} achievements found on ${filePath}`
    );
    return [];
  }

  try {
    return parseAchievements(filePath).filter((achievement) =>
      Boolean(achievement.name?.trim())
    );
  } catch (err) {
    achievementsLogger.error(`Error parsing ${type} - ${filePath}`, err);
    return [];
  }
};
