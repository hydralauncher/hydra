import path from "node:path";
import { existsSync, readdirSync } from "node:fs";
import { AchievementSource, GameAchievementFiles } from "../types";
import { app } from "electron";

const addGame = (
  achievementFiles: GameAchievementFiles,
  gamePath: string,
  objectId: string,
  fileLocation: string[],
  type: AchievementSource
) => {
  const filePath = path.join(gamePath, objectId, ...fileLocation);

  if (existsSync(filePath)) {
    const achivementFile = {
      type,
      filePath: filePath,
    };

    achievementFiles[objectId]
      ? achievementFiles[objectId].push(achivementFile)
      : (achievementFiles[objectId] = [achivementFile]);
  }
};

export const steamFindGameAchievementFiles = (
  objectId?: string
): GameAchievementFiles => {
  //TODO: change to a automatized method
  const publicDir = path.join("C:", "Users", "Public", "Documents");
  const appData = app.getPath("appData");

  const gameAchievementFiles: GameAchievementFiles = {};

  const sources: AchievementSource[] = [
    AchievementSource.codex,
    AchievementSource.goldberg,
    AchievementSource.rune,
    AchievementSource.onlineFix,
  ];

  for (const source of sources) {
    let achievementPath: string;
    let fileLocation: string[];

    if (source === AchievementSource.onlineFix) {
      achievementPath = path.join(publicDir, AchievementSource.onlineFix);
      fileLocation = ["Stats", "Achievements.ini"];
    } else if (source === AchievementSource.goldberg) {
      achievementPath = path.join(appData, "Goldberg SteamEmu Saves");
      fileLocation = ["achievements.json"];
    } else {
      achievementPath = path.join(publicDir, "Steam", source);
      fileLocation = ["achievements.ini"];
    }

    if (!existsSync(achievementPath)) continue;

    const objectIds = readdirSync(achievementPath);

    if (objectId) {
      if (objectIds.includes(objectId)) {
        addGame(
          gameAchievementFiles,
          achievementPath,
          objectId,
          fileLocation,
          source
        );
      }
    } else {
      for (const objectId of objectIds) {
        addGame(
          gameAchievementFiles,
          achievementPath,
          objectId,
          fileLocation,
          source
        );
      }
    }
  }

  return gameAchievementFiles;
};
