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
import { useGameArt, type GameArt } from "./game-art";
import type { SlotSection } from "./slot-section";
import { WidgetEmpty } from "../widget-empty";
import type { WidgetType } from "../../layout/layout-document";
import type { WidgetProps } from "../widget-props";
import { useStatsSection } from "./stats-section";
import "../widget-text.scss";
import "./stats-widget.scss";

const ROW_PX = 168;
const GAP_PX = 16;
const ONE_COLUMN_MIN_PX = 250;
const WIDE_MIN_PX = 350;
const MAX_SCALE = 1.6;
const SCALE_EPSILON = 0.0005;
const WIDE_LAYOUT_PX = 500;

export interface StatsBox {
  w: number;
  h: number;
}

export interface StatsText {
  t: TFunction<"user_profile">;
  number: (value: number) => string;
}

export interface StatsView<N> {
  box: StatsBox;
  scale: number;
  /** The card is as wide as its columns on a desktop. */
  isWide: boolean;
  isSmall: boolean;
  size: WidgetProps["size"];
  isEditing: boolean;
  art: GameArt;
  names: N;
  text: StatsText;
}

export interface StatsGameKit<N> {
  /** Starts the class names and, with underscores, the locale keys of the game. */
  name: string;
  useNames: (assetsBaseUrl: string) => N | null;
  /** False when the game's tables could not be loaded. */
  hasNames: (names: N) => boolean;
}

interface StatsWidgetSpec<N, T> {
  type: WidgetType;
  /** The card cannot be drawn without the game's tables. */
  needsNames?: boolean;
  /** The card holds buttons, so it is a group and not one picture. */
  hasControls?: boolean;
  /** What the card shows, or null when the player has nothing to show yet. */
  read: (data: Record<string, unknown>, names: N) => T | null;
  /** The card in one sentence, for screen readers. */
  summary: (value: T, text: StatsText) => string;
  render: (value: T, view: StatsView<N>) => ReactNode;
}

function useStatsText(): StatsText {
  const { t, i18n } = useTranslation("user_profile");
  return useMemo(() => {
    const format = new Intl.NumberFormat(i18n.language, {
      maximumFractionDigits: 0,
    });
    return { t, number: (value: number) => format.format(value) };
  }, [t, i18n.language]);
}

function StatsFit({
  className,
  size,
  isEditing,
  children,
}: Readonly<{
  className: string;
  size: WidgetProps["size"];
  isEditing: boolean;
  children: (box: StatsBox, scale: number) => ReactNode;
}>) {
  const ref = useRef<HTMLDivElement>(null);
  const [fit, setFit] = useState<(StatsBox & { k: number }) | null>(null);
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
    <div ref={ref} className={cn("stats-fit", className)}>
      {fit && (
        <div
          className="stats-fit__box"
          inert={isEditing}
          style={{ width: fit.w, height: fit.h, transform: `scale(${fit.k})` }}
        >
          {children({ w: fit.w, h: fit.h }, fit.k)}
        </div>
      )}
    </div>
  );
}

const localePrefix = <N,>(kit: StatsGameKit<N>) =>
  `widget_${kit.name.replaceAll("-", "_")}`;

function StatsCard<N, T>({
  kit,
  spec,
  section,
  size,
  isEditing,
}: Readonly<{
  kit: StatsGameKit<N>;
  spec: StatsWidgetSpec<N, T>;
  section: SlotSection & { data: Record<string, unknown> };
  size: WidgetProps["size"];
  isEditing: boolean;
}>) {
  const { useNames, hasNames } = kit;
  const text = useStatsText();
  const art = useGameArt(section.assetsBaseUrl);
  const names = useNames(section.assetsBaseUrl);
  const card = spec.type.slice(spec.type.lastIndexOf("_") + 1);
  const className = `${kit.name}-fit--${card}`;
  if (!art || !names) return <div className={cn("stats-fit", className)} />;
  if (spec.needsNames && !hasNames(names)) {
    return (
      <WidgetEmpty
        label={text.t(`widget_${spec.type}_name`)}
        text={text.t(`${localePrefix(kit)}_empty_not_loaded`)}
      />
    );
  }

  const value = spec.read(section.data, names);
  if (value === null) {
    return (
      <WidgetEmpty
        label={text.t(`widget_${spec.type}_name`)}
        text={text.t(`${localePrefix(kit)}_empty_record`)}
      />
    );
  }
  return (
    <StatsFit className={className} size={size} isEditing={isEditing}>
      {(box, scale) => (
        <div
          className={cn("stats-card", `${kit.name}-card`)}
          role={spec.hasControls ? "group" : "img"}
          aria-label={spec.summary(value, text)}
        >
          {spec.render(value, {
            box,
            scale,
            isWide: box.w >= WIDE_LAYOUT_PX,
            isSmall: size.w === 1 && size.h === 1,
            size,
            isEditing,
            art,
            names,
            text,
          })}
        </div>
      )}
    </StatsFit>
  );
}

/** Builds the widgets of one game: cards that scale to their cell, with the empty states. */
export function createStatsWidget<K extends WidgetType, N>(
  kit: StatsGameKit<N>
) {
  return function statsWidget<T>(spec: StatsWidgetSpec<N, T> & { type: K }) {
    const type: WidgetType = spec.type;
    return function StatsWidget({
      widgetId,
      settings,
      size,
      isEditing,
    }: Readonly<WidgetProps>) {
      const { isMe } = useContext(userProfileContext);
      const { t } = useTranslation("user_profile");
      const { section, pending, unsaved } = useStatsSection(
        widgetId,
        settings,
        type,
        isEditing
      );
      const label = t(`widget_${type}_name`);
      const prefix = `${localePrefix(kit)}_empty`;

      if (!section) {
        if (pending) return <div className="stats-fit" />;
        return (
          <WidgetEmpty
            label={label}
            text={t(unsaved ? `${prefix}_after_save` : `${prefix}_no_stats`)}
          />
        );
      }

      const { data, state } = section;
      if (state !== "ok" || !data) {
        let message = t(`${prefix}_no_stats`);
        if (state === "hidden") message = t(`${prefix}_hidden`);
        else if (isMe) message = t(`${prefix}_no_stats_owner`);
        return <WidgetEmpty label={label} text={message} />;
      }
      return (
        <StatsCard
          kit={kit}
          spec={spec}
          section={{ ...section, data }}
          size={size}
          isEditing={isEditing}
        />
      );
    };
  };
}
