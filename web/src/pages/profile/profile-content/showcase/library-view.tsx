import {
  useCallback,
  useContext,
  useDeferredValue,
  useEffect,
  useMemo,
  useRef,
  useState,
  type FocusEvent,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import {
  ChevronDownIcon,
  FilterIcon,
  LockIcon,
  SearchIcon,
  SortDescIcon,
} from "@primer/octicons-react";
import { Button, GameContextMenu } from "@renderer/components";
import type { GameContextMenuGame } from "@renderer/components/game-context-menu/game-context-menu.types";
import {
  PHONE_LAYOUT_QUERY,
  useMediaQuery,
} from "@renderer/components/sidebar/sidebar-state";
import {
  useCollectionContextMenu,
  userProfileContext,
} from "@renderer/context";
import { selectLibraryPresentationIndex } from "@renderer/features/library-presentation";
import { useAppSelector } from "@renderer/hooks";
import { PROFILE_LIBRARY_SORT_STORAGE_KEY } from "@renderer/session-state-keys";
import { CountLabel } from "./count-label";
import { LibraryCard, type LibraryMenuPosition } from "./library-card";
import { LibraryEmpty } from "./library-empty";
import { LibraryFiltersMenu, useStoreLabel } from "./library-filters";
import { LibraryGrid } from "./library-grid";
import {
  applyOwnLibrary,
  buildSearchIndex,
  countLibrary,
  filterLibrary,
  getLibraryKey,
  getShownCollectionId,
  readLibrarySort,
  sortLibrary,
  toCollectionShow,
  type LibrarySort,
  type ProfileLibraryGame,
} from "./library-model";
import { TabEmpty } from "./tab-empty";
import { TabFailure } from "./tab-failure";
import {
  TabMenu,
  TabMenuHeading,
  TabMenuRadioGroup,
  TabMenuRadioItem,
} from "./tab-menu";
import { TabSkeleton } from "./tab-skeleton";
import { DEFAULT_LIBRARY_FILTERS, type LibraryFilters } from "./tab-state";
import { TabToolbar, TabToolbarFilter } from "./tab-toolbar";
import { useLibraryAdditions } from "./use-library-additions";
import { useLibraryCollections } from "./use-library-collections";
import { useOwnLibraryRefresh } from "./use-library-own-refresh";
import { useProfileLibrary } from "./use-profile-library";
import { useSearchPlaceholder } from "./use-search-placeholder";
import "./library-view.scss";

const SKELETON_CARDS = 10;
const SORT_MENU_WIDTH = 200;

interface LibraryViewProps {
  filters: LibraryFilters;
  requestedCollectionId: string | null;
  onFiltersChange: (update: Partial<LibraryFilters>) => void;
  onRequestedCollectionHandled: () => void;
}

interface OpenGameMenu {
  game: ProfileLibraryGame;
  position: LibraryMenuPosition;
  isVisible: boolean;
}

export function LibraryView(props: Readonly<LibraryViewProps>) {
  const { userProfile } = useContext(userProfileContext);
  return userProfile ? (
    <LibraryContent {...props} userId={userProfile.id} />
  ) : null;
}

function LibraryContent({
  userId,
  filters,
  requestedCollectionId,
  onFiltersChange,
  onRequestedCollectionHandled,
}: Readonly<LibraryViewProps & { userId: string }>) {
  const { t } = useTranslation(["user_profile", "library"]);
  const { userProfile, isMe } = useContext(userProfileContext);
  const hasAchievements = Boolean(userProfile?.hasActiveSubscription);

  const [savedSort, setSavedSort] = useState(readLibrarySort);
  const sort =
    !hasAchievements && savedSort === "achievementCount"
      ? "playedRecently"
      : savedSort;

  const {
    games: loadedGames,
    hasLoaded,
    isComplete,
    hasFailed,
    retry,
  } = useProfileLibrary(userId, sort);
  const {
    collections,
    hasLoaded: hasLoadedCollections,
    hasFailed: haveCollectionsFailed,
    isRetrying: isRetryingCollections,
    retry: retryCollections,
  } = useLibraryCollections(userId, isMe);
  useOwnLibraryRefresh(isMe);
  const { getAddition, toggleAddition } = useLibraryAdditions();
  const { openCollectionContextMenu } = useCollectionContextMenu();
  const { owned } = useAppSelector(selectLibraryPresentationIndex);
  const isOwnLibraryReady = useAppSelector(
    (state) => state.library.hasLoaded && !state.library.isSyncingRemote
  );
  const getStoreLabel = useStoreLabel();

  const games = useMemo(
    () =>
      (isMe && isOwnLibraryReady
        ? applyOwnLibrary(loadedGames, owned)
        : loadedGames
      ).filter((game) => !game.isConcealed),
    [isMe, isOwnLibraryReady, loadedGames, owned]
  );
  const counts = useMemo(() => countLibrary(games), [games]);
  const searchIndex = useMemo(() => buildSearchIndex(games), [games]);
  const deferredFilters = useDeferredValue(filters);
  const listedCollectionId = getShownCollectionId(deferredFilters.show);
  const shownGames = useMemo(
    () =>
      sortLibrary(filterLibrary(games, searchIndex, deferredFilters), sort, {
        keepServerOrder: !isComplete,
        pinnedFirst: !deferredFilters.search.trim(),
      }),
    [deferredFilters, games, isComplete, searchIndex, sort]
  );

  const shownCollectionId = getShownCollectionId(filters.show);
  const shownCollection = collections.find(
    (collection) => collection.id === shownCollectionId
  );
  const isCollectionGone =
    Boolean(shownCollectionId) && hasLoadedCollections && !shownCollection;

  useEffect(() => {
    if (isCollectionGone) onFiltersChange({ show: "all" });
  }, [isCollectionGone, onFiltersChange]);

  const hasRequestFailed =
    Boolean(requestedCollectionId) && haveCollectionsFailed;
  const isRetryingRequest =
    Boolean(requestedCollectionId) && isRetryingCollections;
  const isRequestedCollectionKnown = collections.some(
    (collection) => collection.id === requestedCollectionId
  );

  useEffect(() => {
    if (!requestedCollectionId || !hasLoadedCollections) return undefined;
    const timer = setTimeout(() => {
      onFiltersChange({
        show: isRequestedCollectionKnown
          ? toCollectionShow(requestedCollectionId)
          : "all",
      });
      onRequestedCollectionHandled();
    }, 0);
    return () => clearTimeout(timer);
  }, [
    hasLoadedCollections,
    isRequestedCollectionKnown,
    onFiltersChange,
    onRequestedCollectionHandled,
    requestedCollectionId,
  ]);

  const isPhone = useMediaQuery(PHONE_LAYOUT_QUERY);
  const isCountKnown =
    isComplete &&
    !hasRequestFailed &&
    !isRetryingRequest &&
    filters === deferredFilters;
  const searchPlaceholder = useSearchPlaceholder(
    isCountKnown && !filters.search ? shownGames.length : 0
  );

  const viewRef = useRef<HTMLDivElement>(null);
  const filtersRef = useRef<HTMLSpanElement>(null);
  const focusFilters = useCallback(() => {
    filtersRef.current?.querySelector("button")?.focus({ preventScroll: true });
  }, []);

  const [isPointerFocus, setIsPointerFocus] = useState(false);
  const handleControlsBlur = (event: FocusEvent<HTMLElement>) => {
    if (event.target.classList.contains("showcase-menu__trigger")) {
      setIsPointerFocus(false);
    }
  };

  const shouldFocusCardRef = useRef(false);
  useEffect(() => {
    if (!shouldFocusCardRef.current || shownGames.length === 0)
      return undefined;
    const frame = requestAnimationFrame(() => {
      shouldFocusCardRef.current = false;
      viewRef.current
        ?.querySelector<HTMLElement>(".library-card a")
        ?.focus({ preventScroll: true });
    });
    return () => cancelAnimationFrame(frame);
  }, [shownGames]);

  const [gameMenu, setGameMenu] = useState<OpenGameMenu | null>(null);
  const menuOpenerRef = useRef<HTMLElement | null>(null);

  const openGameMenu = useCallback(
    (
      game: ProfileLibraryGame,
      position: LibraryMenuPosition,
      opener: HTMLElement,
      isKeyboard: boolean
    ) => {
      menuOpenerRef.current = isKeyboard ? opener : null;
      setGameMenu({ game, position, isVisible: true });
    },
    []
  );

  const closeGameMenu = useCallback(() => {
    setGameMenu((current) => current && { ...current, isVisible: false });
    menuOpenerRef.current?.focus({ preventScroll: true });
    menuOpenerRef.current = null;
  }, []);

  const isGameMenuVisible = gameMenu?.isVisible ?? false;
  useEffect(() => {
    if (!isGameMenuVisible || !menuOpenerRef.current) return;
    document
      .querySelector<HTMLButtonElement>(".context-menu .context-menu__item")
      ?.focus({ preventScroll: true });
  }, [isGameMenuVisible]);

  const contextMenuGame = useMemo<GameContextMenuGame | null>(() => {
    if (!gameMenu) return null;
    const { game } = gameMenu;
    const own = owned.get(getLibraryKey(game));
    const local = own?.members.find(
      (member) => member.shop === game.shop && member.objectId === game.objectId
    );
    return {
      ...game,
      id: local?.id,
      executablePath: local?.executablePath ?? null,
      collectionIds: local?.collectionIds ?? game.collectionIds,
      launchOptions: local?.launchOptions,
      discs: local?.discs,
      selectedDiscPath: local?.selectedDiscPath,
      dontAskDiscSelection: local?.dontAskDiscSelection,
      favorite: own?.favorite ?? game.isFavorite,
    };
  }, [gameMenu, owned]);

  const renderGame = useCallback(
    (game: ProfileLibraryGame) => (
      <LibraryCard
        game={game}
        profileUserId={userId}
        hasAchievements={hasAchievements}
        isMe={isMe}
        addition={isMe ? "none" : getAddition(game)}
        onOpenMenu={openGameMenu}
        onToggleAddition={toggleAddition}
      />
    ),
    [getAddition, hasAchievements, isMe, openGameMenu, toggleAddition, userId]
  );

  const changeSort = (nextSort: string) => {
    setSavedSort(nextSort as LibrarySort);
    localStorage.setItem(PROFILE_LIBRARY_SORT_STORAGE_KEY, nextSort);
  };

  const showAll = () => {
    if (counts.all > 0) shouldFocusCardRef.current = true;
    else focusFilters();
    onFiltersChange(DEFAULT_LIBRARY_FILTERS);
  };

  const showHidden = () => {
    shouldFocusCardRef.current = true;
    onFiltersChange({ ...DEFAULT_LIBRARY_FILTERS, show: "hidden" });
  };

  const clearSearch = () => {
    onFiltersChange({ search: "" });
    viewRef.current?.querySelector("input")?.focus({ preventScroll: true });
  };

  if (isComplete && games.length === 0) {
    return (
      <LibraryEmpty isMe={isMe} displayName={userProfile?.displayName ?? ""} />
    );
  }

  const retryAll = () => {
    if (hasFailed) retry();
    if (hasRequestFailed) retryCollections();
  };

  const isToolbarDisabled =
    !hasLoaded || hasFailed || hasRequestFailed || isRetryingRequest;
  const activeFilters: {
    key: "show" | "store" | "completed";
    label: string;
    cleared: Partial<LibraryFilters>;
  }[] = [];
  if (filters.show === "favorites") {
    activeFilters.push({
      key: "show",
      label: t("favorites", { ns: "library" }),
      cleared: { show: "all" },
    });
  } else if (filters.show === "hidden") {
    activeFilters.push({
      key: "show",
      label: t("filter_hidden_games"),
      cleared: { show: "all" },
    });
  } else if (shownCollection) {
    activeFilters.push({
      key: "show",
      label: shownCollection.name,
      cleared: { show: "all" },
    });
  }
  if (filters.store) {
    activeFilters.push({
      key: "store",
      label: getStoreLabel(filters.store),
      cleared: { store: null },
    });
  }
  if (filters.onlyCompleted) {
    activeFilters.push({
      key: "completed",
      label: t("filter_only_completed"),
      cleared: { onlyCompleted: false },
    });
  }

  const sortOptions: { value: LibrarySort; label: string }[] = [
    { value: "playedRecently", label: t("widget_pick_recent") },
    { value: "playtime", label: t("sort_most_played", { ns: "library" }) },
    ...(hasAchievements
      ? [
          {
            value: "achievementCount" as const,
            label: t("sort_achievements", { ns: "library" }),
          },
        ]
      : []),
    { value: "titleAsc", label: t("library_sort_title_asc") },
    { value: "titleDesc", label: t("library_sort_title_desc") },
  ];

  let total: number | undefined = counts.all;
  if (deferredFilters.show === "hidden") total = undefined;
  else if (listedCollectionId) {
    total = counts.collections.get(listedCollectionId) ?? 0;
  }

  const search = deferredFilters.search.trim();
  const visibleCollections = isMe
    ? collections
    : collections.filter((collection) => counts.collections.has(collection.id));

  const isFailureLine = hasLoaded && !hasRequestFailed;
  const selectedSort = sortOptions.find((option) => option.value === sort);

  const renderBody = () => {
    if (hasRequestFailed) return null;
    if (shownGames.length > 0 && !isRetryingRequest) {
      return <LibraryGrid games={shownGames} renderGame={renderGame} />;
    }
    if (hasFailed) return null;
    if (!isComplete || isRetryingRequest) {
      return (
        <TabSkeleton
          count={SKELETON_CARDS}
          className="library-grid__skeleton"
          shapeClassName="library-grid__shape"
        />
      );
    }
    if (search) {
      return (
        <TabEmpty
          icon={SearchIcon}
          title={t("widget_empty_search_title", { query: search })}
          text={t("widget_empty_search_text")}
        >
          <Button
            theme="outline"
            data-track="profile_tab_clear"
            onClick={clearSearch}
          >
            {t("widget_empty_search_clear")}
          </Button>
        </TabEmpty>
      );
    }
    if (counts.all === 0 && deferredFilters.show !== "hidden") {
      return (
        <TabEmpty icon={LockIcon} title={t("filter_hidden_games_tip")}>
          <Button
            theme="outline"
            data-track="profile_tab_clear"
            onClick={showHidden}
          >
            {t("filter_hidden_games")}
          </Button>
        </TabEmpty>
      );
    }
    return (
      <TabEmpty
        icon={FilterIcon}
        title={t("widget_empty_filter_title")}
        text={t("filter_try_another")}
      >
        <Button
          theme="outline"
          data-track="profile_tab_clear"
          onClick={showAll}
        >
          {t("widget_empty_filter_all")}
        </Button>
      </TabEmpty>
    );
  };

  return (
    <div ref={viewRef} className="library-view">
      <TabToolbar
        search={{
          value: filters.search,
          placeholder: searchPlaceholder,
          isDisabled: isToolbarDisabled,
          onChange: (value) => onFiltersChange({ search: value }),
        }}
      >
        {!hasFailed && !hasRequestFailed && (
          <CountLabel
            kind="games"
            shown={shownGames.length}
            total={total}
            isLoading={!isComplete || isRetryingRequest}
          />
        )}
        <span
          className={cn("library-view__controls", {
            "library-view__controls--pointer": isPointerFocus,
          })}
          onPointerDownCapture={() => setIsPointerFocus(true)}
          onKeyDownCapture={() => setIsPointerFocus(false)}
          onBlur={handleControlsBlur}
        >
          <span ref={filtersRef} className="library-view__menu">
            <LibraryFiltersMenu
              userId={userId}
              filters={filters}
              activeLabels={activeFilters.map(({ label }) => label)}
              counts={counts}
              collections={visibleCollections}
              isMe={isMe}
              hasAchievements={hasAchievements}
              isDisabled={isToolbarDisabled}
              onFiltersChange={onFiltersChange}
              onFocusTrigger={focusFilters}
            />
          </span>
          {!isPhone &&
            activeFilters.map(({ key, label, cleared }) => (
              <TabToolbarFilter
                key={key}
                label={label}
                onRemove={() => {
                  onFiltersChange(cleared);
                  focusFilters();
                }}
              />
            ))}
          <span className="library-view__sort">
            <TabMenu
              label={t("sort_by", { ns: "library" })}
              track="profile_sort"
              minWidth={SORT_MENU_WIDTH}
              isDisabled={isToolbarDisabled}
              square={{
                icon: <SortDescIcon size={20} />,
                value: selectedSort?.label ?? "",
              }}
              trigger={
                <>
                  <SortDescIcon size={16} />
                  {selectedSort?.label}
                  <ChevronDownIcon
                    size={12}
                    className="library-view__sort-arrow"
                  />
                </>
              }
            >
              <TabMenuHeading>{t("sort_by", { ns: "library" })}</TabMenuHeading>
              <TabMenuRadioGroup value={sort} onValueChange={changeSort}>
                {sortOptions.map((option) => (
                  <TabMenuRadioItem
                    key={option.value}
                    mark="check"
                    {...option}
                  />
                ))}
              </TabMenuRadioGroup>
            </TabMenu>
          </span>
        </span>
      </TabToolbar>

      {renderBody()}

      {(hasFailed || hasRequestFailed) && (
        <TabFailure
          title={t(
            isFailureLine ? "library_load_more_failed" : "library_load_failed"
          )}
          isLine={isFailureLine}
          onRetry={retryAll}
        />
      )}

      {contextMenuGame && gameMenu && (
        <GameContextMenu
          game={contextMenuGame}
          visible={gameMenu.isVisible}
          position={gameMenu.position}
          onClose={closeGameMenu}
          onCollectionContextMenu={openCollectionContextMenu}
        />
      )}
    </div>
  );
}
