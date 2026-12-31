import { useContext, useEffect, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { logger } from "@renderer/logger";
import {
  loadGameArtwork,
  type FavArtOption,
} from "../profile-widgets/widgets/use-game-artwork";
import {
  useWidgetLibrary,
  type WidgetLibraryGame,
} from "../profile-widgets/widgets/use-widget-library";

const TOP_PLAYED = 20;
const MAX_TRIED = 9;
const ART_LIMIT = 3;
export const GAME_BANNERS = 3;

export interface GameBanner {
  title: string;
  art: FavArtOption;
}

let cached: { userId: string; banners: GameBanner[] } | null = null;

const shuffle = <T>(items: readonly T[]) => {
  const copy = [...items];
  for (let index = copy.length - 1; index > 0; index--) {
    const other = Math.floor(Math.random() * (index + 1));
    [copy[index], copy[other]] = [copy[other], copy[index]];
  }
  return copy;
};

const loadBanner = async (
  game: WidgetLibraryGame
): Promise<GameBanner | null> => {
  try {
    const [art] = await loadGameArtwork(game, "heroes", ART_LIMIT);
    return art ? { title: game.title, art } : null;
  } catch (error) {
    logger.error("Failed to load game artwork", error);
    return null;
  }
};

const loadBanners = async (library: readonly WidgetLibraryGame[]) => {
  const games = shuffle(
    [...library]
      .sort((a, b) => b.playTimeInSeconds - a.playTimeInSeconds)
      .slice(0, TOP_PLAYED)
  ).slice(0, MAX_TRIED);
  const banners: GameBanner[] = [];
  while (banners.length < GAME_BANNERS && games.length > 0) {
    const batch = games.splice(0, GAME_BANNERS - banners.length);
    const found = await Promise.all(batch.map(loadBanner));
    banners.push(...found.filter((banner) => banner !== null));
  }
  return banners;
};

export function useGameBanners(): GameBanner[] | null {
  const { userProfile } = useContext(userProfileContext);
  const userId = userProfile?.id;
  const library = useWidgetLibrary(true);
  const [banners, setBanners] = useState<GameBanner[] | null>(null);

  useEffect(() => {
    if (!userId || !library) return undefined;
    if (cached?.userId === userId) {
      setBanners(cached.banners);
      return undefined;
    }
    let cancelled = false;
    loadBanners(library)
      .then((found) => {
        if (cancelled) return;
        if (found.length > 0) cached = { userId, banners: found };
        setBanners(found);
      })
      .catch((error) => {
        logger.error("Failed to load game banners", error);
        if (!cancelled) setBanners([]);
      });
    return () => {
      cancelled = true;
    };
  }, [library, userId]);

  return banners;
}
