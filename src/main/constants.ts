import { app } from "electron";
import path from "node:path";

export const repackersOnsourceFour = [
  "sourceTwo",
  "sourceOne",
  "sourceNine",
  "sourceFive",
  "TinyRepacks",
] as const;

export const repackers = [
  ...repackersOnsourceFour,
  "sourceThree",
  "CPG",
  "TinyRepacks",
  "GOG",
  "sourceSix",
] as const;

export const months = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
];

export enum GameStatus {
  Seeding = "seeding",
  Downloading = "downloading",
  Paused = "paused",
  CheckingFiles = "checking_files",
  DownloadingMetadata = "downloading_metadata",
  Cancelled = "cancelled",
}

export const defaultDownloadsPath = app.getPath("downloads");

export const databasePath = path.join(
  app.getPath("appData"),
  app.getName(),
  "hydra.db"
);

export const imageCachePath = path.join(app.getPath("userData"), ".imagecache");

export const INSTALLATION_ID_LENGTH = 6;
export const ACTIVATION_KEY_MULTIPLIER = 7;
