import { createContext, useCallback, useEffect, useRef, useState } from "react";

import { setHeaderTitle } from "@renderer/features";
import { levelDBService } from "@renderer/services/leveldb.service";
import { ensureArray } from "@renderer/helpers";
import { logger } from "@renderer/logger";
import { orderBy } from "lodash-es";
import {
  useAppDispatch,
  useAppSelector,
  useFeature,
  useLibraryGamePresentation,
  useUserDetails,
} from "@renderer/hooks";

import type {
  DownloadSource,
  GameRepack,
  GameShop,
  GameStats,
  LibraryGame,
  ShopDetailsWithAssets,
  UserAchievement,
} from "@types";

import { useTranslation } from "react-i18next";
import { useLocation, useNavigate } from "react-router";
import {
  GameDetailsContext,
  GameOptionsCategoryId,
} from "./game-details.context.types";
import {
  applyHosterAvailability,
  fetchHosterAvailability,
  filterDownloadableRepacks,
  SteamContentDescriptor,
} from "@shared";

import { bridge } from "@renderer/platform";
export const gameDetailsContext = createContext<GameDetailsContext>({
  game: null,
  downloadGame: null,
  presentation: null,
  catalogueGame: { shop: "steam", objectId: "" },
  shopDetails: null,
  repacks: [],
  shop: "steam",
  gameTitle: "",
  isLoading: false,
  objectId: undefined,
  showRepacksModal: false,
  showGameOptionsModal: false,
  gameOptionsInitialCategory: "general",
  stats: null,
  achievements: null,
  hasNSFWContentBlocked: false,
  lastDownloadedOption: null,
  isTransferring: false,
  transferProgress: 0,
  selectGameExecutable: async () => null,
  updateGame: async () => {},
  refreshGameDetails: async () => {},
  setShowGameOptionsModal: () => {},
  setGameOptionsInitialCategory: () => {},
  setShowRepacksModal: () => {},
  setHasNSFWContentBlocked: () => {},
  cancelTransfer: () => {},
});

const { Provider } = gameDetailsContext;
export const { Consumer: GameDetailsContextConsumer } = gameDetailsContext;

export interface GameDetailsContextProps {
  children: React.ReactNode;
  objectId: string;
  gameTitle: string;
  shop: GameShop;
  syncHeaderTitle?: boolean;
  lockAchievementIdentity?: boolean;
}

export function GameDetailsContextProvider({
  children,
  objectId,
  gameTitle,
  shop,
  syncHeaderTitle = true,
  lockAchievementIdentity = false,
}: Readonly<GameDetailsContextProps>) {
  const [shopDetails, setShopDetails] = useState<ShopDetailsWithAssets | null>(
    null
  );
  const [achievements, setAchievements] = useState<UserAchievement[] | null>(
    null
  );
  const [game, setGame] = useState<LibraryGame | null>(null);
  const [hasNSFWContentBlocked, setHasNSFWContentBlocked] = useState(false);
  const abortControllerRef = useRef<AbortController | null>(null);
  const achievementUpdateCountRef = useRef(0);
  const isTransferring = false;
  const transferProgress = 0;

  const [stats, setStats] = useState<GameStats | null>(null);

  const [isLoading, setIsLoading] = useState(true);
  const [showRepacksModal, setShowRepacksModal] = useState(false);
  const [showGameOptionsModal, setShowGameOptionsModal] = useState(false);
  const [gameOptionsInitialCategory, setGameOptionsInitialCategory] =
    useState<GameOptionsCategoryId>("general");
  const [repacks, setRepacks] = useState<GameRepack[]>([]);

  const { i18n } = useTranslation("game_details");
  const location = useLocation();
  const navigate = useNavigate();

  // Drops a one-shot request (open repacks, open options) from the history
  // entry, so going back to this page does not open it again.
  const clearLocationRequest = useCallback(() => {
    navigate(`${location.pathname}${location.search}${location.hash}`, {
      replace: true,
    });
  }, [navigate, location.pathname, location.search, location.hash]);

  const dispatch = useAppDispatch();

  const { userDetails } = useUserDetails();
  const { isFeatureEnabled, Feature } = useFeature();
  const multipartHosterDownloads = isFeatureEnabled(
    Feature.MultipartHosterDownloads
  );

  const userPreferences = useAppSelector(
    (state) => state.userPreferences.value
  );
  const presentation = useLibraryGamePresentation({ shop, objectId }, game);
  const downloadGame = presentation?.downloadGame ?? game;
  const operationalShop = presentation?.operationalGame.shop ?? shop;
  const operationalObjectId =
    presentation?.operationalGame.objectId ?? objectId;
  const catalogueShop =
    presentation?.catalogueGame.shop ?? game?.catalogueGame?.shop ?? shop;
  const catalogueObjectId =
    presentation?.catalogueGame.objectId ??
    game?.catalogueGame?.objectId ??
    objectId;
  const gameRequestId = useRef(0);
  const achievementShop = lockAchievementIdentity
    ? shop
    : (presentation?.achievementGame?.shop ?? operationalShop);
  const achievementObjectId = lockAchievementIdentity
    ? objectId
    : (presentation?.achievementGame?.objectId ?? operationalObjectId);

  const updateGame = useCallback(async () => {
    const requestId = ++gameRequestId.current;
    return bridge
      .getGameByObjectId(operationalShop, operationalObjectId)
      .then((result) => {
        if (requestId === gameRequestId.current) setGame(result);
      });
  }, [operationalShop, operationalObjectId]);

  const fetchGameDetails = useCallback(async () => {
    if (abortControllerRef.current) abortControllerRef.current.abort();
    const abortController = new AbortController();
    abortControllerRef.current = abortController;

    const shopDetailsPromise = bridge
      .getGameShopDetails(catalogueObjectId, catalogueShop, i18n.language, {
        artworkIdentity: {
          shop: operationalShop,
          objectId: operationalObjectId,
        },
      })
      .then((result) => {
        if (abortController.signal.aborted) return;

        setShopDetails(result);

        if (
          result?.content_descriptors.ids.includes(
            SteamContentDescriptor.AdultOnlySexualContent
          ) &&
          !userPreferences?.disableNsfwAlert
        ) {
          setHasNSFWContentBlocked(true);
        }

        if (result?.assets) {
          setIsLoading(false);
        }

        if (userDetails && shop !== "custom") {
          const achievementUpdateCount = achievementUpdateCountRef.current;
          const isStaleAchievementResult = () =>
            abortController.signal.aborted ||
            achievementUpdateCount !== achievementUpdateCountRef.current;
          // The browser has no local achievement files: unlocks come from
          // the account only.
          bridge
            .getUnlockedAchievements(achievementObjectId, achievementShop)
            .then((achievements) => {
              if (isStaleAchievementResult()) return;
              setAchievements(achievements ?? []);
            })
            .catch(() => {
              if (!isStaleAchievementResult()) setAchievements([]);
            });
        }
      });

    if (shop !== "custom") {
      void bridge
        .getGameStats(catalogueObjectId, catalogueShop)
        .then((result) => {
          if (abortController.signal.aborted) return;
          setStats(result);
        })
        .catch(() => {
          if (abortController.signal.aborted) return;
          setStats(null);
        });
    }

    const assetsPromise = bridge.getGameAssets(
      catalogueObjectId,
      catalogueShop,
      {
        artworkIdentity: {
          shop: operationalShop,
          objectId: operationalObjectId,
        },
      }
    );

    Promise.all([shopDetailsPromise, assetsPromise])
      .then(([_, assets]) => {
        if (assets) {
          if (abortController.signal.aborted) return;
          setShopDetails((prev) => {
            if (!prev) return null;
            return {
              ...prev,
              assets,
            };
          });
        }
      })
      .finally(() => {
        if (abortController.signal.aborted) return;
        setIsLoading(false);
      });
  }, [
    i18n.language,
    objectId,
    shop,
    catalogueShop,
    catalogueObjectId,
    operationalShop,
    operationalObjectId,
    achievementShop,
    achievementObjectId,
    userDetails,
    userPreferences?.disableNsfwAlert,
    userPreferences?.retroAchievementsWebApiKey,
  ]);

  const refreshGameDetails = useCallback(async () => {
    await Promise.all([updateGame(), fetchGameDetails()]);
  }, [fetchGameDetails, updateGame]);

  useEffect(() => {
    gameRequestId.current += 1;
    setShopDetails(null);
    setGame(null);
    setIsLoading(true);
    setAchievements(null);
    setGameOptionsInitialCategory("general");
    if (syncHeaderTitle) dispatch(setHeaderTitle(gameTitle));
    refreshGameDetails().catch(() => {});
  }, [
    objectId,
    shop,
    gameTitle,
    syncHeaderTitle,
    dispatch,
    refreshGameDetails,
  ]);

  useEffect(() => {
    const state =
      (location && (location.state as Record<string, unknown>)) || {};
    if (state.openRepacks) {
      setShowRepacksModal(true);
      clearLocationRequest();
    }
  }, [location, clearLocationRequest]);

  useEffect(() => {
    const title = presentation?.title ?? game?.title;
    if (syncHeaderTitle && title) {
      dispatch(setHeaderTitle(title));
    }
  }, [presentation?.title, game?.title, syncHeaderTitle, dispatch]);

  useEffect(() => {
    const unsubscribe = bridge.onLibraryBatchComplete(() => {
      refreshGameDetails().catch(() => {});
    });

    return () => {
      unsubscribe();
    };
  }, [refreshGameDetails]);

  useEffect(() => {
    const handler = (ev: Event) => {
      try {
        const detail = (ev as CustomEvent).detail || {};
        if (
          detail.objectId &&
          (detail.objectId === objectId ||
            (detail.objectId === operationalObjectId &&
              (!detail.shop || detail.shop === operationalShop)))
        ) {
          setShowRepacksModal(true);
        }
      } catch (e) {
        void e;
      }
    };

    window.addEventListener("hydra:openRepacks", handler as EventListener);

    return () => {
      window.removeEventListener("hydra:openRepacks", handler as EventListener);
    };
  }, [objectId, operationalObjectId, operationalShop]);

  useEffect(() => {
    const handler = (ev: Event) => {
      try {
        const detail = (ev as CustomEvent).detail || {};
        if (
          detail.objectId &&
          (detail.objectId === objectId ||
            (detail.objectId === operationalObjectId &&
              (!detail.shop || detail.shop === operationalShop)))
        ) {
          setGameOptionsInitialCategory("general");
          setShowGameOptionsModal(true);
        }
      } catch (e) {
        void e;
      }
    };

    window.addEventListener("hydra:openGameOptions", handler as EventListener);

    return () => {
      window.removeEventListener(
        "hydra:openGameOptions",
        handler as EventListener
      );
    };
  }, [objectId, operationalObjectId, operationalShop]);

  useEffect(() => {
    const state =
      (location && (location.state as Record<string, unknown>)) || {};
    if (state.openGameOptions) {
      setGameOptionsInitialCategory("general");
      setShowGameOptionsModal(true);
      clearLocationRequest();
    }
  }, [location, clearLocationRequest]);

  useEffect(() => {
    if (shop === "custom") return;

    let cancelled = false;

    const fetchDownloadSources = async () => {
      try {
        const sourcesRaw = (await levelDBService.values(
          "downloadSources"
        )) as DownloadSource[];
        const sources = orderBy(sourcesRaw, "createdAt", "desc");

        const params = {
          take: 100,
          skip: 0,
          downloadSourceIds: sources.map((source) => source.id),
        };

        const downloads = await bridge.hydraApi.get<GameRepack[]>(
          `/games/${catalogueShop}/${catalogueObjectId}/download-sources`,
          {
            params,
            needsAuth: false,
          }
        );

        if (cancelled) return;

        const downloadOptions = filterDownloadableRepacks(
          ensureArray<GameRepack>(
            downloads,
            `/games/${catalogueShop}/${catalogueObjectId}/download-sources`
          ),
          multipartHosterDownloads
        );

        setRepacks(downloadOptions);

        const results = await fetchHosterAvailability(
          downloadOptions,
          (url, data) => bridge.hydraApi.post(url, { data, needsAuth: false })
        );

        if (cancelled || results.length === 0) return;

        setRepacks(applyHosterAvailability(downloadOptions, results));
      } catch (error) {
        logger.error("Failed to fetch download sources:", error);
      }
    };

    fetchDownloadSources();

    return () => {
      cancelled = true;
    };
  }, [shop, catalogueShop, catalogueObjectId, multipartHosterDownloads]);

  // Executables and transfers belong to the desktop app; the browser never
  // runs a game, so there is no running state either.
  const selectGameExecutable = async () => null;
  const cancelTransfer = () => {};

  return (
    <Provider
      value={{
        game,
        downloadGame,
        presentation: presentation ?? null,
        catalogueGame: { shop: catalogueShop, objectId: catalogueObjectId },
        shopDetails,
        shop: lockAchievementIdentity ? achievementShop : operationalShop,
        repacks,
        gameTitle: presentation?.title ?? shopDetails?.name ?? gameTitle,
        isLoading,
        objectId: lockAchievementIdentity
          ? achievementObjectId
          : operationalObjectId,
        showGameOptionsModal,
        gameOptionsInitialCategory,
        showRepacksModal,
        stats,
        achievements,
        hasNSFWContentBlocked,
        lastDownloadedOption: null,
        isTransferring,
        transferProgress,
        setHasNSFWContentBlocked,
        selectGameExecutable,
        updateGame,
        refreshGameDetails,
        setShowRepacksModal,
        setShowGameOptionsModal,
        setGameOptionsInitialCategory,
        cancelTransfer,
      }}
    >
      {children}
    </Provider>
  );
}
