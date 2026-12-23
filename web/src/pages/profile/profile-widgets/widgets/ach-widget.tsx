import { useContext, useLayoutEffect, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import { useNarrow } from "../canvas/use-narrow";
import { AchItem } from "./ach-item";
import { useHighlight } from "./highlight-context";
import { useTip } from "../tooltip/use-tip";
import {
  achLayout,
  achSlots,
  achTier,
  formatAchPercent,
  readAchSettings,
} from "./ach-settings-model";
import { peelReset } from "./sticker-peel/sticker-peel";
import { useShowcaseAchievements } from "./use-showcase-achievements";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./ach-widget.scss";

export function AchWidget({
  widgetId,
  settings,
  size,
  isEditing,
}: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { isMe } = useContext(userProfileContext);
  const config = readAchSettings(settings);
  const items = useShowcaseAchievements(
    config.achievements,
    widgetId,
    settings
  );
  const label = t("widget_ach_name");
  const highlight = useHighlight();
  const tip = useTip();
  const isNarrow = useNarrow();
  const order = items?.map((item) => item.key).join();

  useLayoutEffect(
    () => peelReset,
    [isEditing, isNarrow, order, size.w, size.h]
  );

  if (items === null) return null;

  const shown = items.slice(0, achSlots(size));
  const layout = achLayout(size, shown.length);

  if (config.look === "shot" && shown.length > 0) {
    return (
      <div
        className={cn("ach-shots", { "ach-shots--one": layout.isOne })}
        style={layout.list}
      >
        {shown.map((item) => (
          <div
            key={item.key}
            className="ach-shots__item"
            {...tip({
              kind: "ach",
              title: item.displayName,
              description: item.description,
              game: item.gameTitle,
              gameIcon: item.gameIconUrl,
              tier: achTier(item.percentage),
              percent:
                item.percentage === null
                  ? null
                  : t("widget_ach_percent", {
                      value: formatAchPercent(item.percentage),
                    }),
              highlight,
            })}
          >
            {item.backgroundUrl && (
              <img className="ach-shots__bg" src={item.backgroundUrl} alt="" />
            )}
            <div className="ach-shots__text">
              {item.iconUrl && (
                <span
                  className={cn("ach__icon-wrap", {
                    "ach__icon-wrap--rays": achTier(item.percentage) >= 3,
                    "ach__icon-wrap--hot": achTier(item.percentage) === 4,
                  })}
                >
                  <img
                    className={`ach-shots__icon ach__icon--tier-${achTier(item.percentage)}`}
                    src={item.iconUrl}
                    alt=""
                  />
                </span>
              )}
              <b>{item.displayName}</b>
            </div>
          </div>
        ))}
      </div>
    );
  }

  return (
    <div
      className={cn("ach", `ach--${layout.variant}`, {
        "ach--one": layout.isOne,
        "ach--stack": layout.isStack,
        "ach--tile": layout.isTile,
      })}
      style={
        layout.iconSize
          ? ({ "--ach-icon": `${layout.iconSize}px` } as CSSProperties)
          : undefined
      }
    >
      <div className="ach__head">
        <span className="widget-text__label">{label}</span>
      </div>
      {shown.length === 0 ? (
        <p className="widget-text__meta">
          {t(isMe ? "widget_ach_empty_owner" : "widget_ach_empty")}
        </p>
      ) : (
        <div className="ach__list" style={layout.list}>
          {shown.map((item) => (
            <AchItem key={item.key} item={item} isEditing={isEditing} />
          ))}
        </div>
      )}
    </div>
  );
}
