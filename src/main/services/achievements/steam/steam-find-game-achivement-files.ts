import path from "node:path";
import fs from "node:fs";
import { AchievementSource, GameAchievementFiles } from "../types";
import { app } from "electron";

const addGame = (
  achievementFiles: GameAchievementFiles,
  achievementPath: string,
  objectId: string,
  fileLocation: string[],
  type: AchievementSource
) => {
  const filePath = path.join(achievementPath, objectId, ...fileLocation);

  const achivementFile = {
    type,
    filePath,
  };

  achievementFiles[objectId]
    ? achievementFiles[objectId].push(achivementFile)
    : (achievementFiles[objectId] = [achivementFile]);
};

export const steamFindGameAchievementFiles = (
  objectId?: string
): GameAchievementFiles => {
  //TODO: change to a automatized method
  const publicDir = path.join("C:", "Users", "Public", "Documents");
  const appData = app.getPath("appData");

  const gameAchievementFiles: GameAchievementFiles = {};

  const sources = [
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

    const objectIds = objectId ? [objectId] : fs.readdirSync(achievementPath);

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

  return gameAchievementFiles;
};
