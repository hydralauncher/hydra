import {
  appendProfileLibraryFilterParams,
  darkenColor,
  ensureArray,
  getProfileLibraryFilter,
  readStoredProfilePlatform,
  readStoredProfileSort,
  readStoredSouvenirSort,
  withCustomGames,
  type ProfileLibraryFilter,
} from "@renderer/helpers";
import { useAppSelector, useToast } from "@renderer/hooks";
import { Feature, isFeatureCached } from "@renderer/hooks/use-feature";
import { logger } from "@renderer/logger";
import type {
  Badge,
  ProfileSouvenir,
  SouvenirsHiddenReason,
  SouvenirsResponse,
  SouvenirSort,
  UserProfile,
  UserStats,
  UserGame,
  UserLibraryResponse,
} from "@types";
import {
  SOUVENIRS_PAGE_SIZE,
  buildUserSouvenirsPath,
  getSouvenirKey,
  normalizeProfileSouvenir,
} from "@shared";
import { average } from "color.js";

import {
  createContext,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";

import { bridge } from "@renderer/platform";
import { sharedRequest } from "@renderer/helpers/shared-request";
import { prefetchOverview } from "@renderer/pages/profile/profile-widgets/layout/overview-api";
import { mergeSouvenirsPage, refreshSouvenirs } from "./merge-souvenirs";
import {
  requestUserProfile,
  takePrefetchedUserProfile,
} from "./profile-prefetch";

export interface SouvenirsRequestOptions {
  keepLoaded?: boolean;
  take?: number;
  keepOnFailure?: boolean;
}

export interface UserProfileContext {
  userProfile: UserProfile | null;
  heroBackground: string;
  /* Indicates if the current user is viewing their own profile */
  isMe: boolean;
  userStats: UserStats | null;
  getUserProfile: () => Promise<void>;
  isProfileOpen: () => boolean;
  getUserStats: (
    filter?: ProfileLibraryFilter,
    onlyIfStale?: boolean
  ) => Promise<void>;
  getUserLibraryGames: (
    sortBy?: string,
    reset?: boolean,
    filter?: ProfileLibraryFilter,
    onlyIfStale?: boolean
  ) => Promise<void>;
  loadMoreLibraryGames: (
    sortBy?: string,
    filter?: ProfileLibraryFilter
  ) => Promise<boolean>;
  setSelectedBackgroundImage: React.Dispatch<React.SetStateAction<string>>;
  backgroundImage: string;
  isLoadingUserStats: boolean;
  badges: Badge[];
  libraryGames: UserGame[];
  pinnedGames: UserGame[];
  customGamesCount: number;
  hasMoreLibraryGames: boolean;
  isLoadingLibraryGames: boolean;
  hasLoadedLibraryGames: boolean;
  hasLibraryFailed: boolean;
  souvenirs: ProfileSouvenir[];
  souvenirsTotal: number;
  hasReachedSouvenirLimit: boolean;
  souvenirsHiddenReason: SouvenirsHiddenReason;
  hasMoreSouvenirs: boolean;
  isLoadingSouvenirs: boolean;
  hasSouvenirsFailed: boolean;
  hasMoreSouvenirsFailed: boolean;
  loadedSouvenirsSortBy: SouvenirSort | null;
  getUserSouvenirs: (
    sortBy?: SouvenirSort,
    options?: SouvenirsRequestOptions
  ) => Promise<boolean>;
  loadMoreSouvenirs: (sortBy?: SouvenirSort, take?: number) => Promise<boolean>;
  updateSouvenir: (
    souvenirId: string,
    update: Partial<ProfileSouvenir>
  ) => void;
  removeSouvenir: (souvenirId: string) => Promise<void>;
  loadedLibrarySortBy: string | null;
}

export const DEFAULT_USER_PROFILE_BACKGROUND = "#151515B3";

const LIBRARY_REQUEST_TIMEOUT_MS = 15_000;
const PROFILE_LIBRARY_PAGE_SIZE = 48;
const SOUVENIRS_MAX_TAKE = 100;

const requestLibraryPage = (url: string) =>
  sharedRequest(`library:${url}`, () =>
    bridge.hydraApi.get<UserLibraryResponse>(url, {
      needsAuth: false,
      timeout: LIBRARY_REQUEST_TIMEOUT_MS,
    })
  );

const fetchLibraryPage = (url: string) =>
  requestLibraryPage(url).catch(() => requestLibraryPage(url));

export const userProfileContext = createContext<UserProfileContext>({
  userProfile: null,
  heroBackground: DEFAULT_USER_PROFILE_BACKGROUND,
  isMe: false,
  userStats: null,
  getUserProfile: async () => {},
  isProfileOpen: () => false,
  getUserStats: async (
    _filter?: ProfileLibraryFilter,
    _onlyIfStale?: boolean
  ) => {},
  getUserLibraryGames: async (
    _sortBy?: string,
    _reset?: boolean,
    _filter?: ProfileLibraryFilter,
    _onlyIfStale?: boolean
  ) => {},
  loadMoreLibraryGames: async (
    _sortBy?: string,
    _filter?: ProfileLibraryFilter
  ) => false,
  setSelectedBackgroundImage: () => {},
  backgroundImage: "",
  isLoadingUserStats: false,
  badges: [],
  libraryGames: [],
  pinnedGames: [],
  customGamesCount: 0,
  hasMoreLibraryGames: false,
  isLoadingLibraryGames: false,
  hasLoadedLibraryGames: false,
  hasLibraryFailed: false,
  souvenirs: [],
  souvenirsTotal: 0,
  hasReachedSouvenirLimit: false,
  souvenirsHiddenReason: null,
  hasMoreSouvenirs: false,
  isLoadingSouvenirs: false,
  hasSouvenirsFailed: false,
  hasMoreSouvenirsFailed: false,
  loadedSouvenirsSortBy: null,
  getUserSouvenirs: async () => false,
  loadMoreSouvenirs: async () => false,
  updateSouvenir: () => {},
  removeSouvenir: async () => {},
  loadedLibrarySortBy: null,
});

const { Provider } = userProfileContext;
export const { Consumer: UserProfileContextConsumer } = userProfileContext;

const DEFAULT_PROFILE_LIBRARY_FILTER = getProfileLibraryFilter("all");

export interface UserProfileContextProviderProps {
  children: React.ReactNode;
  userId: string;
}

export function UserProfileContextProvider({
  children,
  userId,
}: Readonly<UserProfileContextProviderProps>) {
  const { userDetails } = useAppSelector((state) => state.userDetails);
  const authUserId = userDetails?.id;

  const [userStats, setUserStats] = useState<UserStats | null>(null);
  const [isLoadingUserStats, setIsLoadingUserStats] = useState(true);

  const [userProfile, setUserProfile] = useState<UserProfile | null>(null);
  const [libraryGames, setLibraryGames] = useState<UserGame[]>([]);
  const [pinnedGames, setPinnedGames] = useState<UserGame[]>([]);
  const [customGamesCount, setCustomGamesCount] = useState(0);
  const [badges, setBadges] = useState<Badge[]>([]);
  const [heroBackground, setHeroBackground] = useState(
    DEFAULT_USER_PROFILE_BACKGROUND
  );
  const [selectedBackgroundImage, setSelectedBackgroundImage] = useState("");
  const [libraryPage, setLibraryPage] = useState(0);
  const [hasMoreLibraryGames, setHasMoreLibraryGames] = useState(true);
  const [isLoadingLibraryGames, setIsLoadingLibraryGames] = useState(false);
  const [hasLoadedLibraryGames, setHasLoadedLibraryGames] = useState(false);
  const [hasLibraryFailed, setHasLibraryFailed] = useState(false);
  const [souvenirs, setSouvenirs] = useState<ProfileSouvenir[]>([]);
  const [souvenirsTotal, setSouvenirsTotal] = useState(0);
  const [hasReachedSouvenirLimit, setHasReachedSouvenirLimit] = useState(false);
  const [souvenirsHiddenReason, setSouvenirsHiddenReason] =
    useState<SouvenirsHiddenReason>(null);
  const [isLoadingSouvenirs, setIsLoadingSouvenirs] = useState(false);
  const [hasSouvenirsFailed, setHasSouvenirsFailed] = useState(false);
  const [hasMoreSouvenirsFailed, setHasMoreSouvenirsFailed] = useState(false);
  const [loadedSouvenirsSortBy, setLoadedSouvenirsSortBy] =
    useState<SouvenirSort | null>(null);
  const [unconfirmedSouvenirsCount, setUnconfirmedSouvenirsCount] = useState(0);
  const loadedSouvenirs = {
    souvenirs,
    total: souvenirsTotal,
    unconfirmedCount: unconfirmedSouvenirsCount,
    sortBy: loadedSouvenirsSortBy,
  };
  const loadedSouvenirsRef = useRef(loadedSouvenirs);
  loadedSouvenirsRef.current = loadedSouvenirs;
  const lastSouvenirsRequestRef = useRef<{
    sortBy: SouvenirSort;
    options?: SouvenirsRequestOptions;
  } | null>(null);
  const souvenirRequestIdRef = useRef(0);
  const [loadedLibrarySortBy, setLoadedLibrarySortBy] = useState<string | null>(
    null
  );
  const previousUserIdRef = useRef(userId);
  const openUserIdRef = useRef<string | null>(null);
  const userStatsRequestIdRef = useRef(0);
  const libraryRequestIdRef = useRef(0);
  const requestedStatsUrlRef = useRef<string | null>(null);
  const requestedLibraryUrlRef = useRef<string | null>(null);

  const isMe = !!userDetails && userDetails.id === userProfile?.id;

  const getHeroBackgroundFromImageUrl = async (imageUrl: string) => {
    const output = await average(imageUrl, { amount: 1, format: "hex" });

    return `linear-gradient(135deg, ${darkenColor(output as string, 0.5)}, ${darkenColor(output as string, 0.6, 0.5)})`;
  };

  const getBackgroundImageUrl = () => {
    if (selectedBackgroundImage && isMe) return selectedBackgroundImage;
    if (userProfile?.backgroundImageUrl) return userProfile.backgroundImageUrl;

    return "";
  };

  const { t, i18n } = useTranslation("user_profile");

  const { showErrorToast } = useToast();
  const navigate = useNavigate();

  const getUserStats = useCallback(
    async (filter = DEFAULT_PROFILE_LIBRARY_FILTER, onlyIfStale = false) => {
      const params = new URLSearchParams();
      appendProfileLibraryFilterParams(params, filter);
      const url = `/users/${userId}/stats?${params.toString()}`;

      if (onlyIfStale && requestedStatsUrlRef.current === url) return;
      requestedStatsUrlRef.current = url;

      const requestId = ++userStatsRequestIdRef.current;
      setIsLoadingUserStats(true);

      sharedRequest(`stats:${url}`, () =>
        bridge.hydraApi.get<UserStats>(url, { needsAuth: false })
      )
        .then((stats) => {
          if (requestId !== userStatsRequestIdRef.current) return;

          setUserStats(stats);
          setIsLoadingUserStats(false);
        })
        .catch(() => {
          if (requestId === userStatsRequestIdRef.current) {
            setIsLoadingUserStats(false);
          }
          if (requestedStatsUrlRef.current === url) {
            requestedStatsUrlRef.current = null;
          }
        });
    },
    [userId]
  );

  const getUserLibraryGames = useCallback(
    async (
      sortBy?: string,
      reset = true,
      filter = DEFAULT_PROFILE_LIBRARY_FILTER,
      onlyIfStale = false
    ) => {
      if (reset) {
        const resetParams = new URLSearchParams();
        resetParams.append("take", String(PROFILE_LIBRARY_PAGE_SIZE));
        resetParams.append("skip", "0");
        appendProfileLibraryFilterParams(resetParams, withCustomGames(filter));
        if (sortBy) resetParams.append("sortBy", sortBy);
        const resetUrl = `/users/${userId}/library?${resetParams.toString()}`;
        if (onlyIfStale && requestedLibraryUrlRef.current === resetUrl) return;
        requestedLibraryUrlRef.current = resetUrl;
      }

      const requestId = reset
        ? ++libraryRequestIdRef.current
        : libraryRequestIdRef.current;
      const isCurrentRequest = () => requestId === libraryRequestIdRef.current;

      if (reset) {
        setLibraryPage(0);
        setHasMoreLibraryGames(true);
        setIsLoadingLibraryGames(true);
        setHasLibraryFailed(false);
      }

      try {
        const params = new URLSearchParams();
        params.append("take", String(PROFILE_LIBRARY_PAGE_SIZE));
        params.append("skip", "0");
        appendProfileLibraryFilterParams(params, withCustomGames(filter));
        if (sortBy) {
          params.append("sortBy", sortBy);
        }

        const url = `/users/${userId}/library?${params.toString()}`;

        const response = await fetchLibraryPage(url);

        if (!isCurrentRequest()) return;

        if (reset) {
          setLoadedLibrarySortBy(sortBy ?? null);
        }

        if (response) {
          setLibraryGames(response.library);
          setPinnedGames(response.pinnedGames);
          setCustomGamesCount(response.customGamesCount ?? 0);
          setHasMoreLibraryGames(
            response.library.length === PROFILE_LIBRARY_PAGE_SIZE
          );
        } else {
          setLibraryGames([]);
          setPinnedGames([]);
          setHasMoreLibraryGames(false);
        }
      } catch (error) {
        if (!isCurrentRequest()) return;
        if (reset) requestedLibraryUrlRef.current = null;
        setLibraryGames([]);
        setPinnedGames([]);
        setHasMoreLibraryGames(false);
        setHasLibraryFailed(true);
      } finally {
        if (isCurrentRequest()) {
          setIsLoadingLibraryGames(false);
          if (reset) setHasLoadedLibraryGames(true);
        }
      }
    },
    [userId]
  );

  const loadMoreLibraryGames = useCallback(
    async (
      sortBy?: string,
      filter = DEFAULT_PROFILE_LIBRARY_FILTER
    ): Promise<boolean> => {
      if (isLoadingLibraryGames || !hasMoreLibraryGames) {
        return false;
      }

      const requestId = libraryRequestIdRef.current;
      const isCurrentRequest = () => requestId === libraryRequestIdRef.current;

      setIsLoadingLibraryGames(true);
      try {
        const nextPage = libraryPage + 1;
        const params = new URLSearchParams();
        params.append("take", String(PROFILE_LIBRARY_PAGE_SIZE));
        params.append("skip", String(nextPage * PROFILE_LIBRARY_PAGE_SIZE));
        appendProfileLibraryFilterParams(params, withCustomGames(filter));
        if (sortBy) {
          params.append("sortBy", sortBy);
        }

        const url = `/users/${userId}/library?${params.toString()}`;

        const response = await fetchLibraryPage(url);

        if (!isCurrentRequest()) return false;

        if (response && response.library.length > 0) {
          setLibraryGames((prev) => {
            const existingIds = new Set(prev.map((game) => game.objectId));
            const newGames = response.library.filter(
              (game) => !existingIds.has(game.objectId)
            );
            return [...prev, ...newGames];
          });
          setLibraryPage(nextPage);
          setHasMoreLibraryGames(
            response.library.length === PROFILE_LIBRARY_PAGE_SIZE
          );
          return true;
        } else {
          setHasMoreLibraryGames(false);
          return false;
        }
      } catch (error) {
        if (isCurrentRequest()) setHasMoreLibraryGames(false);
        return false;
      } finally {
        if (isCurrentRequest()) setIsLoadingLibraryGames(false);
      }
    },
    [userId, libraryPage, hasMoreLibraryGames, isLoadingLibraryGames]
  );

  const fetchSouvenirsPage = useCallback(
    async (sortBy: SouvenirSort, skip: number, take?: number) => {
      const language = i18n.language.split("-")[0];
      const path = buildUserSouvenirsPath({
        userId,
        skip,
        take,
        sortBy,
        language,
      });

      const needsAuth = Boolean(authUserId);

      return sharedRequest(`souvenirs:${needsAuth}:${path}`, () =>
        bridge.hydraApi.get<SouvenirsResponse | null>(path, { needsAuth })
      );
    },
    [authUserId, i18n.language, userId]
  );

  const getUserSouvenirs = useCallback(
    async (
      sortBy: SouvenirSort = "recent",
      options?: SouvenirsRequestOptions
    ) => {
      const requestId = ++souvenirRequestIdRef.current;
      lastSouvenirsRequestRef.current = { sortBy, options };
      setIsLoadingSouvenirs(true);
      setHasSouvenirsFailed(false);
      setHasMoreSouvenirsFailed(false);

      try {
        const response = await fetchSouvenirsPage(sortBy, 0, options?.take);
        if (requestId !== souvenirRequestIdRef.current) return false;

        const items = (response?.items ?? []).map((item) =>
          normalizeProfileSouvenir(item)
        );
        const total = response?.total ?? 0;
        const loaded = loadedSouvenirsRef.current;
        const refreshed =
          options?.keepLoaded && loaded.sortBy === sortBy
            ? refreshSouvenirs(loaded, items, total)
            : { souvenirs: items, unconfirmedCount: 0 };
        setSouvenirs(refreshed.souvenirs);
        setUnconfirmedSouvenirsCount(refreshed.unconfirmedCount);
        setSouvenirsTotal(total);
        setHasReachedSouvenirLimit(response?.hasReachedLimit ?? false);
        setSouvenirsHiddenReason(response?.hiddenReason ?? null);
        setLoadedSouvenirsSortBy(sortBy);
        return true;
      } catch {
        if (requestId !== souvenirRequestIdRef.current) return false;

        setHasSouvenirsFailed(true);
        if (options?.keepOnFailure) return false;

        setSouvenirs([]);
        setUnconfirmedSouvenirsCount(0);
        setSouvenirsTotal(0);
        setHasReachedSouvenirLimit(false);
        setSouvenirsHiddenReason(null);
        return false;
      } finally {
        if (requestId === souvenirRequestIdRef.current) {
          setIsLoadingSouvenirs(false);
        }
      }
    },
    [fetchSouvenirsPage]
  );

  const hasMoreSouvenirs =
    souvenirs.length - unconfirmedSouvenirsCount < souvenirsTotal;

  const loadMoreSouvenirs = useCallback(
    async (sortBy: SouvenirSort = "recent", take?: number) => {
      if (isLoadingSouvenirs || !hasMoreSouvenirs) {
        return false;
      }

      const requestId = souvenirRequestIdRef.current;
      setIsLoadingSouvenirs(true);
      setHasMoreSouvenirsFailed(false);

      try {
        const isConfirming = unconfirmedSouvenirsCount > 0;
        const knownKeys = new Set(
          souvenirs.map((souvenir) => getSouvenirKey(souvenir.id))
        );
        const pages: {
          skip: number;
          items: ProfileSouvenir[];
          total: number;
        }[] = [];
        let loaded = {
          souvenirs,
          unconfirmedCount: unconfirmedSouvenirsCount,
        };
        let response: SouvenirsResponse | null;
        let canContinue: boolean;

        do {
          const skip = loaded.souvenirs.length - loaded.unconfirmedCount;
          response = await fetchSouvenirsPage(
            sortBy,
            skip,
            isConfirming ? SOUVENIRS_MAX_TAKE : take
          );
          if (requestId !== souvenirRequestIdRef.current || !response) {
            return false;
          }

          const items = response.items.map((item) =>
            normalizeProfileSouvenir(item)
          );
          pages.push({ skip, items, total: response.total });
          loaded = mergeSouvenirsPage(
            loaded.souvenirs,
            skip,
            items,
            response.total
          );

          const nextSkip = loaded.souvenirs.length - loaded.unconfirmedCount;
          canContinue =
            isConfirming &&
            nextSkip > skip &&
            nextSkip < response.total &&
            items.every((souvenir) =>
              knownKeys.has(getSouvenirKey(souvenir.id))
            );
        } while (canContinue);

        setSouvenirs((current) =>
          pages.reduce(
            (merged, { skip, items, total }) =>
              mergeSouvenirsPage(merged, skip, items, total).souvenirs,
            current
          )
        );
        setUnconfirmedSouvenirsCount(loaded.unconfirmedCount);
        setSouvenirsTotal(response.total);
        setHasReachedSouvenirLimit(response.hasReachedLimit);
        setSouvenirsHiddenReason(response.hiddenReason);
        return true;
      } catch {
        if (requestId === souvenirRequestIdRef.current) {
          setHasMoreSouvenirsFailed(true);
        }
        return false;
      } finally {
        if (requestId === souvenirRequestIdRef.current) {
          setIsLoadingSouvenirs(false);
        }
      }
    },
    [
      fetchSouvenirsPage,
      hasMoreSouvenirs,
      isLoadingSouvenirs,
      souvenirs,
      unconfirmedSouvenirsCount,
    ]
  );

  const updateSouvenir = useCallback(
    (souvenirId: string, update: Partial<ProfileSouvenir>) => {
      const key = getSouvenirKey(souvenirId);

      setSouvenirs((current) =>
        current.map((souvenir) =>
          getSouvenirKey(souvenir.id) === key
            ? { ...souvenir, ...update }
            : souvenir
        )
      );
    },
    []
  );

  const removeSouvenir = useCallback(
    async (souvenirId: string) => {
      const key = getSouvenirKey(souvenirId);
      const requestId = souvenirRequestIdRef.current;

      setSouvenirs((current) =>
        current.filter((souvenir) => getSouvenirKey(souvenir.id) !== key)
      );
      setSouvenirsTotal((current) => Math.max(0, current - 1));

      try {
        const response = await fetchSouvenirsPage("recent", 0);
        if (requestId !== souvenirRequestIdRef.current || !response) return;

        setHasReachedSouvenirLimit(response.hasReachedLimit);
      } catch {
        // Keep the last server-provided value until the next successful refresh.
      }
    },
    [fetchSouvenirsPage]
  );

  useLayoutEffect(() => {
    openUserIdRef.current = userId;
    return () => {
      openUserIdRef.current = null;
    };
  }, [userId]);

  const isProfileOpen = useCallback(
    () => openUserIdRef.current === userId,
    [userId]
  );

  const getUserProfile = useCallback(async () => {
    if (!isProfileOpen()) return;

    const storedFilter = getProfileLibraryFilter(readStoredProfilePlatform());

    getUserStats(
      isFeatureCached(Feature.ProfileLayout) ? undefined : storedFilter
    );

    getUserLibraryGames(readStoredProfileSort(), true, storedFilter);
    const lastSouvenirs = lastSouvenirsRequestRef.current;
    void getUserSouvenirs(
      lastSouvenirs?.sortBy ?? readStoredSouvenirSort(),
      lastSouvenirs?.options && {
        ...lastSouvenirs.options,
        keepLoaded: true,
        take: Math.min(
          SOUVENIRS_MAX_TAKE,
          Math.max(
            lastSouvenirs.options.take ?? SOUVENIRS_PAGE_SIZE,
            loadedSouvenirsRef.current.souvenirs.length
          )
        ),
      }
    );

    return sharedRequest(
      `profile:${userId}`,
      () => takePrefetchedUserProfile(userId) ?? requestUserProfile(userId)
    )
      .then(async (userProfile) => {
        if (!isProfileOpen()) return;
        setUserProfile(userProfile);

        if (userProfile.profileImageUrl) {
          getHeroBackgroundFromImageUrl(userProfile.profileImageUrl).then(
            (color) => setHeroBackground(color)
          );
        }
      })
      .catch((error) => {
        if (!isProfileOpen()) return;
        // A 404 is a profile that doesn't exist, not a failure.
        if (error?.status !== 404) {
          logger.error("Failed to load user profile", error);
        }
        showErrorToast(t("user_not_found"));
        navigate(-1);
      });
  }, [
    navigate,
    getUserStats,
    getUserLibraryGames,
    getUserSouvenirs,
    isProfileOpen,
    showErrorToast,
    userId,
    t,
  ]);

  const getBadges = useCallback(async () => {
    const language = i18n.language.split("-")[0];
    const params = new URLSearchParams({ locale: language });

    const badgesUrl = `/badges?${params.toString()}`;
    const badges = await sharedRequest(`badges:${badgesUrl}`, () =>
      bridge.hydraApi.get<Badge[]>(badgesUrl, { needsAuth: false })
    );
    setBadges(ensureArray<Badge>(badges, "/badges"));
  }, [i18n]);

  useEffect(() => {
    if (previousUserIdRef.current !== userId) {
      previousUserIdRef.current = userId;
      libraryRequestIdRef.current++;
      userStatsRequestIdRef.current++;
      requestedLibraryUrlRef.current = null;
      requestedStatsUrlRef.current = null;
      setIsLoadingLibraryGames(false);
      setUserProfile(null);
      setUserStats(null);
      setLibraryGames([]);
      setPinnedGames([]);
      setHasLoadedLibraryGames(false);
      setHasLibraryFailed(false);
      setHeroBackground(DEFAULT_USER_PROFILE_BACKGROUND);
      setLibraryPage(0);
      setHasMoreLibraryGames(true);
      setSouvenirs([]);
      setUnconfirmedSouvenirsCount(0);
      setSouvenirsTotal(0);
      setHasReachedSouvenirLimit(false);
      setSouvenirsHiddenReason(null);
      setLoadedSouvenirsSortBy(null);
      lastSouvenirsRequestRef.current = null;
    }

    prefetchOverview(userId);
    getUserProfile();
    getBadges();
  }, [getUserProfile, getBadges, userId]);

  return (
    <Provider
      value={{
        userProfile,
        heroBackground,
        isMe,
        getUserProfile,
        isProfileOpen,
        getUserStats,
        getUserLibraryGames,
        loadMoreLibraryGames,
        setSelectedBackgroundImage,
        backgroundImage: getBackgroundImageUrl(),
        userStats,
        isLoadingUserStats,
        badges,
        libraryGames,
        pinnedGames,
        customGamesCount,
        hasMoreLibraryGames,
        isLoadingLibraryGames,
        hasLoadedLibraryGames,
        hasLibraryFailed,
        souvenirs,
        souvenirsTotal,
        hasReachedSouvenirLimit,
        souvenirsHiddenReason,
        hasMoreSouvenirs,
        isLoadingSouvenirs,
        hasSouvenirsFailed,
        hasMoreSouvenirsFailed,
        loadedSouvenirsSortBy,
        getUserSouvenirs,
        loadMoreSouvenirs,
        updateSouvenir,
        removeSouvenir,
        loadedLibrarySortBy,
      }}
    >
      {children}
    </Provider>
  );
}
