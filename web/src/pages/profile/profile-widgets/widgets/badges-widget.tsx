import { useContext, useLayoutEffect, useMemo } from "react";
import type { PointerEvent as ReactPointerEvent, SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import type { Badge } from "@types";
import { useNarrow } from "../canvas/use-narrow";
import { formatMonthYear } from "../tooltip/use-completion";
import { useTip } from "../tooltip/use-tip";
import { fitBadges, pileSpots } from "./badges-layout";
import {
  isPeeled,
  peelHover,
  peelMove,
  peelReset,
  peelWarm,
} from "./sticker-peel/sticker-peel";
import { useEarnedBadges } from "./use-earned-badges";
import { useElementSize } from "./use-element-size";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./badges-widget.scss";

const warmOnLoad = (event: SyntheticEvent<HTMLImageElement>) =>
  peelWarm(event.currentTarget);

let held: Element | null = null;

const letGo = () => {
  held = null;
};

function holdPeel(event: ReactPointerEvent<Element>) {
  if (!isPeeled(event.currentTarget)) return;
  held = event.currentTarget;
  window.addEventListener("pointerdown", letGo, { capture: true, once: true });
}

function useBadgeTip(isEditing: boolean) {
  const { i18n } = useTranslation();
  const { userProfile } = useContext(userProfileContext);
  const tip = useTip();

  const earnedAt = useMemo(
    () =>
      new Map(
        (userProfile?.badgesDetails ?? []).map((detail) => [
          detail.badge,
          detail.unlockedAt,
        ])
      ),
    [userProfile?.badgesDetails]
  );

  const isPressing = (event: ReactPointerEvent<Element>) =>
    isEditing && event.buttons !== 0;

  return (badge: Badge, withPeel: boolean) => {
    const date = earnedAt.get(badge.name);
    const props = tip({
      kind: "badge",
      icon: badge.badge.url,
      name: badge.title,
      earnedAt: date ? formatMonthYear(new Date(date), i18n.language) : null,
      description: badge.description,
    });
    if (!withPeel) return props;
    return {
      ...props,
      onPointerEnter: (event: ReactPointerEvent<Element>) => {
        if (!isPressing(event) || held === event.currentTarget) {
          peelHover(event.currentTarget, true, event);
        }
        props.onPointerEnter(event);
      },
      onPointerMove: (event: ReactPointerEvent<Element>) => {
        props.onPointerMove(event);
        if (!isPressing(event)) peelMove(event.currentTarget, event);
      },
      onPointerDown: isEditing ? holdPeel : undefined,
      onPointerLeave: (event: ReactPointerEvent<Element>) => {
        peelHover(event.currentTarget, false);
        props.onPointerLeave();
      },
    };
  };
}

export function BadgesWidget({
  settings,
  size,
  isEditing,
}: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { shown: earned } = useEarnedBadges(settings);
  const [ref, box] = useElementSize<HTMLDivElement>();
  const badgeTip = useBadgeTip(isEditing);
  const isNarrow = useNarrow();
  const label = t("widget_badges_name");
  const order = earned.map((badge) => badge.name).join();

  useLayoutEffect(
    () => peelReset,
    [isEditing, isNarrow, order, box.width, box.height, size.w, size.h]
  );

  if (earned.length === 0) {
    return <WidgetEmpty label={label} text={t("widget_badges_empty")} />;
  }

  const layout = fitBadges(
    box.width + 32,
    box.height + 32,
    size,
    earned.length,
    isNarrow
  );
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
      </div>

      {layout.mode === "one" ? (
        <div className="badges__one" {...badgeTip(first, true)}>
          <img src={first.badge.url} alt="" onLoad={warmOnLoad} />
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
              : { gap: `${layout.gap}px` }
          }
        >
          {shown.map((badge) => (
            <div
              key={badge.name}
              className="badges__item"
              aria-label={badge.title}
              {...badgeTip(badge, true)}
            >
              <img
                src={badge.badge.url}
                alt={badge.title}
                onLoad={warmOnLoad}
              />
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
                    {...badgeTip(badge, false)}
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
