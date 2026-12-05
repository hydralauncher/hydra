import fs from "node:fs";
import path from "node:path";

import type { Game, SteamShortcut, SteamShortcutLinuxStatus } from "@types";
import { gamesSublevel, levelKeys } from "@main/level";
import {
  buildRunDeepLink,
  getHydraShortcutTarget,
} from "@main/helpers/shortcut-launch";
import { STEAM_LAUNCH_PARAM } from "@main/steam-launch/steam-env";
import {
  findCompatToolBlock,
  isHydraSteamShortcut,
  toUnsigned,
} from "./steam-shortcut-match";

export { isHydraSteamShortcut } from "./steam-shortcut-match";
import {
  getSteamLocation,
  getSteamShortcuts,
  getSteamUsersIds,
  writeSteamShortcuts,
} from "./steam";
import { logger } from "./logger";
import { updateGameRecord } from "./game-record-updater";

/** Deep link a Linux Steam shortcut starts: Hydra launches, Steam waits. */
export const getSteamShortcutDeepLink = (
  game: Pick<Game, "shop" | "objectId">
) => `${buildRunDeepLink(game.shop, game.objectId)}&${STEAM_LAUNCH_PARAM}=1`;

export const getSteamShortcutTarget = (game: Pick<Game, "shop" | "objectId">) =>
  getHydraShortcutTarget(getSteamShortcutDeepLink(game));

const unquote = (value: string | undefined) =>
  (value ?? "").trim().replace(/^"(.*)"$/, "$1");

const matchesGame = (shortcut: SteamShortcut, game: Game) => {
  if (
    game.steamShortcutAppId &&
    toUnsigned(shortcut.appid) === toUnsigned(game.steamShortcutAppId)
  )
    return true;
  if (isHydraSteamShortcut(shortcut, game)) return true;
  if (game.executablePath && unquote(shortcut.Exe) === game.executablePath)
    return true;
  return shortcut.appname === game.title;
};

const findGameShortcuts = async (game: Game) => {
  const result: {
    userId: number;
    shortcuts: SteamShortcut[];
    index: number;
  }[] = [];
  const userIds = await getSteamUsersIds();
  const shortcutsByUser = await Promise.all(
    userIds.map((userId) => getSteamShortcuts(userId).catch(() => []))
  );
  userIds.forEach((userId, userIndex) => {
    const shortcuts = shortcutsByUser[userIndex];
    shortcuts.forEach((shortcut, index) => {
      if (matchesGame(shortcut, game))
        result.push({ userId, shortcuts, index });
    });
  });
  return result;
};

export const isSteamRunning = () => {
  if (process.platform !== "linux") return false;
  try {
    return fs.readdirSync("/proc").some((entry) => {
      if (!/^\d+$/.test(entry)) return false;
      try {
        return (
          fs.readFileSync(path.join("/proc", entry, "comm"), "utf8").trim() ===
          "steam"
        );
      } catch {
        return false;
      }
    });
  } catch {
    return false;
  }
};

/* ---------------------- Steam Play tool forced on a shortcut ---------------------- */

const getSteamConfigPath = async () =>
  path.join(await getSteamLocation(), "config", "config.vdf");

export const getForcedCompatTool = async (appId: number) => {
  const content = await fs.promises
    .readFile(await getSteamConfigPath(), "utf8")
    .catch(() => null);
  if (!content) return null;
  return findCompatToolBlock(content, appId)?.name || null;
};

/** Steam rewrites config.vdf on exit, so this only works while it's closed. */
const removeForcedCompatTool = async (appId: number) => {
  if (isSteamRunning()) return false;
  const configPath = await getSteamConfigPath();
  const content = await fs.promises
    .readFile(configPath, "utf8")
    .catch(() => null);
  if (!content) return false;
  const block = findCompatToolBlock(content, appId);
  if (!block) return true;
  await fs.promises.copyFile(configPath, `${configPath}.hydra-backup`);
  await fs.promises.writeFile(
    configPath,
    content.slice(0, block.start) + content.slice(block.end)
  );
  return true;
};

const getGame = async (shop: Game["shop"], objectId: string) => {
  const game = await gamesSublevel.get(levelKeys.game(shop, objectId));
  if (!game) throw new Error("Game not found");
  return game;
};

/* ----------------------------------- API ----------------------------------- */

export const getSteamShortcutLinuxStatus = async (
  shop: Game["shop"],
  objectId: string
): Promise<SteamShortcutLinuxStatus> => {
  const game = await getGame(shop, objectId);
  const matches = await findGameShortcuts(game);
  const shortcut = matches[0] ? matches[0].shortcuts[matches[0].index] : null;
  const rawAppId = shortcut?.appid ?? game.steamShortcutAppId ?? null;
  const appId = rawAppId === null ? null : toUnsigned(rawAppId);

  return {
    exists: Boolean(shortcut),
    appId,
    launchesThroughHydra:
      matches.length > 0 &&
      matches.every(({ shortcuts, index }) =>
        isHydraSteamShortcut(shortcuts[index], game)
      ),
    forcedCompatTool: appId ? await getForcedCompatTool(appId) : null,
    steamRunning: isSteamRunning(),
  };
};

/**
 * Points existing Steam shortcuts for the game at Hydra. The appid stays the
 * same, so Steam keeps the artwork, playtime and controller layout.
 */
export const convertSteamShortcutToHydra = async (
  shop: Game["shop"],
  objectId: string
) => {
  const game = await getGame(shop, objectId);
  const matches = await findGameShortcuts(game);
  if (!matches.length) throw new Error("No Steam shortcut found for this game");

  const target = getSteamShortcutTarget(game);
  const byUser = new Map<number, SteamShortcut[]>();
  for (const { userId, shortcuts, index } of matches) {
    shortcuts[index] = {
      ...shortcuts[index],
      Exe: `"${target.executablePath}"`,
      StartDir: `"${path.dirname(target.executablePath)}"`,
      LaunchOptions: target.arguments,
    };
    byUser.set(userId, shortcuts);
  }
  await Promise.all(
    [...byUser].map(([userId, shortcuts]) =>
      writeSteamShortcuts(userId, shortcuts)
    )
  );

  const appId = matches[0].shortcuts[matches[0].index].appid;
  if (!game.steamShortcutAppId && appId) {
    await updateGameRecord(levelKeys.game(shop, objectId), {
      steamShortcutAppId: appId,
    });
  }

  let compatToolRemoved = true;
  if (appId && (await getForcedCompatTool(appId))) {
    compatToolRemoved = await removeForcedCompatTool(appId);
  }

  logger.info(
    "[steam-shortcut]",
    `Steam shortcut now starts the game through Hydra${
      compatToolRemoved
        ? ""
        : " (Steam still forces a compatibility tool on it)"
    }`,
    { objectId }
  );
  return { compatToolRemoved };
};
