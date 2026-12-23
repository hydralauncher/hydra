import { useContext } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import { useFormat } from "@renderer/hooks";
import { dialTicks } from "./playtime-dial";
import { readPlaytimeLook } from "./playtime-settings-model";
import { useElementSize } from "./use-element-size";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./playtime-widget.scss";

interface DialProps {
  label: string;
  hours: string;
  size: WidgetProps["size"];
}

function PlaytimeDial({ label, hours, size }: Readonly<DialProps>) {
  const { t } = useTranslation("user_profile");
  const [ref, box] = useElementSize<HTMLDivElement>();
  const ticks = dialTicks(box.width, box.height, size.h >= 2);
  const lines = ticks.map((tick) => (
    <line
      key={`${tick.x1.toFixed(1)}-${tick.y1.toFixed(1)}`}
      x1={tick.x1}
      y1={tick.y1}
      x2={tick.x2}
      y2={tick.y2}
      style={{ opacity: tick.opacity }}
    />
  ));
  const viewBox = `0 0 ${box.width} ${box.height}`;

  return (
    <div
      ref={ref}
      className={cn("playtime-dial", {
        "playtime-dial--big": size.h >= 2,
        "playtime-dial--wide": size.w >= 2,
      })}
    >
      <span className="playtime-dial__glow" />
      <svg className="playtime-dial__ticks" viewBox={viewBox} aria-hidden>
        {lines}
      </svg>
      <svg
        className="playtime-dial__ticks playtime-dial__ticks--soft"
        viewBox={viewBox}
        aria-hidden
      >
        {lines}
      </svg>
      <span className="widget-text__label playtime-dial__label">{label}</span>
      <div className="playtime-dial__center">
        <span className="playtime-dial__hours">
          {hours}
          <i>{t("widget_hours_suffix")}</i>
        </span>
      </div>
    </div>
  );
}

export function PlaytimeWidget({ settings, size }: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { userStats, isLoadingUserStats } = useContext(userProfileContext);
  const label = t("widget_playtime_name");

  if (!userStats) {
    if (isLoadingUserStats) return null;
    return <WidgetEmpty label={label} text={t("widget_playtime_empty")} />;
  }

  const hours = formatNumber(
    Math.round(userStats.totalPlayTimeInSeconds.value / 3600)
  );

  if (readPlaytimeLook(settings) === "dial") {
    return <PlaytimeDial label={label} hours={hours} size={size} />;
  }

  return (
    <div className="playtime">
      <span className="widget-text__label">{label}</span>
      <span className="widget-text__big">
        {t("widget_hours_unit", { hours })}
      </span>
      <span className="widget-text__meta">
        {t("widget_playtime_library", {
          count: userStats.libraryCount,
          formatted: formatNumber(userStats.libraryCount),
        })}
      </span>
    </div>
  );
}
