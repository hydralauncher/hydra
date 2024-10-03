import path from "node:path";
import fs from "node:fs";
import { app } from "electron";
import type { AchievementFile } from "@types";
import { AchievementSource } from "@shared";
import { Game } from "@main/entity";

//TODO: change to a automatized method
const publicDir = path.join("C:", "Users", "Public", "Documents");
const appData = app.getPath("appData");

const sources = [
  AchievementSource.codex,
  AchievementSource.goldberg,
  AchievementSource.goldberg2,
  AchievementSource.rune,
  AchievementSource.onlineFix,
  AchievementSource.generic,
];

const addGame = (
  achievementFiles: Map<string, AchievementFile[]>,
  achievementPath: string,
  objectId: string,
  fileLocation: string[],
  type: AchievementSource
) => {
  const filePath = path.join(achievementPath, objectId, ...fileLocation);

  if (!fs.existsSync(filePath)) return;

  const achivementFile = {
    type,
    filePath,
  };

  achievementFiles.get(objectId)
    ? achievementFiles.get(objectId)!.push(achivementFile)
    : achievementFiles.set(objectId, [achivementFile]);
};

const getObjectIdsInFolder = (path: string) => {
  if (fs.existsSync(path)) {
    return fs.readdirSync(path);
  }

  return [];
};

export const findSteamGameAchievementFiles = (game: Game) => {
  const achievementFiles: AchievementFile[] = [];
  for (const source of sources) {
    let achievementPath: string;
    let fileLocation: string[];

    if (source === AchievementSource.onlineFix) {
      achievementPath = path.join(publicDir, AchievementSource.onlineFix);
      fileLocation = ["Stats", "Achievements.ini"];
    } else if (source === AchievementSource.goldberg) {
      achievementPath = path.join(appData, "Goldberg SteamEmu Saves");
      fileLocation = ["achievements.json"];
    } else if (source === AchievementSource.goldberg2) {
      achievementPath = path.join(appData, "GSE Saves");
      fileLocation = ["achievements.json"];
    } else {
      achievementPath = path.join(publicDir, "Steam", source);
      fileLocation = ["achievements.ini"];
    }

    const filePath = path.join(achievementPath, game.objectID, ...fileLocation);

    if (fs.existsSync(filePath)) {
      achievementFiles.push({
        type: source,
        filePath: path.join(achievementPath, game.objectID, ...fileLocation),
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
    type: AchievementSource.generic,
    filePath: steamDataPath,
  };
};

export const findAllSteamGameAchievementFiles = () => {
  const gameAchievementFiles = new Map<string, AchievementFile[]>();

  for (const source of sources) {
    let achievementPath: string;
    let fileLocation: string[];

    if (source === AchievementSource.onlineFix) {
      achievementPath = path.join(publicDir, AchievementSource.onlineFix);
      fileLocation = ["Stats", "Achievements.ini"];
    } else if (source === AchievementSource.goldberg2) {
      achievementPath = path.join(appData, "GSE Saves");
      fileLocation = ["achievements.json"];
    } else if (source === AchievementSource.goldberg) {
      achievementPath = path.join(appData, "Goldberg SteamEmu Saves");
      fileLocation = ["achievements.json"];
    } else {
      achievementPath = path.join(publicDir, "Steam", source);
      fileLocation = ["achievements.ini"];
    }

    const objectIds = getObjectIdsInFolder(achievementPath);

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
