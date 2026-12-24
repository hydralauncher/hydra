import {
  useContext,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import cn from "classnames";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { useGameArt, type GameArt } from "../slot-game/game-art";
import type { SlotSection } from "../slot-game/slot-section";
import { WidgetEmpty } from "../widget-empty";
import type { WidgetProps } from "../widget-props";
import { hasAnchors, useRe7Anchors, type Anchor } from "./re7-anchors";
import type { Re7WidgetType } from "./re7-types";
import { useRe7Section } from "./use-re7";
import "../widget-text.scss";
import "./re7.scss";

const ROW_PX = 168;
const GAP_PX = 16;
const ONE_COLUMN_MIN_PX = 250;
const WIDE_MIN_PX = 350;
const MAX_SCALE = 1.6;
const SCALE_EPSILON = 0.0005;
const WIDE_LAYOUT_PX = 480;

export interface Re7Box {
  w: number;
  h: number;
}

export interface Re7Text {
  t: TFunction<"user_profile">;
  number: (value: number) => string;
}

export interface Re7View {
  box: Re7Box;
  /** The card is as wide as its columns on a desktop. */
  isWide: boolean;
  isSmall: boolean;
  art: GameArt;
  anchors: Record<string, Anchor>;
  text: Re7Text;
}

interface Re7WidgetSpec<T> {
  type: Re7WidgetType;
  /** The card lays out objects of the game, so it needs their sizes. */
  hasProps?: boolean;
  /** What the card shows, or null when the player has nothing to show yet. */
  read: (data: Record<string, unknown>) => T | null;
  /** The card in one sentence, for screen readers. */
  summary: (value: T, text: Re7Text) => string;
  render: (value: T, view: Re7View) => ReactNode;
}

function useRe7Text(): Re7Text {
  const { t, i18n } = useTranslation("user_profile");
  return useMemo(() => {
    const format = new Intl.NumberFormat(i18n.language, {
      maximumFractionDigits: 0,
    });
    return { t, number: (value: number) => format.format(value) };
  }, [t, i18n.language]);
}

function Re7Fit({
  className,
  size,
  isEditing,
  children,
}: Readonly<{
  className: string;
  size: WidgetProps["size"];
  isEditing: boolean;
  children: (box: Re7Box) => ReactNode;
}>) {
  const ref = useRef<HTMLDivElement>(null);
  const [fit, setFit] = useState<(Re7Box & { k: number }) | null>(null);
  const minWidth = size.w === 1 ? ONE_COLUMN_MIN_PX : WIDE_MIN_PX;
  const designHeight = size.h * ROW_PX + (size.h - 1) * GAP_PX;

  useLayoutEffect(() => {
    const outer = ref.current;
    if (!outer) return;
    const measure = () => {
      const { clientWidth: width, clientHeight: height } = outer;
      if (!width || !height) return;
      const k = Math.min(width / minWidth, height / designHeight, MAX_SCALE);
      const next = { k, w: width / k, h: height / k };
      setFit((current) =>
        current &&
        Math.abs(current.k - next.k) < SCALE_EPSILON &&
        Math.abs(current.w - next.w) < 1 &&
        Math.abs(current.h - next.h) < 1
          ? current
          : next
      );
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(outer);
    return () => observer.disconnect();
  }, [minWidth, designHeight]);

  return (
    <div ref={ref} className={cn("re7-fit", className)}>
      {fit && (
        <div
          className="re7-fit__box"
          inert={isEditing}
          style={{ width: fit.w, height: fit.h, transform: `scale(${fit.k})` }}
        >
          {children({ w: fit.w, h: fit.h })}
        </div>
      )}
    </div>
  );
}

function Re7Card<T>({
  spec,
  section,
  size,
  isEditing,
}: Readonly<{
  spec: Re7WidgetSpec<T>;
  section: SlotSection & { data: Record<string, unknown> };
  size: WidgetProps["size"];
  isEditing: boolean;
}>) {
  const text = useRe7Text();
  const art = useGameArt(section.assetsBaseUrl);
  const table = useRe7Anchors(section.assetsBaseUrl);
  const className = `re7-fit--${spec.type.slice("g_re7_".length)}`;
  if (!art || !table) return <div className={cn("re7-fit", className)} />;
  if (spec.hasProps && !hasAnchors(table)) {
    return (
      <WidgetEmpty
        label={text.t(`widget_${spec.type}_name`)}
        text={text.t("widget_re7_empty_not_loaded")}
      />
    );
  }

  const value = spec.read(section.data);
  if (value === null) {
    return (
      <WidgetEmpty
        label={text.t(`widget_${spec.type}_name`)}
        text={text.t("widget_re7_empty_record")}
      />
    );
  }
  return (
    <Re7Fit className={className} size={size} isEditing={isEditing}>
      {(box) => (
        <div
          className="re7-card"
          role="img"
          aria-label={spec.summary(value, text)}
        >
          {spec.render(value, {
            box,
            isWide: box.w >= WIDE_LAYOUT_PX,
            isSmall: size.w === 1 && size.h === 1,
            art,
            anchors: table.anchors,
            text,
          })}
        </div>
      )}
    </Re7Fit>
  );
}

export function re7Widget<T>(spec: Re7WidgetSpec<T>) {
  return function Re7Widget({
    widgetId,
    settings,
    size,
    isEditing,
  }: Readonly<WidgetProps>) {
    const { isMe } = useContext(userProfileContext);
    const { t } = useTranslation("user_profile");
    const { section, pending, unsaved } = useRe7Section(
      widgetId,
      settings,
      spec.type,
      isEditing
    );
    const label = t(`widget_${spec.type}_name`);

    if (!section) {
      if (pending) return <div className="re7-fit" />;
      return (
        <WidgetEmpty
          label={label}
          text={t(
            unsaved
              ? "widget_re7_empty_after_save"
              : "widget_re7_empty_no_stats"
          )}
        />
      );
    }

    const { data, state } = section;
    if (state !== "ok" || !data) {
      let message = t("widget_re7_empty_no_stats");
      if (state === "hidden") message = t("widget_re7_empty_hidden");
      else if (isMe) message = t("widget_re7_empty_no_stats_owner");
      return <WidgetEmpty label={label} text={message} />;
    }
    return (
      <Re7Card
        spec={spec}
        section={{ ...section, data }}
        size={size}
        isEditing={isEditing}
      />
    );
  };
}
