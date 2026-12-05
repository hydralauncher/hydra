import { registerEvent } from "../register-event";
import { gamesSublevel, levelKeys } from "@main/level";
import { logger, WineTools } from "@main/services";
import type { GameShop } from "@types";

const openGameWinetricks = async (
  _event: Electron.IpcMainInvokeEvent,
  shop: GameShop,
  objectId: string
): Promise<boolean> => {
  if (process.platform !== "linux") {
    return false;
  }

  const gameKey = levelKeys.game(shop, objectId);
  const game = await gamesSublevel.get(gameKey);

  if (!game) return false;

  if (shop === "epic" && game.epicInstallation) {
    try {
      return await (
        await import("@main/services/epic")
      ).openManagedEpicWinetricks(objectId);
    } catch {
      return false;
    }
  }
  try {
    await WineTools.openWinetricksGui(shop, objectId);
    return true;
  } catch (error) {
    logger.error("Failed to launch winetricks", error);
    return false;
  }
};

registerEvent("openGameWinetricks", openGameWinetricks);
