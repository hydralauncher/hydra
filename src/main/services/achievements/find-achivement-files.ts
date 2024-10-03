import path from "node:path";
import fs from "node:fs";
import { app } from "electron";
import type { AchievementFile } from "@types";
import { AchievementSource } from "@shared";
import { Game } from "@main/entity";

//TODO: change to a automatized method
const publicDir = path.join("C:", "Users", "Public", "Documents");
const programData = path.join("C:", "ProgramData");
const appData = app.getPath("appData");

const sources = [
  AchievementSource.codex,
  AchievementSource.goldberg,
  AchievementSource.goldberg2,
  AchievementSource.rune,
  AchievementSource.onlineFix,
  AchievementSource.userstats,
  AchievementSource.rld,
];

const getPathFromCracker = (source: AchievementSource) => {
  let folderPath: string;
  let fileLocation: string[];

  if (source === AchievementSource.onlineFix) {
    folderPath = path.join(publicDir, AchievementSource.onlineFix);
    fileLocation = ["Stats", "Achievements.ini"];
  } else if (source === AchievementSource.goldberg) {
    folderPath = path.join(appData, "Goldberg SteamEmu Saves");
    fileLocation = ["achievements.json"];
  } else if (source === AchievementSource.goldberg2) {
    folderPath = path.join(appData, "GSE Saves");
    fileLocation = ["achievements.json"];
  } else if (source === AchievementSource.rld) {
    folderPath = path.join(programData, AchievementSource.rld);
    fileLocation = ["achievements.ini"];
  } else {
    folderPath = path.join(publicDir, "Steam", source);
    fileLocation = ["achievements.ini"];
  }

  return { folderPath, fileLocation };
};

export const findAchievementFiles = (game: Game) => {
  const achievementFiles: AchievementFile[] = [];

  for (const source of sources) {
    const { folderPath, fileLocation } = getPathFromCracker(source);

    const filePath = path.join(folderPath, game.objectID, ...fileLocation);

    if (fs.existsSync(filePath)) {
      achievementFiles.push({
        type: source,
        filePath: path.join(folderPath, game.objectID, ...fileLocation),
      });
    }
  }

  return achievementFiles;
};

export const findAchievementFileInExecutableDirectory = (
  game: Game
): AchievementFile | null => {
  if (!game.executablePath) {
    return null;
  }

  const steamDataPath = path.join(
    game.executablePath,
    "..",
    "SteamData",
    "user_stats.ini"
  );

  return {
    type: AchievementSource.userstats,
    filePath: steamDataPath,
  };
};

export const findAllAchievementFiles = () => {
  const gameAchievementFiles = new Map<string, AchievementFile[]>();

  for (const source of sources) {
    const { folderPath, fileLocation } = getPathFromCracker(source);

    if (!fs.existsSync(folderPath)) {
      return gameAchievementFiles;
    }

    const objectIds = fs.readdirSync(folderPath);

    for (const objectId of objectIds) {
      const filePath = path.join(folderPath, objectId, ...fileLocation);

      if (!fs.existsSync(filePath)) continue;

      const achivementFile = {
        type: source,
        filePath,
      };

      gameAchievementFiles.get(objectId)
        ? gameAchievementFiles.get(objectId)!.push(achivementFile)
        : gameAchievementFiles.set(objectId, [achivementFile]);
    }
  }

  return gameAchievementFiles;
};
