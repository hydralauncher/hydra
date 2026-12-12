import { useEffect, useRef } from "react";
import cn from "classnames";
import { GraphIcon } from "@primer/octicons-react";
import Skeleton from "react-loading-skeleton";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { Avatar } from "@renderer/components";
import { LEADERBOARD_SIDEBAR_COVER_IMAGE_SIZE } from "@renderer/constants";
import { useFormat, useProcessedImage } from "@renderer/hooks";
import type { LeaderboardUser } from "../game-details/leaderboard/game-leaderboard";
import type { MetricDefinition } from "./global-leaderboard";
import { isPlainClick } from "./is-plain-click";
import { hasMedals, RIVAL_PODIUM_SIZE, type Race } from "./rival";
import { RivalTile } from "./rival-tile";
import { useRivalText } from "./use-rival-text";

const RAIL_AVATAR_SIZE = 20;
const SKELETON_KEYS = ["first", "second", "third", "fourth"];
const MEDAL_NAMES = ["gold", "silver", "bronze"];

export interface RivalRailItem {
  key: string;
  to: string;
  title: string;
  metric: MetricDefinition;
  // A game board shows its cover; the others show a tile.
  coverImageUrl?: string | null;
  isGame: boolean;
  // Null while the board loads, and when the value is unknown.
  value: number | null;
  race: Race | null;
  onSelect: () => void;
}

export interface RivalRailProps {
  metrics: RivalRailItem[];
  games: RivalRailItem[];
  isMetricsLoading: boolean;
  isGamesLoading: boolean;
  selectedKey: string | null;
  closestKey: string | null;
  viewerUser: LeaderboardUser;
  statsPath: string;
  isStatsSelected: boolean;
  onSelectStats: () => void;
}

function RailCover({ url }: Readonly<{ url: string | null }>) {
  const cover = useProcessedImage(url, LEADERBOARD_SIDEBAR_COVER_IMAGE_SIZE);

  return (
    <span className="leaderboards-rival__cover">
      {cover && <img src={cover} alt="" loading="lazy" decoding="async" />}
    </span>
  );
}

function RailRank({ race }: Readonly<{ race: Race | null }>) {
  const { t } = useTranslation("leaderboards");
  const { numberFormatter } = useFormat();
  const text = useRivalText();
  const isRanked =
    race !== null && race.kind !== "alone" && race.kind !== "unranked";
  if (!isRanked) {
    return (
      <span className="leaderboards-rival__rank">
        <strong>–</strong>
      </span>
    );
  }

  const medal =
    race.rank <= RIVAL_PODIUM_SIZE && hasMedals(race)
      ? MEDAL_NAMES[race.rank - 1]
      : null;

  return (
    <span className="leaderboards-rival__rank">
      <strong
        className={cn({
          [`leaderboards-rival__rank-number--${medal}`]: medal,
        })}
      >
        {race.topPercent === null
          ? text.ordinal(race.rank)
          : t("rival_top_short", {
              percent: numberFormatter.format(race.topPercent),
            })}
      </strong>
      <span>
        {t("rival_of_total", { total: numberFormatter.format(race.total) })}
      </span>
    </span>
  );
}

function RailItem({
  item,
  isSelected,
  isClosest,
  viewerUser,
}: Readonly<{
  item: RivalRailItem;
  isSelected: boolean;
  isClosest: boolean;
  viewerUser: LeaderboardUser;
}>) {
  const text = useRivalText();
  const ref = useRef<HTMLAnchorElement>(null);
  const { race, metric } = item;
  const rival = race && race.kind !== "outside" ? race.rival?.user : null;
  const line = race ? text.raceLine(race, metric) : "";

  // On narrow pages the rail scrolls sideways: keep the open board in view
  // without moving the page.
  useEffect(() => {
    const element = ref.current;
    const strip = element?.closest<HTMLElement>(".leaderboards-rival__rail");
    if (!isSelected || !element || !strip) return;
    if (strip.scrollWidth <= strip.clientWidth) return;
    strip.scrollTo({
      left: element.offsetLeft - (strip.clientWidth - element.offsetWidth) / 2,
    });
  }, [isSelected]);

  return (
    <Link
      ref={ref}
      data-track="leaderboards_board"
      to={item.to}
      className={cn("leaderboards-rival__item", {
        "leaderboards-rival__item--selected": isSelected,
      })}
      aria-current={isSelected ? "page" : undefined}
      onClick={(event) => {
        if (!isPlainClick(event)) return;
        event.preventDefault();
        item.onSelect();
      }}
    >
      {item.isGame ? (
        <RailCover url={item.coverImageUrl ?? null} />
      ) : (
        <RivalTile metric={metric.id} days={item.value ?? 0} />
      )}

      <span className="leaderboards-rival__item-body">
        <span className="leaderboards-rival__item-title">{item.title}</span>
        {item.value !== null && (
          <span className="leaderboards-rival__item-value">
            {text.value(metric, item.value)}
          </span>
        )}
        {line && (
          <span
            className={cn("leaderboards-rival__item-race", {
              "leaderboards-rival__item-race--closest": isClosest,
            })}
          >
            {rival && (
              <span
                className="leaderboards-rival__item-faces"
                aria-hidden="true"
              >
                <Avatar
                  size={RAIL_AVATAR_SIZE}
                  src={viewerUser.profileImageUrl}
                  alt=""
                />
                <Avatar
                  size={RAIL_AVATAR_SIZE}
                  src={rival.profileImageUrl}
                  alt=""
                />
              </span>
            )}
            <span>{line}</span>
          </span>
        )}
      </span>

      <RailRank race={race} />
    </Link>
  );
}

function RailGroup({
  title,
  items,
  isLoading,
  selectedKey,
  closestKey,
  viewerUser,
}: Readonly<{
  title: string;
  items: RivalRailItem[];
  isLoading: boolean;
  selectedKey: string | null;
  closestKey: string | null;
  viewerUser: LeaderboardUser;
}>) {
  if (!isLoading && items.length === 0) return null;

  return (
    <div className="leaderboards-rival__group">
      <h2 className="leaderboards-rival__group-title">{title}</h2>
      {items.length === 0
        ? SKELETON_KEYS.map((key) => (
            <Skeleton key={key} className="leaderboards-rival__item-skeleton" />
          ))
        : items.map((item) => (
            <RailItem
              key={item.key}
              item={item}
              isSelected={item.key === selectedKey}
              isClosest={item.key === closestKey}
              viewerUser={viewerUser}
            />
          ))}
    </div>
  );
}

// The viewer's boards, each with their position and the race they are in.
export function RivalRail({
  metrics,
  games,
  isMetricsLoading,
  isGamesLoading,
  selectedKey,
  closestKey,
  viewerUser,
  statsPath,
  isStatsSelected,
  onSelectStats,
}: Readonly<RivalRailProps>) {
  const { t } = useTranslation("leaderboards");

  return (
    <nav className="leaderboards-rival__rail" aria-label={t("sidebar_label")}>
      <RailGroup
        title={t("rival_overall")}
        items={metrics}
        isLoading={isMetricsLoading}
        selectedKey={selectedKey}
        closestKey={closestKey}
        viewerUser={viewerUser}
      />
      <RailGroup
        title={t("rival_by_game")}
        items={games}
        isLoading={isGamesLoading}
        selectedKey={selectedKey}
        closestKey={closestKey}
        viewerUser={viewerUser}
      />

      <div className="leaderboards-rival__group leaderboards-rival__group--stats">
        <Link
          data-track="leaderboards_board"
          to={statsPath}
          className={cn("leaderboards__side-item", {
            "leaderboards__side-item--selected": isStatsSelected,
          })}
          aria-current={isStatsSelected ? "page" : undefined}
          onClick={(event) => {
            if (!isPlainClick(event)) return;
            event.preventDefault();
            onSelectStats();
          }}
        >
          <GraphIcon size={16} />
          {t("tab_stats")}
        </Link>
      </div>
    </nav>
  );
}
