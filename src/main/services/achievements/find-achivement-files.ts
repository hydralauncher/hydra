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
const documents = app.getPath("documents");

const sources = [
  AchievementSource.codex,
  AchievementSource.goldberg,
  AchievementSource.rune,
  AchievementSource.onlineFix,
  AchievementSource.userstats,
  AchievementSource.rld,
  AchievementSource.creamAPI,
  AchievementSource.skidrow,
  AchievementSource.smartSteamEmu,
  AchievementSource.empress,
];

const getPathFromCracker = async (source: AchievementSource) => {
  if (source === AchievementSource.smartSteamEmu) {
    return [
      {
        folderPath: path.join(appData, "SmartSteamEmu"),
        fileLocation: ["User", "Achievements"],
      },
    ];
  }

  if (source === AchievementSource.onlineFix) {
    return [
      {
        folderPath: path.join(publicDir, AchievementSource.onlineFix),
        fileLocation: ["Stats", "Achievements.ini"],
      },
    ];
  }

  if (source === AchievementSource.goldberg) {
    return [
      {
        folderPath: path.join(appData, "Goldberg SteamEmu Saves"),
        fileLocation: ["achievements.json"],
      },
      {
        folderPath: path.join(appData, "GSE Saves"),
        fileLocation: ["achievements.json"],
      },
    ];
  }

  if (source === AchievementSource.rld) {
    return [
      {
        folderPath: path.join(programData, "RLD!"),
        fileLocation: ["achievements.ini"],
      },
      {
        folderPath: path.join(programData, "Steam", "Player"),
        fileLocation: ["achievements.ini"],
      },
    ];
  }

  if (source === AchievementSource.creamAPI) {
    return [
      {
        folderPath: path.join(appData, "CreamAPI"),
        fileLocation: ["achievements.ini"],
      },
    ];
  }

  if (source === AchievementSource.skidrow) {
    return [
      {
        folderPath: path.join(documents, "SKIDROW"),
        fileLocation: ["SteamEmu", "UserStats", "achiev.ini"],
      },
      {
        folderPath: path.join(documents, "Player"),
        fileLocation: ["SteamEmu", "UserStats", "achiev.ini"],
      },
    ];
  }

  if (source === AchievementSource.codex) {
    return [
      {
        folderPath: path.join(publicDir, "Steam", "CODEX"),
        fileLocation: ["achievements.ini"],
      },
      {
        folderPath: path.join(appData, "Steam", "CODEX"),
        fileLocation: ["achievements.ini"],
      },
    ];
  }

  return [
    {
      folderPath: path.join(publicDir, "Steam", source),
      fileLocation: ["achievements.ini"],
    },
  ];
};

export const findAchievementFiles = async (game: Game) => {
  const achievementFiles: AchievementFile[] = [];

  for (const source of sources) {
    for (const { folderPath, fileLocation } of await getPathFromCracker(
      source
    )) {
      const filePath = path.join(folderPath, game.objectID, ...fileLocation);

      if (fs.existsSync(filePath)) {
        achievementFiles.push({
          type: source,
          filePath,
        });
      }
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

export const findAllAchievementFiles = async () => {
  const gameAchievementFiles = new Map<string, AchievementFile[]>();

  for (const source of sources) {
    for (const { folderPath, fileLocation } of await getPathFromCracker(
      source
    )) {
      if (!fs.existsSync(folderPath)) {
        continue;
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
  }

  return gameAchievementFiles;
};
