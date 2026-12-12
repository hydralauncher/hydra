import type {
  MyGameScreenshotsApi,
  MyGameScreenshotsLocalBridge,
} from "@shared";

import { bridge } from "@renderer/platform";
export const myGameScreenshotsApi: MyGameScreenshotsApi = {
  get: <T>(path: string) => bridge.hydraApi.get<T>(path, { needsAuth: true }),
  delete: <T>(path: string) =>
    bridge.hydraApi.delete<T>(path, { needsAuth: true }),
};

export const myGameScreenshotsLocal: MyGameScreenshotsLocalBridge = {
  getLocalScreenshotsForGame: (shop, objectId) =>
    bridge.getLocalScreenshotsForGame(shop, objectId),
  deleteLocalScreenshotsForGame: (shop, objectId) =>
    bridge.deleteLocalScreenshotsForGame(shop, objectId),
  countLocalScreenshotFiles: (shop, objectId) =>
    bridge.countLocalScreenshotFilesForGame(shop, objectId),
  getPublishedScreenshotIdsForGame: (shop, objectId) =>
    bridge.getPublishedScreenshotIdsForGame(shop, objectId),
  forgetPublishedScreenshots: (screenshotIds) =>
    bridge.forgetPublishedScreenshots(screenshotIds),
  onLocalScreenshotsChange: (callback) =>
    bridge.onLocalScreenshotsChange(callback),
};
