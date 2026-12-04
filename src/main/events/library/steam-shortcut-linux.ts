import type { GameShop } from "@types";
import {
  convertSteamShortcutToHydra,
  getSteamShortcutLinuxStatus,
} from "@main/services/steam-shortcut-linux";
import { registerEvent } from "../register-event";

registerEvent(
  "getSteamShortcutLinuxStatus",
  (_event, shop: GameShop, objectId: string) =>
    getSteamShortcutLinuxStatus(shop, objectId)
);

registerEvent(
  "convertSteamShortcutToHydra",
  (_event, shop: GameShop, objectId: string) =>
    convertSteamShortcutToHydra(shop, objectId)
);
