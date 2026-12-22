import { useContext, useMemo } from "react";
import { userProfileContext } from "@renderer/context";
import { useAppSelector } from "@renderer/hooks";
import type { GameRunning, GameShop, UserProfile } from "@types";
import type { WidgetSettings } from "../layout/layout-document";
import { gameHero, gameIcon, gameKey } from "./game-art";
import { seedGameOf, useSeedGames, useWidgetSeed } from "./overview-seed";
import { useProfileGames } from "./use-profile-games";

export interface NowGame {
  game: { shop: GameShop; objectId: string; title: string };
  isLive: boolean;
  art: string | null;
  icon: string | null;
  playSeconds: number | null;
  sessionMillis: number | null;
  lastPlayed: Date | null;
}

const firstUrl = (...urls: (string | null | undefined)[]) =>
  urls.find((url) => Boolean(url?.trim())) ?? null;

const liveMillis = (
  running: GameRunning | null,
  profile: UserProfile | null
) => {
  if (running) return running.sessionDurationInMillis;
  const current = profile?.currentGame;
  return current ? current.sessionDurationInSeconds * 1000 : null;
};

export function useNowGame(
  widgetId?: string,
  settings?: WidgetSettings
): NowGame | null {
  const { userProfile, isMe } = useContext(userProfileContext);
  const gameRunning = useAppSelector((state) => state.gameRunning.gameRunning);
  const seed = useWidgetSeed(widgetId, settings, "now");
  const seedGames = useSeedGames();
  const seeded = seed ? seedGameOf(seedGames, seed.game) : null;
  const live = (isMe && gameRunning) || userProfile?.currentGame || null;
  const shown = live ?? userProfile?.recentGames[0] ?? null;
  const isCovered =
    seed !== null && (!shown || (seeded && gameKey(seeded) === gameKey(shown)));
  const games = useProfileGames(!isCovered);

  return useMemo(() => {
    const recent = userProfile?.recentGames[0] ?? null;
    const game = live ?? recent;
    if (!game) return null;

    const sessionMillis = liveMillis(isMe ? gameRunning : null, userProfile);

    const owned =
      (seeded && gameKey(seeded) === gameKey(game) ? seeded : null) ??
      games.find((candidate) => gameKey(candidate) === gameKey(game)) ??
      null;

    return {
      game,
      isLive: Boolean(live),
      art: firstUrl(
        owned && gameHero(owned),
        "libraryHeroImageUrl" in game ? game.libraryHeroImageUrl : null
      ),
      icon: firstUrl(
        owned && gameIcon(owned),
        "customIconUrl" in game ? game.customIconUrl : null,
        game.iconUrl
      ),
      sessionMillis,
      playSeconds: owned?.playTimeInSeconds ?? null,
      lastPlayed: owned?.lastTimePlayed ? new Date(owned.lastTimePlayed) : null,
    };
  }, [games, gameRunning, isMe, live, seeded, userProfile]);
}
