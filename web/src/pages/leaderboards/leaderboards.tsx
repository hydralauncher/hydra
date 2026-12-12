import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { TrophyIcon } from "@primer/octicons-react";
import { SkeletonTheme } from "react-loading-skeleton";
import { useTranslation } from "react-i18next";
import {
  Navigate,
  useLocation,
  useNavigate,
  useParams,
  useSearchParams,
} from "react-router";

import { Button } from "@renderer/components";
import type { LeaderboardUser } from "../game-details/leaderboard/game-leaderboard";
import { useLeaderboardFilters } from "../game-details/leaderboard/use-leaderboard-filters";
import {
  GLOBAL_LEADERBOARD_SCOPES,
  LEADERBOARD_PAGE_TABS,
  normalizeMyGames,
  resolveWeekRange,
  type GlobalLeaderboardScope,
  type LeaderboardPageTab,
  type MetricDefinition,
} from "./global-leaderboard";
import { useFeature, useGlobalLeaderboardsFeature } from "@renderer/hooks";
import { useDocumentTitle } from "@renderer/hooks/use-document-title";
import { bridge } from "@renderer/platform";
import {
  attributeNextLeaderboardRequest,
  leaderboardsCache,
} from "@renderer/services/leaderboards-cache";
import {
  AuthPage,
  buildLeaderboardBoardPath,
  buildLeaderboardsPath,
  isLeaderboardSourceParam,
} from "@shared";
import { useApiResource, useLeaderboardViewer } from "./leaderboards-api";
import { BadgesSection } from "./badges-section";
import { HeaderSelector } from "./header-selector";
import { BlockMessage } from "./leaderboard-bits";
import {
  buildRivalBundleRequest,
  buildRivalFullRequest,
  buildRivalGameRequest,
  gameKey,
  getBoardRace,
  getClosestRace,
  getGameRace,
  normalizeRivalBoard,
  normalizeRivalBundle,
  RIVAL_GAME_METRIC,
  type RivalGameRef,
} from "./rival";
import { RivalRail, type RivalRailItem } from "./rival-rail";
import { RivalView } from "./rival-view";
import { StatsTab } from "./stats-tab";
import { useLinkedGame } from "./use-linked-game";
import { useRivalText } from "./use-rival-text";
import { WeekSubtitle } from "./week-subtitle";
import "../game-details/leaderboard/leaderboard.scss";
import "./leaderboards.scss";
import "./rival.scss";

// Games whose art fills the header of a board that is not about one game.
const RIVAL_ART_GAMES = 5;
const MS_PER_SECOND = 1000;
const SCOPE_STORAGE_KEY = "leaderboard-scope";
const BUNDLE_PATH = "/leaderboards";
const GAME_METRIC: MetricDefinition = {
  id: RIVAL_GAME_METRIC,
  valueType: "duration",
  label: RIVAL_GAME_METRIC,
};
const NO_REQUEST = { params: {}, needsAuth: true };
// Friends first: it is the scope the page opens on.
const RIVAL_SCOPES: GlobalLeaderboardScope[] = ["friends", "global"];

const isScope = (value: string | null): value is GlobalLeaderboardScope =>
  (GLOBAL_LEADERBOARD_SCOPES as readonly (string | null)[]).includes(value);

// The friends ranking opens first until the viewer picks a scope.
const getLinkedScope = (scopeParam: string | null) => {
  if (isScope(scopeParam)) return scopeParam;
  return localStorage.getItem(SCOPE_STORAGE_KEY) ? null : "friends";
};

function LeaderboardsPage({
  viewerUser,
}: Readonly<{ viewerUser: LeaderboardUser }>) {
  const { t } = useTranslation("leaderboards");
  useDocumentTitle(t("title"));
  const [searchParams, setSearchParams] = useSearchParams();
  const navigate = useNavigate();
  const { key: locationKey } = useLocation();
  // Path: /leaderboards (a metric's board), /leaderboards/stats,
  // /leaderboards/games, or /leaderboards/games/:shop/:objectId for one
  // game's board.
  const {
    tab: tabParam = null,
    shop: shopParam = null,
    objectId: objectIdParam = null,
  } = useParams();
  const scopeParam = searchParams.get("scope");
  const metricParam = searchParams.get("metric");
  const linkedTab = (
    LEADERBOARD_PAGE_TABS as readonly (string | null)[]
  ).includes(tabParam)
    ? (tabParam as LeaderboardPageTab)
    : null;
  const linkedGame = useMemo<RivalGameRef | null>(
    () =>
      tabParam === "games" && shopParam && objectIdParam
        ? { shop: shopParam, objectId: objectIdParam }
        : null,
    [objectIdParam, shopParam, tabParam]
  );
  const [requestedTab, setRequestedTab] = useState<LeaderboardPageTab>(
    linkedTab ?? "ranking"
  );
  const [requestedMetric, setRequestedMetric] = useState<string | null>(
    linkedGame ? null : metricParam
  );

  const { scope, setScope, showScope } = useLeaderboardFilters({
    scope: getLinkedScope(scopeParam),
  });
  const [selectedGameKey, setSelectedGameKey] = useState<string | null>(
    linkedGame ? gameKey(linkedGame) : null
  );
  const [generation, setGeneration] = useState(0);

  const sourceParam = searchParams.get("source");
  const attributedSourceRef = useRef<string | null>(null);
  if (!sourceParam) attributedSourceRef.current = null;
  if (
    isLeaderboardSourceParam(sourceParam) &&
    metricParam &&
    attributedSourceRef.current !== searchParams.toString()
  ) {
    attributedSourceRef.current = searchParams.toString();
    attributeNextLeaderboardRequest({
      path: linkedGame
        ? buildLeaderboardBoardPath(RIVAL_GAME_METRIC, linkedGame)
        : BUNDLE_PATH,
      scope: isScope(scopeParam) ? scopeParam : "global",
      period: "week",
      source: sourceParam,
    });
  }

  useEffect(() => {
    if (metricParam && !linkedGame) setRequestedMetric(metricParam);
  }, [metricParam, linkedGame, locationKey]);

  useEffect(() => {
    if (isScope(scopeParam)) showScope(scopeParam);
  }, [scopeParam, locationKey, showScope]);

  useEffect(() => {
    if (!sourceParam) return;
    setSearchParams(
      (params) => {
        params.delete("source");
        return params;
      },
      { replace: true }
    );
  }, [sourceParam, setSearchParams]);

  const { isFeatureEnabled, Feature } = useFeature();
  const showBadges = isFeatureEnabled(Feature.LeaderboardBadges);

  useEffect(() => {
    if (linkedTab) setRequestedTab(linkedTab);
    if (linkedGame) setSelectedGameKey(gameKey(linkedGame));
  }, [linkedTab, linkedGame]);

  // The page is a list of the viewer's races of the week: one request for
  // their games, one for every metric's board and the metric catalogue.
  const games = useApiResource(
    "/leaderboards/me/games",
    { params: { window: "week", scope }, needsAuth: true },
    normalizeMyGames
  );
  const rivalRequest = buildRivalBundleRequest(scope);
  const rivalBundle = useApiResource(
    rivalRequest.path,
    rivalRequest.options,
    normalizeRivalBundle
  );
  const lastGamesRef = useRef(games.data);
  if (games.data) lastGamesRef.current = games.data;
  const shownGames =
    games.data ?? (games.isLoading ? lastGamesRef.current : null);
  const myGames = useMemo(() => shownGames ?? [], [shownGames]);

  // Without a game to show, a link to the games falls back to the metrics.
  const hasNoGameToShow =
    !linkedGame && !games.isLoading && myGames.length === 0;
  const tab: LeaderboardPageTab =
    requestedTab === "games" && hasNoGameToShow ? "ranking" : requestedTab;

  // A linked game outside the viewer's list is not in the rail, so nothing is
  // selected there. Otherwise the first game stands in for an unlisted one.
  const isSelectedGameListed = myGames.some(
    (game) => gameKey(game) === selectedGameKey
  );
  let activeGameKey = selectedGameKey;
  if (!isSelectedGameListed) {
    activeGameKey = linkedGame || !myGames[0] ? null : gameKey(myGames[0]);
  }

  const availableMetrics = useMemo(
    () => rivalBundle.data?.metrics ?? [],
    [rivalBundle.data]
  );
  const metric =
    availableMetrics.find((definition) => definition.id === requestedMetric) ??
    availableMetrics[0] ??
    null;

  const loadedBoard =
    Object.values(rivalBundle.data?.boards ?? {}).find(
      (board) => board?.periodEnd
    ) ?? null;
  const lastBoardRef = useRef(loadedBoard);
  if (loadedBoard) lastBoardRef.current = loadedBoard;
  const referenceBoard = loadedBoard ?? lastBoardRef.current;
  const [weekClock, setWeekClock] = useState(Date.now);
  const weekRange = useMemo(
    () => resolveWeekRange(referenceBoard, weekClock),
    [referenceBoard, weekClock]
  );

  const weekKey = weekRange.start.toISOString().slice(0, 10);
  const lastWeekKeyRef = useRef(weekKey);

  useEffect(() => {
    if (lastWeekKeyRef.current === weekKey) return;
    lastWeekKeyRef.current = weekKey;
    setGeneration((value) => value + 1);
  }, [weekKey]);

  const { retry: retryRaces } = rivalBundle;
  const { retry: retryGames } = games;
  // The URL follows the view. Leaving a game that came from a game page's
  // link drops the link, so it does not come back when the viewer returns to
  // their own games.
  const handleViewChange = (
    value: LeaderboardPageTab,
    metricId: string | null = null
  ) => {
    setRequestedTab(value);
    navigate(buildLeaderboardsPath({ tab: value, metric: metricId }), {
      replace: true,
    });
    window.scrollTo({ top: 0 });
  };

  const openMetric = (value: string) => {
    setRequestedMetric(value);
    handleViewChange("ranking", value);
  };

  const openGame = (key: string) => {
    setSelectedGameKey(key);
    handleViewChange("games");
  };

  const rivalText = useRivalText();
  const secondsLeft = Math.max(
    0,
    (weekRange.end.getTime() - Date.now()) / MS_PER_SECOND
  );
  const metricItems: RivalRailItem[] = availableMetrics.map((definition) => {
    const board = rivalBundle.data?.boards[definition.id] ?? null;

    return {
      key: `metric:${definition.id}`,
      to: buildLeaderboardsPath({ tab: "ranking", metric: definition.id }),
      title: rivalText.title(definition),
      metric: definition,
      isGame: false,
      value: board?.viewer?.value ?? null,
      race: getBoardRace(board, {
        scope,
        metric: definition.id,
        isTimed: definition.valueType === "duration",
        secondsLeft,
      }),
      onSelect: () => openMetric(definition.id),
    };
  });
  const gameItems: RivalRailItem[] = myGames.map((game) => ({
    key: `game:${gameKey(game)}`,
    to: buildLeaderboardsPath({ game }),
    title: game.title,
    metric: GAME_METRIC,
    coverImageUrl: game.coverImageUrl,
    isGame: true,
    value: game.value,
    race: getGameRace(game, { scope, secondsLeft }),
    onSelect: () => openGame(gameKey(game)),
  }));
  const railItems = [...metricItems, ...gameItems];
  // The same places as the rail, where tied players share the better one.
  const standings = rivalBundle.data
    ? Object.fromEntries(
        metricItems.flatMap(({ metric: definition, race }) =>
          race && race.kind !== "unranked"
            ? [[definition.id, { rank: race.rank, value: race.value }]]
            : []
        )
      )
    : null;
  const isRailLoaded = !rivalBundle.isLoading && !games.isLoading;
  const closestItem = isRailLoaded
    ? (getClosestRace(railItems.map((item) => ({ id: item, race: item.race })))
        ?.id ?? null)
    : null;

  // A link or a click picks the board. Until then, the closest race opens.
  const hasPickedBoard = Boolean(metricParam || linkedTab);
  let openKey: string | null = null;
  if (tab === "games") openKey = activeGameKey && `game:${activeGameKey}`;
  else if (hasPickedBoard) openKey = metric && `metric:${metric.id}`;
  else if (isRailLoaded) openKey = (closestItem ?? metricItems[0])?.key ?? null;
  const openItem = railItems.find((item) => item.key === openKey) ?? null;
  const listedGame =
    myGames.find((game) => `game:${gameKey(game)}` === openKey) ?? null;
  const unlistedGame = !listedGame && tab === "games" ? linkedGame : null;
  const unlistedGameAssets = useLinkedGame(unlistedGame);
  const openGameRef: RivalGameRef | null = listedGame ?? unlistedGame;
  const openGameAssets = listedGame ?? unlistedGameAssets;

  const isBoardOpen = tab !== "stats";
  const gameRequest = openGameRef
    ? buildRivalGameRequest(openGameRef, scope)
    : null;
  const gameBoard = useApiResource(
    isBoardOpen && gameRequest ? gameRequest.path : null,
    gameRequest?.options ?? NO_REQUEST,
    normalizeRivalBoard
  );
  const openBoard = openGameRef
    ? gameBoard
    : {
        data:
          (openItem && rivalBundle.data?.boards[openItem.metric.id]) ?? null,
        hasError: rivalBundle.hasError,
        retry: rivalBundle.retry,
      };
  const openMetricDefinition = openItem?.metric ?? GAME_METRIC;
  const openRace = getBoardRace(openBoard.data, {
    scope,
    metric: openMetricDefinition.id,
    isTimed: openMetricDefinition.valueType === "duration",
    secondsLeft,
  });

  const { retry: retryGameBoard } = gameBoard;
  const handleWeekEnd = useCallback(() => {
    leaderboardsCache.clear();
    setWeekClock(Date.now());
    retryRaces();
    retryGames();
    retryGameBoard();
  }, [retryRaces, retryGames, retryGameBoard]);

  // A board opened from a notification is loaded again, with its source.
  const refetchedSourceRef = useRef(attributedSourceRef.current);
  useEffect(() => {
    const attributed = attributedSourceRef.current;
    if (!attributed) {
      refetchedSourceRef.current = null;
      return;
    }
    if (attributed === refetchedSourceRef.current) return;
    refetchedSourceRef.current = attributed;
    setGeneration((value) => value + 1);
    retryRaces();
    retryGameBoard();
  }, [searchParams, retryRaces, retryGameBoard]);

  // Without a friend on the board, the viewer's place among all players.
  const isAlone = isBoardOpen && openRace?.kind === "alone";
  const globalBundleRequest = buildRivalBundleRequest("global");
  const globalBundle = useApiResource(
    isAlone && !openGameRef ? globalBundleRequest.path : null,
    globalBundleRequest.options,
    normalizeRivalBundle
  );
  const globalGameRequest = openGameRef
    ? buildRivalGameRequest(openGameRef, "global")
    : null;
  const globalGameBoard = useApiResource(
    isAlone && globalGameRequest ? globalGameRequest.path : null,
    globalGameRequest?.options ?? NO_REQUEST,
    normalizeRivalBoard
  );
  const globalBoard = openGameRef
    ? globalGameBoard.data
    : (globalBundle.data?.boards[openMetricDefinition.id] ?? null);
  const globalStanding =
    globalBoard?.viewer && globalBoard.total
      ? { ...globalBoard.viewer, total: globalBoard.total }
      : null;

  const artGames = openGameRef
    ? [openGameAssets]
    : myGames.slice(0, RIVAL_ART_GAMES);
  const artUrls = artGames.flatMap(
    (game) => game?.heroImageUrl ?? game?.coverImageUrl ?? []
  );

  return (
    <SkeletonTheme baseColor="#1c1c1c" highlightColor="#444">
      <section className="leaderboards">
        <header className="leaderboards__header">
          <div className="leaderboards__heading">
            <h1 className="leaderboards__title">{t("title")}</h1>
            <p className="leaderboards__period">
              <WeekSubtitle weekRange={weekRange} onWeekEnd={handleWeekEnd} />
            </p>
          </div>

          <div className="leaderboards__toggles">
            <HeaderSelector
              label={t("scope_label")}
              value={scope}
              onChange={setScope}
              options={RIVAL_SCOPES.map((id) => ({
                id,
                label: t(`scope_${id}`),
              }))}
            />
          </div>
        </header>

        <div className="leaderboards__body">
          <RivalRail
            metrics={metricItems}
            games={gameItems}
            isMetricsLoading={rivalBundle.isLoading}
            isGamesLoading={games.isLoading}
            selectedKey={isBoardOpen ? openKey : null}
            closestKey={closestItem?.key ?? null}
            viewerUser={viewerUser}
            statsPath={buildLeaderboardsPath({ tab: "stats" })}
            isStatsSelected={!isBoardOpen}
            onSelectStats={() => handleViewChange("stats")}
          />

          <div key={generation} className="leaderboards__content">
            {isBoardOpen ? (
              <RivalView
                boardKey={`${openKey}:${scope}:${weekKey}`}
                title={
                  openItem?.title ??
                  openGameAssets?.title ??
                  (metric && !openGameRef ? rivalText.title(metric) : "")
                }
                metric={openMetricDefinition}
                game={openGameRef}
                artUrls={artUrls}
                board={openBoard.data}
                race={openRace}
                hasError={openBoard.hasError}
                scope={scope}
                viewerUser={viewerUser}
                closest={
                  closestItem && closestItem.key !== openKey
                    ? {
                        title: closestItem.title,
                        to: closestItem.to,
                        onOpen: closestItem.onSelect,
                      }
                    : null
                }
                globalStanding={globalStanding}
                fullRequest={buildRivalFullRequest(
                  openMetricDefinition.id,
                  openGameRef,
                  scope
                )}
                onRetry={openBoard.retry}
                onSeeGlobal={() => setScope("global")}
              />
            ) : (
              <>
                <StatsTab
                  standings={standings}
                  isLoading={rivalBundle.isLoading}
                  hasError={rivalBundle.hasError}
                  metrics={availableMetrics}
                  viewerUser={viewerUser}
                  onOpenMetric={openMetric}
                  onRetry={rivalBundle.retry}
                />
                {showBadges && <BadgesSection />}
              </>
            )}
          </div>
        </div>
      </section>
    </SkeletonTheme>
  );
}

// The page is the viewer's own races, so it has nothing to show a visitor.
function LeaderboardsSignIn() {
  const { t } = useTranslation(["leaderboards", "leaderboard"]);
  useDocumentTitle(t("title"));

  return (
    <section className="leaderboards">
      <header className="leaderboards__header">
        <div className="leaderboards__heading">
          <h1 className="leaderboards__title">{t("title")}</h1>
        </div>
      </header>

      <div className="leaderboards__board leaderboards__board--empty">
        <BlockMessage
          icon={<TrophyIcon size={32} />}
          title={t("rival_sign_in_title")}
          description={t("rival_sign_in_description")}
          action={
            <Button
              theme="primary"
              data-track="sign_in"
              onClick={() => bridge.openAuthWindow(AuthPage.SignIn)}
            >
              {t("sign_in", { ns: "leaderboard" })}
            </Button>
          }
        />
      </div>
    </section>
  );
}

export default function Leaderboards() {
  const { isEnabled, isLoaded } = useGlobalLeaderboardsFeature();
  const { viewerUser } = useLeaderboardViewer();

  if (!isEnabled) return isLoaded ? <Navigate to="/" replace /> : null;
  if (!viewerUser) return <LeaderboardsSignIn />;

  return <LeaderboardsPage viewerUser={viewerUser} />;
}
