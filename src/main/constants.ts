import { app } from "electron";
import os from "node:os";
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

export const defaultDownloadsPath = path.join(os.homedir(), "downloads");

export const databasePath = path.join(
  app.getPath("appData"),
  app.getName(),
  "hydra.db"
);

export const INSTALLATION_ID_LENGTH = 6;
export const ACTIVATION_KEY_MULTIPLIER = 7;
