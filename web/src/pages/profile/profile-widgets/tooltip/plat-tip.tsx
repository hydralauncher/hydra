import { useTranslation } from "react-i18next";
import {
  CalendarIcon,
  ClockIcon,
  StarIcon,
  TrophyIcon,
} from "@primer/octicons-react";
import type { UserGame } from "@types";
import { useFormat } from "@renderer/hooks";
import { formatAchPercent } from "../widgets/ach-settings-model";
import { gameCover } from "../widgets/game-art";
import { formatMonthYear, useCompletion } from "./use-completion";

const STAT_ICON_SIZE = 13;
const SECONDS_PER_HOUR = 3600;

interface PlatTipProps {
  userId: string;
  game: UserGame;
}

function useSinceLabel(userId: string, game: UserGame) {
  const { t, i18n } = useTranslation("user_profile");
  const completion = useCompletion(userId, game);
  const since = completion
    ? t("widget_tip_complete_since", {
        date: formatMonthYear(completion.completedAt, i18n.language),
      })
    : t("widget_tip_complete");
  return { since, completion };
}

export function PlatTip({ userId, game }: Readonly<PlatTipProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { since, completion } = useSinceLabel(userId, game);
  const cover = gameCover(game);

  const stats = [
    {
      icon: <ClockIcon size={STAT_ICON_SIZE} />,
      label: t("widget_playtime_name"),
      value: t("widget_hours_short", {
        hours: formatNumber(
          Math.round(game.playTimeInSeconds / SECONDS_PER_HOUR)
        ),
      }),
    },
    {
      icon: <TrophyIcon size={STAT_ICON_SIZE} />,
      label: t("widget_achievements_title"),
      value: `${game.unlockedAchievementCount}/${game.achievementCount}`,
    },
    ...(completion
      ? [
          {
            icon: <CalendarIcon size={STAT_ICON_SIZE} />,
            label: t("widget_tip_time_to_complete"),
            value: t("widget_tip_days", { count: completion.days }),
          },
        ]
      : []),
    ...(completion?.rarest
      ? [
          {
            icon: <StarIcon size={STAT_ICON_SIZE} />,
            label: t("widget_tip_rarest"),
            value: `${completion.rarest.name} · ${formatAchPercent(completion.rarest.percentage)}%`,
          },
        ]
      : []),
  ];

  return (
    <>
      <div className="cursor-tip__plat">
        {cover && <img src={cover} alt="" />}
        <div>
          <b>{game.title}</b>
          <span>{since}</span>
        </div>
      </div>
      <div className="cursor-tip__stats">
        {stats.map((stat) => (
          <div key={stat.label}>
            {stat.icon}
            <span>{stat.label}</span>
            <b>{stat.value}</b>
          </div>
        ))}
      </div>
    </>
  );
}

function ShelfRow({ userId, game }: Readonly<PlatTipProps>) {
  const { since } = useSinceLabel(userId, game);
  const cover = gameCover(game);
  return (
    <div>
      {cover && <img src={cover} alt="" />}
      <span>
        <b>{game.title}</b>
        <i>{since}</i>
      </span>
    </div>
  );
}

const MAX_SHELF_ROWS = 8;

interface ShelfTipProps {
  userId: string;
  games: UserGame[];
}

export function ShelfTip({ userId, games }: Readonly<ShelfTipProps>) {
  const { t } = useTranslation("user_profile");
  return (
    <>
      <b className="cursor-tip__title">
        {t("widget_tip_more_complete", { count: games.length })}
      </b>
      <div className="cursor-tip__shelf">
        {games.slice(0, MAX_SHELF_ROWS).map((game) => (
          <ShelfRow
            key={`${game.shop}:${game.objectId}`}
            userId={userId}
            game={game}
          />
        ))}
      </div>
    </>
  );
}
