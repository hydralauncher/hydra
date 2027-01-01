import {
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { ChevronDownIcon, LockIcon, TrophyIcon } from "@primer/octicons-react";
import { PhoneViewer } from "@renderer/components/phone-viewer/phone-viewer";
import { usePhoneLayout } from "@renderer/components/phone-viewer/use-phone-layout";
import {
  needsMoreCaptures,
  toSouvenirCapture,
} from "@renderer/components/phone-viewer/viewer-captures";
import { ScreenshotLightbox } from "@renderer/components/screenshots";
import {
  PHONE_LAYOUT_QUERY,
  useMediaQuery,
} from "@renderer/components/sidebar/sidebar-state";
import { userProfileContext } from "@renderer/context";
import { useFeature, useFormat, useUserDetails } from "@renderer/hooks";
import { buildProfilePath, getSouvenirKey } from "@shared";
import type { ProfileSouvenir, SouvenirSort, UserProfile } from "@types";
import { LockedProfile } from "../locked-profile";
import { useSouvenirViewer } from "../use-souvenir-viewer";
import { ScreenshotCaptureCard, SouvenirCaptureCard } from "./capture-card";
import { CaptureGameIcon } from "./capture-game-icon";
import {
  ALL_GAMES,
  countCaptureGames,
  EMPTY_CAPTURE_LIST,
  groupSouvenirsByGame,
  mergeCaptures,
  readCaptureGame,
  readCaptureGrouping,
  readCaptureSort,
  readCaptureSouvenirSort,
  storeCaptureGame,
  storeCaptureGrouping,
  storeCaptureSort,
  storeCaptureSouvenirSort,
  toScreenshotList,
  toSouvenirList,
  type Capture,
  type CaptureKind,
  type CaptureOrder,
  type CaptureSort,
} from "./capture-model";
import {
  CapturesEmpty,
  CapturesFilterEmpty,
  SouvenirsEmpty,
} from "./captures-empty";
import { CapturesGameMenu, CapturesSortMenu } from "./captures-filters";
import { CapturesNotice, CapturesNotices } from "./captures-notices";
import { CountLabel } from "./count-label";
import { TabChips } from "./tab-chips";
import { TabFailure } from "./tab-failure";
import { TabSkeleton } from "./tab-skeleton";
import { TabToolbar } from "./tab-toolbar";
import { findCard, useCaptureFocus } from "./use-capture-focus";
import { useCaptureScreenshots } from "./use-capture-screenshots";
import { useCaptureSouvenirs } from "./use-capture-souvenirs";
import "./captures-view.scss";

const LOAD_AHEAD_PX = 800;
const LOADING_CARDS = 9;
const LOADING_MORE_CARDS = 3;
const VIEWER_LOAD_AHEAD = 3;

const orders: Record<CaptureSort, CaptureOrder> = {
  newest: "time",
  rarest: "souvenirs-first",
  liked: "shots-first",
};

interface CapturesViewProps {
  kind: CaptureKind;
  showScreenshots: boolean;
  requestedSouvenirId: string | null;
  requestedScreenshotId: string | null;
  onRequestedSouvenirHandled: () => void;
  onRequestedScreenshotHandled: () => void;
}

interface CaptureGroupProps {
  souvenirs: ProfileSouvenir[];
  renderSouvenir: (souvenir: ProfileSouvenir) => React.ReactNode;
}

function CaptureGroup({
  souvenirs,
  renderSouvenir,
}: Readonly<CaptureGroupProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const [isExpanded, setIsExpanded] = useState(true);
  const title = souvenirs[0].gameTitle ?? t("unknown_game");

  return (
    <section className="captures__group">
      <button
        type="button"
        className="captures__group-toggle"
        aria-expanded={isExpanded}
        onClick={() => setIsExpanded(!isExpanded)}
      >
        <ChevronDownIcon size={16} />
        <CaptureGameIcon title={title} iconUrl={souvenirs[0].gameIconUrl} />
        <span className="captures__group-title">{title}</span>
        <span className="captures__group-count">
          {formatNumber(souvenirs.length)}
        </span>
      </button>
      {isExpanded && (
        <ul className="captures__grid">{souvenirs.map(renderSouvenir)}</ul>
      )}
    </section>
  );
}

function useLoadAhead(
  canLoad: boolean,
  isNeededNow: boolean,
  load: () => void
) {
  const endRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!canLoad) return;

    const check = () => {
      const top = endRef.current?.getBoundingClientRect().top;
      const isClose =
        top !== undefined && top < window.innerHeight + LOAD_AHEAD_PX;
      if (isNeededNow || isClose) load();
    };
    check();
    window.addEventListener("scroll", check, { passive: true, capture: true });
    window.addEventListener("resize", check);
    return () => {
      window.removeEventListener("scroll", check, { capture: true });
      window.removeEventListener("resize", check);
    };
  }, [canLoad, isNeededNow, load]);

  return endRef;
}

function Captures({
  userProfile,
  kind,
  showScreenshots,
  requestedSouvenirId,
  requestedScreenshotId,
  onRequestedSouvenirHandled,
  onRequestedScreenshotHandled,
}: Readonly<CapturesViewProps & { userProfile: UserProfile }>) {
  const { t } = useTranslation(["user_profile", "screenshots"]);
  const { isMe, hasReachedSouvenirLimit } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const { isFeatureEnabled, Feature } = useFeature();
  const showCommentCount = isFeatureEnabled(Feature.ScreenshotComments);
  const isPhone = useMediaQuery(PHONE_LAYOUT_QUERY);
  const userId = userProfile.id;
  const hasCloud = Boolean(userProfile.hasActiveSubscription);
  const hasPhoneViewer = usePhoneLayout() !== null;
  const topRef = useRef<HTMLDivElement>(null);
  const [sort, setSort] = useState(readCaptureSort);
  const [souvenirSort, setSouvenirSort] = useState(readCaptureSouvenirSort);
  const [isGrouped, setIsGrouped] = useState(readCaptureGrouping);
  const [game, setGame] = useState(() =>
    requestedSouvenirId ? ALL_GAMES : readCaptureGame(userId)
  );
  const [needsAllCounts, setNeedsAllCounts] = useState(false);
  const isFiltered = game !== ALL_GAMES;
  const isGroupedView = kind === "souvenirs" && isGrouped;
  const allSouvenirSort = sort === "rarest" ? "rare" : "recent";

  const shots = useCaptureScreenshots({
    userId,
    sort: sort === "liked" ? "top" : "recent",
    game,
    isEnabled: showScreenshots,
  });
  const { feed, actions, lightbox } = shots.collection;
  const souvenirs = useCaptureSouvenirs(
    userId,
    kind === "all" ? allSouvenirSort : souvenirSort,
    needsAllCounts || isFiltered || isGroupedView
  );
  const { loadMore: loadMoreSouvenirs, loadLargePage } = souvenirs;
  const { loadMore: loadMoreShots } = feed;
  const { reload } = souvenirs;
  const reloadSouvenirs = useCallback(() => void reload(), [reload]);

  const shotList = useMemo(
    () =>
      shots.status === "ready"
        ? toScreenshotList(feed.items, feed.hasMore)
        : EMPTY_CAPTURE_LIST,
    [feed.hasMore, feed.items, shots.status]
  );
  const souvenirList = useMemo(
    () =>
      souvenirs.status === "ready"
        ? toSouvenirList(souvenirs.items, souvenirs.hasMore, game)
        : EMPTY_CAPTURE_LIST,
    [game, souvenirs.hasMore, souvenirs.items, souvenirs.status]
  );
  const { items, next } = useMemo(
    () =>
      kind === "all"
        ? mergeCaptures(shotList, souvenirList, orders[sort])
        : mergeCaptures(EMPTY_CAPTURE_LIST, souvenirList, "souvenirs-first"),
    [kind, shotList, sort, souvenirList]
  );

  const groups = useMemo(() => {
    const listed = souvenirList.items.flatMap((capture) =>
      capture.source === "souvenirs" ? [capture.item] : []
    );
    return isGroupedView ? groupSouvenirsByGame(listed) : [listed];
  }, [isGroupedView, souvenirList]);
  const viewerSouvenirs = useMemo(
    () =>
      requestedSouvenirId && souvenirs.status === "ready"
        ? souvenirs.items
        : groups.flat(),
    [groups, requestedSouvenirId, souvenirs.items, souvenirs.status]
  );
  const {
    viewer,
    controls: souvenirControls,
    contentWarning,
    openSouvenirKey,
    openSouvenirIndex,
    closeSouvenir,
    disableNsfwAlert,
    likingKeys,
    likeSouvenir,
    requestOpenSouvenir,
  } = useSouvenirViewer({
    souvenirs: viewerSouvenirs,
    requestedSouvenirId,
    hasMore: souvenirs.hasMore,
    isLoading: souvenirs.isLoading,
    onLoadMore: loadLargePage,
    onRequestedSouvenirHandled,
  });

  const isOpenSouvenirGone =
    openSouvenirKey !== null &&
    openSouvenirIndex < 0 &&
    requestedSouvenirId === null;
  useEffect(() => {
    if (isOpenSouvenirGone) closeSouvenir();
  }, [closeSouvenir, isOpenSouvenirGone]);

  useEffect(() => {
    if (requestedSouvenirId) setGame(ALL_GAMES);
  }, [requestedSouvenirId]);

  const { openById } = lightbox;
  useEffect(() => {
    if (!requestedScreenshotId) return;
    openById(userId, requestedScreenshotId);
    onRequestedScreenshotHandled();
  }, [onRequestedScreenshotHandled, openById, requestedScreenshotId, userId]);

  const isNearViewerEnd =
    openSouvenirIndex >= 0 &&
    openSouvenirIndex >= viewerSouvenirs.length - VIEWER_LOAD_AHEAD;
  useEffect(() => {
    if (isNearViewerEnd && !souvenirs.hasMoreFailed) loadMoreSouvenirs();
  }, [isNearViewerEnd, loadMoreSouvenirs, souvenirs.hasMoreFailed]);

  const viewedSouvenir = viewerSouvenirs[openSouvenirIndex];
  const viewedShot = lightbox.status === "closed" ? null : lightbox.screenshot;
  let viewedKey: string | null = null;
  if (viewedSouvenir) viewedKey = `souvenirs:${viewedSouvenir.id}`;
  else if (viewedShot) viewedKey = `shots:${viewedShot.id}`;

  const scrollToTop = useCallback(() => {
    const top = topRef.current;
    if (!top) return;
    const margin = Number.parseFloat(getComputedStyle(top).scrollMarginTop);
    if (top.getBoundingClientRect().top < margin) top.scrollIntoView();
  }, []);

  const shownKindRef = useRef(kind);
  useLayoutEffect(() => {
    if (shownKindRef.current === kind) return;
    shownKindRef.current = kind;
    scrollToTop();
  }, [kind, scrollToTop]);

  const changeSort = (value: CaptureSort) => {
    setSort(value);
    storeCaptureSort(value);
    scrollToTop();
  };
  const changeSouvenirSort = (value: SouvenirSort) => {
    setSouvenirSort(value);
    storeCaptureSouvenirSort(value);
    scrollToTop();
  };
  const changeGrouping = (value: boolean) => {
    setIsGrouped(value);
    storeCaptureGrouping(value);
    scrollToTop();
  };
  const changeGame = useCallback(
    (value: string) => {
      setGame(value);
      storeCaptureGame(userId, value);
      scrollToTop();
    },
    [scrollToTop, userId]
  );

  const allGames = useMemo(
    () => countCaptureGames(shots.games, souvenirs.items),
    [shots.games, souvenirs.items]
  );
  const games = useMemo(
    () => (kind === "all" ? allGames : countCaptureGames([], souvenirs.items)),
    [allGames, kind, souvenirs.items]
  );
  const areGamesComplete =
    shots.gamesStatus !== "loading" && souvenirs.isComplete;
  const isUnknownGame =
    isFiltered &&
    areGamesComplete &&
    shots.gamesStatus === "ready" &&
    !allGames.some((option) => option.value === game);
  useEffect(() => {
    if (isUnknownGame) changeGame(ALL_GAMES);
  }, [changeGame, isUnknownGame]);

  const areShotsHidden = !isMe && Boolean(feed.hiddenReason);
  const areSouvenirsHidden = !isMe && Boolean(souvenirs.hiddenReason);
  const filteredShotsTotal =
    shots.gamesStatus === "ready"
      ? shots.games.reduce((sum, option) => sum + option.count, 0)
      : undefined;
  let shotsTotal: number | undefined;
  if (shots.status === "absent") shotsTotal = 0;
  else if (isFiltered) shotsTotal = filteredShotsTotal;
  else if (shots.status === "ready") shotsTotal = feed.total ?? 0;
  const souvenirsTotal =
    souvenirs.status === "ready" ? souvenirs.total : undefined;

  const isAll = kind === "all";
  const statuses = isAll
    ? [shots.status, souvenirs.status]
    : [souvenirs.status];
  const hasFailure = statuses.includes("failed");
  const isBlocked = isGroupedView && souvenirs.hasMore;
  const hasMoreFailed =
    next === "shots" ? feed.hasLoadMoreFailed : souvenirs.hasMoreFailed;
  const isLoading =
    statuses.includes("loading") ||
    (!hasMoreFailed && (isBlocked || (items.length === 0 && next !== null)));
  const loadedItems = useMemo(
    () => [...shotList.items, ...souvenirList.items],
    [shotList, souvenirList]
  );
  const isViewedCardComing = useCaptureFocus({
    viewedKey,
    items,
    loadedItems,
    canLoadMore: next !== null && !hasMoreFailed,
    isLoading,
  });
  const kindTotal = isAll
    ? (shotsTotal ?? 0) + (souvenirsTotal ?? 0)
    : (souvenirsTotal ?? 0);
  const shownTotal = isFiltered
    ? (games.find((option) => option.value === game)?.count ?? 0)
    : kindTotal;

  const loadNext = useCallback(() => {
    if (next === "shots") void loadMoreShots();
    else loadMoreSouvenirs();
  }, [loadMoreShots, loadMoreSouvenirs, next]);
  const isNextLoading = next === "shots" ? feed.isLoading : souvenirs.isLoading;
  const canLoadNext =
    next !== null &&
    !statuses.includes("loading") &&
    !hasMoreFailed &&
    !isNextLoading;
  const endRef = useLoadAhead(
    canLoadNext,
    isViewedCardComing ||
      (hasPhoneViewer && needsMoreCaptures(viewedKey, items, loadedItems)),
    loadNext
  );

  const focusFirstRef = useRef(false);
  useEffect(() => {
    if (!focusFirstRef.current || isLoading || items.length === 0) return;
    focusFirstRef.current = false;
    findCard(items[0].key)?.focus();
  }, [isLoading, items]);

  const { open, refreshScreenshot } = lightbox;
  const { likingIds, toggleLike } = actions;

  const renderSouvenir = (souvenir: ProfileSouvenir) => (
    <SouvenirCaptureCard
      key={`souvenirs:${souvenir.id}`}
      souvenir={souvenir}
      isOwner={isMe}
      canLike={Boolean(userDetails)}
      isLiking={likingKeys.has(getSouvenirKey(souvenir.id))}
      disableNsfwAlert={disableNsfwAlert}
      onOpen={requestOpenSouvenir}
      onLike={likeSouvenir}
    />
  );
  const renderCapture = (capture: Capture) =>
    capture.source === "souvenirs" ? (
      renderSouvenir(capture.item)
    ) : (
      <ScreenshotCaptureCard
        key={capture.key}
        screenshot={capture.item}
        isOwner={isMe}
        isLiking={likingIds.has(capture.item.id)}
        showCommentCount={showCommentCount}
        onOpen={open}
        onLike={toggleLike}
        onImageError={refreshScreenshot}
      />
    );

  const retry = () => {
    if (isAll && shots.status === "failed") shots.retry();
    if (souvenirs.status === "failed") reloadSouvenirs();
  };
  const retryMore = () => {
    if (next === "shots") void loadMoreShots();
    else souvenirs.retryMore();
  };
  const failedTitle =
    isAll && shots.status === "failed"
      ? t("screenshots_load_failed", { ns: "screenshots" })
      : t("souvenirs_load_failed");
  const hiddenShotsTitle = t(
    feed.hiddenReason === "FRIENDS_ONLY"
      ? "screenshots_friends_only"
      : "screenshots_private",
    { ns: "screenshots" }
  );

  const isKindHidden = isAll
    ? areShotsHidden && (areSouvenirsHidden || souvenirsTotal === 0)
    : areSouvenirsHidden;
  const isKindEmpty = !isLoading && !hasFailure && kindTotal === 0;
  const showsCards = items.length > 0 && !isBlocked;
  const showsToolbar =
    !isKindHidden && !isKindEmpty && (!hasFailure || showsCards || isFiltered);
  const showsChips =
    showScreenshots &&
    !areShotsHidden &&
    !areSouvenirsHidden &&
    (isMe || hasCloud || souvenirsTotal !== 0) &&
    (shotsTotal !== 0 || souvenirsTotal !== 0);

  const countTotal =
    !isAll && showsChips ? (shotsTotal ?? 0) + kindTotal : kindTotal;
  const isCountLoading =
    statuses.includes("loading") ||
    (isFiltered && !areGamesComplete) ||
    (showsChips &&
      (shots.status === "loading" || shots.gamesStatus === "loading"));

  const viewerItems = useMemo(
    () => (isGroupedView ? groups.flat().map(toSouvenirCapture) : items),
    [groups, isGroupedView, items]
  );
  const knownTotal = isCountLoading ? null : shownTotal;
  const viewerTotal = next === null ? viewerItems.length : knownTotal;

  const renderContent = () => {
    if (isLoading) {
      return (
        <TabSkeleton
          count={LOADING_CARDS}
          className="captures__grid"
          shapeClassName="captures__shape"
        />
      );
    }
    if (isKindHidden) {
      return (
        <LockedProfile
          title={isAll ? hiddenShotsTitle : t("locked_souvenirs")}
        />
      );
    }
    if (items.length === 0) {
      if (hasFailure || hasMoreFailed) {
        return (
          <TabFailure
            title={failedTitle}
            onRetry={hasFailure ? retry : retryMore}
          />
        );
      }
      if (isFiltered && kindTotal > 0) {
        return (
          <CapturesFilterEmpty
            onShowAll={() => {
              focusFirstRef.current = true;
              changeGame(ALL_GAMES);
            }}
          />
        );
      }
      return isAll ? (
        <CapturesEmpty isMe={isMe} name={userProfile.displayName} />
      ) : (
        <SouvenirsEmpty isMe={isMe} hasCloud={hasCloud} />
      );
    }

    return (
      <>
        {hasFailure && (
          <TabFailure title={failedTitle} isLine onRetry={retry} />
        )}
        {isAll && areShotsHidden && (
          <CapturesNotice icon={LockIcon} title={hiddenShotsTitle} />
        )}
        {isGroupedView ? (
          <div className="captures__groups">
            {groups.map((group) => (
              <CaptureGroup
                key={group[0].gameId}
                souvenirs={group}
                renderSouvenir={renderSouvenir}
              />
            ))}
          </div>
        ) : (
          <ul className="captures__grid">{items.map(renderCapture)}</ul>
        )}
        {hasMoreFailed && (
          <TabFailure
            title={
              next === "shots"
                ? t("load_more_failed", { ns: "screenshots" })
                : t("souvenirs_load_failed")
            }
            isLine
            onRetry={retryMore}
          />
        )}
        {next !== null && !hasMoreFailed && (
          <TabSkeleton
            count={LOADING_MORE_CARDS}
            className="captures__grid"
            shapeClassName="captures__shape"
          />
        )}
      </>
    );
  };

  const chips = showsChips && (
    <TabChips
      label={t("tab_title", { ns: "screenshots" })}
      chips={[
        {
          key: "all",
          label: t("shots_all"),
          count:
            shotsTotal === undefined || souvenirsTotal === undefined
              ? undefined
              : shotsTotal + souvenirsTotal,
          isSelected: isAll,
          to: buildProfilePath(userId, "screenshots"),
        },
        {
          key: "souvenirs",
          label: t("souvenirs"),
          icon: <TrophyIcon size={14} />,
          count:
            isMe && !hasCloud && souvenirsTotal === 0
              ? undefined
              : souvenirsTotal,
          isSelected: !isAll,
          to: buildProfilePath(userId, "souvenirs"),
        },
      ]}
    />
  );

  return (
    <div className="captures">
      <div ref={topRef} className="captures__top" />

      {isMe && (
        <CapturesNotices
          userId={userId}
          visibility={userProfile.souvenirsVisibility}
          hasCloud={hasCloud}
          hasReachedLimit={hasReachedSouvenirLimit}
          onSynced={reloadSouvenirs}
        />
      )}

      {(showsToolbar || (isPhone && showsChips)) && (
        <TabToolbar chips={isPhone && chips}>
          {showsToolbar && (
            <>
              <CountLabel
                kind="shots"
                shown={shownTotal}
                total={countTotal}
                isLoading={isCountLoading}
              />
              <CapturesGameMenu
                games={games}
                total={statuses.includes("loading") ? undefined : kindTotal}
                value={game}
                isComplete={areGamesComplete}
                isDisabled={statuses.includes("loading") && !isFiltered}
                onOpen={() => setNeedsAllCounts(true)}
                onChange={changeGame}
              />
              <CapturesSortMenu
                kind={kind}
                sort={sort}
                souvenirSort={souvenirSort}
                isGrouped={isGrouped}
                onSortChange={changeSort}
                onSouvenirSortChange={changeSouvenirSort}
                onGroupedChange={changeGrouping}
              />
            </>
          )}
        </TabToolbar>
      )}

      {!isPhone && chips}

      {renderContent()}
      <div ref={endRef} className="captures__end" />

      {hasPhoneViewer ? (
        <>
          <PhoneViewer
            items={viewerItems}
            total={viewerTotal}
            shots={shots.collection}
            souvenirs={souvenirControls}
            onLoadMore={canLoadNext ? loadNext : undefined}
          />
          {contentWarning}
        </>
      ) : (
        <>
          {viewer}
          <ScreenshotLightbox collection={shots.collection} />
        </>
      )}
    </div>
  );
}

export function CapturesView(props: Readonly<CapturesViewProps>) {
  const { userProfile } = useContext(userProfileContext);
  return userProfile ? <Captures {...props} userProfile={userProfile} /> : null;
}
