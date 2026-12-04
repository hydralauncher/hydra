import { app } from "electron";
import fs from "node:fs";
import path from "node:path";

export * from "./steam-env";

export type SteamLaunchState = "launching" | "running" | "exited" | "failed";

export interface SteamLaunchRequest {
  deepLink: string;
  /** Steam's variables (overlay, Steam Input, Game Mode) for the game. */
  env: Record<string, string>;
  waiterPid: number;
  createdAt: number;
}

export interface SteamLaunchStatus {
  state: SteamLaunchState;
  hydraPid: number;
  message?: string;
  updatedAt: number;
}

export const getSteamLaunchDir = () =>
  path.join(app.getPath("userData"), "steam-launch");

const filePath = (token: string, kind: "request" | "status" | "stop") =>
  path.join(getSteamLaunchDir(), `${token}.${kind}.json`);

const readJson = <T>(file: string): T | null => {
  try {
    return JSON.parse(fs.readFileSync(file, "utf8")) as T;
  } catch {
    return null;
  }
};

const writeJson = (file: string, data: unknown) => {
  fs.mkdirSync(path.dirname(file), { recursive: true, mode: 0o700 });
  // Write then rename so the other process never reads half a file.
  const temp = `${file}.${process.pid}.tmp`;
  fs.writeFileSync(temp, JSON.stringify(data), { mode: 0o600 });
  fs.renameSync(temp, file);
};

export const writeSteamLaunchRequest = (
  token: string,
  request: SteamLaunchRequest
) => writeJson(filePath(token, "request"), request);

export const readSteamLaunchRequest = (token: string) =>
  readJson<SteamLaunchRequest>(filePath(token, "request"));

export const writeSteamLaunchStatus = (
  token: string,
  status: Omit<SteamLaunchStatus, "updatedAt" | "hydraPid">
) =>
  writeJson(filePath(token, "status"), {
    ...status,
    hydraPid: process.pid,
    updatedAt: Date.now(),
  } satisfies SteamLaunchStatus);

export const readSteamLaunchStatus = (token: string) =>
  readJson<SteamLaunchStatus>(filePath(token, "status"));

export const requestSteamLaunchStop = (token: string) =>
  writeJson(filePath(token, "stop"), { at: Date.now() });

export const consumeSteamLaunchStop = (token: string) => {
  try {
    fs.unlinkSync(filePath(token, "stop"));
    return true;
  } catch {
    return false;
  }
};

export const removeSteamLaunchFiles = (token: string) => {
  for (const kind of ["request", "status", "stop"] as const) {
    fs.rmSync(filePath(token, kind), { force: true });
  }
};

export const isProcessAlive = (pid: number | undefined | null) => {
  if (!pid) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return (error as NodeJS.ErrnoException).code === "EPERM";
  }
};
