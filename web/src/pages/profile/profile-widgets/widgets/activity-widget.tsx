import { useTranslation } from "react-i18next";
import type { HeatmapCell } from "../../../leaderboards/global-leaderboard";
import { TIP_TARGET_ATTRIBUTE } from "../tooltip/cursor-tip-store";
import { useTip } from "../tooltip/use-tip";
import { useElementSize } from "./use-element-size";
import { fitActivityGrid } from "./activity-grid";
import { activityLevel, activityTones } from "./activity-tones";
import { useHighlight } from "./highlight-context";
import { usePlayActivity } from "./use-play-activity";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./activity-widget.scss";

const WEEKS_PER_MONTH = 4.35;
const MONTHS_PER_YEAR = 12;
const DAYS_PER_WEEK = 7;

function useDayTip() {
  const tip = useTip();

  return (cell: HeatmapCell) =>
    cell.isFuture
      ? {}
      : tip({
          kind: "activity",
          date: cell.date,
          seconds: cell.seconds,
          games: cell.games,
        });
}

export function ActivityWidget({ widgetId, settings }: Readonly<WidgetProps>) {
  const { t, i18n } = useTranslation("user_profile");
  const cells = usePlayActivity(widgetId, settings);
  const [ref, box] = useElementSize<HTMLDivElement>();
  const dayTip = useDayTip();
  const highlight = useHighlight();
  const label = t("widget_activity_name");

  if (cells === "none") {
    return <WidgetEmpty label={label} text={t("widget_activity_empty")} />;
  }

  if (!cells) return null;

  const grid = fitActivityGrid(
    box.width,
    box.height,
    Math.floor(cells.length / DAYS_PER_WEEK)
  );
  const visible =
    box.width > 0 && grid.columns > 0
      ? cells.slice(-grid.columns * DAYS_PER_WEEK)
      : [];
  const played = visible.filter((cell) => cell.seconds > 0).length;
  const months = Math.max(
    1,
    Math.round(visible.length / DAYS_PER_WEEK / WEEKS_PER_MONTH)
  );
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
          <span className="widget-text__meta" data-under-bar>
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
            ...activityTones(highlight),
            gridTemplateRows: `repeat(${DAYS_PER_WEEK}, ${grid.cell}px)`,
            gridAutoColumns: `${grid.cell}px`,
            gap: `${grid.gap}px`,
            marginLeft: `${grid.offset}px`,
          }}
        >
          {visible.map((cell) => (
            <i
              key={cell.date.toISOString()}
              className={`activity__cell activity__cell--${cell.isFuture ? "future" : activityLevel(cell.seconds)}`}
              {...dayTip(cell)}
            />
          ))}
        </div>
      </div>
    </div>
  );
}
