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
  type CSSProperties,
} from "react";
import { ProfileHero } from "../profile-hero/profile-hero";
import { useProfileDraft } from "../profile-edit/profile-draft";
import { ProfileBody } from "../profile-background/profile-body";
import { ProfileShowcaseHero } from "../profile-showcase/profile-showcase-hero";
import { useProfileAccent } from "../profile-showcase/use-profile-accent";
import { ProfileHeroActions } from "../profile-showcase/profile-hero-actions";
import { ProfileTabActions } from "../profile-showcase/profile-tab-actions";
import { ProfileOverview } from "../profile-showcase/profile-overview";
import {
  useAppSelector,
  useFeature,
  useFormat,
  useGamificationProgress,
  useUserDetails,
} from "@renderer/hooks";
import { useDocumentTitle } from "@renderer/hooks/use-document-title";
import { useTranslation } from "react-i18next";
import {
  buildProfilePath,
  buildSettingsPath,
  KEEP_SCROLL_STATE,
  isAchievementSouvenirsEnabled,
  PROFILE_COLLECTION_PARAM,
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
import { ShowcaseTabs } from "./showcase/showcase-tabs";
import { TabPanel } from "./showcase/tab-panel";
import { LibraryView } from "./showcase/library-view";
import { CapturesView } from "./showcase/captures-view";
import { ReviewsView } from "./showcase/reviews-view";
import {
  DEFAULT_LIBRARY_FILTERS,
  type LibraryFilters,
  type ReviewStars,
} from "./showcase/tab-state";
import { useHeldScroll } from "./showcase/use-held-scroll";
import { MissionsView } from "../missions-tab/showcase/missions-view";
import { getRatingText } from "./rating-text";
import { LibraryTab } from "./library-tab";
import { ReviewsTab } from "./reviews-tab";
import { SouvenirsTab } from "./souvenirs-tab";
import { ScreenshotsTab } from "./screenshots-tab";
import {
  applyProfileScreenshotsTotalUpdate,
  type ProfileScreenshotsTotalUpdate,
} from "./screenshots-total";
import { useProfileReviews } from "./use-profile-reviews";
import { useSouvenirViewer } from "./use-souvenir-viewer";
import type { ProfilePlatform } from "./library-tab";
import { AnimatePresence, motion } from "framer-motion";
import { useNavigate, useParams, useSearchParams } from "react-router";
import "./profile-content.scss";
import { PROFILE_CHANGED_EVENT } from "../profile-widgets/widgets/use-profile-generation";

import { bridge } from "@renderer/platform";

const OVERVIEW_EXIT_SECONDS = 0.08;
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
  if (requestedTab === "screenshots" && hasOverview) return "souvenirs";
  if (requestedTab === "missions" && canShowMissions) return "missions";
  return hasOverview ? "overview" : "library";
};

export function ProfileContent() {
  const {
    userProfile,
    isMe,
    userStats,
    libraryGames,
    customGamesCount,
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
    loadedLibrarySortBy,
  } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const profileDraft = useProfileDraft();
  const navigate = useNavigate();
  // Path: /profile/:userId/:tab?/:itemId? (a souvenir or a screenshot).
  const {
    userId: routeUserId,
    tab: routeTab,
    itemId: routeItemId,
  } = useParams();
  const [searchParams] = useSearchParams();
  const requestedCollection =
    routeTab === "library" ? searchParams.get(PROFILE_COLLECTION_PARAM) : null;
  const requestedTab = routeTab ?? null;
  const requestedSouvenir =
    routeTab === "souvenirs" ? (routeItemId ?? null) : null;
  const requestedScreenshot =
    routeTab === "screenshots" ? (routeItemId ?? null) : null;
  const { isFeatureEnabled, Feature } = useFeature();
  const isScreenshotsEnabled = isFeatureEnabled(Feature.Screenshots);
  const isProfileLayoutEnabled = isFeatureEnabled(Feature.ProfileLayout);
  const souvenirsEnabled = useAppSelector((state) =>
    isAchievementSouvenirsEnabled(
      state.userPreferences.value?.enableAchievementSouvenirs,
      bridge.platform
    )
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
  const [isEditing, setIsEditing] = useState(false);
  const [accent, setAccent] = useProfileAccent(
    isProfileLayoutEnabled ? userProfile?.id : undefined
  );
  const finishEditingRef = useRef<(() => Promise<boolean>) | null>(null);
  const handleLayoutForbidden = useCallback(() => {
    setIsEditing(false);
  }, []);
  const [libraryFilters, setLibraryFilters] = useState(DEFAULT_LIBRARY_FILTERS);
  const handleLibraryFiltersChange = useCallback(
    (update: Partial<LibraryFilters>) =>
      setLibraryFilters((current) => ({ ...current, ...update })),
    []
  );
  const [reviewStars, setReviewStars] = useState<ReviewStars>("all");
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

  const {
    reviews,
    reviewsTotalCount,
    isLoadingReviews,
    hasLoadedReviews,
    hasReviewsFailed,
    votingReviews,
    deleteModalVisible,
    resetReviews,
    fetchUserReviews,
    handleDeleteClick,
    handleDeleteConfirm,
    handleDeleteCancel,
    handleVoteReview,
  } = useProfileReviews(userProfile?.id);

  const { level } = useProfileGamification();
  const { progress: ownProgress } = useGamificationProgress();

  const { t } = useTranslation("user_profile");
  const { numberFormatter } = useFormat();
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

  const clearRequestedCollection = useCallback(() => {
    if (!routeUserId) return;
    navigate(buildProfilePath(routeUserId, "library"), {
      replace: true,
      state: KEEP_SCROLL_STATE,
    });
  }, [navigate, routeUserId]);

  // The tab links update the URL themselves.
  const handleTabChange = useCallback((tab: ProfileTabType) => {
    setActiveTab(tab);
  }, []);

  useEffect(() => {
    if (requestedSouvenir && userProfile?.id) setActiveTab("souvenirs");
  }, [requestedSouvenir, userProfile?.id]);

  const loadMoreForSouvenirViewer = useCallback(
    () => void loadMoreSouvenirs(readStoredSouvenirSort()),
    [loadMoreSouvenirs]
  );
  const {
    viewer: souvenirViewer,
    disableNsfwAlert,
    likingKeys,
    likeSouvenir,
    requestOpenSouvenir,
  } = useSouvenirViewer({
    souvenirs,
    requestedSouvenirId: isProfileLayoutEnabled ? null : requestedSouvenir,
    hasMore: hasMoreSouvenirs,
    isLoading: isLoadingSouvenirs,
    onLoadMore: loadMoreForSouvenirViewer,
    onRequestedSouvenirHandled: clearRequestedSouvenir,
  });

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
    if (hasUserProfile && !isProfileLayoutEnabled) {
      getUserLibraryGames(effectiveSortBy, true, libraryFilter, true);
    }
  }, [
    effectiveSortBy,
    libraryFilter,
    getUserLibraryGames,
    hasUserProfile,
    isProfileLayoutEnabled,
  ]);

  useEffect(() => {
    if (hasUserProfile) {
      getUserStats(isProfileLayoutEnabled ? undefined : libraryFilter, true);
    }
  }, [libraryFilter, getUserStats, hasUserProfile, isProfileLayoutEnabled]);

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
    if (isProfileLayoutEnabled) return;

    const handlePinToggled = () => {
      if (userProfile) {
        getUserLibraryGames(effectiveSortBy, true, libraryFilter);
      }
    };

    window.addEventListener("hydra:game-pin-toggled", handlePinToggled);
    return () => {
      window.removeEventListener("hydra:game-pin-toggled", handlePinToggled);
    };
  }, [
    getUserLibraryGames,
    effectiveSortBy,
    libraryFilter,
    userProfile,
    isProfileLayoutEnabled,
  ]);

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
    resetReviews();
    setPlatform(readStoredProfilePlatform());
    setScreenshotsTotal(null);
    setLibraryFilters(DEFAULT_LIBRARY_FILTERS);
    setReviewStars("all");
  }, [resetReviews, userProfile?.id]);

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
      setActiveTab(isProfileLayoutEnabled ? "souvenirs" : "library");
    }
  }, [activeTab, isScreenshotsEnabled, isProfileLayoutEnabled]);

  useEffect(() => {
    if (activeTab !== "overview" || !isMe) setIsEditing(false);
  }, [activeTab, isMe, userProfile?.id]);

  const { save: saveProfileDraft, discard: discardProfileDraft } = profileDraft;
  const handleSaveEditing = async () => {
    await saveProfileDraft(
      async () => (await finishEditingRef.current?.()) ?? false
    );
  };
  const handleCancelEditing = () => {
    discardProfileDraft();
    setIsEditing(false);
  };

  useEffect(() => {
    if (!isEditing) discardProfileDraft();
  }, [isEditing, discardProfileDraft]);

  const handleStartEditing = useCallback(() => {
    if (activeTab !== "overview" && routeUserId) {
      navigate(buildProfilePath(routeUserId), {
        replace: true,
        state: KEEP_SCROLL_STATE,
      });
    }
    setActiveTab("overview");
    setIsEditing(true);
  }, [activeTab, navigate, routeUserId]);

  useEffect(() => {
    fetchUserReviews();
  }, [fetchUserReviews, userDetails?.id]);

  const usersAreFriends = useMemo(() => {
    return userProfile?.relation?.status === "ACCEPTED";
  }, [userProfile]);

  const showcasePanelsRef = useHeldScroll(
    activeTab === "screenshots" ? "souvenirs" : activeTab
  );

  const isLocked =
    !isMe &&
    (userProfile?.profileVisibility === "PRIVATE" ||
      (userProfile?.profileVisibility === "FRIENDS" && !usersAreFriends));

  const content = (() => {
    if (!userProfile) return null;
    if (isLocked) return <LockedProfile />;

    const hasGames = libraryGames.length > 0;
    const hasPinnedGames = pinnedGames.length > 0;
    const hasAnyGames = hasGames || hasPinnedGames;

    const shouldShowRightContent =
      hasAnyGames || userProfile.friends.length > 0 || isMe || level !== null;

    const deleteReviewModal = (
      <DeleteReviewModal
        visible={deleteModalVisible}
        onClose={handleDeleteCancel}
        onConfirm={handleDeleteConfirm}
      />
    );

    if (isProfileLayoutEnabled) {
      const isScreenshotsActive =
        activeTab === "screenshots" && isScreenshotsEnabled;

      return (
        <ProfileBody isOverview={activeTab === "overview"}>
          <ShowcaseTabs
            userId={routeUserId ?? userProfile.id}
            activeTab={activeTab}
            showScreenshots={isScreenshotsEnabled}
            showMissions={canShowMissions}
            isSticky={activeTab !== "overview"}
            actions={
              <ProfileTabActions
                isEditing={isEditing}
                onEdit={handleStartEditing}
              />
            }
            onTabChange={handleTabChange}
          />

          <div ref={showcasePanelsRef}>
            <AnimatePresence mode="wait">
              {activeTab === "overview" && (
                <motion.div
                  key="overview"
                  className="profile-content__section"
                  exit={{ opacity: 0 }}
                  transition={{ duration: OVERVIEW_EXIT_SECONDS }}
                >
                  <div className="profile-content__main">
                    <ProfileOverview
                      isEditing={isEditing}
                      onEditingChange={setIsEditing}
                      isSavingProfile={profileDraft.isSaving}
                      onSave={() => void handleSaveEditing()}
                      onCancel={handleCancelEditing}
                      onForbidden={handleLayoutForbidden}
                      onHighlightChange={setAccent}
                      finishRef={finishEditingRef}
                    />
                  </div>
                </motion.div>
              )}

              {activeTab === "library" && (
                <TabPanel key="library">
                  <LibraryView
                    key={userProfile.id}
                    filters={libraryFilters}
                    requestedCollectionId={
                      userProfile.id === routeUserId
                        ? requestedCollection
                        : null
                    }
                    onFiltersChange={handleLibraryFiltersChange}
                    onRequestedCollectionHandled={clearRequestedCollection}
                  />
                </TabPanel>
              )}

              {(activeTab === "souvenirs" || isScreenshotsActive) && (
                <TabPanel key="captures">
                  <CapturesView
                    key={userProfile.id}
                    kind={isScreenshotsActive ? "all" : "souvenirs"}
                    showScreenshots={isScreenshotsEnabled}
                    requestedSouvenirId={
                      userProfile.id === routeUserId ? requestedSouvenir : null
                    }
                    requestedScreenshotId={
                      userProfile.id === routeUserId
                        ? requestedScreenshot
                        : null
                    }
                    onRequestedSouvenirHandled={clearRequestedSouvenir}
                    onRequestedScreenshotHandled={clearRequestedScreenshot}
                  />
                </TabPanel>
              )}

              {activeTab === "reviews" && (
                <TabPanel key="reviews">
                  <ReviewsView
                    key={userProfile.id}
                    reviews={reviews}
                    isLoading={
                      isLoadingReviews ||
                      (!hasLoadedReviews && !hasReviewsFailed)
                    }
                    hasFailed={hasReviewsFailed}
                    votingReviews={votingReviews}
                    isDeleteOpen={deleteModalVisible}
                    stars={reviewStars}
                    onStarsChange={setReviewStars}
                    onRetry={fetchUserReviews}
                    onVote={handleVoteReview}
                    onDelete={handleDeleteClick}
                  />
                </TabPanel>
              )}

              {activeTab === "missions" && canShowMissions && (
                <TabPanel key="missions" variant="missions">
                  <MissionsView />
                </TabPanel>
              )}
            </AnimatePresence>
          </div>

          {deleteReviewModal}
        </ProfileBody>
      );
    }

    const profileTabs = (
      <ProfileTabs
        userId={routeUserId ?? userProfile.id}
        activeTab={activeTab}
        reviewsTotalCount={reviewsTotalCount}
        souvenirsCount={souvenirsTotal}
        showMissions={canShowMissions}
        screenshotsCount={screenshotsTotal ?? userProfile.screenshotCount ?? 0}
        showScreenshots={isScreenshotsEnabled}
        onTabChange={handleTabChange}
      />
    );

    return (
      <section className="profile-content__section">
        <div className="profile-content__main">
          {profileTabs}

          <div className="profile-content__tab-panels">
            <AnimatePresence mode="wait">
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
                  count={userStats && userStats.libraryCount + customGamesCount}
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
                    userProfile.id === routeUserId ? requestedScreenshot : null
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

        {shouldShowRightContent && activeTab !== "missions" && (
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
                count={userStats?.friendsCount || userProfile.friends.length}
                action={<FriendsBoxAddButton />}
                defaultOpen={true}
              >
                <FriendsBox />
              </ProfileSection>
            )}
            <ReportProfile />
          </div>
        )}

        {deleteReviewModal}
      </section>
    );
  })();

  return (
    <div
      style={
        isProfileLayoutEnabled && accent
          ? ({ "--profile-accent": accent } as CSSProperties)
          : undefined
      }
    >
      {isProfileLayoutEnabled ? (
        <ProfileShowcaseHero
          accent={accent}
          isEditing={isEditing}
          actions={
            <ProfileHeroActions
              isEditing={isEditing}
              isLocked={isLocked}
              onEdit={handleStartEditing}
            />
          }
        />
      ) : (
        <ProfileHero />
      )}

      {content}

      {!isProfileLayoutEnabled && souvenirViewer}
    </div>
  );
}
