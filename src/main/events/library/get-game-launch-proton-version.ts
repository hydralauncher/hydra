import path from "node:path";
import type { GameShop, UserPreferences } from "@types";
import { ProtonManager, Umu, Wine } from "@main/services";
import { db, gamesSublevel, levelKeys } from "@main/level";
import { registerEvent } from "../register-event";

const getGameLaunchProtonVersion = async (
  _event: Electron.IpcMainInvokeEvent,
  shop: GameShop,
  objectId: string
): Promise<string | null> => {
  if (process.platform !== "linux") {
    return null;
  }

  const gameKey = levelKeys.game(shop, objectId);
  const game = await gamesSublevel.get(gameKey).catch(() => null);
  const userPreferences = await db
    .get<string, UserPreferences | null>(levelKeys.userPreferences, {
      valueEncoding: "json",
    })
    .catch(() => null);

  const gameProtonPath = game?.protonPath;
  if (gameProtonPath && Umu.isValidProtonPath(gameProtonPath)) {
    return path.basename(gameProtonPath);
  }

  const defaultProtonPath = userPreferences?.defaultProtonPath;
  if (defaultProtonPath && Umu.isValidProtonPath(defaultProtonPath)) {
    return path.basename(defaultProtonPath);
  }

  // Same "Auto" choice the launch makes, without recording anything.
  const winePrefixPath = await Wine.resolvePrefixPath(
    Wine.getEffectivePrefixPath(game?.winePrefixPath, objectId)
  );
  const preferred = await ProtonManager.resolveAutoProton(winePrefixPath);
  return preferred ? path.basename(preferred) : null;
};

registerEvent("getGameLaunchProtonVersion", getGameLaunchProtonVersion);
