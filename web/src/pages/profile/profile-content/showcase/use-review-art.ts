import { useCallback, useContext, useEffect, useMemo, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { resolveImageSource } from "@renderer/helpers";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { ShopAssets, UserGame } from "@types";
import { peekOverview } from "../../profile-widgets/layout/overview-api";
import { gameKey } from "../../profile-widgets/widgets/game-art";
import { useProfileGames } from "../../profile-widgets/widgets/use-profile-games";
import { useWidgetLibrary } from "../../profile-widgets/widgets/use-widget-library";
import type { UserReview } from "../use-profile-reviews";

const LIBRARY_PAGE_SIZE = 100;
const MAX_SINGLE_REQUESTS = 3;

export interface ReviewArtSource {
  url: string;
  isIcon: boolean;
}

type ReviewGame = UserReview["game"];
type ImageUrls = readonly (string | null | undefined)[];

const resolveSources = (urls: ImageUrls, isIcon: boolean): ReviewArtSource[] =>
  urls.flatMap((url) => {
    const resolved = url?.trim() ? resolveImageSource(url.trim()) : null;
    return resolved ? [{ url: resolved, isIcon }] : [];
  });

const toSources = (wide: ImageUrls, icons: ImageUrls) => [
  ...resolveSources(wide, false),
  ...resolveSources(icons, true),
];

const sourcesOfOwnedGame = (owned: UserGame, game: ReviewGame) =>
  toSources(
    [
      owned.customLibraryImageUrl,
      owned.libraryImageUrl,
      owned.customLibraryHeroImageUrl,
      owned.libraryHeroImageUrl,
    ],
    [owned.customIconUrl, owned.iconUrl, game.iconUrl]
  );

const sourcesOfAssets = (assets: ShopAssets | null, game: ReviewGame) =>
  toSources(
    [assets?.libraryImageUrl, assets?.libraryHeroImageUrl],
    [assets?.iconUrl, game.iconUrl]
  );

export function useReviewArt(reviews: readonly UserReview[]) {
  const { userProfile, userStats, isLoadingLibraryGames } =
    useContext(userProfileContext);
  const userId = userProfile?.id;
  const loadedGames = useProfileGames(false);
  const [seenGames, setSeenGames] = useState<ReadonlyMap<string, ReviewGame>>(
    new Map()
  );
  const [assets, setAssets] = useState<ReadonlyMap<string, ShopAssets | null>>(
    new Map()
  );
  const [requestedAssets] = useState(() => new Set<string>());

  const knownGames = useMemo(() => {
    const overviewGames = userId ? peekOverview(userId)?.games : null;
    return new Map(
      [...Object.values(overviewGames ?? {}), ...loadedGames].map((game) => [
        gameKey(game),
        game,
      ])
    );
  }, [loadedGames, userId]);

  const missingCount = useMemo(
    () =>
      new Set(
        reviews
          .map((review) => gameKey(review.game))
          .filter((key) => !knownGames.has(key))
      ).size,
    [knownGames, reviews]
  );
  const libraryPages = Math.ceil(
    (userStats?.libraryCount ?? 0) / LIBRARY_PAGE_SIZE
  );
  const hasSeenMissing = [...seenGames.keys()].some(
    (key) => !knownGames.has(key)
  );
  const needsLibrary =
    !isLoadingLibraryGames &&
    hasSeenMissing &&
    missingCount > Math.max(MAX_SINGLE_REQUESTS, libraryPages);
  const library = useWidgetLibrary(needsLibrary);
  const libraryGames = useMemo(
    () => new Map((library ?? []).map((game) => [gameKey(game), game])),
    [library]
  );
  const isWaiting = isLoadingLibraryGames || (needsLibrary && !library);

  useEffect(() => {
    if (isWaiting) return;

    for (const [key, game] of seenGames) {
      if (knownGames.has(key) || libraryGames.has(key)) continue;
      if (requestedAssets.has(key)) continue;
      requestedAssets.add(key);

      void bridge
        .getGameAssets(game.objectId, game.shop)
        .catch((error) => {
          logger.error("Failed to load the art of a reviewed game", error);
          return null;
        })
        .then((result) =>
          setAssets((current) => new Map(current).set(key, result))
        );
    }
  }, [isWaiting, knownGames, libraryGames, requestedAssets, seenGames]);

  const markSeen = useCallback((game: ReviewGame) => {
    const key = gameKey(game);
    setSeenGames((current) =>
      current.has(key) ? current : new Map(current).set(key, game)
    );
  }, []);

  const getArt = (game: ReviewGame): ReviewArtSource[] | null => {
    const key = gameKey(game);
    if (!seenGames.has(key)) return null;

    const owned = knownGames.get(key) ?? libraryGames.get(key);
    if (owned) return sourcesOfOwnedGame(owned, game);

    const loaded = assets.get(key);
    return loaded === undefined ? null : sourcesOfAssets(loaded, game);
  };

  return { getArt, markSeen };
}
