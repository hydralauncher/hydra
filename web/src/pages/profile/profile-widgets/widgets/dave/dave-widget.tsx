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
import { hasNames, useDaveNames, type DaveNames } from "./dave-names";
import type { DaveWidgetType } from "./dave-types";
import { useDaveSection } from "./use-dave";
import "../widget-text.scss";
import "./dave.scss";

const ROW_PX = 168;
const GAP_PX = 16;
const ONE_COLUMN_MIN_PX = 250;
const WIDE_MIN_PX = 350;
const MAX_SCALE = 1.6;
const SCALE_EPSILON = 0.0005;
const WIDE_LAYOUT_PX = 500;

export interface DaveBox {
  w: number;
  h: number;
}

export interface DaveText {
  t: TFunction<"user_profile">;
  number: (value: number) => string;
}

export interface DaveView {
  box: DaveBox;
  scale: number;
  /** The card is as wide as its columns on a desktop. */
  isWide: boolean;
  isSmall: boolean;
  art: GameArt;
  names: DaveNames;
  text: DaveText;
}

interface DaveWidgetSpec<T> {
  type: DaveWidgetType;
  /** The card cannot be drawn without the game's tables. */
  needsNames?: boolean;
  /** What the card shows, or null when the player has nothing to show yet. */
  read: (data: Record<string, unknown>, names: DaveNames) => T | null;
  /** The card in one sentence, for screen readers. */
  summary: (value: T, text: DaveText) => string;
  render: (value: T, view: DaveView) => ReactNode;
}

function useDaveText(): DaveText {
  const { t, i18n } = useTranslation("user_profile");
  return useMemo(() => {
    const format = new Intl.NumberFormat(i18n.language, {
      maximumFractionDigits: 0,
    });
    return { t, number: (value: number) => format.format(value) };
  }, [t, i18n.language]);
}

function DaveFit({
  className,
  size,
  isEditing,
  children,
}: Readonly<{
  className: string;
  size: WidgetProps["size"];
  isEditing: boolean;
  children: (box: DaveBox, scale: number) => ReactNode;
}>) {
  const ref = useRef<HTMLDivElement>(null);
  const [fit, setFit] = useState<(DaveBox & { k: number }) | null>(null);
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
    <div ref={ref} className={cn("dave-fit", className)}>
      {fit && (
        <div
          className="dave-fit__box"
          inert={isEditing}
          style={{ width: fit.w, height: fit.h, transform: `scale(${fit.k})` }}
        >
          {children({ w: fit.w, h: fit.h }, fit.k)}
        </div>
      )}
    </div>
  );
}

function DaveCard<T>({
  spec,
  section,
  size,
  isEditing,
}: Readonly<{
  spec: DaveWidgetSpec<T>;
  section: SlotSection & { data: Record<string, unknown> };
  size: WidgetProps["size"];
  isEditing: boolean;
}>) {
  const text = useDaveText();
  const art = useGameArt(section.assetsBaseUrl);
  const names = useDaveNames(section.assetsBaseUrl);
  const className = `dave-fit--${spec.type.slice("g_dave_".length)}`;
  if (!art || !names) return <div className={cn("dave-fit", className)} />;
  if (spec.needsNames && !hasNames(names)) {
    return (
      <WidgetEmpty
        label={text.t(`widget_${spec.type}_name`)}
        text={text.t("widget_dave_empty_not_loaded")}
      />
    );
  }

  const value = spec.read(section.data, names);
  if (value === null) {
    return (
      <WidgetEmpty
        label={text.t(`widget_${spec.type}_name`)}
        text={text.t("widget_dave_empty_record")}
      />
    );
  }
  return (
    <DaveFit className={className} size={size} isEditing={isEditing}>
      {(box, scale) => (
        <div
          className="dave-card"
          role="img"
          aria-label={spec.summary(value, text)}
        >
          {spec.render(value, {
            box,
            scale,
            isWide: box.w >= WIDE_LAYOUT_PX,
            isSmall: size.w === 1 && size.h === 1,
            art,
            names,
            text,
          })}
        </div>
      )}
    </DaveFit>
  );
}

export function daveWidget<T>(spec: DaveWidgetSpec<T>) {
  return function DaveWidget({
    widgetId,
    settings,
    size,
    isEditing,
  }: Readonly<WidgetProps>) {
    const { isMe } = useContext(userProfileContext);
    const { t } = useTranslation("user_profile");
    const { section, pending, unsaved } = useDaveSection(
      widgetId,
      settings,
      spec.type,
      isEditing
    );
    const label = t(`widget_${spec.type}_name`);

    if (!section) {
      if (pending) return <div className="dave-fit" />;
      return (
        <WidgetEmpty
          label={label}
          text={t(
            unsaved
              ? "widget_dave_empty_after_save"
              : "widget_dave_empty_no_stats"
          )}
        />
      );
    }

    const { data, state } = section;
    if (state !== "ok" || !data) {
      let message = t("widget_dave_empty_no_stats");
      if (state === "hidden") message = t("widget_dave_empty_hidden");
      else if (isMe) message = t("widget_dave_empty_no_stats_owner");
      return <WidgetEmpty label={label} text={message} />;
    }
    return (
      <DaveCard
        spec={spec}
        section={{ ...section, data }}
        size={size}
        isEditing={isEditing}
      />
    );
  };
}
