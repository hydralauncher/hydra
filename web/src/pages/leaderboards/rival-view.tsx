import { useState } from "react";
import cn from "classnames";
import { TrophyIcon } from "@primer/octicons-react";
import Skeleton from "react-loading-skeleton";
import { Trans, useTranslation } from "react-i18next";
import { Link } from "react-router";

import { Avatar, Button, RankMedal } from "@renderer/components";
import { LEADERBOARD_HEADER_BANNER_IMAGE_SIZE } from "@renderer/constants";
import { useFeature, useFormat, useProcessedImage } from "@renderer/hooks";
import { bridge } from "@renderer/platform";
import { buildProfilePath } from "@shared";
import type {
  LeaderboardEntry,
  LeaderboardRequestOptions,
  LeaderboardUser,
} from "../game-details/leaderboard/game-leaderboard";
import { LeaderboardRow } from "../game-details/leaderboard/leaderboard-row";
import { requestAddFriendMode } from "../friends-window/add-friend-request";
import type {
  GlobalLeaderboardScope,
  MetricDefinition,
} from "./global-leaderboard";
import { BlockError } from "./leaderboard-bits";
import { useApiResource } from "./leaderboards-api";
import { ReportCheaterButton, ReportCheaterModal } from "./report-cheater";
import {
  getRivalRows,
  hasMedals,
  normalizeRivalBoard,
  RIVAL_PODIUM_SIZE,
  RIVAL_TOP_SIZE,
  type Race,
  type RivalBoard,
  type RivalGameRef,
  type RivalStanding,
} from "./rival";
import { useRivalText } from "./use-rival-text";

const STREAK_METRIC = "streak";
const ROW_SKELETON_KEYS = ["first", "second", "third", "fourth", "fifth"];

export interface RivalViewProps {
  // Changes with the board and the scope, so the entry motion plays again.
  boardKey: string;
  title: string;
  metric: MetricDefinition;
  // The game of a game's board.
  game: RivalGameRef | null;
  // The game's art, or the art of the viewer's games of the week.
  artUrls: string[];
  board: RivalBoard | null;
  race: Race | null;
  hasError: boolean;
  scope: GlobalLeaderboardScope;
  viewerUser: LeaderboardUser;
  // The board where the viewer is closest to moving up, when it is another.
  closest: { title: string; to: string; onOpen: () => void } | null;
  // The viewer among all players, for a board without friends.
  globalStanding: (RivalStanding & { total: number }) | null;
  // The same board from its first place down, loaded when the viewer asks.
  fullRequest: { path: string; options: LeaderboardRequestOptions };
  onRetry: () => void;
  onSeeGlobal: () => void;
}

function ArtSlice({ url }: Readonly<{ url: string }>) {
  const art = useProcessedImage(url, LEADERBOARD_HEADER_BANNER_IMAGE_SIZE);

  return (
    <span className="leaderboards-rival__art-slice">
      {art && <img src={art} alt="" decoding="async" />}
    </span>
  );
}

function Rich({
  i18nKey,
  values,
}: Readonly<{ i18nKey: string; values: Record<string, string> }>) {
  const { t } = useTranslation("leaderboards");

  // Names can contain tags, so they are escaped before the tags in the
  // sentence are read; Trans unescapes them again when rendered.
  return (
    <Trans
      t={t}
      i18nKey={i18nKey}
      values={values}
      components={{ b: <b /> }}
      tOptions={{ interpolation: { escapeValue: true } }}
    />
  );
}

function useAction(
  race: Race,
  metric: MetricDefinition
): React.ReactNode | null {
  const { t } = useTranslation("leaderboards");
  const { numberFormatter } = useFormat();
  const text = useRivalText();
  const amount = text.amount(metric, race.need);

  if (race.kind === "lead") return t("rival_act_lead");
  if (metric.id === STREAK_METRIC) return t("rival_act_streak");
  if (!race.isReachable) return null;
  if (race.kind === "behind" && race.rival) {
    return (
      <Rich
        i18nKey="rival_act_behind"
        values={{ amount, rank: numberFormatter.format(race.rival.rank) }}
      />
    );
  }
  if (race.kind === "tie") {
    return (
      <Rich
        i18nKey="rival_act_tie"
        values={{ amount, rank: numberFormatter.format(race.rank) }}
      />
    );
  }
  if (race.kind === "outside") {
    return <Rich i18nKey="rival_act_outside" values={{ amount }} />;
  }
  return null;
}

function FaceOff({
  boardKey,
  race,
  metric,
  scope,
  viewerUser,
}: Readonly<
  Pick<RivalViewProps, "boardKey" | "metric" | "scope" | "viewerUser"> & {
    race: Race;
  }
>) {
  const { t } = useTranslation(["leaderboards", "leaderboard"]);
  const { numberFormatter } = useFormat();
  const text = useRivalText();
  const { rival } = race;
  const isTimed = metric.valueType === "duration";
  const isCutoff = race.kind === "outside";

  let gapBig = t("rival_tied");
  let gapSmall = t("rival_tied_for", {
    rank: numberFormatter.format(race.rank),
  });
  if (race.kind !== "tie") {
    const side = race.kind === "lead" ? "ahead" : "behind";
    gapBig = isTimed
      ? text.duration(race.gap)
      : numberFormatter.format(race.gap);
    gapSmall = isTimed
      ? t(`rival_${side}`)
      : t(`rival_${side}_unit`, { unit: text.unit(metric, race.gap) });
  }

  const rivalBody = rival && (
    <>
      {isCutoff ? (
        <span className="leaderboards-rival__cutoff" aria-hidden="true">
          {RIVAL_TOP_SIZE}
        </span>
      ) : (
        <span className="leaderboards-rival__face">
          <Avatar
            size={96}
            src={rival.user?.profileImageUrl}
            alt={rival.user?.displayName ?? ""}
          />
        </span>
      )}
      <span className="leaderboards-rival__who-text">
        <span className="leaderboards-rival__who-name">
          {isCutoff ? t("rival_top_100") : rival.user?.displayName}
        </span>
        <span className="leaderboards-rival__who-value">
          {text.value(metric, rival.value)}
        </span>
        <span className="leaderboards-rival__who-place">
          {!isCutoff && rival.rank <= RIVAL_PODIUM_SIZE && hasMedals(race) ? (
            <RankMedal rank={rival.rank} />
          ) : (
            text.ordinal(rival.rank)
          )}
        </span>
      </span>
    </>
  );

  return (
    <div key={boardKey} className="leaderboards-rival__face-off">
      <Link
        to={buildProfilePath(viewerUser.id)}
        className="leaderboards-rival__who leaderboards-rival__who--viewer"
      >
        <span className="leaderboards-rival__face">
          <Avatar
            size={96}
            src={viewerUser.profileImageUrl}
            alt={viewerUser.displayName}
          />
        </span>
        <span className="leaderboards-rival__who-text">
          <span className="leaderboards-rival__who-name">
            {t("you", { ns: "leaderboard" })}
          </span>
          <span className="leaderboards-rival__who-value">
            {text.value(metric, race.value)}
          </span>
          <span className="leaderboards-rival__who-place">
            {text.place(race, scope)}
          </span>
        </span>
      </Link>

      <div className="leaderboards-rival__gap">
        <strong>{gapBig}</strong>
        <span>{gapSmall}</span>
      </div>

      {rival?.user && !isCutoff ? (
        <Link
          to={buildProfilePath(rival.user.id)}
          className="leaderboards-rival__who leaderboards-rival__who--rival"
        >
          {rivalBody}
        </Link>
      ) : (
        <div className="leaderboards-rival__who leaderboards-rival__who--rival">
          {rivalBody}
        </div>
      )}
    </div>
  );
}

function RaceBody({
  props,
  race,
}: Readonly<{ props: RivalViewProps; race: Race }>) {
  const { t } = useTranslation("leaderboards");
  const text = useRivalText();
  const { metric, closest } = props;
  const action = useAction(race, metric);
  const chaser =
    race.kind !== "lead" && race.below && race.value > race.below.value
      ? race.below
      : null;

  return (
    <>
      <FaceOff
        boardKey={props.boardKey}
        race={race}
        metric={metric}
        scope={props.scope}
        viewerUser={props.viewerUser}
      />

      {(action || closest) && (
        <div className="leaderboards-rival__callout">
          {action ? (
            <p>{action}</p>
          ) : (
            closest && (
              <>
                <p>
                  <Rich
                    i18nKey="rival_act_closer"
                    values={{ board: closest.title }}
                  />
                </p>
                <Link
                  to={closest.to}
                  data-track="leaderboards_board"
                  className="button button--outline leaderboards-rival__link-button"
                  onClick={(event) => {
                    event.preventDefault();
                    closest.onOpen();
                  }}
                >
                  {t("rival_go")}
                </Link>
              </>
            )
          )}
        </div>
      )}

      <p className="leaderboards-rival__chaser">
        {chaser && (
          <Rich
            i18nKey="rival_chaser"
            values={{
              name: chaser.user.displayName,
              amount: text.amount(metric, race.value - chaser.value),
            }}
          />
        )}
      </p>
    </>
  );
}

function Standing({
  props,
  race,
}: Readonly<{ props: RivalViewProps; race: Race }>) {
  const { t } = useTranslation("leaderboards");
  const { numberFormatter } = useFormat();
  const text = useRivalText();
  const { metric, viewerUser, globalStanding } = props;
  const isAlone = race.kind === "alone";

  let line = text.raceLine(race, metric);
  if (isAlone) {
    line = props.game
      ? t("rival_empty_game", { board: props.title })
      : t("empty_friends_title");
  } else if (race.kind === "solo") {
    line = text.place(race, props.scope);
  }

  return (
    <>
      <div className="leaderboards-rival__standing">
        <span className="leaderboards-rival__face">
          <Avatar
            size={96}
            src={viewerUser.profileImageUrl}
            alt={viewerUser.displayName}
          />
        </span>
        <div className="leaderboards-rival__standing-text">
          <p>{line}</p>
          {isAlone && globalStanding && (
            <small>
              <Rich
                i18nKey="rival_empty_global"
                values={{
                  rank: numberFormatter.format(globalStanding.rank),
                  total: numberFormatter.format(globalStanding.total),
                }}
              />
            </small>
          )}
        </div>
      </div>

      {isAlone && (
        <div className="leaderboards-rival__standing-actions">
          <Button
            theme="primary"
            data-track="leaderboards_option"
            onClick={props.onSeeGlobal}
          >
            {t("see_global_ranking")}
          </Button>
          <Button
            theme="outline"
            data-track="leaderboards_option"
            onClick={() => {
              requestAddFriendMode();
              void bridge.openFriendsWindow();
            }}
          >
            {t("rival_add_friends")}
          </Button>
        </div>
      )}
    </>
  );
}

// One board as a race: the viewer against the player right ahead of them,
// what it takes to pass, and the ranking around the two.
export function RivalView(props: Readonly<RivalViewProps>) {
  const { t } = useTranslation(["leaderboards", "leaderboard"]);
  const text = useRivalText();
  const { board, race, metric, scope, viewerUser, boardKey } = props;
  const isGame = props.game !== null;
  const { isFeatureEnabled, Feature } = useFeature();
  const canReport = isFeatureEnabled(Feature.LeaderboardReports);
  const [reported, setReported] = useState<LeaderboardEntry | null>(null);
  // The board whose whole ranking the viewer asked for.
  const [wholeKey, setWholeKey] = useState<string | null>(null);
  const isWholeAsked = wholeKey === boardKey;
  const whole = useApiResource(
    isWholeAsked ? props.fullRequest.path : null,
    props.fullRequest.options,
    normalizeRivalBoard
  );
  // A full answer without the viewer is an old API's, unless the viewer has
  // no place on this board either.
  const wholeBoard =
    isWholeAsked && whole.data && (whole.data.viewer || !board?.viewer)
      ? whole.data
      : null;
  const isRace =
    race !== null &&
    (race.kind === "lead" ||
      race.kind === "tie" ||
      race.kind === "behind" ||
      race.kind === "outside");
  const rows =
    board && race && race.kind !== "alone"
      ? getRivalRows(
          wholeBoard ?? board,
          race,
          scope,
          viewerUser,
          wholeBoard !== null
        )
      : [];
  const hasMore =
    race !== null &&
    !wholeBoard &&
    Math.max(race.total, board?.total ?? 0) > rows.length;
  const medals = race && hasMedals(race) ? "medal" : "number";

  let subtitle = t("rival_week_only");
  if (isGame) subtitle = t("rival_this_week", { metric: t("metric_playtime") });
  else if (metric.id === STREAK_METRIC) subtitle = t("rival_streak_now");

  const renderBody = () => {
    if (props.hasError) return <BlockError onRetry={props.onRetry} />;
    if (!race) {
      return <Skeleton className="leaderboards-rival__hero-skeleton" />;
    }
    return isRace ? (
      <RaceBody props={props} race={race} />
    ) : (
      <Standing props={props} race={race} />
    );
  };

  return (
    <>
      <section
        className="leaderboards-rival__hero"
        aria-labelledby="rival-title"
      >
        <div
          className={cn("leaderboards-rival__art", {
            "leaderboards-rival__art--slices": !isGame,
          })}
          aria-hidden="true"
        >
          {props.artUrls.map((url) => (
            <ArtSlice key={url} url={url} />
          ))}
        </div>

        <div className="leaderboards-rival__heading">
          <h2 id="rival-title">{props.title}</h2>
          <p>{subtitle}</p>
        </div>

        {renderBody()}
      </section>

      {!props.hasError && (rows.length > 0 || !race) && (
        <section
          className="leaderboards-rival__list"
          aria-labelledby="rival-ranking"
        >
          <h2 id="rival-ranking">{t("rival_ranking")}</h2>
          {race ? (
            <ol className="leaderboards-rival__rows">
              {rows.map((row) => (
                <LeaderboardRow
                  key={row.entry.user.id}
                  row={{ ...row, progress: 0 }}
                  value={text.value(metric, row.entry.value)}
                  showProgress={false}
                  strip
                  stripRank={medals}
                  action={
                    canReport && !row.isViewer ? (
                      <ReportCheaterButton
                        entry={row.entry}
                        onReport={setReported}
                      />
                    ) : null
                  }
                  reserveAction={canReport}
                />
              ))}
            </ol>
          ) : (
            <div className="leaderboards__skeleton" aria-busy="true">
              {ROW_SKELETON_KEYS.map((key) => (
                <Skeleton key={key} className="leaderboards__skeleton-row" />
              ))}
            </div>
          )}

          {hasMore && (
            <div className="leaderboards-rival__list-footer">
              <button
                type="button"
                data-track="leaderboards_load_more"
                className="leaderboard-section__see-all"
                disabled={isWholeAsked && whole.isLoading}
                aria-busy={isWholeAsked && whole.isLoading}
                onClick={() => {
                  if (isWholeAsked) whole.retry();
                  else setWholeKey(boardKey);
                }}
              >
                <TrophyIcon size={12} />
                {t("see_full_ranking", { ns: "leaderboard" })}
              </button>
            </div>
          )}
        </section>
      )}

      <ReportCheaterModal
        entry={reported}
        context={{
          metric: metric.id,
          window: "week",
          scope,
          game: props.game,
        }}
        formatValue={(value) => text.value(metric, value)}
        onClose={() => setReported(null)}
      />
    </>
  );
}
