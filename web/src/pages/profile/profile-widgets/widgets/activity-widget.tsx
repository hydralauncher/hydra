import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import type { HeatmapCell } from "../../../leaderboards/global-leaderboard";
import { TIP_TARGET_ATTRIBUTE } from "../tooltip/cursor-tip-store";
import { useTip } from "../tooltip/use-tip";
import { useElementSize } from "./use-element-size";
import { fitActivityGrid } from "./activity-grid";
import { usePlayActivity } from "./use-play-activity";
import { useProfileGames } from "./use-profile-games";
import { WidgetEmpty } from "./widget-empty";
import "./widget-text.scss";
import "./activity-widget.scss";

const WEEKS_PER_MONTH = 4.35;
const MONTHS_PER_YEAR = 12;

const titleKey = (title: string) => title.trim().toLowerCase();

function useDayTip() {
  const tip = useTip();
  const games = useProfileGames();
  const icons = useMemo(
    () => new Map(games.map((game) => [titleKey(game.title), game.iconUrl])),
    [games]
  );

  return (cell: HeatmapCell) =>
    cell.isFuture
      ? {}
      : tip({
          kind: "activity",
          date: cell.date,
          seconds: cell.seconds,
          games: cell.games.map((title) => ({
            title,
            icon: icons.get(titleKey(title)) ?? null,
          })),
        });
}

export function ActivityWidget() {
  const { t, i18n } = useTranslation("user_profile");
  const cells = usePlayActivity();
  const [ref, box] = useElementSize<HTMLDivElement>();
  const dayTip = useDayTip();
  const label = t("widget_activity_name");

  if (cells === "hidden" || cells === "none") {
    return (
      <WidgetEmpty
        label={label}
        text={t(
          cells === "hidden"
            ? "widget_activity_owner_only"
            : "widget_activity_empty"
        )}
      />
    );
  }

  if (!cells) return null;

  const grid = fitActivityGrid(box.width, box.height);
  const visible = box.width > 0 ? cells.slice(-grid.columns * 7) : [];
  const played = visible.filter((cell) => cell.seconds > 0).length;
  const months = Math.max(1, Math.round(grid.columns / WEEKS_PER_MONTH));
  const since = visible[0]?.date;
  const range =
    months > MONTHS_PER_YEAR && since
      ? t("widget_activity_since", {
          date: new Intl.DateTimeFormat(i18n.language, {
            month: "short",
            year: "numeric",
          }).format(since),
        })
      : t("widget_activity_months", { count: months });

  return (
    <div className="activity">
      <div className="activity__head">
        <span className="widget-text__label">{label}</span>
        {visible.length > 0 && (
          <span className="widget-text__meta">
            {t("widget_activity_summary", { range, count: played })}
          </span>
        )}
      </div>
      <div ref={ref} className="activity__area">
        <div
          className="activity__heat"
          aria-hidden
          {...{ [TIP_TARGET_ATTRIBUTE]: "" }}
          style={{
            gridTemplateRows: `repeat(7, ${grid.cell}px)`,
            gridAutoColumns: `${grid.cell}px`,
            gap: `${grid.gap}px`,
            marginLeft: `${grid.offset}px`,
          }}
        >
          {visible.map((cell) => (
            <i
              key={cell.date.toISOString()}
              className={`activity__cell activity__cell--${cell.isFuture ? "future" : cell.level}`}
              {...dayTip(cell)}
            />
          ))}
        </div>
      </div>
    </div>
  );
}
