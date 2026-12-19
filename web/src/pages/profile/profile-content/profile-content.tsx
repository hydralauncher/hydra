import { userProfileContext } from "@renderer/context";
import {
  getProfileLibraryFilter,
  readStoredProfilePlatform,
  readStoredProfileSort,
  readStoredSouvenirSort,
} from "@renderer/helpers";
import {
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { ProfileHero } from "../profile-hero/profile-hero";
import { ProfileShowcaseHero } from "../profile-showcase/profile-showcase-hero";
import { useProfileAccent } from "../profile-showcase/use-profile-accent";
import { ProfileShowcaseActions } from "../profile-showcase/profile-showcase-actions";
import { ProfileOverview } from "../profile-showcase/profile-overview";
import {
  useAppSelector,
  useFeature,
  useFormat,
  useGamificationProgress,
  useUserDetails,
} from "@renderer/hooks";
import { useDocumentTitle } from "@renderer/hooks/use-document-title";
import { logger } from "@renderer/logger";
import { useTranslation } from "react-i18next";
import type { GameShop } from "@types";
import {
  AuthPage,
  buildProfilePath,
  buildSettingsPath,
  findSouvenirByNotificationTarget,
  KEEP_SCROLL_STATE,
  isAchievementSouvenirsEnabled,
  useSouvenirContentWarning,
} from "@shared";
import { LockedProfile } from "./locked-profile";
import { ReportProfile } from "../report-profile/report-profile";
import { BadgesBox } from "./badges-box";
import { FriendsBox, FriendsBoxAddButton } from "./friends-box";
import { RecentGamesBox } from "./recent-games-box";
import { UserStatsBox } from "./user-stats-box";
import { ProfileSection } from "../profile-section/profile-section";
import { useProfileGamification } from "../use-profile-gamification";
import { MissionsSidebar, MissionsTab } from "../missions-tab/missions-tab";
import { LevelBox } from "./level-box";
import { DeleteReviewModal } from "@renderer/pages/game-details/modals/delete-review-modal";
import { MAX_MINUTES_TO_SHOW_IN_PLAYTIME } from "@renderer/constants";
import { ProfileTabs, type ProfileTabType } from "./profile-tabs";
import { LibraryTab } from "./library-tab";
import { ReviewsTab } from "./reviews-tab";
import { SouvenirsTab } from "./souvenirs-tab";
import { ScreenshotsTab } from "./screenshots-tab";
import {
  applyProfileScreenshotsTotalUpdate,
  type ProfileScreenshotsTotalUpdate,
} from "./screenshots-total";
import { SouvenirLightbox } from "./souvenir-lightbox";
import { useSouvenirActions } from "./use-souvenir-actions";
import type { ProfilePlatform } from "./library-tab";
import { AnimatePresence } from "framer-motion";
import { useNavigate, useParams } from "react-router";
import { ConfirmationModal } from "@renderer/components";
import "./profile-content.scss";
import { PROFILE_CHANGED_EVENT } from "../profile-widgets/widgets/use-profile-generation";

import { bridge } from "@renderer/platform";
type SortOption = "playtime" | "achievementCount" | "playedRecently";

interface RequestedProfileTabOptions {
  hasRequestedScreenshot: boolean;
  isScreenshotsEnabled: boolean;
  canShowMissions: boolean;
  hasOverview: boolean;
}

const getRequestedProfileTab = (
  requestedTab: string | null,
  {
    hasRequestedScreenshot,
    isScreenshotsEnabled,
    canShowMissions,
    hasOverview,
  }: RequestedProfileTabOptions
): ProfileTabType => {
  if (requestedTab === "library") return "library";
  if (requestedTab === "reviews") return "reviews";
  if (requestedTab === "souvenirs") return "souvenirs";
  if (
    isScreenshotsEnabled &&
    (requestedTab === "screenshots" || hasRequestedScreenshot)
  ) {
    return "screenshots";
  }
  if (requestedTab === "missions" && canShowMissions) return "missions";
  return hasOverview ? "overview" : "library";
};

interface UserReview {
  id: string;
  reviewHtml: string;
  score: number;
  playTimeInSeconds?: number;
  upvotes: number;
  downvotes: number;
  hasUpvoted: boolean;
  hasDownvoted: boolean;
  createdAt: string;
  updatedAt: string;
  user: {
    id: string;
  };
  game: {
    title: string;
    iconUrl: string;
    objectId: string;
    shop: GameShop;
  };
  translations: {
    [key: string]: string;
  };
  detectedLanguage: string | null;
}

interface UserReviewsResponse {
  totalCount: number;
  reviews: UserReview[];
}

const getRatingText = (score: number, t: (key: string) => string): string => {
  switch (score) {
    case 1:
      return t("rating_very_negative");
    case 2:
      return t("rating_negative");
    case 3:
      return t("rating_neutral");
    case 4:
      return t("rating_positive");
    case 5:
      return t("rating_very_positive");
    default:
      return "";
  }
};

export function ProfileContent() {
  const {
    userProfile,
    isMe,
    userStats,
    libraryGames,
    pinnedGames,
    getUserStats,
    getUserProfile,
    getUserLibraryGames,
    loadMoreLibraryGames,
    hasMoreLibraryGames,
    isLoadingLibraryGames,
    hasLoadedLibraryGames,
    souvenirs,
    souvenirsTotal,
    hasReachedSouvenirLimit,
    souvenirsHiddenReason,
    hasMoreSouvenirs,
    isLoadingSouvenirs,
    getUserSouvenirs,
    loadMoreSouvenirs,
    updateSouvenir,
    removeSouvenir,
    loadedLibrarySortBy,
  } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const navigate = useNavigate();
  // Path: /profile/:userId/:tab?/:itemId? (a souvenir or a screenshot).
  const {
    userId: routeUserId,
    tab: routeTab,
    itemId: routeItemId,
  } = useParams();
  const requestedTab = routeTab ?? null;
  const requestedSouvenir =
    routeTab === "souvenirs" ? (routeItemId ?? null) : null;
  const requestedScreenshot =
    routeTab === "screenshots" ? (routeItemId ?? null) : null;
  const { isFeatureEnabled, Feature } = useFeature();
  const isScreenshotsEnabled = isFeatureEnabled(Feature.Screenshots);
  const isProfileLayoutEnabled = isFeatureEnabled(Feature.ProfileLayout);
  const attemptedDeepLinkPagesRef = useRef(new Set<string>());
  const souvenirsEnabled = useAppSelector((state) =>
    isAchievementSouvenirsEnabled(
      state.userPreferences.value?.enableAchievementSouvenirs,
      bridge.platform
    )
  );
  const disableNsfwAlert = useAppSelector(
    (state) => state.userPreferences.value?.disableNsfwAlert === true
  );
  const [sortBy, setSortBy] = useState<SortOption>(readStoredProfileSort);

  const prefetchedSortBy = useRef(readStoredProfileSort()).current;

  const handleSortChange = useCallback((nextSortBy: SortOption) => {
    setSortBy(nextSortBy);
    localStorage.setItem("profile-sort-by", nextSortBy);
  }, []);
  const [platform, setPlatform] = useState<ProfilePlatform>(
    readStoredProfilePlatform
  );

  const handlePlatformChange = useCallback((nextPlatform: ProfilePlatform) => {
    setPlatform(nextPlatform);
    localStorage.setItem("profile-platform", nextPlatform);
  }, []);
  const effectiveSortBy =
    !userProfile?.hasActiveSubscription && sortBy === "achievementCount"
      ? "playedRecently"
      : sortBy;

  const isCorrectingPrefetchedSort =
    Boolean(userProfile) &&
    sortBy === prefetchedSortBy &&
    effectiveSortBy !== prefetchedSortBy &&
    loadedLibrarySortBy !== effectiveSortBy;

  const libraryFilter = useMemo(
    () => getProfileLibraryFilter(platform),
    [platform]
  );

  const isGamificationEnabled = useAppSelector(
    (state) => state.gamification.isEnabled
  );
  const canShowMissions = isMe && isGamificationEnabled;

  const [activeTab, setActiveTab] = useState<ProfileTabType>(() =>
    getRequestedProfileTab(requestedTab, {
      hasRequestedScreenshot: Boolean(requestedScreenshot),
      isScreenshotsEnabled,
      canShowMissions,
      hasOverview: isProfileLayoutEnabled,
    })
  );
  const [isEditingWidgets, setIsEditingWidgets] = useState(false);
  const [accent, setAccent] = useProfileAccent(
    isProfileLayoutEnabled ? userProfile?.id : undefined
  );
  const [isSavingWidgets, setIsSavingWidgets] = useState(false);
  const [isLayoutForbidden, setIsLayoutForbidden] = useState(false);
  const finishEditingRef = useRef<(() => Promise<boolean>) | null>(null);
  const handleLayoutForbidden = useCallback(() => {
    setIsLayoutForbidden(true);
    setIsEditingWidgets(false);
  }, []);
  const [screenshotsTotal, setScreenshotsTotal] = useState<number | null>(null);
  const screenshotsProfileRef = useRef(userProfile);
  screenshotsProfileRef.current = userProfile;
  const handleScreenshotsTotalUpdate = useCallback(
    (update: ProfileScreenshotsTotalUpdate) => {
      setScreenshotsTotal((current) =>
        applyProfileScreenshotsTotalUpdate(
          current,
          update,
          screenshotsProfileRef.current
        )
      );
    },
    []
  );

  // User reviews state
  const [reviews, setReviews] = useState<UserReview[]>([]);
  const [reviewsTotalCount, setReviewsTotalCount] = useState(0);
  const [isLoadingReviews, setIsLoadingReviews] = useState(false);
  const [votingReviews, setVotingReviews] = useState<Set<string>>(new Set());
  const [deleteModalVisible, setDeleteModalVisible] = useState(false);
  const [reviewToDelete, setReviewToDelete] = useState<string | null>(null);

  const { level } = useProfileGamification();
  const { progress: ownProgress } = useGamificationProgress();

  const { t } = useTranslation("user_profile");
  const { numberFormatter } = useFormat();
  const {
    likingKeys,
    visibilityKeys,
    deletingKeys,
    reportingKeys,
    reportedKeys,
    likeSouvenir,
    changeSouvenirVisibility,
    deleteSouvenir,
    reportSouvenir,
  } = useSouvenirActions({
    ownerUserId: userProfile?.id,
    canLike: Boolean(userDetails),
    canReport: Boolean(userDetails) && !isMe,
    updateSouvenir,
    removeSouvenir,
  });
  const {
    openSouvenirKey,
    openSouvenirIndex,
    openSouvenir: souvenir,
    pendingSouvenir,
    requestOpenSouvenir,
    confirmContentWarning,
    dismissContentWarning,
    closeSouvenir,
  } = useSouvenirContentWarning({
    souvenirs,
    disableNsfwAlert,
    ownerUserId: userProfile?.id,
  });

  // Once a linked souvenir or screenshot opens, the URL keeps only its tab.
  const clearRequestedSouvenir = useCallback(() => {
    if (!routeUserId) return;
    navigate(buildProfilePath(routeUserId, "souvenirs"), {
      replace: true,
      state: KEEP_SCROLL_STATE,
    });
  }, [navigate, routeUserId]);

  const clearRequestedScreenshot = useCallback(() => {
    if (!routeUserId) return;
    navigate(buildProfilePath(routeUserId, "screenshots"), {
      replace: true,
      state: KEEP_SCROLL_STATE,
    });
  }, [navigate, routeUserId]);

  // The tab links update the URL themselves.
  const handleTabChange = useCallback((tab: ProfileTabType) => {
    setActiveTab(tab);
  }, []);

  useEffect(() => {
    attemptedDeepLinkPagesRef.current.clear();
  }, [requestedSouvenir, userProfile?.id]);

  useEffect(() => {
    if (!requestedSouvenir || !userProfile?.id) return;

    setActiveTab("souvenirs");
    const normalizedTarget = requestedSouvenir.toLowerCase();
    const match = findSouvenirByNotificationTarget(
      souvenirs,
      requestedSouvenir
    );

    if (match) {
      requestOpenSouvenir(match);
      clearRequestedSouvenir();
      return;
    }

    if (isLoadingSouvenirs) return;
    const pageKey = `${normalizedTarget}:${souvenirs.length}`;
    if (hasMoreSouvenirs && !attemptedDeepLinkPagesRef.current.has(pageKey)) {
      attemptedDeepLinkPagesRef.current.add(pageKey);
      void loadMoreSouvenirs(readStoredSouvenirSort());
      return;
    }

    clearRequestedSouvenir();
  }, [
    clearRequestedSouvenir,
    hasMoreSouvenirs,
    isLoadingSouvenirs,
    loadMoreSouvenirs,
    requestOpenSouvenir,
    requestedSouvenir,
    souvenirs,
    userProfile?.id,
  ]);

  const formatPlayTime = (playTimeInSeconds: number) => {
    const minutes = playTimeInSeconds / 60;

    if (minutes < MAX_MINUTES_TO_SHOW_IN_PLAYTIME) {
      return t("amount_minutes", {
        amount: minutes.toFixed(0),
      });
    }

    const hours = minutes / 60;
    return t("amount_hours", { amount: numberFormatter.format(hours) });
  };

  useDocumentTitle(userProfile?.displayName ?? null);

  const hasUserProfile = Boolean(userProfile);

  useEffect(() => {
    if (hasUserProfile) {
      getUserLibraryGames(effectiveSortBy, true, libraryFilter, true);
    }
  }, [effectiveSortBy, libraryFilter, getUserLibraryGames, hasUserProfile]);

  useEffect(() => {
    if (hasUserProfile) {
      getUserStats(libraryFilter, true);
    }
  }, [libraryFilter, getUserStats, hasUserProfile]);

  const handleLoadMore = useCallback(() => {
    if (
      activeTab === "library" &&
      hasMoreLibraryGames &&
      !isLoadingLibraryGames
    ) {
      loadMoreLibraryGames(effectiveSortBy, libraryFilter);
    }
  }, [
    activeTab,
    hasMoreLibraryGames,
    isLoadingLibraryGames,
    loadMoreLibraryGames,
    effectiveSortBy,
    libraryFilter,
  ]);

  useEffect(() => {
    const handlePinToggled = () => {
      if (userProfile) {
        getUserLibraryGames(effectiveSortBy, true, libraryFilter);
      }
    };

    window.addEventListener("hydra:game-pin-toggled", handlePinToggled);
    return () => {
      window.removeEventListener("hydra:game-pin-toggled", handlePinToggled);
    };
  }, [getUserLibraryGames, effectiveSortBy, libraryFilter, userProfile]);

  useEffect(() => {
    const refresh = () => {
      if (isMe) void getUserProfile();
    };
    window.addEventListener("hydra:game-visibility-updated", refresh);
    return () =>
      window.removeEventListener("hydra:game-visibility-updated", refresh);
  }, [getUserProfile, isMe]);

  useEffect(() => {
    const refresh = () => {
      void getUserProfile();
    };
    window.addEventListener(PROFILE_CHANGED_EVENT, refresh);
    return () => window.removeEventListener(PROFILE_CHANGED_EVENT, refresh);
  }, [getUserProfile]);

  // Read through a ref so a late feature flag response does not re-run the reset below and wipe
  // reviews that already loaded.
  const canShowMissionsRef = useRef(canShowMissions);
  canShowMissionsRef.current = canShowMissions;

  // Clear reviews state when switching users
  useEffect(() => {
    setReviews([]);
    setReviewsTotalCount(0);
    setIsLoadingReviews(false);
    setPlatform(readStoredProfilePlatform());
    setScreenshotsTotal(null);
  }, [userProfile?.id]);

  // Follow the tab in the URL, and reset it when switching users
  useEffect(() => {
    setActiveTab(
      getRequestedProfileTab(requestedTab, {
        hasRequestedScreenshot: false,
        isScreenshotsEnabled: false,
        canShowMissions: canShowMissionsRef.current,
        hasOverview: isProfileLayoutEnabled,
      })
    );
  }, [requestedTab, userProfile?.id, isProfileLayoutEnabled]);

  // The Missions tab follows the flag on its own: open it once a requested missions tab becomes
  // available, leave it if the flag turns off.
  useEffect(() => {
    setActiveTab((current) => {
      if (canShowMissions) {
        return requestedTab === "missions" ? "missions" : current;
      }
      return current === "missions"
        ? getRequestedProfileTab(requestedTab, {
            hasRequestedScreenshot: false,
            isScreenshotsEnabled: false,
            canShowMissions: false,
            hasOverview: isProfileLayoutEnabled,
          })
        : current;
    });
  }, [canShowMissions, requestedTab, isProfileLayoutEnabled]);

  useEffect(() => {
    if (
      isScreenshotsEnabled &&
      (requestedScreenshot || requestedTab === "screenshots")
    ) {
      setActiveTab("screenshots");
    }
  }, [
    isScreenshotsEnabled,
    isProfileLayoutEnabled,
    requestedScreenshot,
    requestedTab,
    userProfile?.id,
  ]);

  useEffect(() => {
    if (!isScreenshotsEnabled && activeTab === "screenshots") {
      setActiveTab(isProfileLayoutEnabled ? "overview" : "library");
    }
  }, [activeTab, isScreenshotsEnabled, isProfileLayoutEnabled]);

  useEffect(() => {
    if (activeTab !== "overview" || !isMe) setIsEditingWidgets(false);
  }, [activeTab, isMe, userProfile?.id]);

  const handleToggleEditingWidgets = useCallback(() => {
    if (isEditingWidgets && finishEditingRef.current) {
      void finishEditingRef.current();
      return;
    }

    if (activeTab === "overview") {
      setIsEditingWidgets((current) => !current);
      return;
    }

    if (routeUserId) {
      navigate(buildProfilePath(routeUserId), {
        replace: true,
        state: KEEP_SCROLL_STATE,
      });
    }
    setActiveTab("overview");
    setIsEditingWidgets(true);
  }, [activeTab, isEditingWidgets, navigate, routeUserId]);

  const fetchUserReviews = useCallback(async () => {
    if (!userProfile?.id) return;

    setIsLoadingReviews(true);
    try {
      const response = await bridge.hydraApi.get<UserReviewsResponse>(
        `/users/${userProfile.id}/reviews`,
        { needsAuth: false }
      );
      setReviews(response.reviews);
      setReviewsTotalCount(response.totalCount);
    } finally {
      setIsLoadingReviews(false);
    }
  }, [userProfile?.id]);

  useEffect(() => {
    fetchUserReviews();
  }, [fetchUserReviews, userDetails?.id]);

  const handleDeleteReview = async (reviewId: string) => {
    try {
      const reviewToDeleteObj = reviews.find(
        (review) => review.id === reviewId
      );
      if (!reviewToDeleteObj) return;

      await bridge.hydraApi.delete(
        `/games/${reviewToDeleteObj.game.shop}/${reviewToDeleteObj.game.objectId}/reviews/${reviewId}`
      );
      // Remove the review from the local state
      setReviews((prev) => prev.filter((review) => review.id !== reviewId));
      setReviewsTotalCount((prev) => prev - 1);
    } catch (error) {
      logger.error("Failed to delete review:", error);
    }
  };

  const handleDeleteClick = (reviewId: string) => {
    setReviewToDelete(reviewId);
    setDeleteModalVisible(true);
  };

  const handleDeleteConfirm = () => {
    if (reviewToDelete) {
      handleDeleteReview(reviewToDelete);
      setReviewToDelete(null);
    }
  };

  const handleDeleteCancel = () => {
    setDeleteModalVisible(false);
    setReviewToDelete(null);
  };

  const handleVoteReview = async (reviewId: string, isUpvote: boolean) => {
    if (!userDetails) {
      bridge.openAuthWindow(AuthPage.SignIn);
      return;
    }

    if (votingReviews.has(reviewId)) return;

    setVotingReviews((prev) => new Set(prev).add(reviewId));

    const review = reviews.find((r) => r.id === reviewId);
    if (!review) {
      setVotingReviews((prev) => {
        const next = new Set(prev);
        next.delete(reviewId);
        return next;
      });
      return;
    }

    const wasUpvoted = review.hasUpvoted;
    const wasDownvoted = review.hasDownvoted;

    // Optimistic update
    setReviews((prev) =>
      prev.map((r) => {
        if (r.id !== reviewId) return r;

        let newUpvotes = r.upvotes;
        let newDownvotes = r.downvotes;
        let newHasUpvoted = r.hasUpvoted;
        let newHasDownvoted = r.hasDownvoted;

        if (isUpvote) {
          if (wasUpvoted) {
            // Remove upvote
            newUpvotes--;
            newHasUpvoted = false;
          } else {
            // Add upvote
            newUpvotes++;
            newHasUpvoted = true;
            if (wasDownvoted) {
              // Remove downvote if it was downvoted
              newDownvotes--;
              newHasDownvoted = false;
            }
          }
        } else if (wasDownvoted) {
          // Remove downvote
          newDownvotes--;
          newHasDownvoted = false;
        } else {
          // Add downvote
          newDownvotes++;
          newHasDownvoted = true;
          if (wasUpvoted) {
            // Remove upvote if it was upvoted
            newUpvotes--;
            newHasUpvoted = false;
          }
        }

        return {
          ...r,
          upvotes: newUpvotes,
          downvotes: newDownvotes,
          hasUpvoted: newHasUpvoted,
          hasDownvoted: newHasDownvoted,
        };
      })
    );

    try {
      const endpoint = isUpvote ? "upvote" : "downvote";
      await bridge.hydraApi.put(
        `/games/${review.game.shop}/${review.game.objectId}/reviews/${reviewId}/${endpoint}`
      );
    } catch (error) {
      logger.error("Failed to vote on review:", error);

      // Rollback optimistic update on error
      setReviews((prev) =>
        prev.map((r) => {
          if (r.id !== reviewId) return r;
          return {
            ...r,
            upvotes: review.upvotes,
            downvotes: review.downvotes,
            hasUpvoted: review.hasUpvoted,
            hasDownvoted: review.hasDownvoted,
          };
        })
      );
    } finally {
      setTimeout(() => {
        setVotingReviews((prev) => {
          const newSet = new Set(prev);
          newSet.delete(reviewId);
          return newSet;
        });
      }, 500);
    }
  };

  const usersAreFriends = useMemo(() => {
    return userProfile?.relation?.status === "ACCEPTED";
  }, [userProfile]);

  const content = (() => {
    if (!userProfile) return null;

    const shouldLockProfile =
      userProfile.profileVisibility === "PRIVATE" ||
      (userProfile.profileVisibility === "FRIENDS" && !usersAreFriends);

    if (!isMe && shouldLockProfile) {
      if (!isProfileLayoutEnabled) return <LockedProfile />;

      return (
        <>
          <div className="profile-content__tab-row profile-content__tab-row--actions-only">
            <ProfileShowcaseActions
              isEditing={false}
              onToggleEditing={handleToggleEditingWidgets}
            />
          </div>
          <LockedProfile />
        </>
      );
    }

    const hasGames = libraryGames.length > 0;
    const hasPinnedGames = pinnedGames.length > 0;
    const hasAnyGames = hasGames || hasPinnedGames;

    const shouldShowRightContent =
      hasAnyGames || userProfile.friends.length > 0 || isMe || level !== null;

    const isOverviewActive = isProfileLayoutEnabled && activeTab === "overview";

    const profileTabs = (
      <ProfileTabs
        userId={routeUserId ?? userProfile.id}
        activeTab={activeTab}
        reviewsTotalCount={reviewsTotalCount}
        souvenirsCount={souvenirsTotal}
        showMissions={canShowMissions}
        screenshotsCount={screenshotsTotal ?? userProfile.screenshotCount ?? 0}
        showScreenshots={isScreenshotsEnabled}
        showOverview={isProfileLayoutEnabled}
        actions={
          isProfileLayoutEnabled ? (
            <ProfileShowcaseActions
              isEditing={isEditingWidgets}
              isSaving={isSavingWidgets}
              canCustomize={!isLayoutForbidden}
              onToggleEditing={handleToggleEditingWidgets}
            />
          ) : undefined
        }
        onTabChange={handleTabChange}
      />
    );

    return (
      <>
        {isProfileLayoutEnabled && profileTabs}
        <section className="profile-content__section">
          <div className="profile-content__main">
            {!isProfileLayoutEnabled && profileTabs}

            <div className="profile-content__tab-panels">
              <AnimatePresence mode="wait">
                {isOverviewActive && (
                  <ProfileOverview
                    key="overview"
                    isEditing={isEditingWidgets}
                    onEditingChange={setIsEditingWidgets}
                    onSavingChange={setIsSavingWidgets}
                    onForbidden={handleLayoutForbidden}
                    onHighlightChange={setAccent}
                    finishRef={finishEditingRef}
                  />
                )}

                {activeTab === "library" && (
                  <LibraryTab
                    sortBy={effectiveSortBy}
                    onSortChange={handleSortChange}
                    platform={platform}
                    onPlatformChange={handlePlatformChange}
                    pinnedGames={pinnedGames}
                    libraryGames={libraryGames}
                    hasMoreLibraryGames={hasMoreLibraryGames}
                    isAwaitingInitialLibrary={
                      isCorrectingPrefetchedSort ||
                      !hasLoadedLibraryGames ||
                      (isLoadingLibraryGames &&
                        libraryGames.length === 0 &&
                        pinnedGames.length === 0)
                    }
                    userStats={userStats}
                    onLoadMore={handleLoadMore}
                    isMe={isMe}
                    hasActiveSubscription={Boolean(
                      userProfile.hasActiveSubscription
                    )}
                  />
                )}

                {activeTab === "reviews" && (
                  <ReviewsTab
                    reviews={reviews}
                    isLoadingReviews={isLoadingReviews}
                    votingReviews={votingReviews}
                    userDetailsId={userDetails?.id}
                    formatPlayTime={formatPlayTime}
                    getRatingText={getRatingText}
                    onVote={handleVoteReview}
                    onDelete={handleDeleteClick}
                  />
                )}

                {activeTab === "souvenirs" && (
                  <SouvenirsTab
                    achievements={souvenirs}
                    hasReachedLimit={hasReachedSouvenirLimit}
                    hiddenReason={souvenirsHiddenReason}
                    canLike={Boolean(userDetails)}
                    hasMore={hasMoreSouvenirs}
                    isLoading={isLoadingSouvenirs}
                    isEnabled={souvenirsEnabled}
                    isMe={isMe}
                    userId={userProfile.id}
                    visibility={userProfile.souvenirsVisibility}
                    hasActiveSubscription={Boolean(
                      userProfile.hasActiveSubscription
                    )}
                    disableNsfwAlert={disableNsfwAlert}
                    likingKeys={likingKeys}
                    onSouvenirClick={requestOpenSouvenir}
                    onLikeClick={(item) => void likeSouvenir(item)}
                    onReload={getUserSouvenirs}
                    onLoadMore={loadMoreSouvenirs}
                    settingsPath={buildSettingsPath("content_gameplay", {
                      anchor: "achievement-souvenirs",
                    })}
                  />
                )}

                {activeTab === "missions" && canShowMissions && <MissionsTab />}
                {activeTab === "screenshots" && isScreenshotsEnabled && (
                  <ScreenshotsTab
                    key={userProfile.id}
                    userId={userProfile.id}
                    isMe={isMe}
                    requestedScreenshotId={
                      userProfile.id === routeUserId
                        ? requestedScreenshot
                        : null
                    }
                    onRequestedScreenshotHandled={clearRequestedScreenshot}
                    onTotalUpdate={handleScreenshotsTotalUpdate}
                  />
                )}
              </AnimatePresence>
            </div>
          </div>

          {activeTab === "missions" && canShowMissions && ownProgress && (
            <div className="profile-content__right-content">
              <MissionsSidebar progress={ownProgress} />
            </div>
          )}

          {shouldShowRightContent &&
            activeTab !== "missions" &&
            !isOverviewActive && (
              <div className="profile-content__right-content">
                {level && (
                  <ProfileSection title={t("level_title")} defaultOpen={true}>
                    <LevelBox level={level} />
                  </ProfileSection>
                )}
                {userStats && (
                  <ProfileSection title={t("stats")} defaultOpen={true}>
                    <UserStatsBox />
                  </ProfileSection>
                )}
                {userProfile?.badges.length > 0 && (
                  <ProfileSection
                    title={t("badges")}
                    count={userProfile.badges.length}
                    defaultOpen={true}
                  >
                    <BadgesBox />
                  </ProfileSection>
                )}
                {userProfile?.recentGames.length > 0 && (
                  <ProfileSection title={t("activity")} defaultOpen={true}>
                    <RecentGamesBox />
                  </ProfileSection>
                )}
                {(userProfile?.friends.length > 0 || isMe) && (
                  <ProfileSection
                    title={t("friends")}
                    count={
                      userStats?.friendsCount || userProfile.friends.length
                    }
                    action={<FriendsBoxAddButton />}
                    defaultOpen={true}
                  >
                    <FriendsBox />
                  </ProfileSection>
                )}
                <ReportProfile />
              </div>
            )}

          <DeleteReviewModal
            visible={deleteModalVisible}
            onClose={handleDeleteCancel}
            onConfirm={handleDeleteConfirm}
          />
        </section>
      </>
    );
  })();

  return (
    <div>
      {isProfileLayoutEnabled ? (
        <ProfileShowcaseHero accent={accent} isEditing={isEditingWidgets} />
      ) : (
        <ProfileHero />
      )}

      {content}

      <SouvenirLightbox
        souvenir={souvenir}
        items={souvenirs}
        index={openSouvenirIndex}
        isOwner={isMe}
        canLike={Boolean(userDetails)}
        isLiking={Boolean(openSouvenirKey && likingKeys.has(openSouvenirKey))}
        isUpdatingVisibility={Boolean(
          openSouvenirKey && visibilityKeys.has(openSouvenirKey)
        )}
        isDeleting={Boolean(
          openSouvenirKey && deletingKeys.has(openSouvenirKey)
        )}
        isReporting={Boolean(
          openSouvenirKey && reportingKeys.has(openSouvenirKey)
        )}
        isReported={Boolean(
          openSouvenirKey && reportedKeys.has(openSouvenirKey)
        )}
        isContentWarningVisible={Boolean(pendingSouvenir)}
        onClose={closeSouvenir}
        onNavigate={(index) => {
          const nextSouvenir = souvenirs[index];
          return nextSouvenir ? requestOpenSouvenir(nextSouvenir) : false;
        }}
        onLike={(item) => void likeSouvenir(item)}
        onVisibilityChange={(item) => void changeSouvenirVisibility(item)}
        onDelete={deleteSouvenir}
        onReport={reportSouvenir}
      />

      <ConfirmationModal
        visible={Boolean(pendingSouvenir)}
        title={t("souvenir_content_warning_title")}
        descriptionText={t("souvenir_content_warning_description", {
          title: pendingSouvenir?.gameTitle ?? t("unknown_game"),
        })}
        confirmButtonLabel={t("allow_nsfw_content", {
          ns: "game_details",
        })}
        cancelButtonLabel={t("refuse_nsfw_content", {
          ns: "game_details",
        })}
        onConfirm={confirmContentWarning}
        onClose={dismissContentWarning}
        clickOutsideToClose={false}
      />
    </div>
  );
}
