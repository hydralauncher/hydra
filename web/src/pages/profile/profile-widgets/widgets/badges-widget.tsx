import { useContext, useMemo } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import type { Badge } from "@types";
import { fitBadges, pileSpots } from "./badges-layout";
import { useElementSize } from "./use-element-size";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./badges-widget.scss";

function useEarnedBadges(): Badge[] {
  const { userProfile, badges } = useContext(userProfileContext);
  return useMemo(
    () =>
      (userProfile?.badges ?? []).flatMap((name) => {
        const badge = badges.find((item) => item.name === name);
        return badge ? [badge] : [];
      }),
    [badges, userProfile?.badges],
  );
}

export function BadgesWidget({ size }: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const earned = useEarnedBadges();
  const [ref, box] = useElementSize<HTMLDivElement>();
  const label = t("widget_badges_name");

  if (earned.length === 0) {
    return <WidgetEmpty label={label} text={t("widget_badges_empty")} />;
  }

  const layout = fitBadges(box.width + 32, box.height + 32, size);
  const overflow =
    earned.length > layout.slots ? earned.length - layout.slots + 1 : 0;
  const shown = earned.slice(0, overflow ? layout.slots - 1 : layout.slots);
  const rest = overflow ? earned.slice(shown.length) : [];
  const spots = pileSpots(rest.length);
  const [first] = earned;

  return (
    <div
      ref={ref}
      className={cn("badges", `badges--${layout.mode}`)}
      style={{ "--badge": `${layout.size}px` } as React.CSSProperties}
    >
      <div className="badges__head">
        <span className="widget-text__label">{label}</span>
        <span className="badges__total">
          {t("widget_badges_count", { count: earned.length })}
        </span>
      </div>

      {layout.mode === "one" ? (
        <div className="badges__one" title={first.description}>
          <img src={first.badge.url} alt="" />
          <b>{first.title}</b>
        </div>
      ) : (
        <div
          className="badges__list"
          style={
            layout.mode === "grid"
              ? {
                  gridTemplateColumns: `repeat(${layout.columns}, minmax(0, 1fr))`,
                }
              : undefined
          }
        >
          {shown.map((badge) => (
            <div
              key={badge.name}
              className="badges__item"
              title={`${badge.title}: ${badge.description}`}
            >
              <img src={badge.badge.url} alt={badge.title} />
              {layout.mode === "grid" && <span>{badge.title}</span>}
            </div>
          ))}
          {rest.length > 0 && (
            <div
              className="badges__item badges__pile"
              aria-label={t("widget_badges_more", {
                count: rest.length,
                names: rest.map((badge) => badge.title).join(", "),
              })}
            >
              <span className="badges__pile-box">
                {rest.map((badge, index) => (
                  <img
                    key={badge.name}
                    src={badge.badge.url}
                    alt=""
                    title={badge.title}
                    style={
                      {
                        left: `${spots[index].left.toFixed(1)}%`,
                        top: `${spots[index].top.toFixed(1)}%`,
                        width: `${spots[index].size}%`,
                        height: `${spots[index].size}%`,
                        zIndex: spots[index].layer,
                        "--turn": `${spots[index].turn}deg`,
                      } as React.CSSProperties
                    }
                  />
                ))}
              </span>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
